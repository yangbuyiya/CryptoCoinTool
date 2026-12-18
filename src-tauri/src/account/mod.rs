//! Private account data travels only in replies to the main window.
//! Never route credentials, responses or positions through the market event bus.
mod book;
mod chart;
mod client;
mod data;
#[cfg(any(test, debug_assertions))]
mod demo;
mod live;
mod pricing;
#[cfg(test)]
mod tests;
mod vault;
mod wire;

use client::{ApiError, Client};
use crypto_coin_tool::store::{Presentation, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, State, WebviewWindow};
use tokio::sync::{watch, Mutex as AsyncMutex};
use vault::Vault;
use zeroize::ZeroizeOnDrop;

type Result<T> = std::result::Result<T, &'static str>;
const STOPPED: &str = "账户视图已关闭";
const VERIFY_AFTER: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Credentials {
    site: String,
    api_key: String,
    secret_key: String,
    passphrase: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Summary,
    Positions,
    Orders,
    Algos,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    connected: bool,
    remembered: bool,
    pending_delete: bool,
    warning: Option<&'static str>,
}

struct Session {
    client: Arc<Client>,
    verified: Instant,
    warning: Option<&'static str>,
}

pub struct Account {
    vault: Arc<Vault>,
    session: Mutex<Option<Session>>,
    // Only one operation can change the vault. Invalidation never waits for I/O.
    changes: AsyncMutex<()>,
    requests: AsyncMutex<()>,
    checking: AsyncMutex<()>,
    chart_settings: Mutex<chart::Settings>,
    // 主窗口视图交接时，迟到的旧停止请求不能中断新视图。
    consumer: Mutex<u32>,
    stop: watch::Sender<()>,
    refresh: watch::Sender<()>,
    // 账户可见性控制访问和任务栏预览，独立于可选的系统防截图设置。
    view_active: AtomicBool,
    hidden: AtomicBool,
    conceal_id: AtomicU32,
    #[cfg(any(test, debug_assertions))]
    demo: Option<Arc<demo::Fixture>>,
}

