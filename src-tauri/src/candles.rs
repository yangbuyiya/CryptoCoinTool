use crate::interval::Interval;
use crate::okx;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[cfg(test)]
const HOUR: u64 = 3_600_000;
const LIMIT: i32 = 800;
const OKX_PAGE: i32 = 300;
const INVALID: &str = "K 线格式或价格无效";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candle<V = f64> {
    pub time: u64, // UTC opening time in seconds for the trend engine
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: V,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyHistory<V = f64> {
    pub symbol: String,
    pub server_time_ms: u64,
    pub closed_at_ms: u64, // exclusive end of the last closed interval
    pub candles: Vec<Candle<V>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_before_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clock {
    server_time: u64,
}

fn bounds(
    server_time_ms: u64,
    after: Option<u64>,
    interval: Interval,
    before: Option<u64>,
) -> Result<(u64, u64), String> {
    let end = interval.floor(server_time_ms).ok_or("交易所时间无效")?;
    let end = match before {
        Some(at) if at <= end && interval.valid_close(at) && after.is_none() => at,
        Some(_) => return Err("历史游标无效".into()),
        None => end,
    };
    let start = after
        .filter(|at| *at <= end && interval.valid_close(*at))
        .unwrap_or(0)
        .max(interval.shift(end, -LIMIT).unwrap_or(0));
    Ok((start, end))
}

pub(crate) async fn fetch(
    client: &reqwest::Client,
    rest: &str,
    symbol: &str,
    after: Option<u64>,
    interval: Interval,
    before: Option<u64>,
) -> Result<HourlyHistory, String> {
    let clock = client
        .get(format!("{rest}/time"))
        .send()
        .await
        .map_err(network)?
        .error_for_status()
        .map_err(network)?
        .json::<Clock>()
        .await
        .map_err(network)?;
    let (start, end) = bounds(clock.server_time, after, interval, before)?;
    let mut bars = BTreeMap::new();
    if start < end {
        let rows = client
            .get(format!("{rest}/klines"))
            .query(&[
                ("symbol", symbol),
                ("interval", interval.name()),
                ("limit", "800"),
                ("startTime", &start.to_string()),
                ("endTime", &(end - 1).to_string()),
            ])
            .send()
            .await
            .map_err(network)?
            .error_for_status()
            .map_err(network)?
            .json::<Vec<Vec<Value>>>()
            .await
            .map_err(network)?;
        bars = binance_bars(&rows, start, end, interval)?;
    }
    let (candles, gap_before_ms) = normalize_bars(bars, after, before, start, end, interval)?;
    Ok(HourlyHistory {
        symbol: symbol.into(),
        server_time_ms: clock.server_time,
        closed_at_ms: end,
        candles,
        gap_before_ms,
    })
}

pub(crate) async fn fetch_okx(
    client: &reqwest::Client,
    symbol: &str,
    after: Option<u64>,
    interval: Interval,
    before: Option<u64>,
) -> Result<HourlyHistory, String> {
    TRADES.fetch(client, symbol, after, interval, before).await
}

pub(crate) struct OkxSeries<V> {
    pub latest: &'static str,
    pub history: &'static str,
    pub limit: i32,
    pub decode: fn(&[Value], Interval) -> Result<(Candle<V>, bool), &'static str>,
}

const TRADES: OkxSeries<f64> = OkxSeries {
    latest: "/market/candles",
    history: "/market/history-candles",
    limit: OKX_PAGE,
    decode: decode_okx_candle,
};

impl<V: PartialEq> OkxSeries<V> {
    pub(crate) async fn fetch(
        &self,
        client: &reqwest::Client,
        symbol: &str,
        after: Option<u64>,
        interval: Interval,
        before: Option<u64>,
    ) -> Result<HourlyHistory<V>, String> {
        let server_time_ms = okx::server_time(client).await?;
        let (start, end) = bounds(server_time_ms, after, interval, before)?;
        let path = if before.is_some() {
            self.history
        } else {
            self.latest
        };
        let mut bars = BTreeMap::new();
        // OKX "after" requests candles older than the given opening time. Each
        // page starts strictly before the oldest open returned by the last page.
        let mut cursor = end;
        while cursor > start {
            let limit = okx_page_size(interval, start, cursor).min(self.limit);
            let rows = okx::get::<Vec<Value>>(
                client,
                path,
                &[
                    ("instId", symbol),
                    ("bar", interval.okx_bar()),
                    ("after", &cursor.to_string()),
                    ("limit", &limit.to_string()),
                ],
            )
            .await?;
            if rows.is_empty() {
                break;
            }
            cursor = self.append(&mut bars, &rows, interval, start, cursor)?;
            if rows.len() < limit as usize {
                break;
            }
        }
        let (candles, gap_before_ms) = normalize_bars(bars, after, before, start, end, interval)?;
        Ok(HourlyHistory {
            symbol: symbol.into(),
            server_time_ms,
            closed_at_ms: end,
            candles,
            gap_before_ms,
        })
    }

    pub(crate) fn append(
        &self,
        bars: &mut BTreeMap<u64, Candle<V>>,
        rows: &[Vec<Value>],
        interval: Interval,
        start: u64,
        cursor: u64,
    ) -> Result<u64, String> {
        let mut oldest = cursor;
        for row in rows {
            let (bar, closed) = (self.decode)(row, interval)?;
            let at = bar.time * 1000;
            oldest = oldest.min(at);
            if closed && at >= start && (at < cursor || bars.contains_key(&at)) {
                insert_bar(bars, at, bar)?;
            }
        }
        if oldest >= cursor {
            return Err("OKX 历史游标未前移".into());
        }
        Ok(oldest)
    }
}

fn okx_page_size(interval: Interval, start: u64, cursor: u64) -> i32 {
    (1..OKX_PAGE)
        .find(|&n| interval.shift(cursor, -n).is_none_or(|at| at <= start))
        .unwrap_or(OKX_PAGE)
}

/// REST and the business WebSocket both return [ts,o,h,l,c,vol,volCcy,volCcyQuote,confirm].
pub fn decode_okx_candle(
    row: &[Value],
    interval: Interval,
) -> Result<(Candle, bool), &'static str> {
    let at = row
        .first()
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .filter(|at| interval.valid_close(*at))
        .ok_or(INVALID)?;
    let closed = match row.get(8).and_then(Value::as_str) {
        Some("1") => true,
        Some("0") => false,
        _ => return Err(INVALID),
    };
    Ok((parse_bar(row, at)?, closed))
}

fn network(error: reqwest::Error) -> String {
    format!("无法读取 Binance K 线：{error}")
}

#[cfg(test)]
fn normalize(
    rows: &[Vec<Value>],
    start: u64,
    end: u64,
) -> Result<(Vec<Candle>, Option<u64>), String> {
    let bars = binance_bars(rows, start, end, Interval::Hour)?;
    normalize_bars(bars, None, None, start, end, Interval::Hour)
}

fn binance_bars(
    rows: &[Vec<Value>],
    start: u64,
    end: u64,
    interval: Interval,
) -> Result<BTreeMap<u64, Candle>, String> {
    let mut bars = BTreeMap::new();
    for row in rows {
        let at = row.first().and_then(Value::as_u64).ok_or(INVALID)?;
        if at >= end || at < start {
            continue;
        }
        if interval.floor(at) != Some(at)
            || row.get(6).and_then(Value::as_u64) != Some(interval.shift(at, 1).ok_or(INVALID)? - 1)
        {
            return Err(INVALID.into());
        }
        insert_bar(&mut bars, at, parse_bar(row, at)?)?;
    }
    Ok(bars)
}

fn parse_bar(row: &[Value], at: u64) -> Result<Candle, &'static str> {
    let volume = row
        .get(5)
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or(INVALID)?;
    parse_ohlc(row, at, volume)
}

