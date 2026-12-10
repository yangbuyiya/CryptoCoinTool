use crate::store::{Exchange, Pair};
use futures_util::{SinkExt, StreamExt};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{watch, OnceCell},
    time::{sleep, timeout},
};
use tokio_tungstenite::tungstenite::Message;

const REST: &str = "https://data-api.binance.vision/api/v3";
const STREAM: &str = "wss://data-stream.binance.vision/stream?streams=";
const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);
pub const MAX_QUOTE_AGE_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Connection {
    Connecting,
    Live,
    Snapshot,
    Offline,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub symbol: String,
    pub price: Decimal,
    pub change: Option<Decimal>,
    pub time_ms: u64,
}

impl Quote {
    pub fn fresh_at(&self, now: u64) -> bool {
        self.time_ms <= now.saturating_add(10_000)
            && now.saturating_sub(self.time_ms) <= MAX_QUOTE_AGE_MS
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Default)]
struct Subscription {
    revision: u64,
    symbols: Vec<String>,
}

pub struct Market {
    http: reqwest::Client,
    catalog: OnceCell<Vec<Pair>>,
    subscriptions: watch::Sender<Subscription>,
    connection: Mutex<Connection>,
    quotes: Mutex<HashMap<String, Quote>>,
    demo: bool,
}