impl Account {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            chart_settings: Mutex::new(chart::Settings(dir.clone())),
            consumer: Mutex::new(0),
            vault: Arc::new(Vault::new(dir)),
            session: Mutex::new(None),
            changes: AsyncMutex::new(()),
            requests: AsyncMutex::new(()),
            checking: AsyncMutex::new(()),
            stop: watch::channel(()).0,
            refresh: watch::channel(()).0,
            view_active: AtomicBool::new(false),
            hidden: AtomicBool::new(false),
            conceal_id: AtomicU32::new(0),
            #[cfg(any(test, debug_assertions))]
            demo: demo::Fixture::isolated(),
        }
    }

    async fn storage<T: Send + 'static>(
        &self,
        action: impl FnOnce(&Vault) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let vault = self.vault.clone();
        tokio::task::spawn_blocking(move || action(&vault))
            .await
            .map_err(|_| "系统凭据库暂时不可用，请重试")?
    }

    async fn status(&self) -> Result<Status> {
        let saved = self.storage(|v| Ok(v.status())).await?;
        let active = self.session.lock().unwrap();
        Ok(Status {
            connected: active.is_some(),
            remembered: saved.remembered,
            pending_delete: saved.pending_delete,
            warning: saved
                .warning
                .or_else(|| active.as_ref().and_then(|s| s.warning)),
        })
    }

    pub(crate) fn stop(&self, disconnect: bool) {
        let mut session = self.session.lock().unwrap();
        if disconnect {
            *session = None;
        }
        self.stop.send_replace(());
    }

    fn make_client(&self, credentials: Credentials) -> Result<Client> {
        #[cfg(any(test, debug_assertions))]
        if let Some(fixture) = self.demo.clone() {
            return Client::fixture(credentials, move |path| fixture.response(path))
                .map_err(|err| err.message());
        }
        Client::new(credentials).map_err(|err| err.message())
    }

    async fn connect(&self, input: Option<Credentials>, remember: bool) -> Result<Status> {
        let mut stop = self.stop.subscribe();
        let _change = self.changes.lock().await;
        let status = self.status().await?;
        if status.pending_delete {
            return Err("请先重试删除本机凭据");
        }
        if status.connected {
            return if input.is_none() {
                Ok(status)
            } else {
                Err("请先断开当前账户")
            };
        }
        current(&stop)?;
        let credentials = match input {
            Some(_) if status.remembered => return Err("请先断开并忘记已保存的账户"),
            Some(credentials) => credentials,
            None if status.remembered => self.storage(Vault::load).await?,
            None => return Err("没有已保存的账户，请重新连接"),
        };
        current(&stop)?;
        let client = Arc::new(self.make_client(credentials)?);
        tokio::select! {
            biased;
            _ = stop.changed() => return Err(STOPPED),
            result = client.verify() => result.map_err(|err| err.message())?,
        }
        current(&stop)?;
        let mut warning = None;
        if remember {
            let verified = client.clone();
            if self
                .storage(move |v| v.save(verified.credentials()))
                .await
                .is_err()
            {
                warning = Some("无法保存到系统凭据库，仅本次有效");
            }
        }
        // Check while holding the same lock used by disconnect and window concealment.
        let published = {
            let mut active = self.session.lock().unwrap();
            if current(&stop).is_ok() {
                *active = Some(Session {
                    client,
                    verified: Instant::now(),
                    warning,
                });
                true
            } else {
                false
            }
        };
        if !published {
            if remember && warning.is_none() {
                self.storage(Vault::forget).await?;
            }
            return Err(STOPPED);
        }
        self.status().await
    }

    async fn disconnect(&self) -> Result<Status> {
        self.stop(true);
        let _change = self.changes.lock().await;
        self.stop(true);
        self.storage(Vault::forget).await?;
        self.status().await
    }

    fn handle_error(&self, stop: &watch::Receiver<()>, error: ApiError) -> &'static str {
        let mut active = self.session.lock().unwrap();
        if current(stop).is_err() {
            return STOPPED;
        }
        if error.invalidates() {
            *active = None;
            self.stop.send_replace(());
        }
        error.message()
    }

    async fn verified_client(&self, stop: &mut watch::Receiver<()>) -> Result<Arc<Client>> {
        let _check = self.checking.lock().await;
        let (client, verify) = {
            let active = self.session.lock().unwrap();
            current(stop)?;
            let session = active.as_ref().ok_or("请先连接 OKX 账户")?;
            (
                session.client.clone(),
                session.verified.elapsed() >= VERIFY_AFTER,
            )
        };
        if verify {
            let result = tokio::select! {
                biased;
                _ = stop.changed() => return Err(STOPPED),
                result = client.verify() => result,
            };
            result.map_err(|err| self.handle_error(stop, err))?;
            let mut active = self.session.lock().unwrap();
            current(stop)?;
            active.as_mut().ok_or(STOPPED)?.verified = Instant::now();
        }
        Ok(client)
    }

    async fn fetch(&self, page: Page) -> Result<Vec<Value>> {
        let mut stop = self.stop.subscribe();
        let _request = self.requests.try_lock().map_err(|_| "正在读取账户数据")?;
        let client = self.verified_client(&mut stop).await?;
        let result = tokio::select! {
            biased;
            _ = stop.changed() => return Err(STOPPED),
            result = client.fetch(page) => result,
        };
        current(&stop)?;
        result.map_err(|err| self.handle_error(&stop, err))
    }
}

fn current(stop: &watch::Receiver<()>) -> Result<()> {
    if stop.has_changed().unwrap_or(true) {
        Err(STOPPED)
    } else {
        Ok(())
    }
}

fn main_only(window: &WebviewWindow) -> Result<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("账户功能仅允许主窗口访问")
    }
}

fn visible(window: &WebviewWindow, account: &Account) -> Result<()> {
    main_only(window)?;
    if !account.view_active.load(Ordering::Acquire)
        || account.hidden.load(Ordering::Acquire)
        || !window.is_visible().unwrap_or(false)
        || window.is_minimized().unwrap_or(true)
    {
        return Err(STOPPED);
    }
    Ok(())
}

