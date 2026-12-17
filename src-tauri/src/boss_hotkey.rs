//! 全局老板键：一键隐藏或恢复行情小窗。
//!
//! 快捷键由 Rust 侧注册（前端不直接调用插件），存储在
//! `WindowSettings.bossHotkey` 中，为空时使用默认组合。

use crypto_coin_tool::store::Store;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub const DEFAULT_HOTKEY: &str = "CmdOrCtrl+Alt+KeyH";

/// 实际生效的快捷键：配置为空时回落到默认组合。
pub fn effective(configured: Option<&str>) -> String {
    let configured = configured.map(str::trim).filter(|value| !value.is_empty());
    configured.unwrap_or(DEFAULT_HOTKEY).to_string()
}

/// 解析并校验快捷键：至少需要 Ctrl、Alt、Command/Cmd 中的两个修饰键，
/// 避免单键或 Shift 组合在日常输入中误触。
/// 解析遵循 global-hotkey 语法：`Ctrl`/`Control`、`Alt`、`Cmd`/`Command`/`Super`、
/// `CmdOrCtrl`（macOS 上映射 Command，其余平台映射 Ctrl）、`KeyH`/`Digit1` 等键码。
pub fn validate(hotkey: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = hotkey
        .parse()
        .map_err(|_| format!("无法识别的快捷键「{hotkey}」，请使用形如 Ctrl+Alt+KeyH 的组合"))?;
    let required = tauri_plugin_global_shortcut::Modifiers::CONTROL
        | tauri_plugin_global_shortcut::Modifiers::ALT
        | tauri_plugin_global_shortcut::Modifiers::SUPER;
    let pressed = shortcut.mods & required;
    if pressed.bits().count_ones() < 2 {
        return Err("请至少组合 Ctrl、Alt、Command 中的两个键".into());
    }
    Ok(shortcut)
}

/// 启动时按配置注册老板键。
pub fn install(app: &AppHandle) -> Result<(), String> {
    let store = app.state::<Mutex<Store>>();
    let hotkey = effective(store.lock().unwrap().config().window.boss_hotkey.as_deref());
    register(app, &hotkey)
}

fn register(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut = validate(hotkey)?;
    app.global_shortcut()
        .register(shortcut)
        .map_err(|error| format!("快捷键 {hotkey} 注册失败：{error}"))
}

/// 修改老板键：先注销旧键，注册成功才保存；失败时恢复旧键并返回错误。
/// `None` 表示注销但不保存。
pub fn set_hotkey(
    app: &AppHandle,
    store: &Mutex<Store>,
    hotkey: Option<String>,
) -> Result<(), String> {
    let previous = effective(store.lock().unwrap().config().window.boss_hotkey.as_deref());
    let previous_shortcut = previous.parse::<Shortcut>().ok();
    let Some(hotkey) = hotkey else {
        let _ = app.global_shortcut().unregister_all();
        store
            .lock()
            .unwrap()
            .edit(|config| {
                config.window.boss_hotkey = None;
                Ok(())
            })
            .map_err(|error| error)?;
        return Ok(());
    };
    let normalized = hotkey.trim();
    if normalized == previous {
        return Ok(());
    }
    let shortcut = validate(normalized)?;
    let shortcuts = app.global_shortcut();
    if let Some(old) = previous_shortcut {
        let _ = shortcuts.unregister(old);
    }
    if shortcuts.register(shortcut).is_err() {
        if let Some(old) = previous_shortcut {
            let _ = shortcuts.register(old);
        }
        return Err(format!("快捷键 {normalized} 可能已被其它程序占用"));
    }
    if let Err(error) = store.lock().unwrap().edit(|config| {
        config.window.boss_hotkey = Some(normalized.to_string());
        Ok(())
    }) {
        let _ = shortcuts.unregister(shortcut);
        if let Some(old) = previous_shortcut {
            let _ = shortcuts.register(old);
        }
        return Err(error);
    }
    Ok(())
}

/// 老板键动作：可见时隐藏，否则恢复并置顶。
pub fn toggle_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true);
    let result = if visible {
        crate::account::visibility(&window, true);
        window.hide()
    } else {
        window
            .show()
            .and_then(|_| window.unminimize())
            .and_then(|_| window.set_focus())
    };
    if !visible || result.is_err() {
        crate::account::visibility(
            &window,
            !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true),
        );
    }
    if let Err(error) = result {
        eprintln!("老板键切换窗口失败：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_two_modifier_combinations_and_rejects_single_keys() {
        assert!(validate("Ctrl+Alt+KeyH").is_ok());
        assert!(validate(DEFAULT_HOTKEY).is_ok());
        assert!(validate("Cmd+Alt+Digit1").is_ok());
        assert!(validate("Control+Super+KeyK").is_ok());
        // 单键或只有一个必需修饰键（Shift 不计入）：日常输入容易误触。
        assert!(validate("KeyH").is_err());
        assert!(validate("Shift+KeyH").is_err());
        assert!(validate("Ctrl+Shift+KeyM").is_err());
        assert!(validate("Ctrl+KeyH").is_err());
        assert!(validate("Ctrl+Alt+乱码").is_err());
    }

    #[test]
    fn empty_configuration_falls_back_to_the_default_hotkey() {
        assert_eq!(effective(None), DEFAULT_HOTKEY);
        assert_eq!(effective(Some("  ")), DEFAULT_HOTKEY);
        assert_eq!(effective(Some("Ctrl+Shift+KeyB")), "Ctrl+Shift+KeyB");
    }
}
