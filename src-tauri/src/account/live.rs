//! One cancellable subscription per visible view. Only whitelisted rows cross the
//! main window's IPC channel. No detached tasks keep private sockets alive.
use super::{
    book::Book,
    pricing::Pricing,
    wire::{self, Frame},
    Account, ApiError, Client, Page, STOPPED,
};
use futures_util::future::BoxFuture;
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashMap, future::pending, time::Duration};
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, sleep_until, Instant},
};

const FALLBACK: Duration = Duration::from_secs(5);
const HEARTBEAT: Duration = Duration::from_secs(8);
const MAX_MARK_AGE: Duration = Duration::from_secs(15);
const COALESCE: Duration = Duration::from_millis(40);

#[derive(Serialize)]
pub struct Update {
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rows: Option<Vec<Value>>,
    message: &'static str,
    pub(super) estimated: bool,
}
impl Update {
    fn status(state: &'static str, message: &'static str) -> Self {
        Self {
            state,
            rows: None,
            message,
            estimated: false,
        }
    }
    fn list(state: &'static str, rows: Vec<Value>) -> Self {
        Self {
            state,
            estimated: rows.iter().any(|r| r["estimated"] == true),
            rows: Some(rows),
            message: "",
        }
    }
}

type Result<T> = std::result::Result<T, ApiError>;
type Task<'a, T> = Option<BoxFuture<'a, T>>;

async fn poll<T>(task: &mut Task<'_, T>) -> T {
    match task {
        Some(f) => f.await,
        None => pending().await,
    }
}

struct Socket<'a> {
    driver: BoxFuture<'a, Result<()>>,
    frames: mpsc::Receiver<Frame>,
}
enum Source {
    Private(Page, bool),
    Marks(Vec<String>),
}
impl<'a> Socket<'a> {
    fn new(_account: &'a Account, client: &'a Client, source: Source, delay: Duration) -> Self {
        let (tx, frames) = mpsc::channel(128);
        let driver = Box::pin(async move {
            if !delay.is_zero() {
                sleep(delay).await;
            }
            #[cfg(any(test, debug_assertions))]
            if let Some(fixture) = &_account.demo {
                return fixture
                    .stream(
                        match source {
                            Source::Private(p, _) => Some(p),
                            _ => None,
                        },
                        tx,
                    )
                    .await;
            }
            match source {
                Source::Private(page, swap_only) => {
                    wire::private(client, page, swap_only, tx).await
                }
                Source::Marks(ids) => wire::marks(&client.credentials().site, &ids, tx).await,
            }
        });
        Self { driver, frames }
    }
    async fn next(&mut self) -> Result<Frame> {
        tokio::select! {
            biased;
            result = &mut self.driver => Err(result.err().unwrap_or(ApiError::Network)),
            item = self.frames.recv() => item.ok_or(ApiError::Network),
        }
    }
}

