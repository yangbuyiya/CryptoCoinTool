use crate::chart_data::{self, ChartHistory, MarketKey};
use crate::interval::Interval;
use crate::okx;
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

mod perpetual;

const REST: &str = "https://data-api.binance.vision/api/v3";
const STREAM: &str = "wss://data-stream.binance.vision/stream?streams=";
const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(5);
pub const MAX_QUOTE_AGE_MS: u64 = 60_000;
/// 非默认展示模式的走势线缓存上限：每个币保留最近 48 个价格点。
pub const SPARK_POINTS: usize = 48;
#[cfg(debug_assertions)]
const HOUR_MS: u64 = 3_600_000;
#[cfg(debug_assertions)]
const DEMO_BARS: u64 = 800;
// 固定相对形态（源自 scripts/fixtures/trend-samples.mjs 的做空样本）：绝对漂移加固定摆动，
// 纪元锚定在首个调用时刻往前 980 小时——按上游引擎该相位起连续约 20 个收盘均为做空，
// 缩放到 100 附近，让演示趋势页在整个验收会话中给出稳定的做空方案。
#[cfg(debug_assertions)]
const DEMO_SCALE: f64 = 0.504_034;
#[cfg(debug_assertions)]
const DEMO_EPOCH_OFFSET: u64 = 980;

#[cfg(debug_assertions)]
fn demo_value(k: u64) -> f64 {
    let k = k as f64;
    (140.0 + k * 0.06 + 4.0 * ((k + 10.0) / 7.0).sin() + 1.5 * ((k + 10.0) / 17.0).cos())
        * DEMO_SCALE
}

#[cfg(debug_assertions)]
fn demo_history(
    symbol: &str,
    after: Option<u64>,
    now: u64,
    epoch: u64,
) -> crate::candles::HourlyHistory {
    use crate::candles::{Candle, HourlyHistory};
    let end = now / HOUR_MS * HOUR_MS;
    let start = after
        .filter(|at| *at <= end && *at % HOUR_MS == 0)
        .unwrap_or(0)
        .max(end.saturating_sub(HOUR_MS * DEMO_BARS));
    let candles = (start..end)
        .step_by(HOUR_MS as usize)
        .map(|at| {
            let k = (at - epoch) / HOUR_MS;
            let scale = if matches!(symbol, "SHIBUSDT" | "SHIB-USDT") {
                1e-7
            } else {
                1.
            };
            let open = demo_value(k - 1) * scale;
            let close = demo_value(k) * scale;
            Candle {
                time: at / 1000,
                open,
                close,
                high: open.max(close) + 0.7 * DEMO_SCALE * scale,
                low: open.min(close) - 0.6 * DEMO_SCALE * scale,
                volume: (20 + k % 13) as f64,
            }
        })
        .collect();
    HourlyHistory {
        symbol: symbol.into(),
        server_time_ms: now,
        closed_at_ms: end,
        candles,
        gap_before_ms: None,
    }
}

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
    pairs: Vec<Pair>,
}

// 每个交易所单独缓存目录、管理连接及订阅版本，修改一侧不会中断另一侧。
struct Feed {
    catalog: OnceCell<Vec<Pair>>,
    subscriptions: watch::Sender<Subscription>,
    connection: Mutex<Connection>,
}

impl Feed {
    fn new() -> Self {
        Self {
            catalog: OnceCell::new(),
            subscriptions: watch::Sender::new(Subscription::default()),
            connection: Mutex::new(Connection::Connecting),
        }
    }
}

pub struct Market {
    http: reqwest::Client,
    chart_catalog: chart_data::Catalog,
    binance: Feed,
    okx: Feed,
    quotes: Mutex<HashMap<String, Quote>>,
    perpetuals: watch::Sender<Subscription>,
    perpetual_quotes: Mutex<HashMap<String, Quote>>,
    sparks: Mutex<HashMap<String, Vec<f64>>>,
    demo: bool,
    #[cfg(debug_assertions)]
    trend_outage: AtomicBool,
    #[cfg(debug_assertions)]
    trend_epoch: std::sync::OnceLock<u64>,
    #[cfg(debug_assertions)]
    trend_clock_offset: std::sync::atomic::AtomicI64,
}

