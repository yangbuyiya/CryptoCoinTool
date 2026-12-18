use super::input::{Params, Sample, HOUR, STEP};
use serde::Serialize;
use std::collections::BTreeMap;

/// Sparse, price-ordered cells [lower inclusive, upper exclusive, long, short].
/// Only within-column relative scores cross the IPC boundary.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub time: u64,
    pub mark: f64,
    pub bins: Vec<[f64; 4]>,
    pub long_peaks: Vec<usize>,
    pub short_peaks: Vec<usize>,
}

struct Scenario {
    born: u64,
    level: f64,
    side: usize,
    band: i32,
    weight: f64,
}

pub(super) fn levels(entry: f64, leverage: u16, margin: f64) -> [f64; 2] {
    let initial = entry / f64::from(leverage);
    [
        (entry - initial) / (1. - margin),
        (entry + initial) / (1. + margin),
    ]
}

fn edge(index: i32, log_step: f64) -> f64 {
    (f64::from(index) * log_step).exp()
}

pub(super) fn band(price: f64, log_step: f64) -> i32 {
    let k = (price.ln() / log_step).floor() as i32;
    // Log and exp are not exact inverses. Keep an exact displayed edge in
    // the upper bin while preserving the preceding representable price.
    if price < edge(k, log_step) {
        k - 1
    } else if price >= edge(k + 1, log_step) {
        k + 1
    } else {
        k
    }
}

fn peaks(bins: &[[f64; 4]], index: usize) -> Vec<usize> {
    let top = bins.iter().map(|b| b[index]).fold(0., f64::max);
    bins.iter()
        .enumerate()
        .filter_map(|(i, b)| (top > 0. && (top - b[index]).abs() <= top * 1e-12).then_some(i))
        .collect()
}

#[derive(Default)]
pub(super) struct Projection {
    candidates: Vec<Scenario>,
    previous: Option<f64>,
}

impl Projection {
    pub(super) fn advance(
        &mut self,
        observation: Option<Sample>,
        params: &Params,
    ) -> Result<(), String> {
        let Some(Sample { mark, interest }) = observation else {
            self.previous = None;
            self.candidates.clear();
            return Ok(());
        };
        let Some(previous) = self.previous.replace(interest) else {
            return Ok(());
        };
        if interest == 0. {
            self.candidates.clear();
            return Ok(());
        }
        let decay = (-((STEP as f64 / HOUR as f64) / params.half_life)).exp2();
        let keep = if interest < previous {
            interest / previous
        } else {
            1.
        };
        self.candidates.retain_mut(|s| {
            s.weight *= decay * keep;
            s.weight > 0.
                && mark.time - s.born <= params.hours * HOUR
                && if s.side == 0 {
                    mark.low > s.level
                } else {
                    mark.high < s.level
                }
        });
        if interest <= previous {
            return Ok(());
        }
        let weight = (interest - previous) / (2. * params.leverage.len() as f64);
        let log_step = (params.step / 100.).ln_1p();
        for &leverage in &params.leverage {
            let levels = levels(mark.close, leverage, params.mmr / 100.);
            for (side, level) in levels.into_iter().enumerate() {
                if !level.is_normal() || level <= 0. {
                    return Err("清算情景参考价超出范围".into());
                }
                self.candidates.push(Scenario {
                    born: mark.time,
                    level,
                    side,
                    band: band(level, log_step),
                    weight,
                });
            }
        }
        Ok(())
    }

    pub(super) fn score(&self, sample: Sample, params: &Params) -> Result<Column, String> {
        let mut weights = BTreeMap::<i32, [f64; 2]>::new();
        let mut max = 0_f64;
        for candidate in &self.candidates {
            let w = &mut weights.entry(candidate.band).or_default()[candidate.side];
            *w += candidate.weight;
            max = max.max(*w);
        }
        if !max.is_finite() {
            return Err("清算情景权重超出范围".into());
        }
        let log_step = (params.step / 100.).ln_1p();
        let mut bins = Vec::with_capacity(weights.len());
        for (k, [long, short]) in weights {
            let lo = edge(k, log_step);
            let hi = edge(k + 1, log_step);
            if lo <= 0. || hi <= lo || !hi.is_finite() {
                return Err("清算情景价档超出范围".into());
            }
            if max > 0. {
                bins.push([lo, hi, long / max * 100., short / max * 100.]);
            }
        }
        Ok(Column {
            time: sample.mark.time,
            mark: sample.mark.close,
            long_peaks: peaks(&bins, 2),
            short_peaks: peaks(&bins, 3),
            bins,
        })
    }

    #[cfg(test)]
    pub(super) fn weight(&self) -> f64 {
        self.candidates.iter().map(|s| s.weight).sum()
    }
}
