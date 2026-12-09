#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crypto_coin_tool::{
    market::Market,
    store::{Pair, Store},
    watchlist::{self, WatchlistEdit},
};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};

mod desktop;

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

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SampleQuote {
    symbol: &'static str,
    price: &'static str,
    change: &'static str,
}

#[tauri::command]
fn sample_quote(app: tauri::AppHandle, step: usize) -> SampleQuote {
    let (price, change) = [
        ("68,450.20", "+2.30%"),
        ("65,100.00", "−1.06%"),
        ("64,900.00", "−1.36%"),
    ][step % 3];
    let quote = SampleQuote {
        symbol: "BTC/USDT",
        price,
        change,
    };
    if let Err(error) =
        desktop::update_summary(&app, &format!("BTC {} {}", quote.price, quote.change))
    {
        eprintln!("无法更新系统栏报价：{error}");
    }
    quote
}

#[tauri::command]
fn minimize_with_sample(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    step: usize,
) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())?;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let quote = sample_quote(app.clone(), step);
        desktop::notify(
            &app,
            "模拟到价提醒",
            &format!("{} {}", quote.symbol, quote.price),
        );
        let _ = window.emit("sample-quote", quote);
    });
    Ok(())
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
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sample_quote,
            minimize_with_sample,
            list_watchlist,
            search_pairs,
            edit_watchlist
        ])
        .run(tauri::generate_context!())
        .expect("无法启动桌面应用");
}
