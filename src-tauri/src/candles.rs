use crate::interval::Interval;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[cfg(test)]
const HOUR: u64 = 3_600_000;
const LIMIT: i32 = 800;

#[derive(Debug, PartialEq, Serialize)]
pub struct Candle {
    pub time: u64, // UTC opening time in seconds for the trend engine
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyHistory {
    pub symbol: String,
    pub server_time_ms: u64,
    pub closed_at_ms: u64, // exclusive end of the last closed interval
    pub candles: Vec<Candle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap_before_ms: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Clock {
    server_time: u64,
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
    let end = interval.floor(clock.server_time).ok_or("交易所时间无效")?;
    let end = match before {
        Some(at) if at <= end && interval.valid_close(at) && after.is_none() => at,
        Some(_) => return Err("历史游标无效".into()),
        None => end,
    };
    let start = after
        .filter(|at| *at <= end && interval.valid_close(*at))
        .unwrap_or(0)
        .max(interval.shift(end, -LIMIT).unwrap_or(0));
    let (candles, mut gap_before_ms) = if start >= end {
        (Vec::new(), None)
    } else {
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
        if before.is_some() && rows.is_empty() {
            (Vec::new(), None)
        } else {
            normalize_interval(&rows, start, end, interval)?
        }
    };
    if after.is_some() && candles.first().is_some_and(|b| b.time * 1000 > start) {
        gap_before_ms = candles.first().map(|b| b.time * 1000);
    }
    Ok(HourlyHistory {
        symbol: symbol.into(),
        server_time_ms: clock.server_time,
        closed_at_ms: end,
        candles,
        gap_before_ms,
    })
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
    normalize_interval(rows, start, end, Interval::Hour)
}

fn normalize_interval(
    rows: &[Vec<Value>],
    start: u64,
    end: u64,
    interval: Interval,
) -> Result<(Vec<Candle>, Option<u64>), String> {
    let invalid = "K 线格式或价格无效";
    let mut bars = BTreeMap::new();
    for row in rows {
        let at = row.first().and_then(Value::as_u64).ok_or(invalid)?;
        if at >= end || at < start {
            continue;
        }
        if interval.floor(at) != Some(at)
            || row.get(6).and_then(Value::as_u64) != Some(interval.shift(at, 1).ok_or(invalid)? - 1)
        {
            return Err(invalid.into());
        }
        let number = |idx: usize| -> Result<f64, &str> {
            row.get(idx)
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .ok_or(invalid)
        };
        let bar = Candle {
            time: at / 1000,
            open: number(1)?,
            high: number(2)?,
            low: number(3)?,
            close: number(4)?,
            volume: number(5)?,
        };
        if bar.low <= 0.0
            || bar.low > bar.open.min(bar.close)
            || bar.high < bar.open.max(bar.close)
            || bar.volume < 0.0
        {
            return Err(invalid.into());
        }
        if let Some(previous) = bars.get(&at) {
            if previous != &bar {
                return Err("同一收盘的 K 线数据冲突".into());
            }
        } else {
            bars.insert(at, bar);
        }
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
        Ok((bars, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
