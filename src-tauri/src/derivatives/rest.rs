//! V5 public endpoints only. Market, account and chart history clients do not
//! share this request budget or its cancellation state.
use super::decode;
use crypto_coin_tool::{interval::Interval, okx};
use reqwest::{header::RETRY_AFTER, Client};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use tokio::{
    sync::{Mutex, Semaphore},
    time::{sleep_until, Instant},
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestError {
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_after_ms: Option<u64>,
}

impl From<String> for RequestError {
    fn from(message: String) -> Self {
        Self {
            message,
            retry_after_ms: None,
        }
    }
}

impl From<&str> for RequestError {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}

impl RequestError {
    fn throttled(delay: Duration) -> Self {
        Self {
            message: format!("OKX 接口限流，{} 秒后重试", delay.as_secs_f64().ceil()),
            retry_after_ms: Some(u64::try_from(delay.as_millis()).unwrap_or(u64::MAX)),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Oi,
    OiHistory,
    Ratio,
    Funding,
    FundingHistory,
    Marks,
}

impl Kind {
    fn path(self) -> &'static str {
        match self {
            Self::Oi => "/public/open-interest",
            Self::OiHistory => "/rubik/stat/contracts/open-interest-history",
            Self::Ratio => "/rubik/stat/contracts/long-short-account-ratio-contract",
            Self::Funding => "/public/funding-rate",
            Self::FundingHistory => "/public/funding-rate-history",
            Self::Marks => "/market/history-mark-price-candles",
        }
    }

    fn spacing(self) -> Duration {
        // Contract account ratio allows 5 requests per 2s. Other endpoints
        // in this set allow at least 10 per 2s. Leave room at the boundaries.
        Duration::from_millis(if self == Self::Ratio { 450 } else { 250 })
    }

    pub(super) fn snapshot(self) -> bool {
        matches!(self, Self::Oi | Self::Funding)
    }
}

#[derive(Debug)]
pub(super) struct Query {
    pub kind: Kind,
    pub count: usize,
    pub period: Interval,
    pub step: u64,
    pub cutoff: u64,
}

impl Query {
    pub fn new(
        kind: Kind,
        period: Option<&str>,
        count: Option<usize>,
        before_ms: Option<u64>,
        now: u64,
    ) -> Result<Self, String> {
        let period = match period.unwrap_or("5m") {
            "5m" => Interval::Five,
            "15m" => Interval::Quarter,
            "30m" => Interval::Half,
            "1H" => Interval::Hour,
            "4H" => Interval::Four,
            _ => return Err("不支持的合约采样周期".into()),
        };
        let count = count.unwrap_or(100);
        if !(1..=1200).contains(&count)
            || before_ms.is_some_and(|t| !decode::valid_time(t))
            || kind == Kind::Marks && period != Interval::Five
        {
            return Err("合约历史参数无效".into());
        }
        Ok(Self {
            kind,
            period,
            count: if kind.snapshot() { 1 } else { count },
            step: period.shift(0, 1).ok_or("合约周期无效")?,
            // A fresh snapshot naturally arrives after its request starts.
            cutoff: if kind.snapshot() {
                before_ms.unwrap_or(u64::MAX)
            } else {
                before_ms.unwrap_or(now).min(now)
            },
        })
    }

    // All three V5 cursor types below are exclusive. Samples timestamped at
    // settlement use an inclusive cutoff, interval data use the previous open.
    pub fn initial_cursor(&self) -> u64 {
        match self.kind {
            Kind::FundingHistory => self.cutoff + 1,
            _ => self.cutoff - self.cutoff % self.step,
        }
    }

    fn params<'a>(
        &self,
        id: &'a str,
        cursor: &'a str,
        limit: &'a str,
    ) -> Vec<(&'static str, &'a str)> {
        let mut params = vec![("instId", id)];
        match self.kind {
            Kind::Oi => params.push(("instType", "SWAP")),
            Kind::Funding => (),
            Kind::OiHistory | Kind::Ratio => {
                params.extend([
                    ("period", self.period.okx_bar()),
                    ("end", cursor),
                    ("limit", limit),
                ]);
            }
            Kind::FundingHistory => params.extend([("after", cursor), ("limit", limit)]),
            Kind::Marks => params.extend([("bar", "5m"), ("after", cursor), ("limit", limit)]),
        }
        params
    }

    pub fn merge(
        &self,
        id: &str,
        rows: Vec<Value>,
        cursor: u64,
        output: &mut BTreeMap<u64, Value>,
    ) -> Result<Option<u64>, String> {
        let mut next = cursor;
        for row in rows {
            let Some(raw) = decode::cursor(self.kind, &row, id) else {
                continue;
            };
            if !self.kind.snapshot() && raw >= cursor {
                continue;
            }
            next = next.min(raw);
            if let Some((ts, value)) = decode::sample(self.kind, &row, raw, self.step) {
                if ts <= self.cutoff {
                    if output.get(&ts).is_some_and(|old| *old != value) {
                        return Err("同一时刻的 OKX 合约数据冲突".into());
                    }
                    output.insert(ts, value);
                }
            }
        }
        Ok((!self.kind.snapshot() && next < cursor).then_some(next))
    }
}

pub(super) struct Rest {
    slots: Semaphore,
    // Serializes pages per endpoint, even during rapid subscription changes.
    next: [Mutex<Option<Instant>>; 6],
}

impl Default for Rest {
    fn default() -> Self {
        Self {
            slots: Semaphore::new(2),
            next: std::array::from_fn(|_| Mutex::new(None)),
        }
    }
}

#[derive(Deserialize)]
struct Envelope {
    code: String,
    #[serde(default)]
    data: Vec<Value>,
}

pub(super) fn retry_after(headers: &reqwest::header::HeaderMap) -> Duration {
    let delay = headers
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|text| {
            text.parse::<u64>().ok().or_else(|| {
                let at = chrono::DateTime::parse_from_rfc2822(text).ok()?;
                Some((at.timestamp() - chrono::Utc::now().timestamp()).max(0) as u64)
            })
        });
    Duration::from_secs(delay.unwrap_or(2).max(2))
}