#[tauri::command]
pub async fn account_status(window: WebviewWindow, account: State<'_, Account>) -> Result<Status> {
    main_only(&window)?;
    // Do not expose the temporary "disabled" record of an in-progress save.
    let _stable = account.changes.lock().await;
    account.status().await
}

#[tauri::command]
pub async fn account_connect(
    window: WebviewWindow,
    account: State<'_, Account>,
    credentials: Value,
    remember: bool,
) -> Result<Status> {
    visible(&window, &account)?;
    let credentials = serde_json::from_value(credentials).map_err(|_| "请检查账户输入")?;
    account.connect(Some(credentials), remember).await
}

#[tauri::command]
pub async fn account_restore(window: WebviewWindow, account: State<'_, Account>) -> Result<Status> {
    visible(&window, &account)?;
    account.connect(None, false).await
}

#[tauri::command]
pub async fn account_disconnect(
    window: WebviewWindow,
    account: State<'_, Account>,
) -> Result<Status> {
    main_only(&window)?;
    let _ = window.emit("account-disconnected", ());
    account.disconnect().await
}

#[tauri::command]
pub async fn account_fetch(
    window: WebviewWindow,
    account: State<'_, Account>,
    page: Page,
) -> Result<Vec<Value>> {
    visible(&window, &account)?;
    check_summary(&window, page)?;
    let rows = account.fetch(page).await?;
    visible(&window, &account)?;
    Ok(rows)
}

