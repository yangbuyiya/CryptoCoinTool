#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crypto_coin_tool::{
    alerts,
    market::{self, Market, Quote},
    quotes::{self, Row},
    store::{
        AlertSource, Comparison, Exchange, Origin, Pair, Presentation, Rule, RuleKind, RuleStatus,
        Side, Store, Trigger,
    },
    watchlist::{self, WatchlistEdit},
};
use rust_decimal::Decimal;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tokio::sync::Notify;

#[cfg(debug_assertions)]
mod acceptance;
mod account;
mod boss_hotkey;
mod chart_files;
mod chart_indicators;
mod chart_stream;
mod derivatives;
mod desktop;
mod heatmap;
mod indicator_alerts;
#[cfg(windows)]
mod taskbar_preview;
mod updates;
mod widget_window;

#[tauri::command]
fn list_rules(store: tauri::State<'_, Mutex<Store>>, symbol: String) -> Vec<Rule> {
    store
        .lock()
        .unwrap()
        .config()
        .rules
        .iter()
        .filter(|rule| rule.pair.symbol == symbol)
        .cloned()
        .collect()
}

#[tauri::command]
async fn edit_rule(
    app: tauri::AppHandle,
    store: tauri::State<'_, Mutex<Store>>,
    market: tauri::State<'_, Arc<Market>>,
    submissions: tauri::State<'_, Mutex<alerts::Submissions>>,
    edit: alerts::Edit,
    confirmation: Option<u64>,
) -> Result<alerts::Submission, String> {
    let key = alerts::pending_price_key(store.lock().unwrap().config(), &edit)?;
    let snapshot = match key {
        Some(key) => Some(market.perpetual_snapshot(&key).await?),
        None => None,
    };
    let (outcome, triggered) = {
        let mut store = store.lock().unwrap();
        let result = submissions.lock().unwrap().submit(
            &mut store,
            edit,
            confirmation,
            |key| {
                snapshot
                    .filter(|q| q.symbol == key)
                    .into_iter()
                    .chain(market.quote(key))
                    .max_by_key(|q| q.time_ms)
            },
            market::now_ms(),
        )?;
        market.set_perpetuals(alerts::perpetual_keys(store.config()));
        result
    };
    deliver_alerts(&app, &triggered);
    Ok(outcome)
}

#[tauri::command]
fn alert_history(store: tauri::State<'_, Mutex<Store>>) -> Vec<Trigger> {
    store
        .lock()
        .unwrap()
        .config()
        .history
        .iter()
        .rev()
        .cloned()
        .collect()
}

#[tauri::command]
async fn preview_rule(
    market: tauri::State<'_, Arc<Market>>,
    store: tauri::State<'_, Mutex<Store>>,
    symbol: String,
    kind: RuleKind,
    target: String,
    comparison: Option<Comparison>,
    origin: Option<Origin>,
    source: Option<AlertSource>,
    side: Option<Side>,
) -> Result<serde_json::Value, String> {
    let source = source.unwrap_or_default();
    let comparison = alerts::validate_direction(kind, comparison, origin, source, side)?;
    let target = (!target.trim().is_empty())
        .then(|| alerts::parse_target(&target))
        .transpose()?;
    let key = store
        .lock()
        .unwrap()
        .config()
        .watchlist
        .iter()
        .find(|pair| pair.symbol == symbol)
        .map(|pair| source.key(pair))
        .ok_or("请先将交易对加入自选")?;
    let quote = if source.is_spot() {
        market.quote(&key).filter(|q| q.fresh_at(market::now_ms()))
    } else {
        Some(market.perpetual_snapshot(&key).await?)
    };
    let met = quote
        .as_ref()
        .zip(target)
        .is_some_and(|(q, target)| alerts::matches(comparison, target, q, market::now_ms()));
    Ok(serde_json::json!({
        "price": quote.map(|q| quotes::format_price(q.price)),
        "met": met,
    }))
}

