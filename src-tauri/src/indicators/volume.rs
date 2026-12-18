use super::{Candle, Output};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Vwap {
    day: Option<u64>,
    weighted: f64,
    volume: f64,
}

impl Vwap {
    pub fn next(&mut self, b: &Candle, out: &mut Output) {
        let day = b.time / 86_400;
        // A gap invalidates the running sum until the next complete UTC day.
        if b.time % 86_400 == 0 {
            *self = Self {
                day: Some(day),
                ..Self::default()
            };
        }
        if self.day != Some(day) {
            out.value(None);
            out.reason = Some("缺少 UTC 日初完整序列");
            return;
        }
        self.weighted += b.volume * ((b.high + b.low + b.close) / 3.);
        self.volume += b.volume;
        out.value((self.volume > 0.).then(|| self.weighted / self.volume));
        if self.volume == 0. {
            out.reason = Some("UTC 当日累计成交量为零");
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Bin {
    pub low: f64,
    pub high: f64,
    pub volume: f64,
}

pub(super) fn profile(rows: &[Candle], count: usize) -> Result<Output, String> {
    if rows.is_empty() {
        return Ok(Output {
            reason: Some("可见范围内无已收盘 K 线"),
            ..Output::default()
        });
    }
    let low = rows.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    let high = rows
        .iter()
        .map(|b| b.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let width = (high - low) / count as f64;
    if !width.is_finite() {
        return Err("VPVR 价格区间无效".into());
    }
    // Collapse a flat viewport into one bin; the last bin includes its upper edge.
    let n = if width == 0. { 1 } else { count };
    let edge = |i| if i == n { high } else { low + width * i as f64 };
    let mut profile: Vec<_> = (0..n)
        .map(|i| Bin {
            low: edge(i),
            high: edge(i + 1),
            volume: 0.,
        })
        .collect();
    // Use bin units for allocation. Subtracting rounded display boundaries
    // makes identical full bins differ by a few ULPs and breaks low-price ties.
    let position = |price: f64| {
        if high == low {
            0.
        } else {
            (price - low) / (high - low) * n as f64
        }
    };
    for b in rows.iter().filter(|b| b.volume > 0.) {
        let start = position(b.low);
        let end = position(b.high);
        if end == start {
            let i = profile.partition_point(|bin| bin.high <= b.low).min(n - 1);
            profile[i].volume += b.volume;
        } else {
            let bins = profile.iter_mut().enumerate().take(end.ceil() as usize);
            for (i, bin) in bins.skip(start as usize) {
                let overlap = end.min((i + 1) as f64) - start.max(i as f64);
                bin.volume += (overlap / (end - start)) * b.volume;
            }
        }
    }
    let mut peak = 0.;
    let mut poc = None;
    for (i, bin) in profile.iter().enumerate() {
        if bin.volume > peak {
            peak = bin.volume;
            poc = Some(i);
        }
    }
    Ok(Output {
        profile,
        poc,
        reason: poc.is_none().then_some("可见区间成交量为零"),
        ..Output::default()
    })
}
