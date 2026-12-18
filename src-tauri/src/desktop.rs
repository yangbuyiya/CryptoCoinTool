use crypto_coin_tool::store::{Presentation, Store};
use std::sync::Mutex;
use tauri::Emitter;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager,
};

pub const APP_TITLE: &str = "刻度 TICK";

fn mode_label(mode: Presentation) -> &'static str {
    match mode {
        Presentation::Default => "默认看板",
        Presentation::Subtle => "低调",
        Presentation::Strip => "隐身条",
        Presentation::Trace => "痕迹",
    }
}

fn mode_item_id(mode: Presentation) -> &'static str {
    match mode {
        Presentation::Default => "mode-default",
        Presentation::Subtle => "mode-subtle",
        Presentation::Strip => "mode-strip",
        Presentation::Trace => "mode-trace",
    }
}

fn build_menu(handle: &AppHandle, current: Presentation) -> tauri::Result<Menu<tauri::Wry>> {
    let restore = MenuItem::with_id(handle, "restore", "打开行情小窗", true, None::<&str>)?;
    let hide = MenuItem::with_id(handle, "hide", "隐藏小窗", true, None::<&str>)?;
    let exit = MenuItem::with_id(handle, "exit", "退出刻度 TICK", true, None::<&str>)?;
    let default = mode_item(handle, Presentation::Default, current)?;
    let subtle = mode_item(handle, Presentation::Subtle, current)?;
    let strip = mode_item(handle, Presentation::Strip, current)?;
    let trace = mode_item(handle, Presentation::Trace, current)?;
    let modes = Submenu::with_id_and_items(
        handle,
        "modes",
        "展示模式",
        true,
        &[&default, &subtle, &strip, &trace],
    )?;
    Menu::with_items(handle, &[&restore, &modes, &hide, &exit])
}

fn mode_item(
    handle: &AppHandle,
    mode: Presentation,
    current: Presentation,
) -> tauri::Result<CheckMenuItem<tauri::Wry>> {
    CheckMenuItem::with_id(
        handle,
        mode_item_id(mode),
        mode_label(mode),
        true,
        mode == current,
        None::<&str>,
    )
}

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let presentation = app
        .state::<Mutex<Store>>()
        .lock()
        .unwrap()
        .config()
        .display
        .presentation;
    let menu = build_menu(app.handle(), presentation)?;
    let mut tray = TrayIconBuilder::with_id("quotes")
        .menu(&menu)
        .tooltip(APP_TITLE)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "restore" => restore_window(app),
            "hide" => crate::boss_hotkey::toggle_window(app),
            "exit" => crate::widget_window::exit_app(app),
            id => {
                if let Some(mode) = match id {
                    "mode-default" => Some(Presentation::Default),
                    "mode-subtle" => Some(Presentation::Subtle),
                    "mode-strip" => Some(Presentation::Strip),
                    "mode-trace" => Some(Presentation::Trace),
                    _ => None,
                } {
                    if let Err(error) = crate::widget_window::switch_presentation(app, mode) {
                        eprintln!("无法切换展示模式：{error}");
                    }
                }
            }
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

/// 展示模式变化后重建托盘菜单，同步勾选状态。
pub fn rebuild_tray_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("quotes") else {
        return;
    };
    let presentation = app
        .state::<Mutex<Store>>()
        .lock()
        .unwrap()
        .config()
        .display
        .presentation;
    match build_menu(app, presentation) {
        Ok(menu) => {
            if let Err(error) = tray.set_menu(Some(menu)) {
                eprintln!("无法更新托盘菜单：{error}");
            }
        }
        Err(error) => eprintln!("无法重建托盘菜单：{error}"),
    }
}

pub fn restore_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let result = window
            .show()
            .and_then(|_| window.unminimize())
            .and_then(|_| window.set_focus());
        if result.is_ok() {
            crate::account::visibility(&window, false);
        }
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

pub type RecordKey = (serde_json::Value, u64);

#[derive(Default)]
pub struct Activation(std::sync::Mutex<Option<RecordKey>>);

pub fn queue_activation(app: &AppHandle, args: impl IntoIterator<Item = String>) {
    let prefix = format!("{}://record/", app.config().identifier);
    let record = args.into_iter().find_map(|arg| {
        let (id, time) = arg.strip_prefix(&prefix)?.split_once('/')?;
        let key = if let Some(i) = id.strip_prefix('i') {
            serde_json::json!(format!("i{}", i.parse::<u64>().ok()?))
        } else {
            serde_json::json!(id.parse::<u64>().ok()?)
        };
        Some((key, time.parse::<u64>().ok()?))
    });
    if let Some(key) = record {
        if let Some(state) = app.try_state::<Activation>() {
            *state.0.lock().unwrap() = Some(key);
            let _ = app.emit("record-activation", ());
        }
    }
}

