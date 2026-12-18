use super::{Candle, Output};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Both Wilder and EMA seed from the first complete mean.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Smooth {
    remaining: usize,
    period: usize,
    alpha: f64,
    state: f64,
}

impl Smooth {
    fn new(period: usize, alpha: f64) -> Self {
        Self {
            remaining: period,
            period,
            alpha,
            state: 0.,
        }
    }
    pub fn wilder(period: usize) -> Self {
        Self::new(period, 1. / period as f64)
    }
    fn ema(period: usize) -> Self {
        Self::new(period, 2. / (period + 1) as f64)
    }

    pub fn next(&mut self, value: f64) -> Option<f64> {
        if self.remaining > 0 {
            self.state += value;
            self.remaining -= 1;
            if self.remaining > 0 {
                return None;
            }
            self.state /= self.period as f64;
        } else {
            self.state += self.alpha * (value - self.state);
        }
        Some(self.state)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Window<T> {
    period: usize,
    values: VecDeque<T>,
}

impl<T> Window<T> {
    pub fn new(period: usize) -> Self {
        Self {
            period,
            values: VecDeque::new(),
        }
    }

    pub fn next(&mut self, value: T) -> Option<&VecDeque<T>> {
        self.values.push_back(value);
        if self.values.len() > self.period {
            self.values.pop_front();
        }
        (self.values.len() == self.period).then_some(&self.values)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Range(Window<(f64, f64)>);

impl Range {
    pub fn new(period: usize) -> Self {
        Self(Window::new(period))
    }
    pub fn next(&mut self, b: &Candle) -> Option<(f64, f64)> {
        let rows = self.0.next((b.low, b.high))?;
        Some(
            rows.iter()
                .fold((b.low, b.high), |(lo, hi), &(l, h)| (lo.min(l), hi.max(h))),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) enum Average {
    Simple(Window<f64>),
    Exponential(Smooth),
    Boll(Window<f64>, f64),
}

impl Average {
    pub fn simple(period: usize) -> Self {
        Self::Simple(Window::new(period))
    }
    pub fn exponential(period: usize) -> Self {
        Self::Exponential(Smooth::ema(period))
    }
    pub fn boll(period: usize, multiplier: f64) -> Self {
        Self::Boll(Window::new(period), multiplier)
    }
    pub fn next(&mut self, close: f64, out: &mut Output) {
        // Recompute over the bounded window, avoiding a drifting cumulative
        // difference and catastrophic cancellation on very narrow bands.
        let mean = |w: &VecDeque<f64>| w.iter().sum::<f64>() / w.len() as f64;
        match self {
            Self::Simple(w) => out.value(w.next(close).map(mean)),
            Self::Exponential(s) => out.value(s.next(close)),
            Self::Boll(w, multiplier) => {
                let bands = w.next(close).map(|rows| {
                    let m = mean(rows);
                    let variance =
                        rows.iter().map(|v| (v - m).powi(2)).sum::<f64>() / rows.len() as f64;
                    let width = *multiplier * variance.sqrt();
                    (m + width, m, m - width)
                });
                out.row([
                    ("upper", bands.map(|b| b.0)),
                    ("middle", bands.map(|b| b.1)),
                    ("lower", bands.map(|b| b.2)),
                ]);
            }
        }
    }
}
