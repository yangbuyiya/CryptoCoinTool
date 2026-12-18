//! Strict extremes are distinct from the existing Chan fractals. An immutable
//! pivot event is published on its *right* confirmation candle, never earlier.
use super::{averages::Window, Candle, Output};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize)]
pub struct Anchor {
    pub side: &'static str,
    pub time: u64,
    pub confirmed: u64,
    pub price: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Sample {
    time: u64,
    low: f64,
    high: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Point {
    time: u64,
    price: f64,
}

/// Scoped to a single market and revision, discarded at the end of each batch.
#[derive(Default)]
pub struct Shared {
    swings: BTreeMap<(usize, usize, u64), (Option<Point>, Option<Point>)>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub(super) enum Method {
    Swing,
    Zone { tolerance: f64, touches: usize },
    Trend,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Band {
    low: f64,
    high: f64,
    touches: usize,
}

impl Band {
    fn single(price: f64) -> Self {
        Self {
            low: price,
            high: price,
            touches: 1,
        }
    }

    fn contains(&self, price: f64, tolerance: f64) -> bool {
        self.high.max(price) <= self.low.min(price) * (1. + tolerance)
    }

    fn edges(&self, resistance: bool) -> (f64, f64) {
        if resistance {
            (self.high, self.low)
        } else {
            (self.low, self.high)
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Side {
    bands: Vec<Band>,
    latest: Option<Point>,
    line: Option<(Point, Point)>,
}

impl Side {
    fn next(
        &mut self,
        b: &Candle,
        confirmed: Option<Point>,
        resistance: bool,
        method: Method,
    ) -> Option<(f64, f64)> {
        let crossed = |outer: f64| {
            if resistance {
                b.close > outer
            } else {
                b.close < outer
            }
        };

        if matches!(method, Method::Trend) {
            if let Some(point) = confirmed {
                self.line = self.latest.replace(point).map(|p| (p, point));
            }
            let (first, second) = self.line?;
            let slope = (second.price - first.price) / second.time.checked_sub(first.time)? as f64;
            let price = second.price + slope * b.time.checked_sub(second.time)? as f64;
            if price <= 0. || !price.is_finite() || crossed(price) {
                self.line = None;
                return None;
            }
            return Some((price, price));
        }

        // Expire old levels before admitting a same-close replacement. The
        // alert engine compares the unchanged preceding row, not this one.
        self.bands.retain(|band| {
            // A cluster awaiting its minimum touch count is not yet a
            // published barrier. A second high inside tolerance can join it.
            if let Method::Zone { tolerance, touches } = method {
                if band.touches < touches && band.contains(b.close, tolerance) {
                    return true;
                }
            }
            !crossed(band.edges(resistance).0)
        });
        if let Some(Point { price, .. }) = confirmed {
            let mut fresh = Band::single(price);
            if let Method::Zone { tolerance, .. } = method {
                if let Some(index) = self
                    .bands
                    .iter()
                    .rposition(|v| v.contains(price, tolerance))
                {
                    let prior = self.bands.remove(index);
                    fresh.low = prior.low.min(price);
                    fresh.high = prior.high.max(price);
                    fresh.touches = prior.touches.saturating_add(1);
                }
            } else {
                // A newer higher resistance (or lower support) cannot be broken
                // before the older one. Such shadows will never be visible again.
                self.bands.retain(|v| {
                    if resistance {
                        v.high > price
                    } else {
                        v.low < price
                    }
                });
            }
            // Bound long-lived checkpoints even in adversarial price sequences.
            const MAX_BANDS: usize = 2400;
            if self.bands.len() >= MAX_BANDS {
                self.bands.remove(0);
            }
            self.bands.push(fresh);
        }
        let min = match method {
            Method::Zone { touches, .. } => touches,
            _ => 1,
        };
        self.bands
            .iter()
            .rev()
            .find(|v| v.touches >= min)
            .map(|v| v.edges(resistance))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Levels {
    left: usize,
    right: usize,
    method: Method,
    samples: Window<Sample>,
    support: Side,
    resistance: Side,
}

impl Levels {
    pub fn new(left: usize, right: usize, method: Method) -> Self {
        Self {
            left,
            right,
            method,
            samples: Window::new(left + right + 1),
            support: Side::default(),
            resistance: Side::default(),
        }
    }

    fn extremes(&mut self, b: &Candle, shared: &mut Shared) -> (Option<Point>, Option<Point>) {
        let Some(samples) = self.samples.next(Sample {
            time: b.time,
            low: b.low,
            high: b.high,
        }) else {
            return (None, None);
        };
        let Some(&mid) = samples.get(self.left) else {
            return (None, None);
        };
        *shared
            .swings
            .entry((self.left, self.right, b.time))
            .or_insert_with(|| {
                let mut lo = true;
                let mut hi = true;
                for row in samples.iter().filter(|row| row.time != mid.time) {
                    lo &= row.low > mid.low;
                    hi &= row.high < mid.high;
                }
                (
                    lo.then_some(Point {
                        time: mid.time,
                        price: mid.low,
                    }),
                    hi.then_some(Point {
                        time: mid.time,
                        price: mid.high,
                    }),
                )
            })
    }

    pub fn next(&mut self, b: &Candle, shared: &mut Shared, out: &mut Output) {
        let (lo, hi) = self.extremes(b, shared);
        for (side, point) in [("support", lo), ("resistance", hi)] {
            if let Some(p) = point {
                out.anchors.push(Anchor {
                    side,
                    time: p.time,
                    confirmed: b.time,
                    price: p.price,
                });
            }
        }
        let s = self.support.next(b, lo, false, self.method);
        let r = self.resistance.next(b, hi, true, self.method);
        out.row([("support", s.map(|v| v.0)), ("resistance", r.map(|v| v.0))]);
        if matches!(self.method, Method::Zone { .. }) {
            out.row([
                ("supportInner", s.map(|v| v.1)),
                ("resistanceInner", r.map(|v| v.1)),
            ]);
        }
        if s.is_none() && r.is_none() {
            out.reason = Some(match self.method {
                Method::Swing => "暂无有效的确认高低点",
                Method::Trend => "暂无两个同侧确认点构成的有效趋势线",
                Method::Zone { .. } => "暂无达到最少触点的有效区域",
            });
        }
    }
}

pub(super) fn pivot(b: &Candle, daily: &[Candle], out: &mut Output) {
    let previous = (b.time - b.time % 86_400).checked_sub(86_400);
    let day = previous.and_then(|t| {
        daily
            .binary_search_by_key(&t, |c| c.time)
            .ok()
            .map(|i| &daily[i])
    });
    let levels = day.map(|d| {
        let p = (d.high + d.low + d.close) / 3.;
        (p, 2. * p - d.high, 2. * p - d.low)
    });
    out.row([
        ("pivot", levels.map(|v| v.0)),
        ("support", levels.map(|v| v.1)),
        ("resistance", levels.map(|v| v.2)),
    ]);
    if levels.is_none() {
        out.reason = Some("缺少上一完整 UTC 日线");
    }
}