impl Rest {
    async fn page(
        &self,
        client: &Client,
        q: &Query,
        id: &str,
        cursor: u64,
        limit: usize,
    ) -> Result<Vec<Value>, RequestError> {
        let mut next = self.next[q.kind as usize].lock().await;
        if let Some(deadline) = *next {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining > q.kind.spacing() {
                // Return long backoffs to the scheduler so other tools can run.
                return Err(RequestError::throttled(remaining));
            }
            sleep_until(deadline).await;
        }
        let _permit = self.slots.acquire().await.map_err(|_| "合约服务已关闭")?;
        *next = Some(Instant::now() + q.kind.spacing());
        let response = client
            .get(format!("{}{}", okx::REST, q.kind.path()))
            .query(&q.params(id, &cursor.to_string(), &limit.to_string()))
            .send()
            .await
            .map_err(|_| "OKX 公共接口连接超时或不可达")?;
        if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
            || (!response.status().is_success() && response.headers().contains_key(RETRY_AFTER))
        {
            let delay = retry_after(response.headers());
            *next = Instant::now().checked_add(delay);
            return Err(RequestError::throttled(delay));
        }
        if !response.status().is_success() {
            return Err(format!("OKX 公共接口不可用 (HTTP {})", response.status().as_u16()).into());
        }
        let body: Envelope = response.json().await.map_err(|_| "OKX 公共数据格式错误")?;
        match body.code.as_str() {
            "0" => Ok(body.data),
            "50011" | "50040" => {
                *next = Some(Instant::now() + Duration::from_secs(2));
                Err(RequestError::throttled(Duration::from_secs(2)))
            }
            _ => Err("OKX 未提供该合约数据".into()),
        }
    }

    pub async fn fetch(&self, query: &Query, id: &str) -> Result<Vec<Value>, RequestError> {
        // Reuse the connection for all pages, then drop the pool as soon as
        // the request completes or the chart cancels it.
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| "无法初始化 OKX 公共数据连接")?;
        let mut output = BTreeMap::new();
        let mut cursor = query.initial_cursor();
        // Allow one extra page for malformed/duplicate/unconfirmed samples.
        for _ in 0..=query.count.div_ceil(100) {
            let limit = (query.count - output.len()).min(100);
            let page = self.page(&client, query, id, cursor, limit).await?;
            let Some(next) = query.merge(id, page, cursor, &mut output)? else {
                break;
            };
            if output.len() >= query.count {
                break;
            }
            cursor = next;
        }
        let excess = output.len().saturating_sub(query.count);
        Ok(output.into_values().skip(excess).collect())
    }
}

#[tokio::test]
async fn throttled_page_returns_before_taking_a_network_slot() {
    let rest = Rest::default();
    let q = Query::new(Kind::Ratio, None, None, None, 1_797_586_200_000).unwrap();
    *rest.next[q.kind as usize].lock().await = Some(Instant::now() + Duration::from_secs(60));
    let error = rest.fetch(&q, "BTC-USDT-SWAP").await.unwrap_err();
    let ipc = serde_json::to_value(&error).unwrap();
    assert!(ipc["retryAfterMs"].as_u64().unwrap() > 0);
    assert_eq!(rest.slots.available_permits(), 2);
    assert!(rest.next[Kind::Oi as usize].lock().await.is_none());
}