#[tauri::command]
pub fn take_record_activation(state: tauri::State<'_, Activation>) -> Option<RecordKey> {
    state.0.lock().unwrap().take()
}

#[cfg(windows)]
fn xml_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn record_heading(
    kind: crypto_coin_tool::store::RuleKind,
    comparison: crypto_coin_tool::store::Comparison,
    origin: Option<crypto_coin_tool::store::Origin>,
) -> String {
    use crypto_coin_tool::store::{Comparison, Level, RuleKind, Side};
    let name = match kind {
        RuleKind::Buy => "买入价",
        RuleKind::TakeProfit => "止盈价",
        RuleKind::StopLoss => "止损价",
    };
    let sign = match comparison {
        Comparison::AtOrBelow => "≤",
        Comparison::AtOrAbove => "≥",
    };
    if let Some(plan) = origin {
        let side = match plan.side {
            Side::Long => "做多",
            Side::Short => "做空",
        };
        let tier = match plan.level {
            Level::Stop => "止损",
            Level::Tp1 => "第一止盈",
            Level::Tp2 => "第二止盈",
        };
        format!("{side}{tier} {sign}")
    } else {
        format!("{name} {sign}")
    }
}

fn trigger_title(record: &crypto_coin_tool::store::Trigger) -> String {
    use crypto_coin_tool::store::{AlertSource, RuleKind, Side};
    let source = match record.source {
        AlertSource::Spot => format!("{} 现货", record.pair.exchange.name()),
        AlertSource::OkxMark => "OKX 永续标记价".to_owned(),
        AlertSource::OkxLast => "OKX 永续最新价".to_owned(),
    };
    let side = match (record.origin, record.side) {
        (None, Some(Side::Long)) => "做多",
        (None, Some(Side::Short)) => "做空",
        (None, None) if record.kind != RuleKind::Buy => {
            if record.comparison == Side::Short.comparison(record.kind) {
                "做空"
            } else {
                "做多"
            }
        }
        _ => "",
    };
    let direction = record_heading(record.kind, record.comparison, record.origin);
    format!(
        "{} · {source} {side}{direction} {} 已触发",
        record.pair.base,
        crypto_coin_tool::quotes::format_price(record.target)
    )
}

pub fn notify(app: &AppHandle, record: &crypto_coin_tool::store::Trigger) -> Result<(), String> {
    #[cfg(windows)]
    return notify_toast(app, record);
    #[cfg(not(windows))]
    return notify_system(app, record);
}