// Reconnect the public feed only if the set of held contracts changes.
// Loading contract units and sizes must never block fills or position updates.
#[derive(Default)]
struct Marks<'a> {
    ids: Vec<String>,
    socket: Option<Socket<'a>>,
    prices: HashMap<String, Value>,
    received: HashMap<String, Instant>,
    pricing: Pricing,
    prepare: Task<'a, Pricing>,
    last_attempt: Option<Instant>,
    failed: bool,
}
impl<'a> Marks<'a> {
    fn sync(&mut self, account: &'a Account, client: &'a Client, book: &Book) {
        let ids = book.instruments();
        if ids != self.ids {
            self.ids = ids;
            self.socket = (!self.ids.is_empty()).then(|| {
                Socket::new(
                    account,
                    client,
                    Source::Marks(self.ids.clone()),
                    Duration::ZERO,
                )
            });
            self.prices.clear();
            self.received.clear();
            self.failed = false;
            self.last_attempt = None;
            self.prepare = None;
        }
        if self.ids.is_empty()
            || self.prepare.is_some()
            || self
                .last_attempt
                .is_some_and(|t| t.elapsed() < Duration::from_secs(20))
        {
            return;
        }
        let rows = book.positions();
        if self.pricing.needs_prepare(&rows) {
            self.last_attempt = Some(Instant::now());
            let mut pricing = self.pricing.clone();
            self.prepare = Some(Box::pin(async move {
                pricing.prepare(&client.credentials().site, &rows).await;
                pricing
            }));
        }
    }
    async fn changed(&mut self, account: &'a Account, client: &'a Client) {
        let Some(socket) = &mut self.socket else {
            return pending().await;
        };
        let frame = tokio::select! {
            pricing = poll(&mut self.prepare) => {
                self.prepare = None;
                self.pricing = pricing;
                return;
            }
            frame = socket.next() => frame,
        };
        match frame {
            Ok(Frame::Ready) => self.failed = false,
            Ok(Frame::Data { rows, .. }) => {
                let time = |v: &Value| {
                    v["ts"]
                        .as_str()
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0)
                };
                for row in rows {
                    let Some(id) = row["instId"].as_str() else {
                        continue;
                    };
                    if time(&row) == 0
                        || self.ids.binary_search_by(|s| s.as_str().cmp(id)).is_err()
                        || self.prices.get(id).is_some_and(|v| time(v) > time(&row))
                    {
                        continue;
                    }
                    self.received.insert(id.to_owned(), Instant::now());
                    self.prices.insert(id.to_owned(), row);
                }
            }
            Err(_) => {
                self.failed = true;
                self.prices.clear();
                self.received.clear();
                *socket = Socket::new(account, client, Source::Marks(self.ids.clone()), FALLBACK);
            }
        }
    }
    fn update(&mut self, book: &Book) -> Update {
        self.prices
            .retain(|id, _| self.received[id].elapsed() < MAX_MARK_AGE);
        if self.failed {
            let mut update = Update::list("fallback", book.official());
            update.message = "标记价重连中，显示交易所持仓盈亏";
            update
        } else {
            Update::list("live", book.rows(Some((&self.pricing, &self.prices))))
        }
    }
}

pub(super) async fn run(
    account: &Account,
    page: Page,
    mut stop: watch::Receiver<()>,
    refresh: watch::Receiver<()>,
    send: impl Fn(Update) -> bool + Sync,
) {
    let _request = tokio::select! {
        biased;
        _ = stop.changed() => return,
        request = account.requests.lock() => request,
    };
    stream(account, page, None, stop, refresh, send).await;
}

// 图表共享一次授权和取消信号。各类别独立校准和过期，不再抢占同一请求锁。
pub(super) async fn stream(
    account: &Account,
    page: Page,
    instrument: Option<&str>,
    mut stop: watch::Receiver<()>,
    mut refresh: watch::Receiver<()>,
    send: impl Fn(Update) -> bool + Sync,
) {
    let mut guard = stop.clone();
    let work = async {
        loop {
            let result = drive(account, page, instrument, &mut guard, &mut refresh, &send).await;
            let Err(message) = result else { return };
            if message == STOPPED {
                return;
            }
            if account.session.lock().unwrap().is_none() {
                send(Update::status("closed", message));
                return;
            }
            if !send(Update::status("stale", message)) {
                return;
            }
            tokio::select! {
                _ = sleep(FALLBACK) => (),
                _ = refresh.changed() => (),
            }
        }
    };
    tokio::select! {
        biased;
        _ = stop.changed() => (),
        _ = work => (),
    }
}

