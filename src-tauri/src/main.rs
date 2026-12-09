#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use tauri::Emitter;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SampleQuote {
    symbol: &'static str,
    price: &'static str,
    change: &'static str,
}

#[tauri::command]
fn sample_quote(window: tauri::WebviewWindow, step: usize) -> SampleQuote {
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
    #[cfg(target_os = "windows")]
    if let Err(error) = window.set_title(&format!("BTC {} {}", quote.price, quote.change)) {
        eprintln!("无法更新任务栏报价：{error}");
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window;
    quote
}

#[tauri::command]
fn minimize_with_sample(window: tauri::WebviewWindow, step: usize) -> Result<(), String> {
    window.minimize().map_err(|error| error.to_string())?;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let quote = sample_quote(window.clone(), step);
        let _ = window.emit("sample-quote", quote);
    });
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![sample_quote, minimize_with_sample])
        .run(tauri::generate_context!())
        .expect("无法启动桌面应用");
}
