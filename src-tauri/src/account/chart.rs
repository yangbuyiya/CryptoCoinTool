//! Only a matching USDT swap and the explicitly enabled display fields may
//! leave the account module. No chart snapshot is persisted.
use super::{live, Account, Page, Result, STOPPED};
use crypto_coin_tool::store::Pair;
use futures_util::future::select_all;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, io::ErrorKind, path::PathBuf};
use tokio::sync::watch;

#[cfg(test)]
#[path = "chart_tests.rs"]
mod tests;

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    version: u8,
    enabled: bool,
    entry: bool,
    pnl: bool,
    tp: bool,
    sl: bool,
    liquidation: bool,
    orders: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: false,
            entry: true,
            pnl: true,
            tp: true,
            sl: true,
            liquidation: true,
            orders: true,
        }
    }
}

impl Preferences {
    pub(super) fn categories(self) -> Vec<Page> {
        let mut pages = Vec::new();
        if self.enabled {
            if self.entry || self.pnl || self.liquidation {
                pages.push(Page::Positions);
            }
            // 普通委托可附带止盈止损，策略委托也可能含有独立的挂单。
            if self.orders || self.tp || self.sl {
                pages.extend([Page::Orders, Page::Algos]);
            }
        }
        pages
    }

    fn project(self, page: Page, inst: &str, row: Value) -> Option<Value> {
        if row["instId"] != inst || !self.enabled {
            return None;
        }
        let mut out = json!({"mgnMode":row["mgnMode"]});
        match page {
            Page::Positions => {
                if !(self.entry || self.pnl || self.liquidation) {
                    return None;
                }
                out["direction"] = row["direction"].clone();
                if self.entry {
                    out["avgPx"] = row["avgPx"].clone();
                }
                if self.liquidation {
                    out["liqPx"] = row["liqPx"].clone();
                }
                if self.pnl {
                    for k in ["upl", "ccy", "estimated"] {
                        out[k] = row[k].clone();
                    }
                }
            }
            Page::Orders | Page::Algos => {
                let plans: Vec<_> = row["plans"]
                    .as_array()?
                    .iter()
                    .filter(|plan| match plan["category"].as_str() {
                        Some("tp") => self.tp,
                        Some("sl") => self.sl,
                        Some("orders") => self.orders,
                        _ => false,
                    })
                    .collect();
                if self.orders && page == Page::Orders {
                    out["px"] = row["px"].clone();
                    out["remaining"] = row["remaining"].clone();
                } else if plans.is_empty() {
                    return None;
                }
                for k in ["action", "side", "posSide", "size", "closeAll", "state"] {
                    out[k] = row[k].clone();
                }
                out["plans"] = json!(plans);
            }
            Page::Summary => return None,
        }
        Some(out)
    }
}

pub(super) struct Settings(pub PathBuf);

impl Settings {
    pub(super) fn access(&self, prefs: Option<Preferences>) -> Result<Preferences> {
        let path = self.0.join("chart-layers.json");
        let current = match fs::read(&path) {
            Ok(bytes) => {
                let value = serde_json::from_slice::<Value>(&bytes).ok();
                if value
                    .as_ref()
                    .and_then(|v| v.get("version"))
                    .is_some_and(|v| v != 1)
                {
                    return Err("账户图层偏好版本不兼容，已保留原文件");
                }
                let Some(data) = value.and_then(|v| serde_json::from_value(v).ok()) else {
                    let backup = path.with_extension(format!("{}.invalid", uuid::Uuid::new_v4()));
                    let _ = fs::rename(&path, backup);
                    return Err("账户图层偏好损坏，已禁用本次显示");
                };
                data
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Preferences::default(),
            Err(_) => return Err("无法读取账户图层偏好"),
        };
        let Some(next) = prefs else {
            return Ok(current);
        };
        if next.version != 1 {
            return Err("不支持的账户图层版本");
        }
        const ERROR: &str = "无法保存账户图层偏好";
        fs::create_dir_all(&self.0).map_err(|_| ERROR)?;
        let tmp = tempfile::NamedTempFile::new_in(&self.0).map_err(|_| ERROR)?;
        serde_json::to_writer(tmp.as_file(), &next).map_err(|_| ERROR)?;
        tmp.as_file().sync_all().map_err(|_| ERROR)?;
        tmp.persist(path).map_err(|_| ERROR)?;
        Ok(next)
    }
}

pub(super) fn matches(pairs: &[Pair], owner: &str, instrument: &str) -> bool {
    pairs.iter().any(|p| {
        p.symbol == owner
            && p.quote == "USDT"
            && !p.base.is_empty()
            && instrument == format!("{}-USDT-SWAP", p.base)
    })
}

#[derive(Serialize)]
pub struct Frame {
    page: Page,
    update: live::Update,
}

pub(super) async fn run(
    account: &Account,
    instrument: &str,
    prefs: Preferences,
    mut stop: watch::Receiver<()>,
    send: impl Fn(Frame) -> bool + Sync,
) -> Result<()> {
    let categories = prefs.categories();
    if categories.is_empty() {
        return Err(STOPPED);
    }
    let _request = tokio::select! {
        biased;
        _ = stop.changed()=>return Err(STOPPED),
        request = account.requests.lock()=>request,
    };
    let streams = categories.into_iter().map(|page| {
        let emit = &send;
        Box::pin(live::stream(
            account,
            page,
            Some(instrument),
            stop.clone(),
            account.refresh.subscribe(),
            move |mut update| {
                if let Some(rows) = update.rows.take() {
                    let visible: Vec<_> = rows
                        .into_iter()
                        .filter_map(|row| prefs.project(page, instrument, row))
                        .collect();
                    update.estimated = visible.iter().any(|row| row["estimated"] == true);
                    update.rows = Some(visible);
                }
                emit(Frame { page, update })
            },
        ))
    });
    // 权限失效、窗口离开或私有通道关闭时同时销毁所有子流。
    let _ = select_all(streams).await;
    Ok(())
}
