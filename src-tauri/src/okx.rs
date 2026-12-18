//! OKX V5 public data. No credentials or private channels.
use crate::{
    market::Quote,
    store::{Exchange, Pair},
};
use futures_util::{SinkExt, StreamExt};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::json;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::{
    tungstenite::{
        client::IntoClientRequest, handshake::derive_accept_key, protocol::Role, Message, Utf8Bytes,
    },
    WebSocketStream,
};

pub(crate) mod perpetual;

const REST: &str = "https://openapi.okx.com/api/v5";
pub(crate) const PUBLIC_WS: &str = "wss://ws.okx.com/ws/v5/public";
pub const BUSINESS_WS: &str = "wss://ws.okx.com/ws/v5/business";
pub type Socket = WebSocketStream<reqwest::Upgraded>;

// 让 WebSocket 握手和 REST 一样遵循系统代理。保留 TLS 证书校验，
// 只在服务端正确应答本次握手后把连接移交给 tungstenite。
pub async fn connect(url: &str) -> Result<Socket, String> {
    use reqwest::header::{CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, UPGRADE};
    let request = url.into_client_request().map_err(|e| e.to_string())?;
    let accept = derive_accept_key(request.headers()[SEC_WEBSOCKET_KEY].as_bytes());
    let host_path = url.strip_prefix("wss://").ok_or("OKX 订阅地址无效")?;
    let network = |error| format!("无法连接 OKX WebSocket：{error}");
    let response = reqwest::Client::builder()
        .http1_only()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(network)?
        .get(format!("https://{host_path}"))
        .headers(request.into_parts().0.headers)
        .send()
        .await
        .map_err(network)?;
    let headers = response.headers();
    if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS
        || !headers
            .get(UPGRADE)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"websocket"))
        || !headers
            .get(CONNECTION)
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"upgrade"))
        || !headers
            .get(SEC_WEBSOCKET_ACCEPT)
            .is_some_and(|v| v == &accept)
    {
        return Err(format!("OKX WebSocket 握手失败（{}）", response.status()));
    }
    let io = response.upgrade().await.map_err(network)?;
    Ok(WebSocketStream::from_raw_socket(io, Role::Client, None).await)
}

#[derive(Deserialize)]
struct Response<T> {
    code: String,
    msg: String,
    data: Vec<T>,
}

impl<T> Response<T> {
    fn into_data(self) -> Result<Vec<T>, String> {
        if self.code != "0" {
            return Err(format!("OKX 请求失败（{}）：{}", self.code, self.msg));
        }
        Ok(self.data)
    }
}