impl Market {
    pub fn new(demo: bool) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .build()?,
            catalog: OnceCell::new(),
            subscriptions: watch::Sender::new(Subscription::default()),
            connection: Mutex::new(Connection::Connecting),
            quotes: Mutex::new(HashMap::new()),
            demo,
        })
    }

    pub async fn hourly_history(
        &self,
        symbol: &str,
        after_close_ms: Option<u64>,
    ) -> Result<crate::candles::HourlyHistory, String> {
        if !self
            .subscriptions
            .borrow()
            .symbols
            .iter()
            .any(|s| s == symbol)
        {
            return Err("请先将交易对加入自选".into());
        }
        crate::candles::fetch(&self.http, REST, symbol, after_close_ms).await
    }

    pub fn is_demo(&self) -> bool {
        self.demo
    }

    pub fn connection(&self) -> Connection {
        *self.connection.lock().unwrap()
    }

    pub async fn catalog(&self) -> Result<&[Pair], String> {
        if self.demo {
            return Ok(self
                .catalog
                .get_or_init(|| async { crate::watchlist::demo_catalog() })
                .await);
        }
        let pairs = self
            .catalog
            .get_or_try_init(|| async {
                let response = self
                    .http
                    .get(format!("{REST}/exchangeInfo"))
                    .query(&[("symbolStatus", "TRADING"), ("showPermissionSets", "false")])
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<Catalog>()
                    .await?;
                Ok::<_, reqwest::Error>(
                    response
                        .symbols
                        .into_iter()
                        .filter(|ticker| {
                            ticker.status == "TRADING"
                                && ticker.is_spot_trading_allowed
                                && ticker.quote_asset == "USDT"
                        })
                        .map(|ticker| Pair {
                            exchange: Exchange::Binance,
                            symbol: ticker.symbol,
                            base: ticker.base_asset,
                            quote: ticker.quote_asset,
                        })
                        .collect(),
                )
            })
            .await
            .map_err(|error| format!("无法读取 Binance 现货目录：{error}"))?;
        Ok(pairs)
    }

    pub fn set_pairs(&self, pairs: &[Pair]) {
        let mut symbols: Vec<_> = pairs.iter().map(|pair| pair.symbol.clone()).collect();
        symbols.sort_unstable();
        let mut quotes = self.quotes.lock().unwrap();
        self.subscriptions.send_if_modified(|current| {
            if current.symbols == symbols {
                return false;
            }
            quotes.retain(|symbol, _| symbols.binary_search(symbol).is_ok());
            current.revision += 1;
            current.symbols = symbols;
            true
        });
    }

    pub fn retry(&self) {
        self.subscriptions.send_if_modified(|current| {
            if current.symbols.is_empty() {
                return false;
            }
            current.revision += 1;
            true
        });
    }

    pub fn quotes(&self) -> HashMap<String, Quote> {
        self.quotes.lock().unwrap().clone()
    }

    pub fn quote(&self, symbol: &str) -> Option<Quote> {
        self.quotes.lock().unwrap().get(symbol).cloned()
    }

    pub fn demo_update(
        &self,
        symbol: &str,
        price: Decimal,
        change: Option<Decimal>,
        stale: bool,
    ) -> Result<(Quote, bool), String> {
        if !self.demo {
            return Err("行情模拟只在测试模式中可用".into());
        }
        let mut quotes = self.quotes.lock().unwrap();
        if self
            .subscriptions
            .borrow()
            .symbols
            .binary_search_by(|item| item.as_str().cmp(symbol))
            .is_err()
        {
            return Err("请先将交易对加入自选".into());
        }
        let now = now_ms();
        let time_ms = if stale {
            now.saturating_sub(MAX_QUOTE_AGE_MS + 1)
        } else {
            now
        };
        let quote = Quote {
            symbol: symbol.into(),
            price,
            change,
            time_ms,
        };
        let previous = quotes.insert(symbol.into(), quote.clone());
        *self.connection.lock().unwrap() = if stale {
            Connection::Offline
        } else {
            Connection::Live
        };
        Ok((quote, previous.is_some_and(|old| !old.fresh_at(now))))
    }

    fn accept(&self, revision: u64, quote: Quote) -> Option<bool> {
        let mut quotes = self.quotes.lock().unwrap();
        let subscribed = self.subscriptions.borrow();
        let now = now_ms();
        if revision != subscribed.revision
            || subscribed.symbols.binary_search(&quote.symbol).is_err()
            || !quote.fresh_at(now)
        {
            return None;
        }
        if quotes
            .get(&quote.symbol)
            .is_some_and(|previous| previous.time_ms >= quote.time_ms)
        {
            return None;
        }
        let previous = quotes.insert(quote.symbol.clone(), quote);
        Some(previous.is_some_and(|old| !old.fresh_at(now)))
    }

    pub async fn run(&self, on_quote: impl Fn(&Quote, bool) + Send + Sync) {
        if self.demo {
            return;
        }
        let mut subscriptions = self.subscriptions.subscribe();
        loop {
            let active = subscriptions.borrow_and_update().clone();
            *self.connection.lock().unwrap() = Connection::Connecting;
            if active.symbols.is_empty() {
                if subscriptions.changed().await.is_err() {
                    return;
                }
                continue;
            }
            let deliver = |quote: Quote| {
                if let Some(recovered) = self.accept(active.revision, quote.clone()) {
                    on_quote(&quote, recovered);
                }
            };
            tokio::select! {
                biased;
                result = subscriptions.changed() => if result.is_err() { return; },
                _ = self.watch_symbols(STREAM, &active.symbols, &deliver) => {},
            }
        }
    }

    async fn watch_symbols(
        &self,
        stream_url: &str,
        symbols: &[String],
        deliver: &(impl Fn(Quote) + Sync),
    ) {
        let streaming = AtomicBool::new(false);
        let stream_loop = async {
            let streams = symbols
                .iter()
                .map(|s| format!("{}@miniTicker", s.to_ascii_lowercase()))
                .collect::<Vec<_>>()
                .join("/");
            let mut failures = 0;
            loop {
                if let Ok(Ok((mut socket, _))) = timeout(
                    Duration::from_secs(10),
                    tokio_tungstenite::connect_async(format!("{stream_url}{streams}")),
                )
                .await
                {
                    while let Ok(Some(Ok(message))) =
                        timeout(Duration::from_secs(45), socket.next()).await
                    {
                        match message {
                            Message::Text(frame) => {
                                if let Some(quote) = decode_stream(&frame) {
                                    streaming.store(true, Ordering::Relaxed);
                                    *self.connection.lock().unwrap() = Connection::Live;
                                    failures = 0;
                                    deliver(quote);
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
                if streaming.swap(false, Ordering::Relaxed) {
                    *self.connection.lock().unwrap() = Connection::Offline;
                }
                sleep(backoff(failures)).await;
                failures = failures.saturating_add(1);
            }
        };
        let snapshot_loop = async {
            let mut first = true;
            let mut failures = 0;
            loop {
                if first || !streaming.load(Ordering::Relaxed) {
                    first = false;
                    let fetched = self.fetch_snapshots(symbols, deliver).await;
                    if !streaming.load(Ordering::Relaxed) {
                        *self.connection.lock().unwrap() = if fetched.is_ok() {
                            Connection::Snapshot
                        } else {
                            Connection::Offline
                        };
                    }
                    if fetched.is_err() {
                        let delay = SNAPSHOT_INTERVAL.max(backoff(failures));
                        failures = failures.saturating_add(1);
                        sleep(delay).await;
                        continue;
                    }
                    failures = 0;
                }
                sleep(SNAPSHOT_INTERVAL).await;
            }
        };
        tokio::join!(stream_loop, snapshot_loop);
    }

    async fn fetch_snapshots(
        &self,
        symbols: &[String],
        deliver: &(impl Fn(Quote) + Sync),
    ) -> Result<(), reqwest::Error> {
        for chunk in symbols.chunks(50) {
            let symbols = serde_json::to_string(chunk).expect("strings serialize");
            let response = self
                .http
                .get(format!("{REST}/ticker/24hr"))
                .query(&[("symbols", symbols.as_str()), ("type", "MINI")])
                .send()
                .await?
                .error_for_status()?
                .json::<Vec<Ticker>>()
                .await?;
            for quote in response.into_iter().filter_map(Ticker::into_quote) {
                deliver(quote);
            }
        }
        Ok(())
    }
}

fn backoff(failures: u32) -> Duration {
    Duration::from_secs((2 << failures.min(4)).min(30))
}

#[derive(Deserialize)]
struct Catalog {
    symbols: Vec<CatalogPair>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogPair {
    symbol: String,
    status: String,
    base_asset: String,
    quote_asset: String,
    is_spot_trading_allowed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ticker {
    #[serde(alias = "s")]
    symbol: String,
    #[serde(alias = "c")]
    last_price: String,
    #[serde(alias = "o")]
    open_price: String,
    #[serde(alias = "E")]
    close_time: u64,
}

impl Ticker {
    fn into_quote(self) -> Option<Quote> {
        let price = Decimal::from_str_exact(&self.last_price).ok()?;
        if price <= Decimal::ZERO {
            return None;
        }
        let change = Decimal::from_str_exact(&self.open_price)
            .ok()
            .filter(|open| *open > Decimal::ZERO)
            .and_then(|open| {
                price
                    .checked_sub(open)?
                    .checked_div(open)?
                    .checked_mul(Decimal::new(100, 0))
            });
        Some(Quote {
            symbol: self.symbol,
            price,
            change,
            time_ms: self.close_time,
        })
    }
}

#[derive(Deserialize)]
struct CombinedFrame {
    data: Ticker,
}

fn decode_stream(frame: &str) -> Option<Quote> {
    serde_json::from_str::<CombinedFrame>(frame)
        .ok()?
        .data
        .into_quote()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rest_and_websocket_frames_have_matching_prices_and_change() {
        let stream = decode_stream(r#"{"stream":"shibusdt@miniTicker","data":{"s":"SHIBUSDT","E":500,"c":"0.0000123","o":"0.0000120"}}"#).unwrap();
        let snapshot = serde_json::from_str::<Ticker>(r#"{"symbol":"SHIBUSDT","closeTime":500,"lastPrice":"0.0000123","openPrice":"0.0000120"}"#).unwrap().into_quote().unwrap();
        assert_eq!(stream, snapshot);
        assert_eq!(stream.change, Some(Decimal::new(25, 1)));
    }

    #[test]
    fn changing_subscription_rejects_older_generation_and_out_of_order_quotes() {
        let market = Market::new(true).unwrap();
        let pairs = crate::watchlist::demo_catalog();
        market.set_pairs(&pairs[..1]);
        let quote = Quote {
            symbol: "BTCUSDT".into(),
            price: Decimal::ONE,
            change: None,
            time_ms: now_ms(),
        };
        assert_eq!(market.accept(1, quote.clone()), Some(false));
        assert!(market.accept(1, quote.clone()).is_none());
        market.set_pairs(&[]);
        market.set_pairs(&pairs[..1]);
        assert!(market.accept(1, quote.clone()).is_none());
        assert_eq!(market.accept(3, quote), Some(false));
    }

    #[test]
    fn rows_keep_each_exchange_timestamp_across_out_of_order_and_recovery() {
        let market = Market::new(true).unwrap();
        let pairs = &crate::watchlist::demo_catalog()[..2];
        market.set_pairs(pairs);
        let now = now_ms();
        let tick = |symbol: &str, value, at| Quote {
            symbol: symbol.into(),
            price: Decimal::new(value, 0),
            change: None,
            time_ms: at,
        };
        market.accept(1, tick("BTCUSDT", 90, now - 40_000)).unwrap();
        market
            .accept(1, tick("BTCUSDT", 100, now - 30_000))
            .unwrap();
        assert_eq!(market.accept(1, tick("BTCUSDT", 42, now - 35_000)), None);
        market.accept(1, tick("ETHUSDT", 50, now)).unwrap();
        let at = now + 31_000;
        let rows = crate::quotes::rows(pairs, &market.quotes(), at, Connection::Offline);
        assert!(rows[0].stale && !rows[1].stale);
        assert_eq!(rows[0].time_ms, Some(now - 30_000));
        assert_eq!(rows[0].price.as_deref(), Some("100.00"));
        market.accept(1, tick("BTCUSDT", 101, now)).unwrap();
        let rows = crate::quotes::rows(pairs, &market.quotes(), at, Connection::Snapshot);
        assert!(!rows[0].stale);
        assert_eq!(rows[0].time_ms, Some(now));
        assert_eq!(rows[0].connection, Connection::Snapshot);
    }

    #[test]
    fn retries_with_a_bounded_backoff() {
        assert_eq!(backoff(0).as_secs(), 2);
        assert_eq!(backoff(2).as_secs(), 8);
        assert_eq!(backoff(u32::MAX).as_secs(), 30);
    }

    #[tokio::test]
    #[ignore = "validates the public Binance network endpoints"]
    async fn live_catalog_snapshot_and_subscription() {
        let market = Market::new(false).unwrap();
        let selected = market
            .catalog()
            .await
            .unwrap()
            .iter()
            .find(|pair| pair.symbol == "BTCUSDT")
            .unwrap()
            .clone();
        let index = Mutex::new(Vec::new());
        market
            .fetch_snapshots(&["BTCUSDT".into()], &|q| index.lock().unwrap().push(q))
            .await
            .unwrap();
        assert_eq!(index.lock().unwrap()[0].symbol, "BTCUSDT");
        let (mut socket, _) = timeout(
            Duration::from_secs(15),
            tokio_tungstenite::connect_async(format!("{STREAM}btcusdt@miniTicker")),
        )
        .await
        .unwrap()
        .unwrap();
        let streamed = timeout(Duration::from_secs(10), async {
            while let Some(message) = socket.next().await {
                if let Ok(Message::Text(frame)) = message {
                    if let Some(quote) = decode_stream(&frame) {
                        return quote;
                    }
                }
            }
            panic!("stream closed before a quote");
        })
        .await
        .unwrap();
        assert!(streamed.fresh_at(now_ms()));
        assert_eq!(streamed.symbol, selected.symbol);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let disconnected = format!("ws://{}/", listener.local_addr().unwrap());
        let reject_stream = tokio::spawn(async move {
            while let Ok((connection, _)) = listener.accept().await {
                drop(connection);
            }
        });
        let (quotes, mut received) = tokio::sync::mpsc::unbounded_channel();
        let observe = |q| {
            let _ = quotes.send(q);
        };
        let symbols = [selected.symbol];
        let worker = market.watch_symbols(&disconnected, &symbols, &observe);
        tokio::select! {
            _ = worker => panic!("feed stopped unexpectedly"),
            result = timeout(Duration::from_secs(25), async {
                for _ in 0..2 {
                    let quote = received.recv().await.unwrap();
                    assert_eq!(quote.symbol, symbols[0]);
                }
            }) => result.unwrap(),
        }
        reject_stream.abort();
    }
}
