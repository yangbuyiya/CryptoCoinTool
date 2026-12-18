//! The chart has a single cancellable stream. It never publishes a Quote.
use crypto_coin_tool::{
    candles::decode_okx_candle,
    chart_data::{decode_mark, MarketKey},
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
    volume: Option<f64>,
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
        volume: Some(n("v")?),
    };
    (bar.low > 0.
        && bar.low <= bar.open.min(bar.close)
        && bar.high >= bar.open.max(bar.close)
        && bar.volume? >= 0.)
        .then_some(bar)
}

fn okx_subscription(key: MarketKey<'_>, interval: Interval) -> Message {
    Message::text(
        serde_json::json!({
            "op": "subscribe",
            "args": [{"channel":key.channel(interval), "instId":key.instrument()}]
        })
        .to_string(),
    )
}

fn decode_okx(frame: &str, key: MarketKey<'_>, now: u64, interval: Interval) -> Option<Update> {
    let frame: Value = serde_json::from_str(frame).ok()?;
    let arg = frame.get("arg")?;
    if arg.get("instId")? != key.instrument()
        || arg.get("channel")?.as_str()? != key.channel(interval)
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
            let (bar, closed) = if key.mark() {
                decode_mark(row.as_array()?, interval).ok()?
            } else {
                let (bar, closed) = decode_okx_candle(row.as_array()?, interval).ok()?;
                (bar.into(), closed)
            };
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
    owner: String,
    symbol: String,
    task: tauri::async_runtime::JoinHandle<()>,
    cancel: tokio::sync::watch::Sender<()>,
}
impl Drop for Active {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub struct ChartStream(Mutex<Option<Active>>);
impl ChartStream {
    /// Other public tools may follow the active chart, never replace it.
    pub(crate) fn follow(
        &self,
        session: u64,
        identity: Option<(&str, &str)>,
    ) -> Result<tokio::sync::watch::Receiver<()>, String> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|a| {
                a.session == session
                    && identity.is_none_or(|(owner, symbol)| a.owner == owner && a.symbol == symbol)
            })
            .map(|a| a.cancel.subscribe())
            .ok_or_else(|| "看板已切换".to_owned())
    }

    /// A superseded chart must not continue paging through REST history.
    /// Independent callers without a window session keep their own lifetime.
    pub async fn while_active<T>(
        &self,
        session: Option<u64>,
        future: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        let Some(session) = session else {
            return future.await;
        };
        let mut cancel = self.follow(session, None)?;
        tokio::select! {
            biased;
            _=cancel.changed()=> Err("看板已切换".into()),
            result=future=>result,
        }
    }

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
    owner: Option<String>,
    interval: Option<Interval>,
) -> Result<(), String> {
    let stream = window.state::<ChartStream>();
    let Some(symbol) = symbol else {
        stream.cancel(session);
        return Ok(());
    };
    let interval = interval.ok_or("缺少 K 线周期")?;
    let owner = owner.unwrap_or_else(|| symbol.clone());
    window.state::<Arc<Market>>().chart_key(&owner, &symbol)?;
    if window.is_minimized().unwrap_or(true) {
        return Err("看板已收起".into());
    }
    let mut current = stream.0.lock().unwrap();
    current.take();
    let task = tauri::async_runtime::spawn(run(
        window.clone(),
        owner.clone(),
        symbol.clone(),
        session,
        interval,
    ));
    *current = Some(Active {
        session,
        owner,
        symbol,
        task,
        cancel: tokio::sync::watch::channel(()).0,
    });
    Ok(())
}

