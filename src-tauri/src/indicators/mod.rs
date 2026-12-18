//! Confirmed candles only. No chart state, persistence or side effects.
//! A Calculator belongs to one market/interval/parameter revision. Replaying
//! history must use a different instance from the live checkpoint.
mod averages;
mod momentum;
mod parameters;
mod support;
mod volatility;
mod volume;

use crate::{candles::Candle, interval::Interval};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub use support::{Anchor, Shared};
pub use volume::Bin;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Output {
    pub series: BTreeMap<String, Vec<Option<f64>>>,
    pub anchors: Vec<Anchor>,
    pub profile: Vec<Bin>,
    pub poc: Option<usize>,
    /// Reason for a missing reading on the most recent close.
    pub reason: Option<&'static str>,
}

impl Output {
    fn row<const N: usize>(&mut self, values: [(&'static str, Option<f64>); N]) {
        self.reason = values
            .iter()
            .all(|v| v.1.is_none())
            .then_some("连续样本不足");
        for (key, value) in values {
            self.series
                .entry(key.into())
                .or_default()
                .push(value.filter(|v| v.is_finite()));
        }
    }

    fn value(&mut self, value: Option<f64>) {
        self.row([("value", value)]);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Engine {
    Average(averages::Average),
    Rsi(momentum::Rsi),
    Kdj(momentum::Kdj),
    Macd(momentum::Macd),
    Volatility(volatility::Volatility),
    Levels(support::Levels),
    Channel(averages::Range),
    Pivot,
    Vwap(volume::Vwap),
    Profile(usize),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Calculator {
    interval: Interval,
    id: String,
    params: Value,
    previous: Option<(u64, f64)>,
    engine: Engine,
}

pub fn validate(id: &str, params: &Value) -> Result<(), String> {
    parameters::engine(id, params).map(drop)
}

fn validate_bar(b: &Candle, interval: Interval, volume: bool) -> Result<(), String> {
    let ms = b.time.checked_mul(1000).ok_or("K 线时间无效")?;
    if interval.floor(ms) != Some(ms)
        || ![b.open, b.high, b.low, b.close]
            .iter()
            .all(|v| v.is_finite())
        || b.high < b.open.max(b.close)
        || b.low > b.open.min(b.close)
        || (volume && (!b.volume.is_finite() || b.volume < 0.))
    {
        return Err("K 线样本无效".into());
    }
    Ok(())
}

impl Calculator {
    pub fn new(
        interval: Interval,
        has_volume: bool,
        id: &str,
        params: &Value,
    ) -> Result<Self, String> {
        let engine = parameters::engine(id, params)?;
        if !has_volume && matches!(engine, Engine::Vwap(_) | Engine::Profile(_)) {
            return Err("该价格来源不提供成交量".into());
        }
        if matches!(interval, Interval::Week | Interval::Month) && matches!(engine, Engine::Pivot) {
            return Err("周线和月线不适用昨日枢轴位".into());
        }
        if matches!(interval, Interval::Day | Interval::Week | Interval::Month)
            && matches!(engine, Engine::Vwap(_))
        {
            return Err("日内 VWAP 仅适用于日线以下周期".into());
        }
        Ok(Self {
            interval,
            id: id.to_owned(),
            params: params.clone(),
            previous: None,
            engine,
        })
    }

    /// Returns columns for new bars only, ignoring replayed timestamps.
    pub fn append(&mut self, bars: &[Candle], daily: &[Candle]) -> Result<Output, String> {
        self.append_shared(&mut Shared::default(), bars, daily)
    }

    /// Share immutable confirmed extrema for the same input in a single batch.
    pub fn append_shared(
        &mut self,
        shared: &mut Shared,
        bars: &[Candle],
        daily: &[Candle],
    ) -> Result<Output, String> {
        if matches!(self.engine, Engine::Profile(_)) {
            return Err("VPVR 需要指定可见区间".into());
        }
        // Validate before touching the checkpoint so a bad page can be retried.
        for b in bars {
            validate_bar(b, self.interval, matches!(self.engine, Engine::Vwap(_)))?;
        }
        if matches!(self.engine, Engine::Pivot) {
            for day in daily {
                validate_bar(day, Interval::Day, false)?;
            }
            if daily.windows(2).any(|w| w[0].time >= w[1].time) {
                return Err("日线顺序无效".into());
            }
        }

        let mut out = Output::default();
        for b in bars {
            if let Some((time, _)) = self.previous {
                if b.time <= time {
                    continue;
                }
                if self.interval.shift(time * 1000, 1) != Some(b.time * 1000) {
                    self.previous = None;
                    self.engine = parameters::engine(&self.id, &self.params)?;
                }
            }
            let prev = self.previous.map(|(_, price)| price);
            match &mut self.engine {
                Engine::Average(s) => s.next(b.close, &mut out),
                Engine::Rsi(s) => s.next(b.close, prev, &mut out),
                Engine::Kdj(s) => s.next(b, &mut out),
                Engine::Macd(s) => s.next(b.close, &mut out),
                Engine::Volatility(s) => s.next(b, prev, &mut out),
                Engine::Levels(s) => s.next(b, shared, &mut out),
                Engine::Channel(range) => {
                    let pair = range.next(b);
                    out.row([
                        ("support", pair.map(|p| p.0)),
                        ("resistance", pair.map(|p| p.1)),
                    ]);
                }
                Engine::Pivot => support::pivot(b, daily, &mut out),
                Engine::Vwap(s) => s.next(b, &mut out),
                Engine::Profile(_) => return Err("VPVR 需要指定可见区间".into()),
            }
            self.previous = Some((b.time, b.close));
        }
        Ok(out)
    }
}

/// Visible is the half-open [start,end) of confirmed candles used by VPVR.
pub fn calculate(
    bars: &[Candle],
    interval: Interval,
    has_volume: bool,
    daily: &[Candle],
    visible: Option<(usize, usize)>,
    id: &str,
    params: &Value,
) -> Result<Output, String> {
    let mut calc = Calculator::new(interval, has_volume, id, params)?;
    if let Engine::Profile(count) = calc.engine {
        let (start, end) = visible.unwrap_or((0, bars.len()));
        let rows = bars.get(start..end).ok_or("可见区间无效")?;
        for b in rows {
            validate_bar(b, interval, true)?;
        }
        if rows.windows(2).any(|w| w[0].time >= w[1].time) {
            return Err("可见 K 线顺序无效".into());
        }
        return volume::profile(rows, count);
    }
    calc.append(bars, daily)
}

#[cfg(test)]
mod tests;
