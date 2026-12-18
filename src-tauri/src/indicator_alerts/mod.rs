mod engine;
mod scheduler;
#[cfg(test)]
mod tests;

use crate::{chart_files, chart_indicators::prices};
use crypto_coin_tool::{
    market::Market,
    store::{Config, Store},
};
use engine::{Condition, State};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{Emitter, Manager};
use tokio::sync::Notify;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Rule {
    id: u64,
    revision: u64,
    owner_key: String,
    condition: Condition,
    state: Option<State>,
    status: String,
}
impl Rule {
    fn valid(&self, config: &Config) -> bool {
        config.indicator_owners.get(&self.condition.owner) == Some(&self.owner_key)
            && config.watchlist.iter().any(|pair| {
                pair.symbol == self.condition.owner
                    && crypto_coin_tool::chart_data::MarketKey::for_pair(
                        pair,
                        &self.condition.symbol,
                    )
                    .is_ok()
            })
    }
    fn active(&self, config: &Config) -> bool {
        self.state.is_some() && self.valid(config)
    }
    fn snapshot(&self, config: &Config) -> Value {
        let active = self.active(config);
        let status = if self.state.is_some() && !active {
            "自选已移除，需手动启用"
        } else {
            &self.status
        };
        json!({"id":self.id,"revision":self.revision,"condition":self.condition,"label":self.condition.label(),"status":status,
 "active":active,"close":self.state.as_ref().map(|s|s.close)})
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    id: u64,
    revision: u64,
    condition: Condition,
    label: String,
    time: u64,
    price: f64,
    level: Option<f64>,
    recovered: bool,
    delivery: String,
}
impl Record {
    fn detail(&self) -> String {
        let time = chrono::DateTime::from_timestamp_millis(self.time as i64)
            .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_default();
        format!(
            "{} 收盘 {}{}{}",
            time,
            self.price,
            self.level
                .map(|v| format!(" · 原价位 {v}"))
                .unwrap_or_default(),
            if self.recovered {
                " · 恢复检测"
            } else {
                ""
            }
        )
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Book {
    serial: u64,
    rules: Vec<Rule>,
    history: Vec<Record>,
}
pub struct Service {
    path: PathBuf,
    book: Mutex<Result<Book, String>>,
    wake: Notify,
    running: Mutex<bool>,
}
impl Service {
    pub fn new(settings: &Path) -> Self {
        let path = settings.with_file_name("indicator-alerts.json");
        let book = chart_files::read(&path)
            .and_then(|v| match v {
                None => Ok(Book::default()),
                Some(v) => serde_json::from_value::<Book>(v)
                    .map_err(|_| "指标提醒文件损坏，原件已保留".to_string()),
            })
            .and_then(|b| {
                for r in &b.rules {
                    r.condition.start()?;
                }
                Ok(b)
            });
        Self {
            path,
            book: Mutex::new(book),
            wake: Notify::new(),
            running: Mutex::new(false),
        }
    }
    fn read<T>(&self, f: impl FnOnce(&Book) -> T) -> Result<T, String> {
        let guard = self.book.lock().unwrap();
        guard.as_ref().map(f).map_err(Clone::clone)
    }
    fn write<T>(&self, f: impl FnOnce(&mut Book) -> Result<T, String>) -> Result<T, String> {
        let mut guard = self.book.lock().unwrap();
        let mut next = guard.as_ref().map_err(Clone::clone)?.clone();
        let result = f(&mut next)?;
        chart_files::save(
            &self.path,
            &serde_json::to_value(&next).map_err(|_| "检查点无效")?,
        )?;
        *guard = Ok(next);
        Ok(result)
    }
}
#[tauri::command]
pub fn indicator_list(
    store: tauri::State<'_, Mutex<Store>>,
    service: tauri::State<'_, Service>,
) -> Result<Value, String> {
    let store = store.lock().unwrap();
    service.read(|b|json!({"rules":b.rules.iter().map(|r|r.snapshot(store.config())).collect::<Vec<_>>(),"history":b.history}))
}
fn status(s: &State) -> String {
    if s.warming() {
        "等待有效样本"
    } else {
        "监测中"
    }
    .into()
}
fn check(book: &Book, id: u64, revision: u64) -> Result<&Rule, String> {
    book.rules
        .iter()
        .find(|r| r.id == id && r.revision == revision)
        .ok_or("规则已更新，请刷新后重试".into())
}

#[tauri::command]
pub async fn indicator_edit(
    app: tauri::AppHandle,
    action: String,
    id: u64,
    revision: u64,
    condition: Option<Condition>,
) -> Result<(), String> {
    let service = app.state::<Service>();
    let store = app.state::<Mutex<Store>>();
    let market = app.state::<Arc<Market>>();
    if id == 0 && revision != 0 {
        return Err("新增规则不接受旧版本号".into());
    }
    if action == "pause" || action == "delete" {
        service.write(|b| {
            check(b, id, revision)?;
            if action == "delete" {
                b.rules.retain(|r| r.id != id);
            } else if let Some(rule) = b.rules.iter_mut().find(|r| r.id == id) {
                rule.state = None;
                rule.revision += 1;
                rule.status = "已暂停".into();
            }
            Ok(())
        })?;
    } else {
        let c = match action.as_str() {
            "enable" => service.read(|b| check(b, id, revision).map(|r| r.condition.clone()))??,
            "save" => condition.ok_or("缺少指标条件")?,
            _ => return Err("未知操作".into()),
        };
        service.read(|b| {
            if id == 0 {
                Ok(())
            } else {
                check(b, id, revision).map(|_| ())
            }
        })??;
        let mut state = c.start()?;
        // Capture ownership before awaiting the server. A remove/re-add invalidates this reply.
        let token = {
            let mut lock = store.lock().unwrap();
            lock.edit(|cfg| {
                let owner = cfg
                    .watchlist
                    .iter()
                    .find(|p| p.symbol == c.owner)
                    .ok_or("请先添加自选")?;
                crypto_coin_tool::chart_data::MarketKey::for_pair(owner, &c.symbol)?;
                Ok(cfg
                    .indicator_owners
                    .entry(c.owner.clone())
                    .or_insert_with(|| uuid::Uuid::new_v4().to_string())
                    .clone())
            })?
        };
        let batch = market
            .chart_history(&c.owner, &c.symbol, None, c.interval, None)
            .await?;
        let bars = prices(batch.candles, false)?;
        state.apply(&c, &bars, true)?;
        if state.close == 0
            || state.close != batch.closed_at_ms
            || c.interval.floor(batch.server_time_ms) != Some(state.close)
        {
            return Err("尚无最新有效收盘，稍后重试".into());
        }
        let lock = store.lock().unwrap();
        if lock.config().indicator_owners.get(&c.owner) != Some(&token) {
            return Err("自选已变更".into());
        }
        service.write(|b| {
            let target = if id == 0 {
                if b.rules.len() >= 128 {
                    return Err("最多保存 128 条指标提醒".into());
                }
                b.serial += 1;
                b.serial
            } else {
                let rule = check(b, id, revision)?;
                if rule.condition.owner != c.owner {
                    return Err("不能更换规则归属".into());
                }
                b.rules.retain(|r| r.id != id);
                id
            };
            b.rules.push(Rule {
                id: target,
                revision: revision + 1,
                condition: c,
                owner_key: token,
                status: status(&state),
                state: Some(state),
            });
            Ok(())
        })?;
    }
    let _ = app.emit("indicator-events", ());
    schedule(&app);
    Ok(())
}

pub fn schedule(app: &tauri::AppHandle) {
    let service = app.state::<Service>();
    let mut running = service.running.lock().unwrap();
    if *running {
        service.wake.notify_one();
        return;
    }
    let store = app.state::<Mutex<Store>>();
    let lock = store.lock().unwrap();
    if service
        .read(|b| b.rules.iter().any(|r| r.active(lock.config())))
        .unwrap_or(false)
    {
        *running = true;
        tauri::async_runtime::spawn(scheduler::run(app.clone()));
    }
}
