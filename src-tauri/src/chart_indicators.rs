//! One bounded calculation context per chart. Browsing history never advances live seeds.
use crypto_coin_tool::{
    candles::Candle,
    indicators::{self, Calculator, Output, Shared},
    interval::Interval,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
};

#[derive(Deserialize)]
pub struct Request {
    key: String,
    id: String,
    params: Value,
    version: u32,
}
#[derive(Default)]
pub struct Cache(Mutex<VecDeque<Entry>>);
struct Entry {
    key: String,
    bars: Vec<Candle>,
    calc: Calculator,
    output: Output,
}

pub fn prices(bars: Vec<Candle<Option<f64>>>, volume: bool) -> Result<Vec<Candle>, String> {
    bars.into_iter()
        .map(|c| {
            if (volume && c.volume.is_none())
                || c.time > 253402300799
                || c.low <= 0.0
                || c.low > c.open.min(c.close)
                || c.high < c.open.max(c.close)
                || c.volume.is_some_and(|v| v < 0.0)
            {
                return Err("行情输入无效".into());
            }
            Ok(Candle {
                time: c.time,
                open: c.open,
                close: c.close,
                high: c.high,
                low: c.low,
                volume: c.volume.unwrap_or_default(),
            })
        })
        .collect()
}

impl Entry {
    fn overlap(&self, bars: &[Candle]) -> usize {
        let Some(first) = bars.first() else { return 0 };
        let at = self.bars.partition_point(|b| b.time < first.time);
        let tail = &self.bars[at..];
        if bars.starts_with(tail) {
            tail.len()
        } else {
            0
        }
    }
    fn extend(&mut self, bars: &[Candle], n: usize, shared: &mut Shared) -> Result<(), String> {
        if n == bars.len() {
            for line in self.output.series.values_mut() {
                line.drain(..line.len() - n);
            }
            self.output.anchors.retain(|a| a.confirmed >= bars[0].time);
            self.bars = bars.to_vec();
            return Ok(());
        }
        let mut next = self.calc.append_shared(shared, &bars[n..], &[])?;
        for (name, line) in &mut next.series {
            if let Some(last) = self.output.series.get(name) {
                let mut joined = last[last.len() - n..].to_vec();
                joined.append(line);
                *line = joined;
            }
        }
        let mut anchors = std::mem::take(&mut self.output.anchors);
        anchors.retain(|a| a.confirmed >= bars[0].time);
        anchors.append(&mut next.anchors);
        next.anchors = anchors;
        self.output = next;
        self.bars = bars.to_vec();
        Ok(())
    }
}
struct Batch<'a> {
    series: &'a str,
    interval: Interval,
    volume: bool,
    bars: &'a [Candle],
    daily: &'a [Candle],
    visible: (usize, usize),
    history: bool,
}
impl Batch<'_> {
    fn one(
        &self,
        request: &Request,
        queue: &mut VecDeque<Entry>,
        shared: &mut BTreeMap<usize, Shared>,
    ) -> Result<Value, String> {
        let Request {
            id,
            params,
            version,
            ..
        } = request;
        if *version != 1 {
            return Err("未知版本".into());
        }
        let bars = self.bars;
        if self.history || matches!(id.as_str(), "pivot" | "vpvr" | "vwap") {
            return indicators::calculate(
                bars,
                self.interval,
                self.volume,
                self.daily,
                Some(self.visible),
                id,
                params,
            )
            .map(|out| json!(out));
        }
        let key = format!(
            "{}|{}|{}|{id}|{params}",
            self.series,
            self.interval.name(),
            self.volume
        );
        let old = queue
            .iter()
            .position(|e| e.key == key)
            .and_then(|i| queue.remove(i));
        let n = old.as_ref().map(|old| old.overlap(bars)).unwrap_or(0);
        let entry = if n > 0 {
            let mut e = old.unwrap();
            if n != bars.len() || n != e.bars.len() {
                e.extend(bars, n, shared.entry(n).or_default())?
            }
            e
        } else {
            let mut calc = Calculator::new(self.interval, self.volume, id, params)?;
            let output = calc.append_shared(shared.entry(0).or_default(), bars, &[])?;
            Entry {
                key,
                bars: bars.to_vec(),
                output,
                calc,
            }
        };
        let response = json!(entry.output);
        queue.push_front(entry);
        queue.truncate(32);
        Ok(response)
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn chart_calculate(
    cache: tauri::State<'_, Cache>,
    series: String,
    interval: Interval,
    volume: bool,
    bars: Vec<Candle<Option<f64>>>,
    daily: Vec<Candle<Option<f64>>>,
    visible: (usize, usize),
    history: bool,
    requests: Vec<Request>,
) -> Result<BTreeMap<String, Value>, String> {
    if bars.is_empty()
        || bars.len() > 4000
        || daily.len() > 4000
        || requests.len() > 40
        || series.len() > 160
    {
        return Err("行情样本超限".into());
    }
    let bars = prices(bars, volume)?;
    if bars.windows(2).any(|w| w[0].time >= w[1].time) {
        return Err("行情时间未递增".into());
    }
    let daily = prices(daily, volume)?;
    let batch = Batch {
        series: &series,
        interval,
        volume,
        bars: &bars,
        daily: &daily,
        visible,
        history,
    };
    let mut queue = cache.0.lock().map_err(|_| "指标缓存不可用")?;
    let mut shared = BTreeMap::new();
    let mut replies = BTreeMap::new();
    for r in requests {
        let out = batch
            .one(&r, &mut queue, &mut shared)
            .unwrap_or_else(|e| json!({"error":e}));
        replies.insert(r.key, out);
    }
    Ok(replies)
}