fn check_summary(window: &WebviewWindow, page: Page) -> Result<()> {
    if page == Page::Summary {
        let display = crate::widget_window::display_prefs(window.state::<Mutex<Store>>());
        if display.presentation != Presentation::Default || !display.show_position_summary {
            return Err(STOPPED);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn account_stream(
    window: WebviewWindow,
    account: State<'_, Account>,
    token: u32,
    page: Page,
    on_update: tauri::ipc::Channel<live::Update>,
) -> Result<()> {
    visible(&window, &account)?;
    check_summary(&window, page)?;
    let _owner = account.require_consumer(token)?;
    account.stop(false);
    let stop = account.stop.subscribe();
    let refresh = account.refresh.subscribe();
    tauri::async_runtime::spawn(async move {
        let account = window.state::<Account>();
        live::run(&account, page, stop, refresh, |update| {
            on_update.send(update).is_ok()
        })
        .await;
    });
    Ok(())
}

#[tauri::command]
pub fn account_refresh(window: WebviewWindow, account: State<'_, Account>) -> Result<()> {
    visible(&window, &account)?;
    account.refresh.send_replace(());
    Ok(())
}

impl Account {
    fn require_consumer(&self, token: u32) -> Result<std::sync::MutexGuard<'_, u32>> {
        let owner = self.consumer.lock().unwrap();
        if token == 0 || *owner != token || !self.view_active.load(Ordering::Acquire) {
            return Err(STOPPED);
        }
        Ok(owner)
    }

    fn release_consumer(&self, token: u32) {
        if let Ok(mut owner) = self.require_consumer(token) {
            self.stop(false);
            *owner = owner.wrapping_add(1).max(1);
        }
    }
}

#[tauri::command]
pub fn account_chart_preferences(
    window: WebviewWindow,
    account: State<'_, Account>,
    prefs: Option<chart::Preferences>,
) -> Result<chart::Preferences> {
    main_only(&window)?;
    account.chart_settings.lock().unwrap().access(prefs)
}

#[tauri::command]
pub fn account_chart_stream(
    window: WebviewWindow,
    account: State<'_, Account>,
    token: u32,
    owner: String,
    instrument: String,
    on_update: tauri::ipc::Channel<chart::Frame>,
) -> Result<()> {
    visible(&window, &account)?;
    if crate::widget_window::display_prefs(window.state::<Mutex<Store>>()).presentation
        != Presentation::Default
        || !chart::matches(
            &window
                .state::<Mutex<Store>>()
                .lock()
                .unwrap()
                .config()
                .watchlist,
            &owner,
            &instrument,
        )
    {
        return Err(STOPPED);
    }
    let prefs = account.chart_settings.lock().unwrap().access(None)?;
    if prefs.categories().is_empty() {
        return Err(STOPPED);
    }
    let _owner = account.require_consumer(token)?;
    account.stop(false);
    let stop = account.stop.subscribe();
    tauri::async_runtime::spawn(async move {
        let account = window.state::<Account>();
        let _ = chart::run(&account, &instrument, prefs, stop, |frame| {
            on_update.send(frame).is_ok()
        })
        .await;
    });
    Ok(())
}

#[tauri::command]
pub fn account_stop(window: WebviewWindow, account: State<'_, Account>, token: u32) -> Result<()> {
    main_only(&window)?;
    account.release_consumer(token);
    Ok(())
}

#[tauri::command]
pub fn account_protect(
    window: WebviewWindow,
    account: State<'_, Account>,
    enabled: bool,
) -> Result<u32> {
    main_only(&window)?;
    if enabled
        && (account.hidden.load(Ordering::Acquire)
            || !window.is_visible().unwrap_or(false)
            || window.is_minimized().unwrap_or(true))
    {
        return Err(STOPPED);
    }
    if enabled {
        let prefs = crate::widget_window::display_prefs(window.state::<Mutex<Store>>());
        if prefs.screenshot_protection {
            #[cfg(debug_assertions)]
            if account
                .demo
                .as_ref()
                .is_some_and(|fixture| fixture.protection_error.load(Ordering::Acquire))
            {
                return Err("无法启用防截图保护，请重试或在显示设置中关闭该选项");
            }
            window
                .set_content_protected(true)
                .map_err(|_| "无法启用防截图保护，请重试或在显示设置中关闭该选项")?;
        }
    }
    let mut owner = account.consumer.lock().unwrap();
    *owner = owner.wrapping_add(1).max(1);
    if account.view_active.swap(enabled, Ordering::AcqRel) != enabled {
        if !enabled {
            account.stop(false);
            let _ = window.set_content_protected(false);
        }
        #[cfg(windows)]
        crate::taskbar_preview::protect(&window, enabled);
    }
    Ok(*owner)
}

pub fn visibility(window: &WebviewWindow, hidden: bool) {
    let account = window.state::<Account>();
    if account.hidden.swap(hidden, Ordering::AcqRel) == hidden {
        return;
    }
    if hidden {
        account.stop(false);
        // A rapid restore must not reveal the last painted account frame while JS
        // is still handling the hide event.
        let id = account
            .conceal_id
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        if account.view_active.load(Ordering::Acquire) {
            let _ = window.as_ref().hide();
        }
        let _ = window.emit("account-conceal", id);
    } else {
        let _ = window.emit("account-resume", ());
    }
}

#[tauri::command]
pub fn account_cleared(window: WebviewWindow, account: State<'_, Account>, id: u32) -> Result<()> {
    main_only(&window)?;
    if account.conceal_id.load(Ordering::Acquire) == id {
        let _ = window.as_ref().show();
    }
    Ok(())
}

#[cfg(debug_assertions)]
#[tauri::command]
pub fn demo_account(
    window: WebviewWindow,
    account: State<'_, Account>,
    action: String,
) -> Result<usize> {
    main_only(&window)?;
    let fixture = account.demo.as_ref().ok_or("需要独立模拟账户环境")?;
    match action.as_str() {
        "toggle" => crate::boss_hotkey::toggle_window(window.app_handle()),
        "offline" => fixture.offline.store(true, Ordering::Release),
        "online" => {
            fixture.ws_down.store(false, Ordering::Release);
            fixture.offline.store(false, Ordering::Release);
        }
        "dropWs" => fixture.ws_down.store(true, Ordering::Release),
        "hedge" => fixture.hedged.store(true, Ordering::Release),
        "closeShort" => fixture.hedged.store(false, Ordering::Release),
        "failProtection" => fixture.protection_error.store(true, Ordering::Release),
        "restoreProtection" => fixture.protection_error.store(false, Ordering::Release),
        "fill" => fixture.filled.store(true, Ordering::Release),
        "chartOrder" => {
            fixture.chart_order.store(true, Ordering::Release);
            fixture.filled.store(false, Ordering::Release);
        }
        "count" => (),
        _ => return Err("不支持此测试操作"),
    }
    Ok(fixture.requests.load(Ordering::Acquire))
}
