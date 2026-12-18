use serde::Deserialize;

pub(super) const STEP: u64 = 300_000;
pub(super) const HOUR: u64 = 3_600_000;
const SAMPLE_LIMIT: usize = 1_440;
const LEVERS: [u16; 6] = [5, 10, 20, 25, 50, 100];

/// Margin and grid step are both percentage points, e.g. 0.5 means 0.5%.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    pub hours: u64,
    pub leverage: Vec<u16>,
    pub mmr: f64,
    pub half_life: f64,
    pub step: f64,
}

impl Params {
    pub(super) fn validate(&mut self) -> Result<(), String> {
        if !matches!(self.hours, 6 | 12 | 24 | 48)
            || !(0.0..=2.0).contains(&self.mmr)
            || !(1.0..=48.0).contains(&self.half_life)
            || ![0.1, 0.25, 0.5, 1.].contains(&self.step)
        {
            return Err("清算热力图参数超出范围".into());
        }
        if !(1..=LEVERS.len()).contains(&self.leverage.len())
            || self
                .leverage
                .iter()
                .any(|l| !LEVERS.contains(l) || self.mmr >= 100.0 / f64::from(*l))
        {
            return Err("请选择有效杠杆，假设维持保证金率须低于所选每档杠杆的倒数".into());
        }
        self.leverage.sort_unstable();
        if self.leverage.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("杠杆情景不能重复".into());
        }
        Ok(())
    }
}

/// `time` is the observation's effective time. This is the *historical* OI
/// in contracts, never a live snapshot, account ratio or traded volume.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct OpenInterest {
    #[serde(alias = "ts")]
    pub time: u64,
    pub oi: Option<f64>,
}

/// The public data adapter passes confirmed candles with their closing boundary.
/// If an opening boundary is supplied as well, both timestamps must agree.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    #[serde(alias = "ts")]
    pub time: u64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    #[serde(default)]
    pub open_time: Option<u64>,
    #[serde(default)]
    pub confirmed: Option<bool>,
}

impl Mark {
    fn valid(&self) -> bool {
        self.confirmed != Some(false)
            && self
                .open_time
                .is_none_or(|t| t.checked_add(STEP) == Some(self.time))
            && [self.low, self.open, self.close, self.high]
                .iter()
                .all(|p| p.is_finite() && *p > 0.)
            && self.low <= self.open
            && self.low <= self.close
            && self.high >= self.open
            && self.high >= self.close
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Sample {
    pub interest: f64,
    pub mark: Mark,
}

// Resolve descending pages and overlaps without choosing arbitrarily between
// two contradictory observations. A conflict stays a gap even after a retry.
fn grid<T: Copy + PartialEq>(
    input: &[T],
    time: impl Fn(&T) -> u64,
    start: u64,
    len: usize,
) -> Vec<Option<T>> {
    let mut rows = vec![None; len];
    let mut seen = vec![false; len];
    for item in input {
        let Some(offset) = time(item).checked_sub(start) else {
            continue;
        };
        if offset % STEP != 0 || offset / STEP >= len as u64 {
            continue;
        }
        let index = (offset / STEP) as usize;
        if !seen[index] {
            rows[index] = Some(*item);
            seen[index] = true;
        } else if rows[index] != Some(*item) {
            rows[index] = None;
        }
    }
    rows
}

pub(super) fn align(
    oi: &[OpenInterest],
    marks: &[Mark],
    cutoff: u64,
    hours: u64,
) -> Result<Vec<Option<Sample>>, String> {
    if oi.len() > SAMPLE_LIMIT || marks.len() > SAMPLE_LIMIT {
        return Err("清算模型最多读取 1440 个五分钟样本".into());
    }
    // One baseline plus a full lookback before the first visible interval.
    let start = cutoff.saturating_sub(2 * hours * HOUR);
    let len = ((cutoff - start) / STEP + 1) as usize;
    let interest = grid(oi, |p| p.time, start, len);
    let prices = grid(marks, |p| p.time, start, len);
    Ok(interest
        .into_iter()
        .zip(prices)
        .map(|(oi, mark)| {
            let interest = oi?.oi?;
            let mark = mark?;
            (interest.is_finite() && interest >= 0. && mark.valid())
                .then_some(Sample { interest, mark })
        })
        .collect())
}