impl Market {
    pub fn new(demo: bool) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .build()?,
            chart_catalog: Default::default(),
            binance: Feed::new(),
            okx: Feed::new(),
            quotes: Mutex::new(HashMap::new()),
            perpetuals: watch::Sender::new(Subscription::default()),
            perpetual_quotes: Mutex::new(HashMap::new()),
            sparks: Mutex::new(HashMap::new()),
            demo,
            #[cfg(debug_assertions)]
            trend_outage: AtomicBool::new(false),
            #[cfg(debug_assertions)]
            trend_epoch: std::sync::OnceLock::new(),
            #[cfg(debug_assertions)]
            trend_clock_offset: Default::default(),
        })
    }

    fn feed(&self, exchange: Exchange) -> &Feed {
        match exchange {
            Exchange::Binance => &self.binance,
            Exchange::Okx => &self.okx,
        }
    }

    pub async fn hourly_history(
        &self,
        symbol: &str,
        after_close_ms: Option<u64>,
    ) -> Result<crate::candles::HourlyHistory, String> {
        self.history(symbol, after_close_ms, Interval::Hour, None)
            .await
    }

    pub fn chart_key<'a>(&self, owner: &str, symbol: &'a str) -> Result<MarketKey<'a>, String> {
        let watch = self
            .feed(Exchange::for_symbol(owner))
            .subscriptions
            .borrow();
        let pair = watch
            .pairs
            .iter()
            .find(|p| p.symbol == owner)
            .ok_or("请先将交易对加入自选")?;
        MarketKey::for_pair(pair, symbol)
    }

    pub async fn verify_chart(&self, key: MarketKey<'_>) -> Result<(), String> {
        self.chart_catalog
            .validate(&self.http, key, self.demo)
            .await
    }

    pub async fn chart_history(
        &self,
        owner: &str,
        symbol: &str,
        after: Option<u64>,
        interval: Interval,
        before: Option<u64>,
    ) -> Result<ChartHistory, String> {
        let key = self.chart_key(owner, symbol)?;
        if before.is_some() && after.is_some()
            || before
                .into_iter()
                .chain(after)
                .any(|t| !interval.valid_close(t))
        {
            return Err("历史游标无效".into());
        }
        if matches!(key, MarketKey::Spot(_, _)) {
            return self
                .history(owner, after, interval, before)
                .await
                .map(chart_data::with_volume);
        }
        self.verify_chart(key).await?;
        #[cfg(debug_assertions)]
        if self.demo {
            let mut batch =
                chart_data::with_volume(self.history(owner, after, interval, before).await?);
            let scale =
                key.demo_scale() / MarketKey::Spot(Exchange::for_symbol(owner), owner).demo_scale();
            for bar in &mut batch.candles {
                bar.open *= scale;
                bar.high *= scale;
                bar.low *= scale;
                bar.close *= scale;
                if key.mark() {
                    bar.volume = None;
                }
            }
            batch.symbol = symbol.into();
            return Ok(batch);
        }
        let id = key.instrument();
        let mut batch = if key.mark() {
            chart_data::fetch_mark(&self.http, id, after, interval, before).await?
        } else {
            chart_data::with_volume(
                crate::candles::fetch_okx(&self.http, id, after, interval, before).await?,
            )
        };
        self.chart_key(owner, symbol)?;
        batch.symbol = symbol.into();
        Ok(batch)
    }

    pub async fn history(
        &self,
        symbol: &str,
        after_close_ms: Option<u64>,
        interval: Interval,
        before_ms: Option<u64>,
    ) -> Result<crate::candles::HourlyHistory, String> {
        let exchange = Exchange::for_symbol(symbol);
        if !self
            .feed(exchange)
            .subscriptions
            .borrow()
            .symbols
            .iter()
            .any(|s| s == symbol)
        {
            return Err("请先将交易对加入自选".into());
        }
        #[cfg(debug_assertions)]
        if self.demo {
            if self.trend_outage.load(Ordering::Relaxed) {
                return Err("模拟小时 K 线断流".into());
            }
            let epoch = *self
                .trend_epoch
                .get_or_init(|| (now_ms() / HOUR_MS) * HOUR_MS - DEMO_EPOCH_OFFSET * HOUR_MS);
            let clock =
                now_ms().saturating_add_signed(self.trend_clock_offset.load(Ordering::Relaxed));
            if interval == Interval::Hour && before_ms.is_none() {
                return Ok(demo_history(symbol, after_close_ms, clock, epoch));
            }
            let end = interval.floor(clock).ok_or("模拟时间无效")?;
            let end = before_ms.unwrap_or(end);
            let mut batch = demo_history(symbol, None, clock, epoch);
            batch.closed_at_ms = end;
            for (index, bar) in batch.candles.iter_mut().rev().enumerate() {
                bar.time = interval.shift(end, -(index as i32) - 1).unwrap_or_default() / 1000;
            }
            batch.candles.retain(|bar| {
                bar.time * 1000 >= after_close_ms.unwrap_or(0).max(1_503_014_400_000)
            });
            return Ok(batch);
        }
        if exchange == Exchange::Okx {
            return crate::candles::fetch_okx(
                &self.http,
                symbol,
                after_close_ms,
                interval,
                before_ms,
            )
            .await;
        }
        crate::candles::fetch(
            &self.http,
            REST,
            symbol,
            after_close_ms,
            interval,
            before_ms,
        )
        .await
    }

    #[cfg(debug_assertions)]
    pub fn set_demo_trend_feed(&self, outage: bool, clock_ms: Option<u64>) -> Result<(), String> {
        if !self.demo {
            return Err("仅模拟行情支持调整测试数据源".into());
        }
        if let Some(clock) = clock_ms {
            let now = now_ms();
            if now.abs_diff(clock) > HOUR_MS * 48 {
                return Err("测试时钟需在当前时间前后两天内".into());
            }
            self.trend_clock_offset
                .store(clock as i64 - now as i64, Ordering::Relaxed);
        }
        self.trend_outage.store(outage, Ordering::Relaxed);
        Ok(())
    }

    pub fn is_demo(&self) -> bool {
        self.demo
    }

    #[cfg(debug_assertions)]
    pub fn demo_clock(&self) -> u64 {
        now_ms().saturating_add_signed(self.trend_clock_offset.load(Ordering::Relaxed))
    }

    pub fn connection(&self, exchange: Exchange) -> Connection {
        *self.feed(exchange).connection.lock().unwrap()
    }

    pub async fn catalog(&self, exchange: Exchange) -> Result<&[Pair], String> {
        let catalog = &self.feed(exchange).catalog;
        if self.demo {
            return Ok(catalog
                .get_or_init(|| async { crate::watchlist::demo_catalog_for(exchange) })
                .await);
        }
        if exchange == Exchange::Okx {
            return Ok(catalog.get_or_try_init(|| okx::catalog(&self.http)).await?);
        }
        let pairs = catalog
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
        let mut quotes = self.quotes.lock().unwrap();
        let mut sparks = self.sparks.lock().unwrap();
        for exchange in [Exchange::Binance, Exchange::Okx] {
            let mut symbols: Vec<_> = pairs
                .iter()
                .filter(|pair| pair.exchange == exchange)
                .map(|pair| pair.symbol.clone())
                .collect();
            symbols.sort_unstable();
            self.feed(exchange)
                .subscriptions
                .send_if_modified(|current| {
                    if current.symbols == symbols {
                        return false;
                    }
                    for removed in current
                        .symbols
                        .iter()
                        .filter(|s| symbols.binary_search(s).is_err())
                    {
                        quotes.remove(removed);
                        sparks.remove(removed);
                    }
                    current.revision += 1;
                    current.symbols = symbols;
                    current.pairs = pairs
                        .iter()
                        .filter(|pair| pair.exchange == exchange)
                        .cloned()
                        .collect();
                    true
                });
        }
    }

    pub fn retry(&self) {
        for subscriptions in [
            &self.binance.subscriptions,
            &self.okx.subscriptions,
            &self.perpetuals,
        ] {
            subscriptions.send_if_modified(|current| {
                if current.symbols.is_empty() {
                    return false;
                }
                current.revision += 1;
                true
            });
        }
    }

    pub fn quotes(&self) -> HashMap<String, Quote> {
        self.quotes.lock().unwrap().clone()
    }

    pub fn quote(&self, symbol: &str) -> Option<Quote> {
        if symbol.starts_with("okx:") {
            return self.perpetual_quotes.lock().unwrap().get(symbol).cloned();
        }
        self.quotes.lock().unwrap().get(symbol).cloned()
    }

    /// 非默认展示模式的走势线数据：该币最近最多 48 个价格点。
    pub fn spark(&self, symbol: &str) -> Option<Vec<f64>> {
        self.sparks.lock().unwrap().get(symbol).cloned()
    }

    /// 为走势线缓存追加一个价格点，超过上限时丢弃最旧的。
    fn record_spark(&self, symbol: &str, price: Decimal) {
        let Ok(value) = price.normalize().to_string().parse::<f64>() else {
            return;
        };
        if !value.is_finite() || value <= 0.0 {
            return;
        }
        let mut sparks = self.sparks.lock().unwrap();
        let series = sparks.entry(symbol.to_string()).or_default();
        if series.len() >= SPARK_POINTS {
            let overflow = series.len() + 1 - SPARK_POINTS;
            series.drain(..overflow);
        }
        series.push(value);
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
        if symbol.starts_with("okx:") {
            if okx::perpetual::parse_key(symbol).is_none() || price <= Decimal::ZERO {
                return Err("无效的 OKX 永续模拟行情".into());
            }
            let mut quotes = self.perpetual_quotes.lock().unwrap();
            let previous = quotes.insert(symbol.into(), quote.clone());
            return Ok((quote, previous.is_some_and(|old| !old.fresh_at(now))));
        }
        let mut quotes = self.quotes.lock().unwrap();
        let feed = self.feed(Exchange::for_symbol(symbol));
        if feed
            .subscriptions
            .borrow()
            .symbols
            .binary_search_by(|item| item.as_str().cmp(symbol))
            .is_err()
        {
            return Err("请先将交易对加入自选".into());
        }
        let previous = quotes.insert(symbol.into(), quote.clone());
        self.record_spark(symbol, price);
        *feed.connection.lock().unwrap() = if stale {
            Connection::Offline
        } else {
            Connection::Live
        };
        Ok((quote, previous.is_some_and(|old| !old.fresh_at(now))))
    }

    fn accept(&self, revision: u64, quote: Quote) -> Option<bool> {
        let mut quotes = self.quotes.lock().unwrap();
        let feed = self.feed(Exchange::for_symbol(&quote.symbol));
        let recovered =
            Self::accept_subscribed(&mut quotes, &feed.subscriptions, revision, &quote)?;
        self.record_spark(&quote.symbol, quote.price);
        Some(recovered)
    }

    fn accept_subscribed(
        quotes: &mut HashMap<String, Quote>,
        subscriptions: &watch::Sender<Subscription>,
        revision: u64,
        quote: &Quote,
    ) -> Option<bool> {
        let subscribed = subscriptions.borrow();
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
        let previous = quotes.insert(quote.symbol.clone(), quote.clone());
        Some(previous.is_some_and(|old| !old.fresh_at(now)))
    }

    pub async fn run(&self, on_quote: impl Fn(&Quote, bool) + Send + Sync) {
        if self.demo {
            return;
        }
        tokio::join!(
            self.run_feed(Exchange::Binance, STREAM, &on_quote),
            self.run_feed(Exchange::Okx, okx::PUBLIC_WS, &on_quote),
            self.run_perpetuals(&on_quote)
        );
    }

    async fn run_feed(
        &self,
        exchange: Exchange,
        stream_url: &str,
        on_quote: &(impl Fn(&Quote, bool) + Sync),
    ) {
        let feed = self.feed(exchange);
        let mut subscriptions = feed.subscriptions.subscribe();
        loop {
            let active = subscriptions.borrow_and_update().clone();
            *feed.connection.lock().unwrap() = Connection::Connecting;
            if active.symbols.is_empty() {
                if subscriptions.changed().await.is_err() {
                    return;
                }
                continue;
            }
            let deliver = |quote: Quote| {
                if Exchange::for_symbol(&quote.symbol) != exchange {
                    return;
                }
                if let Some(recovered) = self.accept(active.revision, quote.clone()) {
                    on_quote(&quote, recovered);
                }
            };
            tokio::select! {
                biased;
                result = subscriptions.changed() => if result.is_err() { return; },
                _ = self.watch_symbols(exchange, stream_url, &active.symbols, &deliver) => {},
            }
        }
    }

    async fn watch_symbols(
        &self,
        exchange: Exchange,
        stream_url: &str,
        symbols: &[String],
        deliver: &(impl Fn(Quote) + Sync),
    ) {
        let connection = &self.feed(exchange).connection;
        let streaming = AtomicBool::new(false);
        let stream_loop = async {
            let url = match exchange {
                Exchange::Binance => {
                    let streams = symbols
                        .iter()
                        .map(|s| format!("{}@miniTicker", s.to_ascii_lowercase()))
                        .collect::<Vec<_>>()
                        .join("/");
                    format!("{stream_url}{streams}")
                }
                Exchange::Okx => stream_url.to_owned(),
            };
            let mut failures = 0;
            loop {
                let live = |quote: Quote| {
                    streaming.store(true, Ordering::Relaxed);
                    *connection.lock().unwrap() = Connection::Live;
                    failures = 0;
                    deliver(quote);
                };
                match exchange {
                    Exchange::Binance => binance_stream(&url, live).await,
                    Exchange::Okx => {
                        if let Ok(mut socket) = okx::connect(&url).await {
                            okx::stream(&mut socket, symbols, live).await;
                        }
                    }
                }
                if streaming.swap(false, Ordering::Relaxed) {
                    *connection.lock().unwrap() = Connection::Offline;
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
                    let fetched = match exchange {
                        Exchange::Binance => self.fetch_snapshots(symbols, deliver).await.is_ok(),
                        Exchange::Okx => okx::snapshots(&self.http, symbols, deliver).await.is_ok(),
                    };
                    if !streaming.load(Ordering::Relaxed) {
                        *connection.lock().unwrap() = if fetched {
                            Connection::Snapshot
                        } else {
                            Connection::Offline
                        };
                    }
                    if !fetched {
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
            let symbols = serde_json::to_string(chunk).expect("字符串序列化不会失败");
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

async fn binance_stream(url: &str, mut deliver: impl FnMut(Quote) + Send) {
    let Ok(Ok((mut socket, _))) = timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async(url),
    )
    .await
    else {
        return;
    };
    while let Ok(Some(Ok(message))) = timeout(Duration::from_secs(45), socket.next()).await {
        match message {
            Message::Text(frame) => {
                if let Some(quote) = decode_stream(&frame) {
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
        Quote::from_prices(
            self.symbol,
            &self.last_price,
            &self.open_price,
            self.close_time,
        )
    }
}

impl Quote {
    pub(crate) fn from_prices(
        symbol: String,
        last: &str,
        open: &str,
        time_ms: u64,
    ) -> Option<Self> {
        let price = Decimal::from_str_exact(last).ok()?;
        if price <= Decimal::ZERO {
            return None;
        }
        let change = Decimal::from_str_exact(open)
            .ok()
            .filter(|open| *open > Decimal::ZERO)
            .and_then(|open| {
                price
                    .checked_sub(open)?
                    .checked_div(open)?
                    .checked_mul(Decimal::new(100, 0))
            });
        Some(Quote {
            symbol,
            price,
            change,
            time_ms,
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

    #[cfg(debug_assertions)]
    #[test]
    fn demo_history_is_deterministic_incremental_and_contiguous() {
        let base = 500 * 24 * HOUR_MS;
        let epoch = base + 11 * HOUR_MS - DEMO_EPOCH_OFFSET * HOUR_MS;
        let now = base + 11 * HOUR_MS + 37 * 60_000;
        let end = base + 11 * HOUR_MS;
        let full = demo_history("ETHUSDT", None, now, epoch);
        assert_eq!(full.server_time_ms, now);
        assert_eq!(full.closed_at_ms, end);
        assert_eq!(full.candles.len(), DEMO_BARS as usize);
        let first = full.candles.first().unwrap();
        assert_eq!(first.time * 1000, end - HOUR_MS * DEMO_BARS);
        for window in full.candles.windows(2) {
            assert_eq!(window[1].time - window[0].time, HOUR_MS / 1000);
            assert_eq!(window[1].open, window[0].close);
        }
        let last = full.candles.last().unwrap();
        assert_eq!(last.time * 1000 + HOUR_MS, end);
        assert!(last.low > 0.0 && last.low <= last.open.min(last.close));
        assert!(last.high >= last.open.max(last.close));
        // 同一时刻重复读取结果一致；增量读取只返回新收盘，且与前一批收盘价衔接。
        let again = demo_history("ETHUSDT", None, now, epoch);
        assert_eq!(full.candles, again.candles);
        let next = demo_history("ETHUSDT", Some(end), base + 12 * HOUR_MS + 60_000, epoch);
        assert_eq!(next.closed_at_ms, base + 12 * HOUR_MS);
        assert_eq!(next.candles.len(), 1);
        assert_eq!(next.candles[0].open, last.close);
        // 无效或晚于当前收盘的增量参数与真实接口一样被忽略。
        let ignored = demo_history(
            "ETHUSDT",
            Some(end + 2 * HOUR_MS),
            base + 12 * HOUR_MS + 60_000,
            epoch,
        );
        assert_eq!(ignored.candles.len(), DEMO_BARS as usize);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn demo_trend_outage_fails_hourly_history_until_cleared() {
        let market = Market::new(true).unwrap();
        market.set_pairs(&crate::watchlist::demo_catalog()[..1]);
        let now = now_ms();
        let end = now / HOUR_MS * HOUR_MS;
        assert!(tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { market.hourly_history("BTCUSDT", None).await })
            .is_ok());
        market.set_demo_trend_feed(true, None).unwrap();
        assert_eq!(
            tokio::runtime::Runtime::new()
                .unwrap()
                .block_on(async { market.hourly_history("BTCUSDT", None).await })
                .unwrap_err(),
            "模拟小时 K 线断流"
        );
        market.set_demo_trend_feed(false, None).unwrap();
        let recovered = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(async { market.hourly_history("BTCUSDT", None).await })
            .unwrap();
        assert_eq!(recovered.closed_at_ms, end);
    }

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
        let rows = crate::quotes::rows(pairs, &market.quotes(), at, |_| Connection::Offline);
        assert!(rows[0].stale && !rows[1].stale);
        assert_eq!(rows[0].time_ms, Some(now - 30_000));
        assert_eq!(rows[0].price.as_deref(), Some("100.00"));
        market.accept(1, tick("BTCUSDT", 101, now)).unwrap();
        let rows = crate::quotes::rows(pairs, &market.quotes(), at, |_| Connection::Snapshot);
        assert!(!rows[0].stale);
        assert_eq!(rows[0].time_ms, Some(now));
        assert_eq!(rows[0].connection, Connection::Snapshot);
    }

    #[test]
    fn independent_subscriptions_do_not_reset_each_other() {
        use crate::watchlist::demo_catalog_for;
        let market = Market::new(true).unwrap();
        let pairs = [
            demo_catalog_for(Exchange::Binance)[0].clone(),
            demo_catalog_for(Exchange::Okx)[0].clone(),
        ];
        market.set_pairs(&pairs);
        market
            .demo_update("BTCUSDT", 150.into(), None, false)
            .unwrap();
        market
            .demo_update("BTC-USDT", 123.into(), None, true)
            .unwrap();
        let rows =
            crate::quotes::rows(&pairs, &market.quotes(), now_ms(), |e| market.connection(e));
        assert_eq!(rows[0].connection, Connection::Live);
        assert_eq!(rows[1].connection, Connection::Offline);
        assert!(!rows[0].stale && rows[1].stale);
        assert_eq!(market.spark("BTCUSDT").unwrap(), [150.0]);
        assert_eq!(market.spark("BTC-USDT").unwrap(), [123.0]);
        market.set_pairs(&pairs[1..]);
        assert!(market.quote("BTCUSDT").is_none());
        assert!(market.spark("BTCUSDT").is_none());
        let update = Quote {
            symbol: "BTC-USDT".into(),
            price: 120.into(),
            change: None,
            time_ms: now_ms(),
        };
        assert_eq!(market.accept(1, update), Some(true));
        assert_eq!(market.spark("BTC-USDT").unwrap(), [123.0, 120.0]);
        assert_eq!(market.binance.subscriptions.borrow().revision, 2);
        assert_eq!(market.okx.subscriptions.borrow().revision, 1);
    }

    #[test]
    fn retries_with_a_bounded_backoff() {
        assert_eq!(backoff(0).as_secs(), 2);
        assert_eq!(backoff(2).as_secs(), 8);
        assert_eq!(backoff(u32::MAX).as_secs(), 30);
    }

    #[test]
    fn spark_cache_keeps_only_the_most_recent_points() {
        let market = Market::new(true).unwrap();
        market.set_pairs(&crate::watchlist::demo_catalog()[..1]);
        let now = now_ms();
        for value in 1..=50_u32 {
            market
                .accept(
                    1,
                    Quote {
                        symbol: "BTCUSDT".into(),
                        price: Decimal::new(i64::from(value), 0),
                        change: None,
                        time_ms: now - 1000 + u64::from(value),
                    },
                )
                .unwrap();
        }
        let spark = market.spark("BTCUSDT").expect("已订阅的币应有缓存");
        assert_eq!(spark.len(), SPARK_POINTS);
        assert_eq!(spark.first(), Some(&3.0));
        assert_eq!(spark.last(), Some(&50.0));
        // 未订阅的币没有缓存；移出订阅后缓存一并清空。
        assert!(market.spark("ETHUSDT").is_none());
        market.set_pairs(&[]);
        assert!(market.spark("BTCUSDT").is_none());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn demo_updates_feed_the_spark_cache() {
        let market = Market::new(true).unwrap();
        market.set_pairs(&crate::watchlist::demo_catalog()[..1]);
        market
            .demo_update("BTCUSDT", Decimal::new(120, 0), None, false)
            .unwrap();
        market
            .demo_update("BTCUSDT", Decimal::new(121, 0), None, false)
            .unwrap();
        assert_eq!(
            market.spark("BTCUSDT").as_deref(),
            Some(&[120.0, 121.0][..])
        );
    }

    #[tokio::test]
    #[ignore = "validates the public Binance network endpoints"]
    async fn live_catalog_snapshot_and_subscription() {
        let market = Market::new(false).unwrap();
        let selected = market
            .catalog(Exchange::Binance)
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
            panic!("在收到行情前实时流就关闭了");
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
        let worker = market.watch_symbols(Exchange::Binance, &disconnected, &symbols, &observe);
        tokio::select! {
            _ = worker => panic!("行情订阅进程意外退出"),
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