async fn run(
    window: WebviewWindow,
    owner: String,
    symbol: String,
    session: u64,
    interval: Interval,
) {
    let stream = window.state::<ChartStream>();
    let market = window.state::<Arc<Market>>();
    let Ok(key) = market.chart_key(&owner, &symbol) else {
        return;
    };
    #[cfg(debug_assertions)]
    if market.is_demo() {
        if market.verify_chart(key).await.is_err() {
            return;
        }
        let scale = key.demo_scale();
        loop {
            let now = market.demo_clock();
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
                    volume: (!key.mark()).then_some(30. * (now - start) as f64 / duration as f64),
                    closed: false,
                }),
            );
            sleep(Duration::from_secs(2)).await;
        }
    }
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
        if market.chart_key(&owner, &symbol).is_err() {
            return;
        }
        if market.verify_chart(key).await.is_ok() {
            match key {
                MarketKey::Spot(Exchange::Binance, _) => {
                    stream_binance(&symbol, interval, publish).await
                }
                _ => stream_okx(key, interval, publish).await,
            }
        }
        stream.publish(&window, session, None);
        sleep(Duration::from_secs(backoff)).await;
        backoff = (2 * backoff).min(30);
    }
}

async fn stream_okx(
    key: MarketKey<'_>,
    interval: Interval,
    mut publish: impl FnMut(Option<Update>),
) {
    let Ok(mut socket) = okx::connect(okx::BUSINESS_WS).await else {
        return;
    };
    if socket.send(okx_subscription(key, interval)).await.is_err() {
        return;
    }
    while let Ok(Some(text)) = timeout(Duration::from_secs(45), okx::next_text(&mut socket)).await {
        publish(decode_okx(&text, key, now_ms(), interval));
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
    const BTC: MarketKey<'static> = MarketKey::Spot(Exchange::Okx, "BTC-USDT");
    #[test]
    fn late_cancellation_cannot_stop_the_next_session() {
        let stream = ChartStream::default();
        let worker = |session| Active {
            session,
            owner: "BTCUSDT".into(),
            symbol: "okx:mark:BTC-USDT-SWAP".into(),
            task: tauri::async_runtime::spawn(std::future::pending()),
            cancel: tokio::sync::watch::channel(()).0,
        };
        stream.0.lock().unwrap().replace(worker(1));
        stream.0.lock().unwrap().replace(worker(2));
        let follow = |session, owner, symbol| stream.follow(session, Some((owner, symbol)));
        let follower = follow(2, "BTCUSDT", "okx:mark:BTC-USDT-SWAP").unwrap();
        assert!(follow(1, "BTCUSDT", "okx:mark:BTC-USDT-SWAP").is_err());
        assert!(follow(2, "BTC-USDT", "okx:mark:BTC-USDT-SWAP").is_err());
        assert!(follow(2, "BTCUSDT", "okx:last:BTC-USDT-SWAP").is_err());
        stream.cancel(1);
        assert_eq!(stream.0.lock().unwrap().as_ref().unwrap().session, 2);
        stream.cancel(2);
        assert!(follower.has_changed().is_err());
        assert!(stream.0.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn switching_session_stops_pending_pages_but_not_background_readers() {
        let stream = ChartStream::default();
        stream.0.lock().unwrap().replace(Active {
            session: 9,
            owner: "BTC-USDT".into(),
            symbol: "BTC-USDT".into(),
            task: tauri::async_runtime::spawn(std::future::pending()),
            cancel: tokio::sync::watch::channel(()).0,
        });
        assert!(stream.while_active(Some(7), async { Ok(1) }).await.is_err());
        let request = stream.while_active::<usize>(Some(9), std::future::pending());
        let cancel = async {
            tokio::task::yield_now().await;
            stream.stop();
        };
        let (result, ()) = tokio::join!(request, cancel);
        assert!(result.is_err());
        assert_eq!(stream.while_active(None, async { Ok(4) }).await.unwrap(), 4);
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
    #[ignore = "OKX public swap WebSocket"]
    async fn live_okx_mark_and_last_candles() {
        for key in [
            MarketKey::OkxMark("BTC-USDT-SWAP"),
            MarketKey::OkxLast("BTC-USDT-SWAP"),
        ] {
            timeout(Duration::from_secs(25), async {
                let mut socket = okx::connect(okx::BUSINESS_WS).await.unwrap();
                socket
                    .send(okx_subscription(key, Interval::Hour))
                    .await
                    .unwrap();
                let frame = okx::next_text(&mut socket)
                    .await
                    .expect("OKX 永续 K 线流提前关闭");
                let bar = decode_okx(&frame, key, now_ms(), Interval::Hour)
                    .expect("OKX 永续盘中数据无效");
                assert!(bar.close > 0.);
                assert_eq!(bar.volume.is_none(), key.mark());
            })
            .await
            .unwrap();
        }
    }

    #[tokio::test]
    #[ignore = "OKX business WebSocket"]
    async fn live_okx_candle() {
        timeout(Duration::from_secs(25), async {
            let mut socket = okx::connect(okx::BUSINESS_WS).await.unwrap();
            socket
                .send(okx_subscription(BTC, Interval::Hour))
                .await
                .unwrap();
            let frame = okx::next_text(&mut socket)
                .await
                .expect("OKX K 线流提前关闭");
            let bar = decode_okx(&frame, BTC, now_ms(), Interval::Hour).expect("有效 OKX 盘中蜡烛");
            assert!(bar.close > 0.);
        })
        .await
        .unwrap();
    }

    #[test]
    fn mark_and_trade_streams_reject_wrong_channels_and_do_not_invent_volume() {
        let data: Value =
            serde_json::from_str(include_str!("../../scripts/fixtures/chart-okx-swap.json"))
                .unwrap();
        let id = "BTC-USDT-SWAP";
        let mark = MarketKey::OkxMark(id);
        let last = MarketKey::OkxLast(id);
        let parse = |field: &str, key| {
            decode_okx(&data[field].to_string(), key, 3 * HOUR + 2, Interval::Hour)
        };
        assert!(parse("mark", last).is_none());
        assert!(parse("last", mark).is_none());
        assert!(parse("last", BTC).is_none());
        assert_eq!(parse("last", last).unwrap().volume, Some(80.));
        let open = parse("mark", mark).unwrap();
        assert_eq!(open.volume, None);
        assert_eq!(open.close, 11.4);
        assert!(!open.closed);
        let next = Update {
            high: 11.8,
            event_ms: open.event_ms + 1,
            ..open.clone()
        };
        assert!(newer(Some(&open), &next));
        assert!(!newer(Some(&next), &open));
        assert!(!newer(
            Some(&next),
            &Update {
                event_ms: next.event_ms + 1,
                ..open
            }
        ));
    }

    #[test]
    fn okx_stream_checks_channel_symbol_and_close_before_publishing() {
        let request = okx_subscription(BTC, Interval::Week);
        let subscription: Value = serde_json::from_str(request.to_text().unwrap()).unwrap();
        assert_eq!(subscription["op"], "subscribe");
        assert_eq!(subscription["args"][0]["channel"], "candle1Wutc");
        assert_eq!(subscription["args"][0]["instId"], "BTC-USDT");

        let mut frame = serde_json::json!({
            "arg":{"instId":"BTC-USDT","channel":"candle1H"},
            "data":[[HOUR.to_string(),"10","12","8","11","30","320","320","0"]]
        });
        let read = |data: &Value, now| decode_okx(&data.to_string(), BTC, now, Interval::Hour);
        let forming = read(&frame, HOUR + 2000).unwrap();
        assert!(!forming.closed);
        assert_eq!(forming.volume, Some(30.));
        assert_eq!(forming.time, 3600);
        assert!(decode_okx(
            &frame.to_string(),
            MarketKey::Spot(Exchange::Okx, "ETH-USDT"),
            HOUR + 2000,
            Interval::Hour
        )
        .is_none());
        assert!(decode_okx(&frame.to_string(), BTC, HOUR + 2000, Interval::Five).is_none());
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
            volume: Some(25.),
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
                volume: Some(0.),
                ..b
            }
        ));
    }
}
