use super::*;
use crypto_coin_tool::{candles::Candle, interval::Interval, market::now_ms};
use std::{collections::BTreeMap, time::Duration};
type Key = (String, &'static str);

struct Work {
    owner: String,
    interval: Interval,
    after: u64,
    rules: Vec<(u64, u64)>,
}
fn groups(book: &Book, config: &Config) -> BTreeMap<Key, Work> {
    let mut groups = BTreeMap::new();
    for r in book.rules.iter().filter(|r| r.active(config)) {
        let c = &r.condition;
        let after = r.state.as_ref().unwrap().close;
        let job = groups
            .entry((c.symbol.clone(), c.interval.name()))
            .or_insert_with(|| Work {
                owner: c.owner.clone(),
                interval: c.interval,
                after,
                rules: vec![],
            });
        job.after = job.after.min(after);
        job.rules.push((r.id, r.revision));
    }
    groups
}

fn advance(
    b: &mut Book,
    cfg: &Config,
    job: &Work,
    bars: &[Candle],
    recovered: bool,
) -> Result<Vec<Record>, String> {
    let mut records = vec![];
    for r in &mut b.rules {
        if !job.rules.contains(&(r.id, r.revision)) || !r.active(cfg) {
            continue;
        }
        let state = r.state.as_mut().unwrap();
        let c = &r.condition;
        let before = state.close;
        let Some(end) = bars.last() else { continue };
        if end.time * 1000 < before {
            continue;
        }
        let Some(hit) = (match state.apply(c, bars, false) {
            Ok(None) => {
                r.status = status(state);
                None
            }
            Ok(hit) => hit,
            Err(_) => {
                let mut fresh = c.start()?;
                fresh.apply(c, bars, true)?;
                *state = fresh;
                r.status = "数据中断，已重建基线".into();
                None
            }
        }) else {
            continue;
        };
        let record = Record {
            id: r.id,
            revision: r.revision,
            condition: c.clone(),
            label: c.label(),
            time: hit.time,
            level: hit.level,
            price: hit.price,
            recovered: recovered
                || c.interval
                    .shift(before, 1)
                    .is_some_and(|n| n <= end.time * 1000),
            delivery: if cfg.display.presentation.is_stealth() {
                "静默"
            } else {
                "待发送"
            }
            .into(),
        };
        r.state = None;
        r.status = "已触发".into();
        r.revision += 1;
        b.history.insert(0, record.clone());
        records.push(record);
    }
    b.history.truncate(200);
    Ok(records)
}

fn clock(_market: &Market) -> u64 {
    #[cfg(debug_assertions)]
    if _market.is_demo() {
        return _market.demo_clock();
    }
    now_ms()
}
async fn poll(
    app: &tauri::AppHandle,
    key: &Key,
    work: &Work,
    recovered: bool,
) -> Result<u64, String> {
    let market = app.state::<Arc<Market>>();
    let mut batch = market
        .chart_history(&work.owner, &key.0, Some(work.after), work.interval, None)
        .await?;
    // The live endpoint caps results at 800 bars. Recover the oldest missing
    // page first so a long shutdown cannot silently skip an earlier crossing.
    let mut catch_up = false;
    if let Some(end) = work
        .interval
        .shift(work.after, 800)
        .filter(|t| *t < batch.closed_at_ms)
    {
        let page = market
            .chart_history(&work.owner, &key.0, None, work.interval, Some(end))
            .await?;
        if !page.candles.is_empty() && page.closed_at_ms == end {
            batch = page;
            catch_up = true;
        }
    }
    let bars = prices(batch.candles, false)?;
    if batch.symbol != key.0 || batch.closed_at_ms > batch.server_time_ms {
        return Err("收盘来源或时间不符".into());
    }
    let next = work
        .interval
        .shift(batch.closed_at_ms, 1)
        .ok_or("周期无效")?;
    let delay = if catch_up {
        0
    } else {
        next.saturating_sub(batch.server_time_ms).max(1500)
    };
    if bars.is_empty() || batch.closed_at_ms <= work.after {
        return Ok(delay);
    }
    if bars
        .last()
        .and_then(|bar| work.interval.shift(bar.time * 1000, 1))
        != Some(batch.closed_at_ms)
    {
        return Err("收盘数据不完整".into());
    }
    let service = app.state::<Service>();
    let records = {
        let store = app.state::<Mutex<Store>>();
        let lock = store.lock().unwrap();
        service.write(|b| advance(b, lock.config(), work, &bars, catch_up || recovered))?
    };
    for record in records {
        if record.delivery == "静默" {
            continue;
        }
        let ok = crate::desktop::notify_indicator(
            app,
            record.id,
            record.time,
            &record.label,
            &record.detail(),
        )
        .is_ok();
        service.write(|b| {
            if let Some(row) = b
                .history
                .iter_mut()
                .find(|r| r.id == record.id && r.revision == record.revision)
            {
                row.delivery = if ok { "已发送" } else { "通知失败" }.into();
            }
            Ok(())
        })?;
    }
    let _ = app.emit("indicator-events", ());
    Ok(delay)
}

pub async fn run(app: tauri::AppHandle) {
    let service = app.state::<Service>();
    let market = app.state::<Arc<Market>>();
    let mut timers = BTreeMap::<Key, (u64, u64)>::new();
    loop {
        let work = {
            let mut running = service.running.lock().unwrap();
            let store = app.state::<Mutex<Store>>();
            let lock = store.lock().unwrap();
            let jobs = service
                .read(|b| groups(b, lock.config()))
                .unwrap_or_default();
            if jobs.is_empty() {
                *running = false;
                return;
            }
            jobs
        };
        timers.retain(|k, _| work.contains_key(k));
        let now = clock(&market);
        let mut wait = 60_000;
        for (key, job) in work {
            let (due, backoff) = timers
                .get(&key)
                .copied()
                .unwrap_or_else(|| (job.interval.shift(job.after, 1).unwrap_or(now), 0));
            if due <= now {
                let (delay, retry) = match poll(&app, &key, &job, backoff > 0).await {
                    Ok(delay) => (delay + 250, 0),
                    Err(_) => {
                        let ms = (backoff * 2).clamp(2500, 60_000);
                        let _ = service.write(|book| {
                            for r in &mut book.rules {
                                if job.rules.contains(&(r.id, r.revision)) && r.state.is_some() {
                                    r.status = "行情中断，等待补齐".into();
                                }
                            }
                            Ok(())
                        });
                        let _ = app.emit("indicator-events", ());
                        (ms, ms)
                    }
                };
                timers.insert(key, (clock(&market) + delay, retry));
                wait = wait.min(delay);
            } else {
                wait = wait.min(due - now + 250);
            }
        }
        // Stop immediately when the final one-shot rule has fired. Schedule()
        // serializes creation of another runner against this transition.
        {
            let mut running = service.running.lock().unwrap();
            let store = app.state::<Mutex<Store>>();
            let lock = store.lock().unwrap();
            if !service
                .read(|b| b.rules.iter().any(|r| r.active(lock.config())))
                .unwrap_or(false)
            {
                *running = false;
                return;
            }
        }
        tokio::select! {
        _=service.wake.notified()=>{timers.clear();},
        _=tokio::time::sleep(Duration::from_millis(wait))=>{}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::indicator_alerts::tests::*;
    #[test]
    fn merged_once_and_stale_revision_ignored() {
        let (mut b, cfg) = sample();
        let mut second = b.rules[0].clone();
        second.id += 1;
        b.rules.push(second);
        let jobs = groups(&b, &cfg);
        assert_eq!(jobs.len(), 1);
        let j = jobs.values().next().unwrap();
        b.rules[1].revision += 1;
        let bars = [bar(2, 14.), bar(3, 15.)];
        let hits = advance(&mut b, &cfg, j, &bars, true).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].level, Some(11.));
        assert!(hits[0].recovered);
        assert!(advance(&mut b, &cfg, j, &bars, true).unwrap().is_empty());
        assert_eq!(b.history.len(), 1);
        b.rules[1].state = None;
        assert!(groups(&b, &cfg).is_empty());
    }
    #[test]
    fn gap_rebuilds_without_crossing() {
        let (mut b, cfg) = sample();
        let j = groups(&b, &cfg).into_values().next().unwrap();
        assert!(advance(&mut b, &cfg, &j, &[bar(8, 18.)], true)
            .unwrap()
            .is_empty());
        assert!(b.rules[0].status.contains("中断"));
    }
    #[test]
    fn hidden_modes_keep_records_without_delivery() {
        use crypto_coin_tool::store::Presentation;
        for mode in [Presentation::Strip, Presentation::Trace] {
            let (mut b, mut cfg) = sample();
            cfg.display.presentation = mode;
            let work = groups(&b, &cfg).into_values().next().unwrap();
            let hits = advance(&mut b, &cfg, &work, &[bar(2, 11.), bar(3, 12.)], false).unwrap();
            assert_eq!(hits[0].delivery, "静默");
            assert_eq!(hits[0].time, 1004 * 60000);
            assert!(groups(&b, &cfg).is_empty());
        }
    }
}
