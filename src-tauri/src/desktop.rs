use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

pub const APP_TITLE: &str = "Crypto Coin Tool";

pub fn restore_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let result = window
            .show()
            .and_then(|_| window.unminimize())
            .and_then(|_| window.set_focus());
        if let Err(error) = result {
            eprintln!("无法恢复行情窗口：{error}");
        }
    }
}

pub fn update_summary(app: &AppHandle, summary: &str) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.set_title(summary)?;
    }
    Ok(())
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        eprintln!("无法发送系统通知：{error}");
    }
}
