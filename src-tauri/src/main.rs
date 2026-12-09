#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crypto_coin_tool::{
    alerts,
    market::{self, Market},
    quotes::{self, Row},
    store::{Pair, Rule, RuleKind, Store},
    watchlist::{self, WatchlistEdit},
};
use rust_decimal::Decimal;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

mod desktop;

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
fn edit_rule(store: tauri::State<'_, Mutex<Store>>, edit: alerts::Edit) -> Result<(), String> {
    store
        .lock()
        .unwrap()
        .edit(|config| alerts::apply(config, edit))
}

#[tauri::command]
fn preview_rule(
    market: tauri::State<'_, Arc<Market>>,
    symbol: String,
    kind: RuleKind,
    target: String,
) -> Result<bool, String> {
    let target = alerts::parse_target(&target)?;
    Ok(market
        .quotes()
        .get(&symbol)
        .is_some_and(|quote| alerts::matches(kind, target, quote, market::now_ms())))
}

#[tauri::command]
fn list_watchlist(store: tauri::State<'_, Mutex<Store>>) -> Vec<Pair> {
    store.lock().unwrap().config().watchlist.clone()
}

#[tauri::command]
async fn search_pairs(
    market: tauri::State<'_, Arc<Market>>,
    query: String,
) -> Result<Vec<Pair>, String> {
    Ok(watchlist::search(market.catalog().await?, &query))
}

#[tauri::command]
async fn edit_watchlist(
    market: tauri::State<'_, Arc<Market>>,
    store: tauri::State<'_, Mutex<Store>>,
    edit: WatchlistEdit,
) -> Result<Vec<Pair>, String> {
    let catalog = match &edit {
        WatchlistEdit::Add { .. } => market.catalog().await?,
        _ => &[],
    };
    let mut store = store.lock().unwrap();
    store.edit(|config| watchlist::apply(config, catalog, edit))?;
    market.set_pairs(&store.config().watchlist);
    Ok(store.config().watchlist.clone())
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
    market.demo_update(&symbol, price, change, stale)?;
    Ok(())
}

fn read_rows(store: &Mutex<Store>, market: &Market) -> Vec<Row> {
    let store = store.lock().unwrap();
    quotes::rows(
        &store.config().watchlist,
        &market.quotes(),
        market::now_ms(),
    )
}

fn publish_quotes(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut previous_title = String::new();
        let mut previous_visible_rows = None;
        loop {
            let rows = read_rows(&app.state::<Mutex<Store>>(), &app.state::<Arc<Market>>());
            let title = quotes::summary(&rows, desktop::APP_TITLE);
            if title != previous_title {
                if let Err(error) = desktop::update_summary(&app, &title) {
                    eprintln!("无法更新系统栏行情：{error}");
                } else {
                    previous_title = title;
                }
            }
            let Some(window) = app.get_webview_window("main") else {
                break;
            };
            if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true) {
                if previous_visible_rows.as_ref() != Some(&rows)
                    && window.emit("quotes", &rows).is_ok()
                {
                    previous_visible_rows = Some(rows);
                }
            } else {
                previous_visible_rows = None;
            }
            tokio::time::sleep(std::time::Duration::from_millis(850)).await;
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let settings = app.path().app_config_dir()?.join("settings.json");
            #[cfg(debug_assertions)]
            let settings = std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG")
                .map(std::path::PathBuf::from)
                .unwrap_or(settings);
            let store = Store::open(settings)?;
            let demo =
                cfg!(debug_assertions) && std::env::var_os("CRYPTO_COIN_TOOL_DEMO").is_some();
            let market = Arc::new(Market::new(demo)?);
            market.set_pairs(&store.config().watchlist);
            app.manage(market.clone());
            app.manage(Mutex::new(store));
            tauri::async_runtime::spawn(async move { market.run(|_| {}).await });
            #[cfg(target_os = "macos")]
            desktop::install_menu_bar(app)?;
            #[cfg(not(target_os = "macos"))]
            desktop::update_summary(app.handle(), desktop::APP_TITLE)?;
            publish_quotes(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_watchlist,
            search_pairs,
            edit_watchlist,
            quote_snapshot,
            demo_quote,
            list_rules,
            edit_rule,
            preview_rule
        ])
        .run(tauri::generate_context!())
        .expect("无法启动桌面应用");
}
