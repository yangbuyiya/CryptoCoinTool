//! Local, causal OKX exposure scenarios. No network, account state, chart
//! settings or wall clock are consulted while replaying a window.
mod input;
mod score;
#[cfg(test)]
mod tests;

pub use input::{Mark, OpenInterest, Params};
use input::{Sample, HOUR, STEP};
pub use score::Column;
use score::Projection;
use std::collections::VecDeque;

const MAX_BINS: usize = 180_000;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report<'a> {
    pub version: u8,
    pub columns: &'a VecDeque<Column>,
    pub cutoff: Option<u64>,
    pub gaps: usize,
    pub warmup_gaps: usize,
    pub reason: Option<&'static str>,
}

#[derive(Default)]
pub struct Model {
    cutoff: u64,
    params: Option<Params>,
    rows: Vec<Option<Sample>>,
    projection: Projection,
    columns: VecDeque<Column>,
}

impl Model {
    /// A cache hit requires equality of all overlapping inputs, including gaps.
    /// Corrections, backfills and parameter changes always force a clean replay.
    fn retained(
        &self,
        params: &Params,
        cutoff: u64,
        rows: &[Option<Sample>],
        visible: usize,
    ) -> usize {
        if self.params.as_ref() != Some(params)
            || rows.len() != self.rows.len()
            || cutoff < self.cutoff
        {
            return 0;
        }
        let delta = (cutoff - self.cutoff) / STEP;
        if delta >= visible as u64 {
            return 0;
        }
        let shift = delta as usize;
        let keep = rows.len() - shift;
        if self.rows[shift..] == rows[..keep] {
            keep
        } else {
            0
        }
    }

    pub fn calculate(
        &mut self,
        oi: &[OpenInterest],
        marks: &[Mark],
        mut params: Params,
        cutoff: u64,
        current: impl Fn() -> bool,
    ) -> Result<Report<'_>, String> {
        params.validate()?;
        let cutoff = cutoff - cutoff % STEP;
        let rows = input::align(oi, marks, cutoff, params.hours)?;
        let visible = ((params.hours * HOUR / STEP) as usize).min(rows.len());
        let start = rows.len() - visible;
        let retained = self.retained(&params, cutoff, &rows, visible);
        if retained == 0 {
            self.projection = Projection::default();
            self.columns.clear();
        } else {
            let first = cutoff - (visible as u64 - 1) * STEP;
            while self.columns.front().is_some_and(|c| c.time < first) {
                self.columns.pop_front();
            }
        }
        // An interrupted calculation must never be reused as a complete window.
        self.params = None;
        let mut size: usize = self.columns.iter().map(|c| c.bins.len()).sum();
        for (i, &observation) in rows.iter().enumerate().skip(retained) {
            if !current() {
                return Err("热力图计算已取消".into());
            }
            self.projection.advance(observation, &params)?;
            if i >= start {
                if let Some(sample) = observation {
                    let column = self.projection.score(sample, &params)?;
                    size += column.bins.len();
                    if size > MAX_BINS {
                        return Err("清算热力图过密，请增大价格档宽或缩短回看时间".into());
                    }
                    self.columns.push_back(column);
                }
            }
        }
        let warmup_gaps = rows[..start].iter().filter(|s| s.is_none()).count();
        self.params = Some(params);
        self.cutoff = cutoff;
        self.rows = rows;
        let last = self.columns.back();
        let reason = match last {
            Some(col) if col.time < cutoff => Some("最新样本未对齐"),
            Some(col) if !col.bins.is_empty() => None,
            _ => Some("暂无可估算分布"),
        };
        Ok(Report {
            version: 1,
            columns: &self.columns,
            cutoff: last.map(|c| c.time),
            gaps: visible - self.columns.len(),
            warmup_gaps,
            reason,
        })
    }
}
