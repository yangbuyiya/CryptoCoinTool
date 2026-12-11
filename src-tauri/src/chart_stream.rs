//! The chart has a single cancellable stream. It never publishes a Quote.
use crypto_coin_tool::interval::Interval;
use crypto_coin_tool::market::{now_ms, Market};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{Emitter, Manager, WebviewWindow};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;

#[cfg(test)]
const HOUR: u64 = 3_600_000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    time: u64,
    event_ms: u64,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
    closed: bool,
}

#[cfg(test)]
fn decode(frame: &str, symbol: &str, now: u64) -> Option<Update> {
    decode_interval(frame, symbol, now, Interval::Hour)
}
fn decode_interval(frame: &str, symbol: &str, now: u64, interval: Interval) -> Option<Update> {
    let data: Value = serde_json::from_str(frame).ok()?;
    let k = data.get("k")?;
    let event_ms = data.get("E")?.as_u64()?;
    let start = k.get("t")?.as_u64()?;
    let end = interval.shift(start, 1)?;
    let closed = k.get("x")?.as_bool()?;
    if data.get("e")? != "kline"
        || data.get("s")? != symbol
        || k.get("s")? != symbol
        || k.get("i")? != interval.name()
        || interval.floor(start) != Some(start)
        || k.get("T")?.as_u64()? != end - 1
        || now.abs_diff(event_ms) > 60_000
        || event_ms < start
        || event_ms > end.saturating_add(60_000)
        || (closed && event_ms < end - 1)
    {
        return None;
    }
    let n = |key: &str| {
        k.get(key)?
            .as_str()?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    let bar = Update {
        time: start / 1000,
        event_ms,
        closed,
        open: n("o")?,
        high: n("h")?,
        low: n("l")?,
        close: n("c")?,
        volume: n("v")?,
    };
    (bar.low > 0.
        && bar.low <= bar.open.min(bar.close)
        && bar.high >= bar.open.max(bar.close)
        && bar.volume >= 0.)
        .then_some(bar)
}

fn newer(old: Option<&Update>, next: &Update) -> bool {
    let Some(old) = old else { return true };
    if next.time < old.time || next.event_ms < old.event_ms {
        return false;
    }
    if next.time > old.time {
        return true;
    }
    !old.closed
        && (next.event_ms > old.event_ms || next.closed)
        && next.volume >= old.volume
        && next.high >= old.high
        && next.low <= old.low
        && next.open == old.open
}

struct Active {
    session: u64,
    task: tauri::async_runtime::JoinHandle<()>,
}
impl Drop for Active {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub struct ChartStream(Mutex<Option<Active>>);
impl ChartStream {
    #[cfg(debug_assertions)]
    pub fn session(&self) -> Option<u64> {
        self.0.lock().unwrap().as_ref().map(|a| a.session)
    }
    fn cancel(&self, session: u64) {
        let mut current = self.0.lock().unwrap();
        if current.as_ref().is_some_and(|a| a.session == session) {
            current.take();
        }
    }
    pub fn stop(&self) {
        self.0.lock().unwrap().take();
    }
    fn publish(&self, window: &WebviewWindow, session: u64, bar: Option<&Update>) {
        let guard = self.0.lock().unwrap();
        if guard.as_ref().is_some_and(|a| a.session == session) {
            let _ = window.emit(
                "chart-kline",
                serde_json::json!({"session":session,"bar":bar}),
            );
        }
    }
}

#[tauri::command]
pub fn chart_subscription(
    window: WebviewWindow,
    session: u64,
    symbol: Option<String>,
    interval: Option<Interval>,
) -> Result<(), String> {
    let stream = window.state::<ChartStream>();
    let Some(symbol) = symbol else {
        stream.cancel(session);
        return Ok(());
    };
    let interval = interval.ok_or("缺少 K 线周期")?;
    if !super::list_watchlist(window.state())
        .iter()
        .any(|p| p.symbol == symbol)
    {
        return Err("仅支持自选交易对及已开放的 K 线周期".into());
    }
    if window.is_minimized().unwrap_or(true) {
        return Err("看板已收起".into());
    }
    let demo = window.state::<Arc<Market>>().is_demo();
    let mut current = stream.0.lock().unwrap();
    current.take();
    let task = tauri::async_runtime::spawn(run(window.clone(), symbol, session, demo, interval));
    *current = Some(Active { session, task });
    Ok(())
}

async fn run(window: WebviewWindow, symbol: String, session: u64, demo: bool, interval: Interval) {
    let stream = window.state::<ChartStream>();
    if demo {
        let scale = if symbol == "SHIBUSDT" { 1e-7 } else { 1. };
        loop {
            #[cfg(debug_assertions)]
            let now = window.state::<Arc<Market>>().demo_clock();
            #[cfg(not(debug_assertions))]
            let now = now_ms();
            let start = interval.floor(now).unwrap();
            let duration = interval.shift(start, 1).unwrap() - start;
            stream.publish(
                &window,
                session,
                Some(&Update {
                    time: start / 1000,
                    event_ms: now,
                    open: 100. * scale,
                    close: 100.1 * scale,
                    high: 100.3 * scale,
                    low: 99.7 * scale,
                    volume: 30. * (now - start) as f64 / duration as f64,
                    closed: false,
                }),
            );
            sleep(Duration::from_secs(2)).await;
        }
    }
    let url = format!(
        "wss://data-stream.binance.vision/ws/{}@kline_{}",
        symbol.to_ascii_lowercase(),
        interval.name()
    );
    let mut previous = None;
    let mut backoff = 1;
    loop {
        if let Ok(Ok((mut socket, _))) = timeout(
            Duration::from_secs(10),
            tokio_tungstenite::connect_async(&url),
        )
        .await
        {
            while let Ok(Some(Ok(message))) = timeout(Duration::from_secs(15), socket.next()).await
            {
                match message {
                    Message::Text(text) => {
                        if let Some(bar) = decode_interval(&text, &symbol, now_ms(), interval)
                            .filter(|b| newer(previous.as_ref(), b))
                        {
                            stream.publish(&window, session, Some(&bar));
                            previous = Some(bar);
                            backoff = 1;
                        }
                    }
                    Message::Ping(_) => {
                        if socket.flush().await.is_err() {
                            break;
                        }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
        }
        stream.publish(&window, session, None);
        sleep(Duration::from_secs(backoff)).await;
        backoff = (2 * backoff).min(30);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_cancellation_cannot_stop_the_next_session() {
        let stream = ChartStream::default();
        let worker = |session| Active {
            session,
            task: tauri::async_runtime::spawn(std::future::pending()),
        };
        stream.0.lock().unwrap().replace(worker(1));
        stream.0.lock().unwrap().replace(worker(2));
        stream.cancel(1);
        assert_eq!(stream.0.lock().unwrap().as_ref().unwrap().session, 2);
        stream.cancel(2);
        assert!(stream.0.lock().unwrap().is_none());
    }

    #[tokio::test]
    #[ignore = "Binance public WebSocket"]
    async fn live_eth_candle() {
        timeout(Duration::from_secs(25), async {
            let (mut ws, _) = tokio_tungstenite::connect_async(
                "wss://data-stream.binance.vision/ws/ethusdt@kline_1h",
            )
            .await
            .unwrap();
            while let Some(message) = ws.next().await {
                if let Message::Text(frame) = message.unwrap() {
                    let bar = decode(&frame, "ETHUSDT", now_ms()).expect("有效盘中蜡烛");
                    assert!(bar.close > 0.0);
                    return;
                }
            }
            panic!("K 线流提前关闭");
        })
        .await
        .unwrap();
    }
    fn frame() -> Value {
        serde_json::json!({"e":"kline","s":"ETHUSDT","E":HOUR+2000,
        "k":{"s":"ETHUSDT","t":HOUR,"T":2*HOUR-1,"i":"1h","x":false,"o":"100","h":"110","l":"90","c":"101","v":"20"}})
    }
    #[test]
    fn rejects_other_pairs_wrong_time_bad_prices_and_volume() {
        let read = |v: Value| decode(&v.to_string(), "ETHUSDT", HOUR + 2000);
        assert!(read(frame()).is_some());
        for (key, value) in [
            ("s", "BTCUSDT"),
            ("i", "4h"),
            ("o", "0"),
            ("c", "120"),
            ("h", "NaN"),
            ("l", "102"),
            ("v", "-1"),
        ] {
            let mut f = frame();
            f["k"][key] = Value::from(value);
            assert!(read(f).is_none());
        }
        for key in ["t", "T"] {
            let mut f = frame();
            f["k"][key] = Value::from(42);
            assert!(read(f).is_none());
        }
        assert!(decode(&frame().to_string(), "ETHUSDT", 3 * HOUR).is_none());
    }
    #[test]
    fn replaces_cumulative_volume_and_never_reopens_a_close() {
        let a = decode(&frame().to_string(), "ETHUSDT", HOUR + 2000).unwrap();
        let b = Update {
            volume: 25.,
            event_ms: a.event_ms + 1,
            ..a.clone()
        };
        assert!(newer(Some(&a), &b));
        assert!(!newer(Some(&b), &a));
        assert!(!newer(Some(&b), &b));
        let back = Update {
            event_ms: b.event_ms + 1,
            ..a.clone()
        };
        assert!(!newer(Some(&b), &back));
        let closed = Update {
            closed: true,
            event_ms: 2 * HOUR,
            ..b.clone()
        };
        assert!(newer(Some(&b), &closed));
        assert!(!newer(
            Some(&closed),
            &Update {
                closed: false,
                event_ms: 2 * HOUR + 1,
                ..b.clone()
            }
        ));
        assert!(newer(
            Some(&closed),
            &Update {
                time: 7200,
                event_ms: 2 * HOUR + 1,
                volume: 0.,
                ..b
            }
        ));
    }
}