pub(crate) fn parse_ohlc<V>(row: &[Value], at: u64, volume: V) -> Result<Candle<V>, &'static str> {
    let number = |idx: usize| -> Result<f64, &str> {
        row.get(idx)
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|x| x.is_finite())
            .ok_or(INVALID)
    };
    let bar = Candle {
        time: at / 1000,
        open: number(1)?,
        high: number(2)?,
        low: number(3)?,
        close: number(4)?,
        volume,
    };
    if bar.low <= 0.0 || bar.low > bar.open.min(bar.close) || bar.high < bar.open.max(bar.close) {
        return Err(INVALID);
    }
    Ok(bar)
}

fn insert_bar<V: PartialEq>(
    bars: &mut BTreeMap<u64, Candle<V>>,
    at: u64,
    bar: Candle<V>,
) -> Result<(), String> {
    if let Some(previous) = bars.get(&at) {
        if previous != &bar {
            return Err("同一收盘的 K 线数据冲突".into());
        }
    } else {
        bars.insert(at, bar);
    }
    Ok(())
}

fn normalize_bars<V>(
    bars: BTreeMap<u64, Candle<V>>,
    after: Option<u64>,
    before: Option<u64>,
    start: u64,
    end: u64,
    interval: Interval,
) -> Result<(Vec<Candle<V>>, Option<u64>), String> {
    if start >= end || (before.is_some() && bars.is_empty()) {
        return Ok((Vec::new(), None));
    }
    let mut bars: Vec<_> = bars.into_values().collect();
    if bars
        .last()
        .is_none_or(|bar| interval.shift(bar.time * 1000, 1) != Some(end))
    {
        return Err("最新收盘尚未发布，请重试".into());
    }
    // Price structure cannot span a missing hour. The contiguous tail can still
    // support an hourly reading even when there are too few complete 4h parents.
    let gap = bars
        .windows(2)
        .rposition(|w| interval.shift(w[0].time * 1000, 1) != Some(w[1].time * 1000));
    if let Some(index) = gap {
        let tail = bars.split_off(index + 1);
        let start = tail[0].time * 1000;
        Ok((tail, Some(start)))
    } else {
        let gap = bars
            .first()
            .map(|b| b.time * 1000)
            .filter(|at| after.is_some() && *at > start);
        Ok((bars, gap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn okx_row(hour: u64, confirm: &str) -> Vec<Value> {
        vec![
            Value::from((hour * HOUR).to_string()),
            "10".into(),
            "12".into(),
            "9".into(),
            "11".into(),
            "1.5".into(),
            "15".into(),
            "15".into(),
            confirm.into(),
        ]
    }

    #[test]
    fn okx_pages_form_one_contiguous_history_with_exclusive_cursor() {
        let interval = Interval::Hour;
        let (start, end) = bounds(1000 * HOUR + 1234, None, interval, None).unwrap();
        let mut bars = BTreeMap::new();
        let mut cursor = end;
        for count in [300, 300, 200] {
            assert_eq!(okx_page_size(interval, start, cursor), count);
            let page: Vec<_> = (1..=count)
                .map(|n| okx_row(cursor / HOUR - n as u64, "1"))
                .collect();
            cursor = TRADES
                .append(&mut bars, &page, interval, start, cursor)
                .unwrap();
        }
        assert_eq!(cursor, start);
        let (bars, gap) = normalize_bars(bars, None, None, start, end, interval).unwrap();
        assert_eq!(bars.len(), LIMIT as usize);
        assert_eq!(bars[0].time * 1000, start);
        assert_eq!(bars[799].time * 1000, end - HOUR);
        assert_eq!(bars[0].volume, 1.5);
        assert_eq!(gap, None);
        assert_eq!(okx_page_size(interval, end - HOUR, end), 1);
        assert_eq!(bounds(end, Some(end), interval, None), Ok((end, end)));
        assert!(bounds(end, Some(start), interval, Some(end)).is_err());
        assert!(bounds(end, None, interval, Some(end + HOUR)).is_err());
    }

    #[test]
    fn okx_rejects_unconfirmed_invalid_and_stalled_history() {
        let mut bars = BTreeMap::new();
        let interval = Interval::Hour;
        let end = 11 * HOUR;
        let start = 8 * HOUR;
        let page = [okx_row(10, "0"), okx_row(9, "1")];
        assert_eq!(
            TRADES
                .append(&mut bars, &page, interval, start, end)
                .unwrap(),
            9 * HOUR
        );
        assert_eq!(bars.len(), 1);
        assert!(TRADES
            .append(&mut bars, &page, interval, start, 9 * HOUR)
            .is_err());
        assert!(normalize_bars(bars, None, None, start, end, interval).is_err());
        for (index, value) in [(0, "1"), (4, "NaN"), (5, "-1"), (8, "2")] {
            let mut bad = okx_row(10, "1");
            bad[index] = Value::from(value);
            assert!(decode_okx_candle(&bad, interval).is_err());
        }
        let mut bars = BTreeMap::new();
        TRADES
            .append(&mut bars, &[okx_row(10, "1")], interval, start, end)
            .unwrap();
        let (_, gap) = normalize_bars(bars, Some(start), None, start, end, interval).unwrap();
        assert_eq!(gap, Some(10 * HOUR));
    }

    #[tokio::test]
    #[ignore = "OKX public REST"]
    async fn live_okx_history() {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap();
        let interval = Interval::Hour;
        let latest = fetch_okx(&http, "BTC-USDT", None, interval, None)
            .await
            .unwrap();
        assert_eq!(latest.candles.len(), LIMIT as usize);
        assert_eq!(latest.gap_before_ms, None);
        let cursor = latest.candles[0].time * 1000;
        let older = fetch_okx(&http, "BTC-USDT", None, interval, Some(cursor))
            .await
            .unwrap();
        assert_eq!(older.candles.len(), LIMIT as usize);
        assert_eq!(older.closed_at_ms, cursor);
        assert_eq!(older.candles.last().unwrap().time * 1000 + HOUR, cursor);
        let after = latest.closed_at_ms - HOUR;
        let newer = fetch_okx(&http, "BTC-USDT", Some(after), interval, None)
            .await
            .unwrap();
        assert_eq!(newer.candles.first(), latest.candles.last());
        for i in [Interval::Day, Interval::Week, Interval::Month] {
            let series = fetch_okx(&http, "BTC-USDT", None, i, None).await.unwrap();
            assert!(!series.candles.is_empty() && series.gap_before_ms.is_none());
        }
    }

    fn row(h: u64) -> Vec<Value> {
        serde_json::from_value(serde_json::json!([
            h * HOUR,
            "10",
            "12",
            "9",
            "11",
            "0",
            (h + 1) * HOUR - 1
        ]))
        .unwrap()
    }
    #[test]
    fn sorts_closed_hours_and_deduplicates_a_short_listing() {
        let now = 11 * HOUR + 37 * 60_000;
        let end = now / HOUR * HOUR;
        let (bars, gap) = normalize(&[row(10), row(9), row(11), row(10)], 0, end).unwrap();
        assert_eq!(gap, None);
        assert_eq!(
            bars.iter().map(|b| b.time).collect::<Vec<_>>(),
            [9 * 3600, 10 * 3600]
        );
        assert_eq!(bars.last().unwrap().time * 1000 + HOUR, 11 * HOUR);
    }
    #[test]
    fn keeps_a_contiguous_tail_and_rejects_conflicts_stale_tails_and_bad_numbers() {
        let mut rows: Vec<_> = (1..200).map(row).collect();
        rows.extend((202..250).map(row));
        let (tail, gap) = normalize(&rows, 0, 250 * HOUR).unwrap();
        assert_eq!(gap, Some(202 * HOUR));
        assert_eq!(tail.len(), 48);
        assert!(normalize(&[row(9)], 0, 11 * HOUR).is_err());
        let mut other = row(10);
        other[4] = Value::from("10");
        assert!(normalize(&[row(10), other], 0, 11 * HOUR).is_err());
        for (idx, value) in [(2, "8"), (3, "0"), (5, "-1"), (4, "NaN")] {
            let mut invalid = row(10);
            invalid[idx] = Value::from(value);
            assert!(normalize(&[invalid], 0, 11 * HOUR).is_err());
        }
    }
}
