use crate::handle_quote;
use crypto_coin_tool::market::Market;
use rust_decimal::Decimal;
use std::{sync::Arc, time::Duration};
use tauri::{Manager, WebviewWindow};

pub fn start(app: &tauri::App, market: Arc<Market>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if let Err(error) = replay(&window, &market).await {
            eprintln!("验收报价加载失败：{error}");
        }
    });
}

async fn replay(window: &WebviewWindow, market: &Market) -> Result<(), String> {
    match std::env::var("CRYPTO_COIN_TOOL_ACCEPTANCE").as_deref() {
        Ok("visual") => visual_replay(window, market).await,
        Ok("trend") => trend_replay(window, market).await,
        _ => simulated_replay(window, market).await,
    }
}

async fn visual_replay(window: &WebviewWindow, market: &Market) -> Result<(), String> {
    loop {
        for (symbol, price, change) in [
            ("BTCUSDT", Decimal::new(6_512_345, 2), Decimal::new(234, 2)),
            ("SHIBUSDT", Decimal::new(1_234, 8), Decimal::new(-187, 2)),
        ] {
            if let Ok((quote, recovered)) = market.demo_update(symbol, price, Some(change), false) {
                handle_quote(window.app_handle(), market, &quote, recovered)?;
            }
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

async fn trend_replay(window: &WebviewWindow, market: &Market) -> Result<(), String> {
    let initial = [("BTCUSDT", 65_000), ("ETHUSDT", 100), ("SOLUSDT", 140)];
    loop {
        for (symbol, price) in initial {
            publish(window, market, symbol, price)?;
        }
        for _ in 0..20 {
            if window.is_minimized().map_err(|e| e.to_string())? {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if window.is_minimized().map_err(|e| e.to_string())? {
                    publish(window, market, "BTCUSDT", 65_100)?;
                    publish(window, market, "ETHUSDT", 95)?;
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

async fn simulated_replay(window: &WebviewWindow, market: &Market) -> Result<(), String> {
    let initial = [("BTCUSDT", 65_000i64), ("ETHUSDT", 3_100), ("SOLUSDT", 140)];
    let mut instructed = false;
    loop {
        for (symbol, price) in initial {
            publish(window, market, symbol, price)?;
        }
        if !instructed {
            eprintln!("模拟报价已就绪。最小化窗口后，BTC 会更新，ETH 会触发买入提醒。");
            instructed = true;
        }
        for _ in 0..20 {
            if window.is_minimized().map_err(|error| error.to_string())? {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if window.is_minimized().map_err(|error| error.to_string())? {
                    publish(window, market, "BTCUSDT", 65_100)?;
                    publish(window, market, "ETHUSDT", 2_900)?;
                    return Ok(());
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

fn publish(
    window: &WebviewWindow,
    market: &Market,
    symbol: &str,
    price: i64,
) -> Result<(), String> {
    let (quote, recovered) =
        market.demo_update(symbol, Decimal::from(price), Some(Decimal::ONE), false)?;
    handle_quote(window.app_handle(), market, &quote, recovered)
}