pub(crate) async fn get<T: DeserializeOwned>(
    client: &reqwest::Client,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Vec<T>, String> {
    let network = |error| format!("无法读取 OKX 行情：{error}");
    client
        .get(format!("{REST}{path}"))
        .query(query)
        .send()
        .await
        .map_err(network)?
        .error_for_status()
        .map_err(network)?
        .json::<Response<T>>()
        .await
        .map_err(network)?
        .into_data()
}

pub(crate) async fn server_time(client: &reqwest::Client) -> Result<u64, String> {
    #[derive(Deserialize)]
    struct Clock {
        ts: String,
    }
    get::<Clock>(client, "/public/time", &[])
        .await?
        .first()
        .and_then(|clock| clock.ts.parse().ok())
        .ok_or_else(|| "OKX 交易所时间无效".into())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Instrument {
    inst_type: String,
    inst_id: String,
    state: String,
    base_ccy: String,
    quote_ccy: String,
}

impl Instrument {
    fn into_pair(self) -> Option<Pair> {
        (self.inst_type == "SPOT"
            && self.state == "live"
            && self.quote_ccy == "USDT"
            && !self.base_ccy.is_empty()
            && self.inst_id == format!("{}-USDT", self.base_ccy))
        .then_some(Pair {
            exchange: Exchange::Okx,
            symbol: self.inst_id,
            base: self.base_ccy,
            quote: self.quote_ccy,
        })
    }
}

pub(crate) async fn catalog(client: &reqwest::Client) -> Result<Vec<Pair>, String> {
    let instruments =
        get::<Instrument>(client, "/public/instruments", &[("instType", "SPOT")]).await?;
    let pairs: Vec<_> = instruments
        .into_iter()
        .filter_map(Instrument::into_pair)
        .collect();
    if pairs.is_empty() {
        return Err("OKX 暂无可用的 USDT 现货交易对，请重试".into());
    }
    Ok(pairs)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ticker {
    inst_type: String,
    inst_id: String,
    last: String,
    #[serde(default)]
    open24h: String,
    ts: String,
}

impl Ticker {
    fn into_quote(self) -> Option<Quote> {
        if self.inst_type != "SPOT" || !self.inst_id.ends_with("-USDT") {
            return None;
        }
        Quote::from_prices(
            self.inst_id,
            &self.last,
            &self.open24h,
            self.ts.parse().ok()?,
        )
    }
}

pub(crate) async fn snapshots(
    client: &reqwest::Client,
    symbols: &[String],
    deliver: &(impl Fn(Quote) + Sync),
) -> Result<(), String> {
    let tickers = if let [symbol] = symbols {
        get::<Ticker>(client, "/market/ticker", &[("instId", symbol)]).await?
    } else {
        get::<Ticker>(client, "/market/tickers", &[("instType", "SPOT")]).await?
    };
    let mut received = false;
    for ticker in tickers {
        if symbols.binary_search(&ticker.inst_id).is_ok() {
            if let Some(quote) = ticker.into_quote() {
                deliver(quote);
                received = true;
            }
        }
    }
    received
        .then_some(())
        .ok_or_else(|| "OKX 未返回自选行情".into())
}

// OKX 连接空闲 20 秒后主动发文本 ping，早于 30 秒断开期限。协议层 Ping 由 tungstenite 自动应答。
pub async fn next_text(socket: &mut Socket) -> Option<Utf8Bytes> {
    let mut waiting = false;
    loop {
        let idle = Duration::from_secs(if waiting { 8 } else { 20 });
        let message = match timeout(idle, socket.next()).await {
            Ok(Some(Ok(message))) => message,
            Err(_) if !waiting => {
                timeout(Duration::from_secs(5), socket.send(Message::text("ping")))
                    .await
                    .ok()?
                    .ok()?;
                waiting = true;
                continue;
            }
            _ => return None,
        };
        waiting = false;
        match message {
            Message::Text(text) if text == "pong" => continue,
            Message::Text(text) => {
                if text.contains("\"event\"") {
                    let event = serde_json::from_str::<serde_json::Value>(&text).ok()?;
                    if event["event"] == "error" || event["event"] == "notice" {
                        return None;
                    }
                    continue;
                }
                return Some(text);
            }
            Message::Ping(_) => socket.flush().await.ok()?,
            Message::Close(_) => return None,
            _ => {}
        }
    }
}

#[derive(Deserialize)]
struct Frame<T> {
    arg: Channel,
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Channel {
    channel: String,
    inst_id: String,
}

fn decode_stream(frame: &str) -> Option<Quote> {
    let frame: Frame<Ticker> = serde_json::from_str(frame).ok()?;
    if frame.arg.channel != "tickers" {
        return None;
    }
    frame
        .data
        .into_iter()
        .find(|t| t.inst_id == frame.arg.inst_id)?
        .into_quote()
}

pub(crate) async fn stream(
    socket: &mut Socket,
    symbols: &[String],
    mut deliver: impl FnMut(Quote) + Send,
) {
    let args: Vec<_> = symbols
        .iter()
        .map(|s| json!({"channel":"tickers","instId":s}))
        .collect();
    let request = json!({"op":"subscribe", "args": args});
    if socket
        .send(Message::text(request.to_string()))
        .await
        .is_err()
    {
        return;
    }
    while let Ok(Some(text)) = timeout(Duration::from_secs(45), next_text(socket)).await {
        if let Some(quote) =
            decode_stream(&text).filter(|q| symbols.binary_search(&q.symbol).is_ok())
        {
            deliver(quote);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market::now_ms;
    use rust_decimal::Decimal;
    use std::sync::Mutex;

    #[test]
    fn only_live_spot_usdt_instruments_are_searchable() {
        let instrument = json!({"instType":"SPOT","instId":"BTC-USDT","state":"live","baseCcy":"BTC","quoteCcy":"USDT"});
        let pair = |data| {
            serde_json::from_value::<Instrument>(data)
                .unwrap()
                .into_pair()
        };
        let btc = pair(instrument.clone()).unwrap();
        assert_eq!(btc.exchange, Exchange::Okx);
        assert_eq!(btc.symbol, "BTC-USDT");
        for (key, invalid) in [
            ("instType", "SWAP"),
            ("state", "suspend"),
            ("quoteCcy", "USD"),
            ("instId", "BTCUSDT"),
        ] {
            let mut row = instrument.clone();
            row[key] = json!(invalid);
            assert!(pair(row).is_none());
        }
        let failure: Response<Instrument> =
            serde_json::from_value(json!({"code":"50011","msg":"rate limit","data":[]})).unwrap();
        assert!(failure.into_data().unwrap_err().contains("50011"));
    }

    #[test]
    fn tickers_use_rolling_open_and_reject_foreign_channels_or_invalid_prices() {
        let ticker = json!({"instId":"BTC-USDT","instType":"SPOT","last":"97.5","open24h":"100","sodUtc0":"120","ts":"1250"});
        let quote = serde_json::from_value::<Ticker>(ticker.clone())
            .unwrap()
            .into_quote()
            .unwrap();
        let mut frame = json!({"arg":{"channel":"tickers","instId":"BTC-USDT"},"data":[ticker]});
        assert_eq!(decode_stream(&frame.to_string()), Some(quote.clone()));
        assert_eq!(quote.change, Some(Decimal::new(-25, 1)));
        assert_eq!(quote.time_ms, 1250);
        frame["data"][0]["open24h"] = json!("0");
        assert_eq!(decode_stream(&frame.to_string()).unwrap().change, None);
        for (key, bad) in [
            ("instId", "ETH-USDT"),
            ("instType", "SWAP"),
            ("last", "0"),
            ("ts", "invalid"),
        ] {
            let mut invalid = frame.clone();
            invalid["data"][0][key] = json!(bad);
            assert!(decode_stream(&invalid.to_string()).is_none());
        }
        frame["arg"]["channel"] = json!("trades");
        assert!(decode_stream(&frame.to_string()).is_none());
    }

    #[tokio::test]
    #[ignore = "OKX public REST and WebSocket"]
    async fn live_okx_catalog_snapshot_and_subscription() {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap();
        let pairs = catalog(&client).await.unwrap();
        let symbols = ["BTC-USDT".to_string(), "ETH-USDT".to_string()];
        for symbol in &symbols {
            assert!(pairs.iter().any(|p| p.symbol == *symbol));
        }
        for selected in [&symbols[..1], &symbols[..]] {
            let quotes = Mutex::new(Vec::new());
            snapshots(&client, selected, &|q| quotes.lock().unwrap().push(q))
                .await
                .unwrap();
            let quotes = quotes.into_inner().unwrap();
            assert_eq!(quotes.len(), selected.len());
            assert!(quotes
                .iter()
                .all(|q| selected.contains(&q.symbol) && q.fresh_at(now_ms())));
        }
        timeout(Duration::from_secs(25), async {
            let mut socket = connect(PUBLIC_WS).await.unwrap();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Quote>();
            tokio::select! {
                _ = stream(&mut socket, &symbols, |q| tx.send(q).unwrap()) => panic!("OKX 提前断流"),
                _ = async {
                    let mut received = std::collections::HashSet::new();
                    while received.len() < symbols.len() {
                        let q = rx.recv().await.unwrap();
                        assert!(q.fresh_at(now_ms()));
                        assert!(symbols.contains(&q.symbol));
                        received.insert(q.symbol);
                    }
                } => {}
            }
        }).await.unwrap();
    }
}