#[tauri::command]
fn alert_prices(
    market: tauri::State<'_, Arc<Market>>,
    store: tauri::State<'_, Mutex<Store>>,
    symbol: String,
) -> serde_json::Value {
    let store = store.lock().unwrap();
    let now = market::now_ms();
    let price = |source| {
        store
            .config()
            .rules
            .iter()
            .find(|rule| {
                rule.pair.symbol == symbol
                    && rule.source == source
                    && rule.status == RuleStatus::Enabled
            })
            .and_then(|rule| market.quote(&rule.quote_key()))
            .filter(|q| q.fresh_at(now))
            .map(|q| quotes::format_price(q.price))
    };
    serde_json::json!({
        "okxMark": price(AlertSource::OkxMark),
        "okxLast": price(AlertSource::OkxLast),
    })
}

#[tauri::command]
fn list_watchlist(store: tauri::State<'_, Mutex<Store>>) -> Vec<Pair> {
    store.lock().unwrap().config().watchlist.clone()
}

#[tauri::command]
fn market_source(
    store: tauri::State<'_, Mutex<Store>>,
    exchange: Option<Exchange>,
) -> Result<Exchange, String> {
    let mut store = store.lock().unwrap();
    if let Some(exchange) = exchange {
        store.edit(|config| {
            config.market_source = exchange;
            Ok(())
        })?;
    }
    Ok(store.config().market_source)
}

#[tauri::command]
async fn search_pairs(
    market: tauri::State<'_, Arc<Market>>,
    store: tauri::State<'_, Mutex<Store>>,
    query: String,
    exchange: Option<Exchange>,
) -> Result<Vec<Pair>, String> {
    let source = exchange.unwrap_or_else(|| store.lock().unwrap().config().market_source);
    let catalog = market.catalog(source).await?;
    Ok(watchlist::search(catalog, &query))
}

#[tauri::command]
async fn edit_watchlist(
    app: tauri::AppHandle,
    market: tauri::State<'_, Arc<Market>>,
    store: tauri::State<'_, Mutex<Store>>,
    quote_refresh: tauri::State<'_, Arc<Notify>>,
    edit: WatchlistEdit,
) -> Result<Vec<Pair>, String> {
    let catalog = match &edit {
        WatchlistEdit::Add { symbol } => market.catalog(Exchange::for_symbol(symbol)).await?,
        _ => &[],
    };
    let mut store = store.lock().unwrap();
    store.edit(|config| watchlist::apply(config, catalog, edit))?;
    market.set_pairs(&store.config().watchlist);
    market.set_perpetuals(alerts::perpetual_keys(store.config()));
    quote_refresh.notify_one();
    let pairs = store.config().watchlist.clone();
    drop(store);
    indicator_alerts::schedule(&app);
    Ok(pairs)
}

#[tauri::command]
fn chart_layers(
    store: tauri::State<'_, Mutex<Store>>,
    prefs: Option<crypto_coin_tool::store::ChartLayers>,
) -> Result<crypto_coin_tool::store::ChartLayers, String> {
    let mut store = store.lock().unwrap();
    if let Some(value) = prefs {
        store.edit(|config| {
            config.chart_layers = value;
            Ok(())
        })?;
    }
    Ok(store.config().chart_layers)
}

#[tauri::command]
async fn hourly_history(
    market: tauri::State<'_, Arc<Market>>,
    symbol: String,
    after_close_ms: Option<u64>,
    before_ms: Option<u64>,
    interval: Option<crypto_coin_tool::interval::Interval>,
) -> Result<crypto_coin_tool::candles::HourlyHistory, String> {
    market
        .history(
            &symbol,
            after_close_ms,
            interval.unwrap_or(crypto_coin_tool::interval::Interval::Hour),
            before_ms,
        )
        .await
}

#[tauri::command]
async fn chart_history(
    stream: tauri::State<'_, chart_stream::ChartStream>,
    session: Option<u64>,
    market: tauri::State<'_, Arc<Market>>,
    owner: String,
    symbol: String,
    after_close_ms: Option<u64>,
    before_ms: Option<u64>,
    interval: crypto_coin_tool::interval::Interval,
) -> Result<crypto_coin_tool::chart_data::ChartHistory, String> {
    stream
        .while_active(
            session,
            market.chart_history(&owner, &symbol, after_close_ms, interval, before_ms),
        )
        .await
}

#[tauri::command]
fn retry_quotes(market: tauri::State<'_, Arc<Market>>) {
    market.retry();
}

