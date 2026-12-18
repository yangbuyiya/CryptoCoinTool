//! The public tools follow the chart's cancellation signal. They do not own
//! its subscription, history cache, account stream or price alert services.
mod decode;
#[cfg(debug_assertions)]
mod demo;
mod rest;
mod stream;
#[cfg(test)]
mod tests;

use crate::chart_stream::ChartStream;
use crypto_coin_tool::{
    chart_data::MarketKey,
    market::{now_ms, Market},
};
use rest::{Kind, Query};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::{Manager, WebviewWindow};
use tokio::sync::watch;

#[derive(Default)]
pub struct Service {
    rest: rest::Rest,
    next_connect: tokio::sync::Mutex<Option<tokio::time::Instant>>,
    current: Mutex<Option<Session>>,
}

struct Session {
    chart: watch::Receiver<()>,
    cancelled: watch::Sender<Option<u64>>,
    stream_revision: Option<u64>,
    stream: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Session {
    fn new(chart: watch::Receiver<()>) -> Self {
        Self {
            chart,
            cancelled: watch::channel(None).0,
            stream_revision: None,
            stream: None,
        }
    }

    fn cancel_requests(&self, revision: u64) {
        self.cancelled.send_if_modified(|old| {
            if old.is_some_and(|rev| rev >= revision) {
                return false;
            }
            *old = Some(revision);
            true
        });
    }

    fn set_stream(&mut self, revision: u64, active: bool) -> bool {
        if self
            .stream_revision
            .is_some_and(|rev| rev > revision || rev == revision && active)
        {
            return false;
        }
        self.stream_revision = Some(revision);
        if let Some(task) = self.stream.take() {
            task.abort();
        }
        active
    }
}

fn main_only(label: &str) -> Result<(), String> {
    if label == "main" {
        Ok(())
    } else {
        Err("合约工具仅供主窗口使用".into())
    }
}

fn contract(key: MarketKey<'_>) -> Result<&str, String> {
    match key {
        MarketKey::OkxMark(id) | MarketKey::OkxLast(id) => Ok(id),
        MarketKey::Spot(_, _) => Err("合约工具只支持 OKX USDT 永续".into()),
    }
}

impl Service {
    fn with_session<T>(
        &self,
        window: &WebviewWindow,
        session: u64,
        identity: Option<(&str, &str)>,
        f: impl FnOnce(&mut Session) -> T,
    ) -> Result<T, String> {
        main_only(window.label())?;
        let mut guard = self.current.lock().unwrap();
        let chart = window.state::<ChartStream>().follow(session, identity)?;
        // The sender belongs to exactly one chart subscription. Even a reused
        // numeric session on webview reload cannot resurrect the old revision.
        if guard
            .as_ref()
            .is_some_and(|s| s.chart.has_changed().is_err())
        {
            guard.take();
        }
        Ok(f(guard.get_or_insert_with(|| Session::new(chart))))
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn derivatives_request(
    window: WebviewWindow,
    session: u64,
    owner: String,
    symbol: String,
    kind: Kind,
    period: Option<String>,
    before_ms: Option<u64>,
    count: Option<usize>,
    revision: Option<u64>,
) -> Result<Vec<Value>, rest::RequestError> {
    let service = window.state::<Service>();
    let (mut chart, mut cancelled) =
        service.with_session(&window, session, Some((&owner, &symbol)), |s| {
            (s.chart.clone(), s.cancelled.subscribe())
        })?;
    let market = window.state::<Arc<Market>>();
    let key = market.chart_key(&owner, &symbol)?;
    let id = contract(key)?;
    let revision = revision.unwrap_or(0);
    let now = now_ms();
    #[cfg(debug_assertions)]
    let now = if market.is_demo() {
        market.demo_clock()
    } else {
        now
    };
    let query = Query::new(kind, period.as_deref(), count, before_ms, now)?;
    tokio::select! {
        biased;
        _ = chart.changed() => Err("看板已切换".into()),
        _ = cancelled.wait_for(|v| v.is_some_and(|r| revision <= r)) => Err("合约请求已取消".into()),
        result = async {
            market.verify_chart(key).await?;
            #[cfg(debug_assertions)]
            if market.is_demo() {
                return Ok(demo::history(id, &query, now));
            }
            service.rest.fetch(&query, id).await
        } => result,
    }
}

#[tauri::command]
pub fn derivatives_cancel(
    window: WebviewWindow,
    session: u64,
    revision: u64,
) -> Result<(), String> {
    window
        .state::<Service>()
        .with_session(&window, session, None, |s| s.cancel_requests(revision))
}

#[tauri::command]
pub fn derivatives_stream(
    window: WebviewWindow,
    session: u64,
    owner: String,
    symbol: String,
    revision: u64,
    active: bool,
) -> Result<(), String> {
    main_only(window.label())?;
    if active {
        contract(window.state::<Arc<Market>>().chart_key(&owner, &symbol)?)?;
    }
    let service = window.state::<Service>();
    service.with_session(&window, session, Some((&owner, &symbol)), |s| {
        if s.set_stream(revision, active) {
            let feed = stream::Feed {
                session,
                owner: owner.clone(),
                symbol: symbol.clone(),
                revision,
            };
            let mut chart = s.chart.clone();
            let window = window.clone();
            s.stream = Some(tauri::async_runtime::spawn(async move {
                tokio::select! {
                    biased;
                    _ = chart.changed() => (),
                    _ = feed.run(&window) => (),
                }
            }));
        }
    })
}
