#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SampleQuote {
    symbol: &'static str,
    price: &'static str,
    change: &'static str,
}

#[tauri::command]
fn sample_quote(step: usize) -> SampleQuote {
    let (price, change) = [
        ("68,450.20", "+2.30%"),
        ("65,100.00", "−1.06%"),
        ("64,900.00", "−1.36%"),
    ][step % 3];
    SampleQuote {
        symbol: "BTC/USDT",
        price,
        change,
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![sample_quote])
        .run(tauri::generate_context!())
        .expect("无法启动桌面应用");
}