#[tauri::command]
fn quote_snapshot(
    store: tauri::State<'_, Mutex<Store>>,
    market: tauri::State<'_, Arc<Market>>,
) -> Vec<Row> {
    read_rows(&store, &market)
}

#[tauri::command]
fn demo_quote(
    app: tauri::AppHandle,
    market: tauri::State<'_, Arc<Market>>,
    symbol: String,
    price: String,
    change: Option<String>,
    stale: bool,
) -> Result<(), String> {
    let price = Decimal::from_str_exact(&price).map_err(|_| "模拟价格无效")?;
    if price <= Decimal::ZERO {
        return Err("模拟价格应大于零".into());
    }
    let change = change
        .as_deref()
        .map(Decimal::from_str_exact)
        .transpose()
        .map_err(|_| "模拟涨跌幅无效")?;
    let (quote, recovered) = market.demo_update(&symbol, price, change, stale)?;
    handle_quote(&app, &market, &quote, recovered)
}

#[cfg(debug_assertions)]
#[tauri::command]
fn demo_trend_feed(
    app: tauri::AppHandle,
    market: tauri::State<'_, Arc<Market>>,
    outage: bool,
    clock_ms: Option<u64>,
) -> Result<(), String> {
    market.set_demo_trend_feed(outage, clock_ms)?;
    indicator_alerts::schedule(&app);
    Ok(())
}

#[tauri::command]
fn demo_window_state(
    market: tauri::State<'_, Arc<Market>>,
    window: tauri::WebviewWindow,
) -> Result<(bool, String), String> {
    if !market.is_demo() {
        return Err("窗口状态探针只在测试模式中可用".into());
    }
    let minimized = window.is_minimized().map_err(|error| error.to_string())?;
    let title = window.title().map_err(|error| error.to_string())?;
    Ok((minimized, title))
}

#[cfg(debug_assertions)]
#[tauri::command]
fn demo_chart_state(window: tauri::WebviewWindow, restore: bool) -> Result<Option<u64>, String> {
    if !window.state::<Arc<Market>>().is_demo() {
        return Err("仅模拟行情可读取看板订阅".into());
    }
    if restore {
        desktop::restore_window(window.app_handle());
    }
    Ok(window.state::<chart_stream::ChartStream>().session())
}

#[tauri::command]
fn set_presentation(app: tauri::AppHandle, presentation: Presentation) -> Result<(), String> {
    widget_window::switch_presentation(&app, presentation)
}

#[tauri::command]
fn set_boss_hotkey(
    app: tauri::AppHandle,
    store: tauri::State<'_, Mutex<Store>>,
    hotkey: Option<String>,
) -> Result<(), String> {
    boss_hotkey::set_hotkey(&app, &store, hotkey)
}

fn handle_quote(
    app: &tauri::AppHandle,
    market: &Market,
    quote: &Quote,
    recovered: bool,
) -> Result<(), String> {
    let triggered = {
        let store = app.state::<Mutex<Store>>();
        let mut store = store.lock().unwrap();
        if market.quote(&quote.symbol).as_ref() != Some(quote) {
            return Ok(());
        }
        let now = market::now_ms();
        if !store.config().rules.iter().any(|rule| {
            rule.status == RuleStatus::Enabled
                && rule.watches(&quote.symbol)
                && alerts::matches(rule.comparison, rule.target, quote, now)
        }) {
            return Ok(());
        }
        let records =
            store.edit(|config| Ok(alerts::record_matches(config, quote, now, recovered, None)))?;
        market.set_perpetuals(alerts::perpetual_keys(store.config()));
        records
    };
    deliver_alerts(app, &triggered);
    Ok(())
}

