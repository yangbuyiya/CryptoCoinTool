use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const HOUR: u64 = 3_600_000;
const LIMIT: u64 = 800;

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
    let end = clock.server_time / HOUR * HOUR;
    let start = after
        .filter(|at| *at <= end && *at % HOUR == 0)
        .unwrap_or(0)
        .max(end.saturating_sub(HOUR * LIMIT));
    let candles = if start >= end {
        Vec::new()
    } else {
        let rows = client
            .get(format!("{rest}/klines"))
            .query(&[
                ("symbol", symbol),
                ("interval", "1h"),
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
        normalize(&rows, start, end)?
    };
    Ok(HourlyHistory {
        symbol: symbol.into(),
        server_time_ms: clock.server_time,
        closed_at_ms: end,
        candles,
    })
}

fn network(error: reqwest::Error) -> String {
    format!("无法读取 Binance 小时 K 线：{error}")
}

fn normalize(rows: &[Vec<Value>], start: u64, end: u64) -> Result<Vec<Candle>, String> {
    let invalid = "小时 K 线格式或价格无效";
    let mut bars = BTreeMap::new();
    for row in rows {
        let at = row.first().and_then(Value::as_u64).ok_or(invalid)?;
        if at >= end || at < start {
            continue;
        }
        if at % HOUR != 0 || row.get(6).and_then(Value::as_u64) != Some(at + HOUR - 1) {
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
    let bars: Vec<_> = bars.into_values().collect();
    if bars
        .windows(2)
        .any(|w| w[1].time - w[0].time != HOUR / 1000)
        || bars.last().is_some_and(|bar| bar.time * 1000 + HOUR != end)
    {
        return Err("小时 K 线存在缺口或最新收盘尚未发布，请重试".into());
    }
    Ok(bars)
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
        let bars = normalize(&[row(10), row(9), row(11), row(10)], 0, end).unwrap();
        assert_eq!(
            bars.iter().map(|b| b.time).collect::<Vec<_>>(),
            [9 * 3600, 10 * 3600]
        );
        assert_eq!(bars.last().unwrap().time * 1000 + HOUR, 11 * HOUR);
    }
    #[test]
    fn rejects_gaps_conflicts_stale_tails_and_bad_numbers() {
        assert!(normalize(&[row(8), row(10)], 0, 11 * HOUR).is_err());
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
