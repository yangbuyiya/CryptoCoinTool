//! The chart has a single cancellable stream. It never publishes a Quote.
use crypto_coin_tool::{
    candles::decode_okx_candle,
    interval::Interval,
    market::{now_ms, Market},
    okx,
    store::Exchange,
};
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

fn okx_subscription(symbol: &str, interval: Interval) -> Message {
    Message::text(
        serde_json::json!({
            "op": "subscribe",
            "args": [{"channel": format!("candle{}", interval.okx_bar()), "instId": symbol}]
        })
        .to_string(),
    )
}

fn decode_okx(frame: &str, symbol: &str, now: u64, interval: Interval) -> Option<Update> {
    let frame: Value = serde_json::from_str(frame).ok()?;
    let arg = frame.get("arg")?;
    if arg.get("instId")? != symbol
        || arg.get("channel")?.as_str()? != format!("candle{}", interval.okx_bar())
    {
        return None;
    }
    // OKX supplies the opening time only. Use receipt time for freshness, and
    // let the confirmed REST history own the transition into a closed bar.
    frame
        .get("data")?
        .as_array()?
        .iter()
        .filter_map(|row| {
            let (bar, closed) = decode_okx_candle(row.as_array()?, interval).ok()?;
            let start = bar.time * 1000;
            let end = interval.shift(start, 1)?;
            if now < start
                || (closed && (now < end - 1 || now > end + 60_000))
                || (!closed && now >= end)
            {
                return None;
            }
            Some(Update {
                time: bar.time,
                event_ms: now,
                open: bar.open,
                high: bar.high,
                low: bar.low,
                close: bar.close,
                volume: bar.volume,
                closed,
            })
        })
        .max_by_key(|bar| (bar.time, bar.closed))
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
        let scale = if matches!(symbol.as_str(), "SHIBUSDT" | "SHIB-USDT") {
            1e-7
        } else {
            1.
        };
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
    let exchange = Exchange::for_symbol(&symbol);
    let mut previous = None;
    let mut backoff = 1;
    loop {
        let publish = |update: Option<Update>| {
            if let Some(bar) = update.filter(|b| newer(previous.as_ref(), b)) {
                stream.publish(&window, session, Some(&bar));
                previous = Some(bar);
                backoff = 1;
            }
        };
        match exchange {
            Exchange::Okx => stream_okx(&symbol, interval, publish).await,
            Exchange::Binance => stream_binance(&symbol, interval, publish).await,
        }
        stream.publish(&window, session, None);
        sleep(Duration::from_secs(backoff)).await;
        backoff = (2 * backoff).min(30);
    }
}

async fn stream_okx(symbol: &str, interval: Interval, mut publish: impl FnMut(Option<Update>)) {
    let Ok(mut socket) = okx::connect(okx::BUSINESS_WS).await else {
        return;
    };
    if socket
        .send(okx_subscription(symbol, interval))
        .await
        .is_err()
    {
        return;
    }
    while let Ok(Some(text)) = timeout(Duration::from_secs(45), okx::next_text(&mut socket)).await {
        publish(decode_okx(&text, symbol, now_ms(), interval));
    }
}

async fn stream_binance(symbol: &str, interval: Interval, mut publish: impl FnMut(Option<Update>)) {
    let url = format!(
        "wss://data-stream.binance.vision/ws/{}@kline_{}",
        symbol.to_ascii_lowercase(),
        interval.name()
    );
    let Ok(Ok((mut socket, _))) = timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async(&url),
    )
    .await
    else {
        return;
    };
    while let Ok(Some(Ok(message))) = timeout(Duration::from_secs(15), socket.next()).await {
        match message {
            Message::Text(text) => publish(decode_interval(&text, symbol, now_ms(), interval)),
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

    #[tokio::test]
    #[ignore = "OKX business WebSocket"]
    async fn live_okx_candle() {
        timeout(Duration::from_secs(25), async {
            let mut socket = okx::connect(okx::BUSINESS_WS).await.unwrap();
            socket
                .send(okx_subscription("BTC-USDT", Interval::Hour))
                .await
                .unwrap();
            let frame = okx::next_text(&mut socket)
                .await
                .expect("OKX K 线流提前关闭");
            let bar = decode_okx(&frame, "BTC-USDT", now_ms(), Interval::Hour)
                .expect("有效 OKX 盘中蜡烛");
            assert!(bar.close > 0.);
        })
        .await
        .unwrap();
    }

    #[test]
    fn okx_stream_checks_channel_symbol_and_close_before_publishing() {
        let request = okx_subscription("BTC-USDT", Interval::Week);
        let subscription: Value = serde_json::from_str(request.to_text().unwrap()).unwrap();
        assert_eq!(subscription["op"], "subscribe");
        assert_eq!(subscription["args"][0]["channel"], "candle1Wutc");
        assert_eq!(subscription["args"][0]["instId"], "BTC-USDT");

        let mut frame = serde_json::json!({
            "arg":{"instId":"BTC-USDT","channel":"candle1H"},
            "data":[[HOUR.to_string(),"10","12","8","11","30","320","320","0"]]
        });
        let read =
            |data: &Value, now| decode_okx(&data.to_string(), "BTC-USDT", now, Interval::Hour);
        let forming = read(&frame, HOUR + 2000).unwrap();
        assert!(!forming.closed);
        assert_eq!(forming.volume, 30.);
        assert_eq!(forming.time, 3600);
        assert!(decode_okx(&frame.to_string(), "ETH-USDT", HOUR + 2000, Interval::Hour).is_none());
        assert!(decode_okx(&frame.to_string(), "BTC-USDT", HOUR + 2000, Interval::Five).is_none());
        assert!(read(&frame, HOUR - 1).is_none());
        assert!(read(&frame, 2 * HOUR).is_none());
        frame["data"][0][8] = Value::from("1");
        assert!(read(&frame, HOUR + 2000).is_none());
        assert!(read(&frame, 2 * HOUR + 60_001).is_none());
        let closed = read(&frame, 2 * HOUR + 100).unwrap();
        assert!(closed.closed && newer(Some(&forming), &closed));
        assert!(!newer(Some(&closed), &forming));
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