async fn drive(
    account: &Account,
    page: Page,
    instrument: Option<&str>,
    guard: &mut watch::Receiver<()>,
    refresh: &mut watch::Receiver<()>,
    send: &(impl Fn(Update) -> bool + Sync),
) -> super::Result<()> {
    let client = account.verified_client(guard).await?;
    let swap_only = instrument.is_some();
    let mut private = Socket::new(
        account,
        &client,
        Source::Private(page, swap_only),
        Duration::ZERO,
    );
    let mut marks = Marks::default();
    let mut retry = Duration::from_secs(1);
    let mut ready = false;
    let mut aligned = false;
    let mut book = Book::scoped(page, vec![], instrument).map_err(|e| e.message())?;
    let mut snapshot: Task<'_, Result<Book>> = None;
    let mut started = 0;
    let mut subscribed = false;
    let mut due = Instant::now();
    let mut dirty = false;
    let mut emitted = Instant::now();
    enum Event {
        Refresh,
        Verify,
        Request,
        Snapshot(Result<Book>),
        Account(Result<Frame>),
        Mark,
        Publish,
    }
    let interval = Duration::from_secs(if page == Page::Algos { 10 } else { 30 });
    let verify_at = || {
        account
            .session
            .lock()
            .unwrap()
            .as_ref()
            .map(|session| Instant::from_std(session.verified + super::VERIFY_AFTER))
            .unwrap_or_else(Instant::now)
    };
    let mut check = verify_at();
    loop {
        let publish = emitted + if dirty { COALESCE } else { HEARTBEAT };
        let event = tokio::select! {
            _ = refresh.changed() => Event::Refresh,
            _ = sleep_until(check), if snapshot.is_none() => Event::Verify,
            _ = sleep_until(due), if snapshot.is_none() => Event::Request,
            result = poll(&mut snapshot) => Event::Snapshot(result),
            result = private.next() => Event::Account(result),
            _ = marks.changed(account, &client), if aligned => Event::Mark,
            _ = sleep_until(publish), if aligned => Event::Publish,
        };
        let mut update = None;
        match event {
            Event::Refresh => due = Instant::now(),
            Event::Verify => {
                account.verified_client(guard).await?;
                check = verify_at();
            }
            Event::Request => {
                account.verified_client(guard).await?;
                check = verify_at();
                subscribed = ready;
                started = book.revision();
                let client = client.clone();
                snapshot = Some(Box::pin(async move {
                    Book::scoped(
                        page,
                        client.snapshot_for(page, swap_only).await?,
                        instrument,
                    )
                }));
            }
            Event::Snapshot(result) => {
                snapshot = None;
                match result {
                    Ok(rest) => {
                        book.reconcile(rest, started);
                        aligned = subscribed && ready;
                        if aligned {
                            marks.sync(account, &client, &book);
                            update = Some(marks.update(&book));
                            due = Instant::now() + interval;
                        } else {
                            let state = if retry.as_secs() > 1 {
                                "fallback"
                            } else {
                                "connecting"
                            };
                            update = Some(Update::list(state, book.official()));
                            due = if ready {
                                Instant::now()
                            } else {
                                Instant::now() + FALLBACK
                            };
                        }
                    }
                    Err(e) if e.invalidates() => return Err(account.handle_error(guard, e)),
                    Err(e) => {
                        aligned = false;
                        marks = Marks::default();
                        update = Some(Update::status("stale", e.message()));
                        due = Instant::now() + FALLBACK;
                    }
                }
            }
            Event::Account(Ok(Frame::Ready)) => {
                // Orders have no initial snapshot. Reconcile after all ACKs
                // to cover changes between the first REST request and login.
                ready = true;
                due = Instant::now();
            }
            Event::Account(Ok(Frame::Data { channel, rows })) => {
                if let Err(e) = book.update(&channel, rows) {
                    aligned = false;
                    subscribed = false;
                    marks = Marks::default();
                    update = Some(Update::status("stale", e.message()));
                    if snapshot.is_none() {
                        due = Instant::now();
                    }
                } else if aligned {
                    marks.sync(account, &client, &book);
                    dirty = true;
                }
            }
            Event::Account(Err(e)) if e.invalidates() => return Err(account.handle_error(guard, e)),
            Event::Account(Err(e)) => {
                if ready && aligned {
                    retry = Duration::from_secs(1);
                    due = Instant::now();
                }
                subscribed = false;
                ready = false;
                aligned = false;
                marks = Marks::default();
                update = Some(Update::status("fallback", "实时连接中断，暂用快照"));
                if e == ApiError::Time {
                    let _ = client.sync_clock().await;
                }
                private = Socket::new(account, &client, Source::Private(page, swap_only), retry);
                retry = (retry * 2).min(Duration::from_secs(30));
            }
            Event::Mark => dirty = true,
            Event::Publish => {
                let expired = marks
                    .prices
                    .keys()
                    .any(|id| marks.received[id].elapsed() >= MAX_MARK_AGE);
                update = Some(if dirty || marks.failed || expired {
                    marks.update(&book)
                } else {
                    Update::status("live", "")
                });
            }
        }
        if let Some(value) = update {
            super::current(guard)?;
            if !send(value) {
                return Ok(());
            }
            dirty = false;
            emitted = Instant::now();
        }
    }
}
