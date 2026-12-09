use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager,
};
use tauri_plugin_notification::NotificationExt;

pub const APP_TITLE: &str = "刻度 TICK";

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let restore = MenuItem::with_id(app, "restore", "打开行情小窗", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "退出刻度 TICK", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&restore, &exit])?;
    let mut tray = TrayIconBuilder::with_id("quotes")
        .menu(&menu)
        .tooltip(APP_TITLE)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "restore" => restore_window(app),
            "exit" => crate::widget_window::exit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                restore_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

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
