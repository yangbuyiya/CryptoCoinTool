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
    #[cfg(windows)]
    if let Some(window) = app.get_webview_window("main") {
        window.set_title(summary)?;
    }
    #[cfg(target_os = "macos")]
    if let Some(tray) = app.tray_by_id("quotes") {
        tray.set_title(Some(summary))?;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (app, summary);
    Ok(())
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(error) = app.notification().builder().title(title).body(body).show() {
        eprintln!("无法发送系统通知：{error}");
    }
}

#[cfg(target_os = "macos")]
pub fn install_menu_bar(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    let restore = MenuItem::with_id(app, "restore", "恢复行情窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&restore, &quit])?;
    let mut tray = TrayIconBuilder::with_id("quotes")
        .title(APP_TITLE)
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "restore" => restore_window(app),
            "quit" => {
                if let Some(window) = app.get_webview_window("main") {
                    crate::widget_window::save_current_position(&window);
                }
                app.exit(0);
            }
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