#[cfg(windows)]
fn notify_toast(app: &AppHandle, record: &crypto_coin_tool::store::Trigger) -> Result<(), String> {
    use crypto_coin_tool::quotes::format_price;
    let body = format!(
        "触发价 {} {}{}",
        format_price(record.price),
        record.pair.quote,
        if record.recovered {
            " · 恢复后检测到"
        } else {
            ""
        }
    );
    show_toast(
        app,
        &record.rule_id.to_string(),
        record.time_ms,
        &trigger_title(record),
        &body,
    )
}
pub fn notify_indicator(
    app: &AppHandle,
    id: u64,
    time: u64,
    title: &str,
    body: &str,
) -> Result<(), String> {
    #[cfg(windows)]
    return show_toast(app, &format!("i{id}"), time, title, body);
    #[cfg(not(windows))]
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = (id, time);
        app.notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
fn show_toast(
    app: &AppHandle,
    group: &str,
    time: u64,
    title: &str,
    body: &str,
) -> Result<(), String> {
    use windows::{
        core::HSTRING,
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager},
    };
    #[cfg(debug_assertions)]
    if app
        .state::<std::sync::Arc<crypto_coin_tool::market::Market>>()
        .is_demo()
        && std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG").is_some()
        && std::env::var_os("CRYPTO_COIN_TOOL_FAIL_NOTIFICATION").is_some()
    {
        return Err("模拟 Windows 通知提交失败".into());
    }
    let id = &app.config().identifier;
    let uri = format!("{id}://record/{group}/{time}");
    let title = xml_text(title);
    let price = xml_text(body);
    let xml = format!(
        r#"<toast activationType="protocol" launch="{uri}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{price}</text></binding></visual><actions><action activationType="protocol" content="查看触发记录" arguments="{uri}"/></actions></toast>"#
    );
    let show = || -> windows::core::Result<bool> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?;
        // A newly installed desktop AUMID can report ERROR_NOT_FOUND until its first toast.
        if notifier
            .Setting()
            .is_ok_and(|setting| setting != NotificationSetting::Enabled)
        {
            return Ok(false);
        }
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        // Distinct identities keep two tiers from the same quote independently actionable.
        toast.SetGroup(&HSTRING::from(group))?;
        toast.SetTag(&HSTRING::from(format!("{time:x}")))?;
        notifier.Show(&toast)?;
        Ok(true)
    };
    match show() {
        Ok(true) => Ok(()),
        Ok(false) => Err("Windows 当前已关闭应用通知".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// 非 Windows 平台走 Tauri 通知插件（macOS 使用系统 UNUserNotification）。
/// 已知限制：点击通知只会激活应用，不携带 `identifier://record/` 深链参数。
#[cfg(not(windows))]
fn notify_system(app: &AppHandle, record: &crypto_coin_tool::store::Trigger) -> Result<(), String> {
    use crypto_coin_tool::quotes::format_price;
    use tauri_plugin_notification::NotificationExt;
    let title = trigger_title(record);
    let body = format!(
        "触发价 {} {}{}",
        format_price(record.price),
        record.pair.quote,
        if record.recovered {
            " · 恢复后检测到"
        } else {
            ""
        }
    );
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::record_heading;
    use crypto_coin_tool::store::{Comparison, RuleKind};

    #[test]
    fn notification_names_the_actual_feed_even_for_a_binance_watchlist_pair() {
        use crypto_coin_tool::store::{AlertSource, Side, Trigger};
        let mut record = Trigger {
            rule_id: 1,
            pair: crypto_coin_tool::watchlist::demo_catalog().remove(0),
            kind: RuleKind::TakeProfit,
            comparison: Comparison::AtOrBelow,
            side: Some(Side::Short),
            source: AlertSource::OkxMark,
            origin: None,
            target: 65000.into(),
            price: 64900.into(),
            time_ms: 1000,
            recovered: false,
            delivery: None,
        };
        assert_eq!(
            super::trigger_title(&record),
            "BTC · OKX 永续标记价 做空止盈价 ≤ 65,000.00 已触发"
        );
        record.source = AlertSource::OkxLast;
        assert!(super::trigger_title(&record).contains("OKX 永续最新价 做空止盈价 ≤"));
        record.source = AlertSource::Spot;
        record.side = None;
        assert!(super::trigger_title(&record).contains("Binance 现货 做空止盈价 ≤"));
    }

    #[test]
    fn headings_show_the_recorded_comparison_for_each_kind() {
        assert_eq!(
            record_heading(RuleKind::Buy, Comparison::AtOrBelow, None),
            "买入价 ≤"
        );
        assert_eq!(
            record_heading(RuleKind::TakeProfit, Comparison::AtOrAbove, None),
            "止盈价 ≥"
        );
        // 做空方案的止盈按 ≤ 触发，止损按 ≥ 触发。
        assert_eq!(
            record_heading(RuleKind::TakeProfit, Comparison::AtOrBelow, None),
            "止盈价 ≤"
        );
        assert_eq!(
            record_heading(RuleKind::StopLoss, Comparison::AtOrAbove, None),
            "止损价 ≥"
        );
        assert_eq!(
            record_heading(RuleKind::StopLoss, Comparison::AtOrBelow, None),
            "止损价 ≤"
        );
    }

    #[test]
    fn native_titles_identify_both_short_targets_and_stop() {
        use crypto_coin_tool::store::{Interval, Level, Origin, Side};
        for (level, kind, cmp, expected) in [
            (
                Level::Tp1,
                RuleKind::TakeProfit,
                Comparison::AtOrBelow,
                "做空第一止盈 ≤",
            ),
            (
                Level::Tp2,
                RuleKind::TakeProfit,
                Comparison::AtOrBelow,
                "做空第二止盈 ≤",
            ),
            (
                Level::Stop,
                RuleKind::StopLoss,
                Comparison::AtOrAbove,
                "做空止损 ≥",
            ),
        ] {
            let origin = Origin {
                level,
                side: Side::Short,
                interval: Interval::Hour,
                closed_at_ms: 3_600_000,
            };
            assert_eq!(record_heading(kind, cmp, Some(origin)), expected);
        }
    }
}
