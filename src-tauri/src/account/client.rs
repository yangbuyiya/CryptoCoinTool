//! 私有只读 REST。签名路径、站点与参数全部由后端构造，不接收前端 URL。
use super::{data, Credentials, Page};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, SecondsFormat, Utc};
use hmac::{Hmac, Mac};
use reqwest::{header::HeaderValue, redirect::Policy, Method, Request, StatusCode, Url};
use serde_json::Value;
use sha2::Sha256;
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, AtomicI64, Ordering},
    time::Duration,
};
use tokio::{
    sync::Mutex,
    time::{sleep_until, Instant},
};
use zeroize::Zeroizing;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ApiError {
    Invalid,
    Permission,
    Ip,
    Time,
    Limited,
    Network,
    Unavailable,
    Incomplete,
}

impl ApiError {
    pub(super) fn message(&self) -> &'static str {
        match self {
            Self::Invalid => {
                "无法验证 OKX 凭据，请检查注册站点、实盘 API Key、Secret Key 和 Passphrase"
            }
            Self::Permission => "未确认纯读取权限，请使用仅勾选「读取」的 OKX API Key 重新连接",
            Self::Ip => "当前 IP 无权访问，请检查 OKX API Key 的 IP 白名单",
            Self::Time => "OKX 时间验证失败，请同步电脑时间后重试",
            Self::Limited => "OKX 请求过于频繁，请稍后重试",
            Self::Network => "无法访问 OKX，请检查网络与站点后重试",
            Self::Unavailable => "当前站点或账户暂不支持此查询，请检查 OKX 服务范围",
            Self::Incomplete => "OKX 数据不完整，请稍后重试",
        }
    }

    pub(super) fn invalidates(&self) -> bool {
        matches!(self, Self::Invalid | Self::Permission | Self::Ip)
    }
}

#[derive(Clone, Copy)]
enum Product {
    Swap,
    Futures,
}

impl Product {
    fn name(self) -> &'static str {
        match self {
            Self::Swap => "SWAP",
            Self::Futures => "FUTURES",
        }
    }
}

#[derive(Clone, Copy)]
enum Book {
    Ordinary,
    Stops,
    Trigger,
    Trailing,
}

impl Book {
    fn ord_type(self) -> Option<&'static str> {
        match self {
            Self::Ordinary => None,
            Self::Stops => Some("conditional,oco"),
            Self::Trigger => Some("trigger"),
            Self::Trailing => Some("move_order_stop"),
        }
    }
}

#[derive(Clone, Copy)]
enum Endpoint<'a> {
    Config,
    Time,
    Positions(Product),
    Pending(Product, Book, Option<&'a str>),
}

impl Endpoint<'_> {
    fn url(self, origin: &str) -> Result<Url, ApiError> {
        let path = match self {
            Self::Config => "/api/v5/account/config",
            Self::Time => "/api/v5/public/time",
            Self::Positions(_) => "/api/v5/account/positions",
            Self::Pending(_, Book::Ordinary, _) => "/api/v5/trade/orders-pending",
            Self::Pending(..) => "/api/v5/trade/orders-algo-pending",
        };
        let mut url = Url::parse(origin).map_err(|_| ApiError::Invalid)?;
        url.set_path(path);
        if let Self::Positions(product) | Self::Pending(product, ..) = self {
            url.query_pairs_mut()
                .append_pair("instType", product.name());
        }
        if let Self::Pending(_, book, after) = self {
            let mut query = url.query_pairs_mut();
            if let Some(kind) = book.ord_type() {
                query.append_pair("ordType", kind);
            }
            query.append_pair("limit", "100");
            if let Some(cursor) = after {
                query.append_pair("after", cursor);
            }
        }
        Ok(url)
    }

    // 各端点独立排队，分页、手动刷新和校时重试都遵循两秒内的请求数限制。
    fn pacing(self) -> (usize, Duration) {
        let (slot, ms) = match self {
            Self::Config => (0, 410),
            Self::Time => (1, 210),
            Self::Positions(_) => (2, 210),
            Self::Pending(_, Book::Ordinary, _) => (3, 40),
            Self::Pending(..) => (4, 110),
        };
        (slot, Duration::from_millis(ms))
    }
}

#[cfg(any(test, debug_assertions))]
type Fixture = Box<dyn Fn(&str) -> Value + Send + Sync>;

pub(super) struct Client {
    credentials: Credentials,
    origin: &'static str,
    http: reqwest::Client,
    verified: AtomicBool,
    offset: AtomicI64,
    next: [Mutex<Instant>; 5],
    #[cfg(any(test, debug_assertions))]
    fixture: Option<Fixture>,
}

