//! A complete REST baseline plus per-instrument or per-order private channel changes.
//! Raw account fields stay here. Only explicitly mapped display rows cross IPC.
use super::{client::ApiError, data, pricing::Pricing, Page};
use rust_decimal::Decimal;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

const ALGOS: &str = "conditional,oco,trigger,move_order_stop";

struct Entry {
    raw: Value,
    display: Option<Value>,
    revision: u64,
}

fn stamp(raw: &Value, field: &str) -> u64 {
    raw[field]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn stale(page: Page, candidate: &Entry, existing: &Entry) -> bool {
    let (a, b) = (
        stamp(&candidate.raw, "uTime"),
        stamp(&existing.raw, "uTime"),
    );
    // A terminal order cannot become active again. A position can reopen under
    // the same posId only after the closure, even if that row was pushed late.
    if existing.display.is_none()
        && candidate.display.is_some()
        && (matches!(page, Page::Orders | Page::Algos) || (b != 0 && a <= b))
    {
        return true;
    }
    if a != 0 && b != 0 && a != b {
        return a < b;
    }
    // Several fills can share a millisecond. A delayed partial update must not
    // increase the remaining quantity after a larger cumulative fill.
    if page == Page::Orders {
        let filled = |entry: &Entry| {
            entry.display.as_ref()?["filled"]
                .as_str()?
                .parse::<Decimal>()
                .ok()
        };
        if let (Some(next), Some(previous)) = (filled(candidate), filled(existing)) {
            if next != previous {
                return next < previous;
            }
        }
    }
    let (a, b) = (
        stamp(&candidate.raw, "pTime"),
        stamp(&existing.raw, "pTime"),
    );
    a != 0 && b != 0 && a < b
}

pub(super) struct Book {
    page: Page,
    instrument: Option<String>,
    revision: u64,
    entries: HashMap<String, Entry>,
}

impl Book {
    pub fn new(page: Page, rows: Vec<Value>) -> Result<Self, ApiError> {
        Self::scoped(page, rows, None)
    }

    pub fn scoped(
        page: Page,
        rows: Vec<Value>,
        instrument: Option<&str>,
    ) -> Result<Self, ApiError> {
        let mut book = Self {
            page,
            instrument: instrument.map(str::to_owned),
            revision: 0,
            entries: HashMap::new(),
        };
        for raw in rows {
            if let Some((key, entry)) = book.decode(raw, false)? {
                book.apply(key, entry, false);
            }
        }
        Ok(book)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    // Exchange timestamps outrank local arrival order, including pushes that
    // preceded the request. An absent REST row retires its deletion marker.
    pub fn reconcile(&mut self, mut snapshot: Self, started: u64) {
        snapshot.revision = self.revision;
        for (key, entry) in self.entries.drain() {
            let concurrent = entry.revision > started;
            let keep = match snapshot.entries.get(&key) {
                Some(rest) => {
                    stale(self.page, rest, &entry)
                        || (concurrent && !stale(self.page, &entry, rest))
                }
                None => concurrent && entry.display.is_some(),
            };
            if keep {
                snapshot.entries.insert(key, entry);
            }
        }
        *self = snapshot;
    }

    pub fn update(&mut self, channel: &str, rows: Vec<Value>) -> Result<(), ApiError> {
        if !matches!(
            (self.page, channel),
            (Page::Summary | Page::Positions, "positions")
                | (Page::Orders, "orders")
                | (Page::Algos, "orders-algo" | "algo-advance")
        ) {
            return Err(ApiError::Incomplete);
        }
        // Validate the full frame before advancing the revision or changing any row.
        let decoded = rows
            .into_iter()
            .map(|raw| self.decode(raw, true))
            .collect::<Result<Vec<_>, _>>()?;
        for (key, entry) in decoded.into_iter().flatten() {
            self.apply(key, entry, true);
        }
        Ok(())
    }

    fn decode(&self, raw: Value, pushed: bool) -> Result<Option<(String, Entry)>, ApiError> {
        let product = raw["instType"]
            .as_str()
            .filter(|p| matches!(*p, "SWAP" | "FUTURES"))
            .ok_or(ApiError::Incomplete)?;
        // 终态增量可能省略 instId，但只能删除本簿已有的订单或持仓。
        if let Some(inst) = &self.instrument {
            if product != "SWAP" || raw["instId"].as_str().is_some_and(|v| v != inst) {
                return Ok(None);
            }
        }
        let (id, display) = match self.page {
            Page::Positions | Page::Summary => {
                let display = data::position(&raw, product, self.page == Page::Summary)?;
                if !pushed && display.is_none() {
                    return Ok(None);
                }
                ("posId", display)
            }
            Page::Orders | Page::Algos => {
                let algo = self.page == Page::Algos;
                if algo && pushed && !ALGOS.split(',').any(|s| raw["ordType"] == s) {
                    // algo-advance also carries iceberg and TWAP orders.
                    return if raw["ordType"]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        Ok(None)
                    } else {
                        Err(ApiError::Incomplete)
                    };
                }
                let ended = matches!(
                    raw["state"].as_str(),
                    Some(
                        "filled"
                            | "canceled"
                            | "mmp_canceled"
                            | "effective"
                            | "order_failed"
                            | "partially_failed"
                    )
                );
                let display = if pushed && ended {
                    None
                } else if self.instrument.is_some() {
                    Some(data::map_order(&raw, product, algo.then_some(ALGOS), true)?.1)
                } else {
                    Some(data::order(&raw, product, algo.then_some(ALGOS))?.1)
                };
                (if algo { "algoId" } else { "ordId" }, display)
            }
        };
        let key = raw[id]
            .as_str()
            .filter(|id| !id.trim().is_empty())
            .ok_or(ApiError::Incomplete)?;
        if self.instrument.is_some() && raw["instId"].is_null() && !self.entries.contains_key(key) {
            return Ok(None);
        }
        Ok(Some((
            key.to_owned(),
            Entry {
                raw,
                display,
                revision: 0,
            },
        )))
    }

    fn apply(&mut self, key: String, mut entry: Entry, pushed: bool) {
        if self
            .entries
            .get(&key)
            .is_some_and(|old| stale(self.page, &entry, old))
        {
            return;
        }
        if pushed {
            self.revision += 1;
        }
        entry.revision = self.revision;
        self.entries.insert(key, entry);
    }

    pub fn instruments(&self) -> Vec<String> {
        if !matches!(self.page, Page::Summary | Page::Positions) {
            return Vec::new();
        }
        self.entries
            .values()
            .filter(|e| e.display.is_some())
            .filter_map(|e| e.raw["instId"].as_str())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    pub fn positions(&self) -> Vec<Value> {
        self.entries
            .values()
            .filter(|e| e.display.is_some())
            .map(|e| e.raw.clone())
            .collect()
    }

    pub fn official(&self) -> Vec<Value> {
        self.rows(None)
    }

    pub fn rows(&self, estimates: Option<(&Pricing, &HashMap<String, Value>)>) -> Vec<Value> {
        let mut rows: Vec<_> = self
            .entries
            .values()
            .filter_map(|entry| {
                let row = entry.display.as_ref()?;
                let estimate = estimates.and_then(|(pricing, marks)| {
                    let raw = &entry.raw;
                    let mark = marks.get(raw["instId"].as_str()?)?;
                    if mark["markPx"] == raw["markPx"] {
                        return None;
                    }
                    let priced = pricing.revalue(raw, mark)?;
                    let mut mapped = data::position(
                        &priced,
                        raw["instType"].as_str()?,
                        self.page == Page::Summary,
                    )
                    .ok()??;
                    if mapped["upl"] != row["upl"] || mapped["markPx"] != row["markPx"] {
                        mapped["estimated"] = true.into();
                    }
                    Some(mapped)
                });
                Some(estimate.unwrap_or_else(|| row.clone()))
            })
            .collect();
        if matches!(self.page, Page::Summary | Page::Positions) {
            rows.sort_by(|a, b| {
                ["instId", "direction", "key"]
                    .iter()
                    .map(|k| a[*k].as_str().cmp(&b[*k].as_str()))
                    .find(|o| !o.is_eq())
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        } else {
            rows.sort_by(|a, b| {
                stamp(b, "cTime")
                    .cmp(&stamp(a, "cTime"))
                    .then_with(|| a["key"].as_str().cmp(&b["key"].as_str()))
            });
        }
        rows
    }
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
