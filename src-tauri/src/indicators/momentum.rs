use super::{
    averages::{Range, Smooth},
    Candle, Output,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Rsi {
    gains: Smooth,
    losses: Smooth,
}

impl Rsi {
    pub fn new(period: usize) -> Self {
        Self {
            gains: Smooth::wilder(period),
            losses: Smooth::wilder(period),
        }
    }

    pub fn next(&mut self, close: f64, previous: Option<f64>, out: &mut Output) {
        let values = previous.and_then(|p| {
            let gain = self.gains.next((close - p).max(0.));
            let loss = self.losses.next((p - close).max(0.));
            gain.zip(loss)
        });
        out.value(values.and_then(|(up, down)| (up + down > 0.).then(|| 100. * up / (up + down))));
        if values == Some((0., 0.)) {
            out.reason = Some("价格无涨跌，RSI 分母为零");
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Kdj {
    range: Range,
    k: f64,
    d: f64,
    k_period: usize,
    d_period: usize,
}

impl Kdj {
    pub fn new(period: usize, k_period: usize, d_period: usize) -> Self {
        Self {
            range: Range::new(period),
            k: 50.,
            d: 50.,
            k_period,
            d_period,
        }
    }

    pub fn next(&mut self, b: &Candle, out: &mut Output) {
        let range = self.range.next(b);
        let values = range.and_then(|(lo, hi)| {
            if hi <= lo {
                return None;
            }
            let rsv = 100. * (b.close - lo) / (hi - lo);
            self.k += (rsv - self.k) / self.k_period as f64;
            self.d += (self.k - self.d) / self.d_period as f64;
            Some((self.k, self.d, 3. * self.k - 2. * self.d))
        });
        out.row([
            ("k", values.map(|v| v.0)),
            ("d", values.map(|v| v.1)),
            ("j", values.map(|v| v.2)),
        ]);
        if range.is_some() && values.is_none() {
            out.reason = Some("高低价相同，KDJ 分母为零");
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Macd {
    fast: Option<f64>,
    slow: Option<f64>,
    dea: f64,
    alpha: [f64; 3],
}

impl Macd {
    pub fn new(fast: usize, slow: usize, signal: usize) -> Self {
        Self {
            fast: None,
            slow: None,
            dea: 0.,
            alpha: [fast, slow, signal].map(|n| 2. / (n + 1) as f64),
        }
    }
    pub fn next(&mut self, close: f64, out: &mut Output) {
        // Preserve calculateMacd in vendor/trend-workbench/chan.ts, including
        // the first-close seeds and double histogram (unlike standalone EMA).
        let fast = self.fast.get_or_insert(close);
        let slow = self.slow.get_or_insert(close);
        *fast += self.alpha[0] * (close - *fast);
        *slow += self.alpha[1] * (close - *slow);
        let dif = *fast - *slow;
        self.dea += self.alpha[2] * (dif - self.dea);
        out.row([
            ("dif", Some(dif)),
            ("dea", Some(self.dea)),
            ("hist", Some(2. * (dif - self.dea))),
        ]);
    }
}
