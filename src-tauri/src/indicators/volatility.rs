use super::{averages::Smooth, Candle, Output};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Bands {
    upper: f64,
    lower: f64,
    bullish: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Volatility {
    atr: Smooth,
    multiplier: Option<f64>,
    bands: Option<Bands>,
}

impl Volatility {
    pub fn new(period: usize, multiplier: Option<f64>) -> Self {
        Self {
            atr: Smooth::wilder(period),
            multiplier,
            bands: None,
        }
    }

    pub fn next(&mut self, b: &Candle, previous: Option<f64>, out: &mut Output) {
        let tr = previous.map_or(b.high - b.low, |p| b.high.max(p) - b.low.min(p));
        let atr = self.atr.next(tr);
        let Some(multiplier) = self.multiplier else {
            out.value(atr);
            return;
        };
        let Some(atr) = atr else {
            out.row([("upper", None), ("lower", None), ("direction", None)]);
            return;
        };

        let mid = (b.high + b.low) * 0.5;
        let mut upper = mid + multiplier * atr;
        let mut lower = mid - multiplier * atr;
        let mut bullish = false;
        if let (Some(old), Some(prev)) = (&self.bands, previous) {
            if prev <= old.upper {
                upper = upper.min(old.upper);
            }
            if prev >= old.lower {
                lower = lower.max(old.lower);
            }
            bullish = if old.bullish {
                b.close >= lower
            } else {
                b.close > upper
            };
        }
        self.bands = Some(Bands {
            upper,
            lower,
            bullish,
        });
        out.row([
            ("upper", (!bullish).then_some(upper)),
            ("lower", bullish.then_some(lower)),
            ("direction", Some(if bullish { 1. } else { -1. })),
        ]);
    }
}