fn deliver_alerts(app: &tauri::AppHandle, records: &[Trigger]) {
    // 隐身条与痕迹模式不发系统通知：delivery 记为 None，触发记录照常写入。
    let stealth = app
        .state::<Mutex<Store>>()
        .lock()
        .unwrap()
        .config()
        .display
        .presentation
        .is_stealth();
    for item in records {
        let delivery = if stealth {
            None
        } else {
            match desktop::notify(app, item) {
                Ok(()) => Some(crypto_coin_tool::store::Delivery::Sent),
                Err(error) => {
                    eprintln!("通知提交失败：{error}");
                    Some(crypto_coin_tool::store::Delivery::Failed)
                }
            }
        };
        let store = app.state::<Mutex<Store>>();
        let result = store.lock().unwrap().edit(|c| {
            if let Some(record) = c
                .history
                .iter_mut()
                .find(|r| r.rule_id == item.rule_id && r.time_ms == item.time_ms)
            {
                record.delivery = delivery;
            }
            Ok(())
        });
        if let Err(error) = result {
            eprintln!("无法更新通知发送状态：{error}");
        }
    }
    if !records.is_empty() {
        let _ = app.emit("alerts-changed", ());
    }
}

fn read_rows(store: &Mutex<Store>, market: &Market) -> Vec<Row> {
    let store = store.lock().unwrap();
    let presentation = store.config().display.presentation;
    let mut rows = quotes::rows(
        &store.config().watchlist,
        &market.quotes(),
        market::now_ms(),
        |exchange| market.connection(exchange),
    );
    // 走势线缓存只在非默认模式下随事件下发，默认模式事件内容保持不变。
    if presentation != Presentation::Default {
        for row in &mut rows {
            row.spark = market.spark(&row.symbol);
        }
    }
    rows
}

fn publish_quotes(app: tauri::AppHandle, quote_refresh: Arc<Notify>) {
    tauri::async_runtime::spawn(async move {
        let mut previous_title = String::new();
        let mut previous_visible_rows = None;
        let mut previous_minimized = None;
        loop {
            let rows = read_rows(&app.state::<Mutex<Store>>(), &app.state::<Arc<Market>>());
            // 隐身模式下任务栏标题固定为应用名，不出现任何行情内容。
            let stealth = app
                .state::<Mutex<Store>>()
                .lock()
                .unwrap()
                .config()
                .display
                .presentation
                .is_stealth();
            let title = if stealth {
                desktop::APP_TITLE.to_string()
            } else {
                quotes::summary(&rows, desktop::APP_TITLE)
            };
            if title != previous_title {
                if let Err(error) = desktop::update_summary(&app, &title) {
                    eprintln!("无法更新任务栏行情：{error}");
                } else {
                    previous_title = title;
                }
            }
            let Some(window) = app.get_webview_window("main") else {
                break;
            };
            #[cfg(windows)]
            taskbar_preview::update(&window, &rows, stealth);
            let minimized = window.is_minimized().unwrap_or(true);
            // 老板键隐藏等同「看不见的最小化」：停掉看板订阅并暂停报价下发。
            let hidden = minimized || !window.is_visible().unwrap_or(false);
            if previous_minimized != Some(hidden) {
                account::visibility(&window, hidden);
            }
            if hidden && previous_minimized != Some(true) {
                app.state::<chart_stream::ChartStream>().stop();
            }
            if previous_minimized != Some(hidden) && window.emit("trend-minimized", hidden).is_ok()
            {
                previous_minimized = Some(hidden);
            }
            if !hidden {
                if previous_visible_rows.as_ref() != Some(&rows)
                    && window.emit("quotes", &rows).is_ok()
                {
                    previous_visible_rows = Some(rows);
                }
            } else {
                previous_visible_rows = None;
            }
            tokio::select! {
                _ = quote_refresh.notified() => {},
                _ = tokio::time::sleep(std::time::Duration::from_millis(850)) => {},
            }
        }
    });
}