impl Client {
    pub(super) fn new(credentials: Credentials) -> Result<Self, ApiError> {
        let origin = match credentials.site.as_str() {
            "global" => "https://openapi.okx.com",
            "us" => "https://us.okx.com",
            "eea" => "https://eea.okx.com",
            _ => return Err(ApiError::Invalid),
        };
        for field in [
            &credentials.api_key,
            &credentials.secret_key,
            &credentials.passphrase,
        ] {
            if field.trim().is_empty() || field.chars().any(char::is_control) {
                return Err(ApiError::Invalid);
            }
        }
        let http = reqwest::Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| ApiError::Network)?;
        Ok(Self {
            credentials,
            origin,
            http,
            verified: AtomicBool::new(false),
            offset: AtomicI64::new(0),
            next: std::array::from_fn(|_| Mutex::new(Instant::now())),
            #[cfg(any(test, debug_assertions))]
            fixture: None,
        })
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) fn fixture(
        credentials: Credentials,
        request: impl Fn(&str) -> Value + Send + Sync + 'static,
    ) -> Result<Self, ApiError> {
        let mut client = Self::new(credentials)?;
        client.fixture = Some(Box::new(request));
        Ok(client)
    }

    pub(super) fn credentials(&self) -> &Credentials {
        &self.credentials
    }

    fn now(&self) -> Result<DateTime<Utc>, ApiError> {
        Utc::now()
            .timestamp_millis()
            .checked_add(self.offset.load(Ordering::Relaxed))
            .and_then(DateTime::from_timestamp_millis)
            .ok_or(ApiError::Time)
    }

    // 私有 WS 和 REST 共用校时偏移。严禁把测试输入发给真实交易所。
    pub(super) fn ws_timestamp(&self) -> Result<i64, ApiError> {
        #[cfg(any(test, debug_assertions))]
        if self.fixture.is_some() {
            return Err(ApiError::Unavailable);
        }
        if !self.verified.load(Ordering::Acquire) {
            return Err(ApiError::Permission);
        }
        Ok(self.now()?.timestamp())
    }

    fn request(&self, endpoint: Endpoint<'_>, now: DateTime<Utc>) -> Result<Request, ApiError> {
        let mut request = Request::new(Method::GET, endpoint.url(self.origin)?);
        if matches!(endpoint, Endpoint::Time) {
            return Ok(request);
        }
        let timestamp = now.to_rfc3339_opts(SecondsFormat::Millis, true);
        let mut mac = Hmac::<Sha256>::new_from_slice(self.credentials.secret_key.as_bytes())
            .map_err(|_| ApiError::Invalid)?;
        mac.update(timestamp.as_bytes());
        mac.update(b"GET");
        // 使用实际序列化后的路径与查询串，避免二次编码或参数排序导致签名与请求不符。
        mac.update(&request.url().as_str().as_bytes()[self.origin.len()..]);
        let signature = Zeroizing::new(STANDARD.encode(mac.finalize().into_bytes()));
        for (key, value) in [
            ("ok-access-key", self.credentials.api_key.as_str()),
            ("ok-access-passphrase", self.credentials.passphrase.as_str()),
            ("ok-access-sign", signature.as_str()),
            ("ok-access-timestamp", timestamp.as_str()),
        ] {
            let mut header = HeaderValue::from_str(value).map_err(|_| ApiError::Invalid)?;
            header.set_sensitive(true);
            request.headers_mut().insert(key, header);
        }
        Ok(request)
    }

    async fn send(&self, endpoint: Endpoint<'_>) -> Result<Vec<Value>, ApiError> {
        let (slot, interval) = endpoint.pacing();
        {
            let mut next = self.next[slot].lock().await;
            sleep_until(*next).await;
            *next = Instant::now() + interval;
        }
        let request = self.request(endpoint, self.now()?)?;
        #[cfg(any(test, debug_assertions))]
        if let Some(fixture) = &self.fixture {
            return decode(
                StatusCode::OK,
                fixture(&request.url().as_str()[self.origin.len()..]),
            );
        }
        let response = self
            .http
            .execute(request)
            .await
            .map_err(|_| ApiError::Network)?;
        let status = response.status();
        if status.is_redirection() || status.is_server_error() {
            return Err(ApiError::Network);
        }
        // 401 也会带可用于校时的业务码。只向上返回本地枚举，绝不拼接服务端的 msg。
        // 收到响应头之后仍可能断网。传输失败时暂停复核，不能误判为权限被撤回。
        let bytes = response.bytes().await.map_err(|_| ApiError::Network)?;
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        decode(status, body)
    }

    pub(super) async fn sync_clock(&self) -> Result<(), ApiError> {
        let time = self.send(Endpoint::Time).await?;
        let server = time
            .first()
            .and_then(|row| row["ts"].as_str())
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .ok_or(ApiError::Time)?;
        self.offset
            .store(server - Utc::now().timestamp_millis(), Ordering::Relaxed);
        Ok(())
    }

    async fn get(&self, endpoint: Endpoint<'_>) -> Result<Vec<Value>, ApiError> {
        match self.send(endpoint).await {
            Err(ApiError::Time) => {
                self.sync_clock().await?;
                self.send(endpoint).await
            }
            result => result,
        }
    }

    pub(super) async fn verify(&self) -> Result<(), ApiError> {
        self.verified.store(false, Ordering::Release);
        let config = self.get(Endpoint::Config).await.map_err(|e| match e {
            ApiError::Incomplete => ApiError::Permission,
            other => other,
        })?;
        if config.len() != 1
            || !config[0]["perm"]
                .as_str()
                .is_some_and(|perm| perm.split(',').all(|v| v.trim() == "read_only"))
        {
            return Err(ApiError::Permission);
        }
        self.verified.store(true, Ordering::Release);
        Ok(())
    }

    pub(super) async fn fetch(&self, page: Page) -> Result<Vec<Value>, ApiError> {
        let rows = self.snapshot(page).await?;
        Ok(super::book::Book::new(page, rows)?.official())
    }

    // Keep the private rows in Rust. The same reducer validates REST and WS fields.
    pub(super) async fn snapshot(&self, page: Page) -> Result<Vec<Value>, ApiError> {
        self.snapshot_for(page, false).await
    }

    pub(super) async fn snapshot_for(
        &self,
        page: Page,
        swap_only: bool,
    ) -> Result<Vec<Value>, ApiError> {
        if !self.verified.load(Ordering::Acquire) {
            return Err(ApiError::Permission);
        }
        let result = match page {
            Page::Summary | Page::Positions => self.positions(swap_only).await,
            Page::Orders => self.orders(&[Book::Ordinary], swap_only).await,
            Page::Algos => {
                self.orders(&[Book::Stops, Book::Trigger, Book::Trailing], swap_only)
                    .await
            }
        };
        if result.as_ref().is_err_and(ApiError::invalidates) {
            self.verified.store(false, Ordering::Release);
        }
        result
    }

    async fn positions(&self, swap_only: bool) -> Result<Vec<Value>, ApiError> {
        let mut rows = vec![];
        for product in [Product::Swap, Product::Futures] {
            if swap_only && matches!(product, Product::Futures) {
                continue;
            }
            for row in self.get(Endpoint::Positions(product)).await? {
                if row["instType"] != product.name() {
                    return Err(ApiError::Incomplete);
                }
                rows.push(row);
            }
        }
        Ok(rows)
    }

    async fn orders(&self, books: &[Book], swap_only: bool) -> Result<Vec<Value>, ApiError> {
        let mut orders = HashMap::<String, (u64, Value)>::new();
        for product in [Product::Swap, Product::Futures] {
            if swap_only && matches!(product, Product::Futures) {
                continue;
            }
            for &book in books {
                let mut seen = HashSet::new();
                let mut after = None;
                loop {
                    let items = self
                        .get(Endpoint::Pending(product, book, after.as_deref()))
                        .await?;
                    let full = items.len() == 100;
                    if items.len() > 100 {
                        return Err(ApiError::Incomplete);
                    }
                    for item in items {
                        let id = data::check_order(&item, product.name(), book.ord_type())?;
                        after = Some(id.to_owned());
                        let updated = item["uTime"]
                            .as_str()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0);
                        if orders.get(id).is_none_or(|(prev, _)| *prev < updated) {
                            orders.insert(id.to_owned(), (updated, item));
                        }
                    }
                    if !full {
                        break;
                    }
                    if !seen.insert(after.clone()) {
                        return Err(ApiError::Incomplete);
                    }
                }
            }
        }
        Ok(orders.into_values().map(|(_, row)| row).collect())
    }
}

fn decode(status: StatusCode, mut body: Value) -> Result<Vec<Value>, ApiError> {
    let error = match body["code"].as_str() {
        Some("0") if status.is_success() => match body["data"].take() {
            Value::Array(rows) => return Ok(rows),
            _ => ApiError::Incomplete,
        },
        Some("50102" | "50112") => ApiError::Time,
        Some("50035" | "50110" | "50121") => ApiError::Ip,
        Some("50030" | "50120") => ApiError::Permission,
        Some(
            "50007" | "50008" | "50012" | "50100" | "50101" | "50103" | "50104" | "50105" | "50106"
            | "50107" | "50111" | "50113" | "50114" | "50119",
        ) => ApiError::Invalid,
        Some("50011" | "50040" | "50061") => ApiError::Limited,
        Some("50051" | "50052" | "50059" | "50060" | "50067") => ApiError::Unavailable,
        _ if status == StatusCode::TOO_MANY_REQUESTS => ApiError::Limited,
        _ if status == StatusCode::UNAUTHORIZED => ApiError::Invalid,
        _ if status == StatusCode::FORBIDDEN => ApiError::Unavailable,
        None if status.is_success() => ApiError::Incomplete,
        _ => ApiError::Network,
    };
    Err(error)
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
