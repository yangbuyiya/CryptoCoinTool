use super::ChartHistory;
use crate::{
    candles::{parse_ohlc, Candle, HourlyHistory, OkxSeries},
    interval::Interval,
};
use serde_json::Value;

pub(super) const MARK: OkxSeries<Option<f64>> = OkxSeries {
    latest: "/market/mark-price-candles",
    history: "/market/history-mark-price-candles",
    limit: 100,
    decode: decode_mark,
};

/// Both mark endpoints and the business channel are [ts, o, h, l, c, confirm].
/// Decode without a fake volume so a trade frame never parses as a mark frame.
pub fn decode_mark(
    row: &[Value],
    interval: Interval,
) -> Result<(Candle<Option<f64>>, bool), &'static str> {
    const INVALID: &str = "OKX 标记价 K 线无效";
    let [time, _, _, _, _, confirm] = row else {
        return Err(INVALID);
    };
    let at = time
        .as_str()
        .and_then(|s| s.parse().ok())
        .filter(|at| interval.valid_close(*at))
        .ok_or(INVALID)?;
    let closed = match confirm.as_str() {
        Some("1") => true,
        Some("0") => false,
        _ => return Err(INVALID),
    };
    Ok((parse_ohlc(row, at, None)?, closed))
}

pub(crate) async fn fetch_mark(
    client: &reqwest::Client,
    id: &str,
    after: Option<u64>,
    interval: Interval,
    before: Option<u64>,
) -> Result<ChartHistory, String> {
    MARK.fetch(client, id, after, interval, before).await
}

pub(crate) fn with_volume(history: HourlyHistory) -> ChartHistory {
    ChartHistory {
        symbol: history.symbol,
        server_time_ms: history.server_time_ms,
        closed_at_ms: history.closed_at_ms,
        gap_before_ms: history.gap_before_ms,
        candles: history.candles.into_iter().map(Into::into).collect(),
    }
}

impl From<Candle> for Candle<Option<f64>> {
    fn from(c: Candle) -> Self {
        Self {
            time: c.time,
            open: c.open,
            high: c.high,
            low: c.low,
            close: c.close,
            volume: Some(c.volume),
        }
    }
}