fn main() {
    #[cfg(not(debug_assertions))]
    if std::env::var_os("CRYPTO_COIN_TOOL_ACCEPTANCE").is_some() {
        eprintln!("桌面验收脚本需要调试安装版。");
        std::process::exit(2);
    }
    let builder = tauri::Builder::default()
        .manage(chart_stream::ChartStream::default())
        .manage(derivatives::Service::default())
        .manage(heatmap::Service::default())
        .manage(desktop::Activation::default())
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            desktop::queue_activation(app, args);
            desktop::restore_window(app)
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        boss_hotkey::toggle_window(app);
                    }
                })
                .build(),
        );
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_plugin_notification::init());
    builder
        .setup(|app| {
            app.manage(updates::Updates::new(app.handle())?);
            #[cfg(debug_assertions)]
            let acceptance = std::env::var_os("CRYPTO_COIN_TOOL_ACCEPTANCE").is_some();
            #[cfg(debug_assertions)]
            if acceptance && std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG").is_none() {
                return Err("桌面验收需要独立的测试配置。".into());
            }
            let settings = app.path().app_config_dir()?.join("settings.json");
            #[cfg(debug_assertions)]
            let settings = std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG")
                .map(std::path::PathBuf::from)
                .unwrap_or(settings);
            let account_dir = app.path().app_local_data_dir()?.join("okx-account");
            #[cfg(debug_assertions)]
            let account_dir = std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG")
                .map(|_| settings.with_file_name("okx-account"))
                .unwrap_or(account_dir);
            app.manage(chart_files::Files::new(&settings));
            app.manage(indicator_alerts::Service::new(&settings));
            app.manage(chart_indicators::Cache::default());
            let store = Store::open(settings)?;
            let demo =
                cfg!(debug_assertions) && std::env::var_os("CRYPTO_COIN_TOOL_DEMO").is_some();
            let market = Arc::new(Market::new(demo)?);
            app.manage(account::Account::new(account_dir));
            market.set_pairs(&store.config().watchlist);
            market.set_perpetuals(alerts::perpetual_keys(store.config()));
            app.manage(market.clone());
            app.manage(Mutex::new(store));
            app.manage(Mutex::new(alerts::Submissions::default()));
            desktop::queue_activation(app.handle(), std::env::args());
            widget_window::setup(app)?;
            desktop::setup_tray(app)?;
            if let Err(error) = boss_hotkey::install(app.handle()) {
                eprintln!("无法注册老板键：{error}");
            }
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                if let Err(error) = taskbar_preview::install(&window) {
                    eprintln!("无法启用任务栏报价缩略图：{error}");
                }
                #[cfg(not(windows))]
                let _ = window;
            }
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                market
                    .run(|quote, recovered| {
                        if let Err(error) = handle_quote(&handle, &market, quote, recovered) {
                            eprintln!("无法记录价格提醒：{error}");
                        }
                    })
                    .await;
            });
            desktop::update_summary(app.handle(), desktop::APP_TITLE)?;
            let quote_refresh = Arc::new(Notify::new());
            app.manage(quote_refresh.clone());
            publish_quotes(app.handle().clone(), quote_refresh);
            indicator_alerts::schedule(app.handle());
            #[cfg(debug_assertions)]
            if acceptance && demo {
                acceptance::start(app, app.state::<Arc<Market>>().inner().clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            account::account_status,
            account::account_chart_preferences,
            account::account_chart_stream,
            account::account_connect,
            account::account_restore,
            account::account_disconnect,
            account::account_fetch,
            account::account_stream,
            account::account_refresh,
            account::account_stop,
            account::account_protect,
            account::account_cleared,
            #[cfg(debug_assertions)]
            account::demo_account,
            list_watchlist,
            hourly_history,
            chart_history,
            chart_files::chart_file,
            chart_indicators::chart_calculate,
            indicator_alerts::indicator_edit,
            indicator_alerts::indicator_list,
            chart_layers,
            chart_stream::chart_subscription,
            derivatives::derivatives_request,
            derivatives::derivatives_cancel,
            derivatives::derivatives_stream,
            heatmap::heatmap_calculate,
            heatmap::heatmap_clear,
            market_source,
            search_pairs,
            edit_watchlist,
            quote_snapshot,
            retry_quotes,
            demo_quote,
            #[cfg(debug_assertions)]
            demo_trend_feed,
            #[cfg(debug_assertions)]
            demo_chart_state,
            demo_window_state,
            list_rules,
            edit_rule,
            preview_rule,
            alert_prices,
            alert_history,
            updates::update_status,
            updates::check_updates,
            updates::apply_update,
            updates::open_update_releases,
            desktop::take_record_activation,
            widget_window::window_settings,
            widget_window::set_window_settings,
            widget_window::display_prefs,
            widget_window::set_display_prefs,
            widget_window::set_panel,
            widget_window::set_quote_preset,
            widget_window::fit_presentation,
            widget_window::control_window,
            set_presentation,
            set_boss_hotkey
        ])
        .run(tauri::generate_context!())
        .expect("无法启动桌面应用");
}
