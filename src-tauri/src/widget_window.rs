use crypto_coin_tool::store::{DisplayPrefs, Store, WindowSettings};
use serde::Deserialize;
use std::{sync::Mutex, time::Duration};
use tauri::{App, Emitter, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent};

const MIN_OPACITY: u8 = 45;

#[derive(Clone, Copy)]
struct QuoteGeometry {
    position: PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    scale: f64,
}

#[derive(Default)]
struct Panels(Mutex<Option<QuoteGeometry>>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Panel {
    Quotes,
    Manage,
    Settings,
    Rules,
    Editor,
    History,
}

#[tauri::command]
pub fn set_panel(window: WebviewWindow, panel: Panel) -> tauri::Result<()> {
    let panels = window.state::<Panels>();
    let mut saved = panels.0.lock().unwrap();
    let target = match panel {
        Panel::Quotes => {
            if let Some(home) = *saved {
                window.set_position(home.position)?;
                window.set_size(home.size)?;
                *saved = None;
            }
            return Ok(());
        }
        Panel::Manage => [420.0, 340.0],
        Panel::Settings => [320.0, 260.0],
        Panel::Rules | Panel::History => [420.0, 388.0],
        Panel::Editor => [340.0, 300.0],
    };
    let current = window.outer_position()?;
    let inner = window.inner_size()?;
    let outer = window.outer_size()?;
    let scale = window.scale_factor()?;
    let home = *saved.get_or_insert(QuoteGeometry {
        position: current,
        size: inner,
        scale,
    });
    let monitor = window.current_monitor()?;
    let mut size = tauri::LogicalSize::new(target[0], target[1]).to_physical::<u32>(scale);
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let frame = [
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        ];
        size.width = size.width.min(area.size.width.saturating_sub(frame[0]));
        size.height = size.height.min(area.size.height.saturating_sub(frame[1]));
        if let Some([x, y]) = fit_window(
            [home.position.x, home.position.y],
            [size.width + frame[0], size.height + frame[1]],
            [area.position.x, area.position.y],
            [area.size.width, area.size.height],
            true,
        ) {
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }
    window.set_size(size)
}

#[tauri::command]
pub fn set_quote_preset(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    size: [u32; 2],
) -> Result<(), String> {
    if !matches!(size, [312, 180] | [280, 140]) {
        return Err("不支持的窗口尺寸".into());
    }
    let panels = window.state::<Panels>();
    let mut panel = panels.0.lock().unwrap();
    let home = panel.as_mut().ok_or("请从窗口设置选择尺寸")?;
    let physical = tauri::LogicalSize::new(size[0], size[1]).to_physical::<u32>(home.scale);
    let mut placement = home.position;
    let monitors = window.available_monitors().map_err(|e| e.to_string())?;
    if let Some(monitor) = monitors.iter().find(|m| {
        contains_point(
            [placement.x, placement.y],
            [m.position().x, m.position().y],
            [m.size().width, m.size().height],
        )
    }) {
        let area = monitor.work_area();
        let outer = window.outer_size().map_err(|e| e.to_string())?;
        let inner = window.inner_size().map_err(|e| e.to_string())?;
        if let Some([x, y]) = fit_window(
            [placement.x, placement.y],
            [
                physical.width + outer.width.saturating_sub(inner.width),
                physical.height + outer.height.saturating_sub(inner.height),
            ],
            [area.position.x, area.position.y],
            [area.size.width, area.size.height],
            true,
        ) {
            placement = PhysicalPosition::new(x, y);
        }
    }
    store.lock().unwrap().edit(|config| {
        config.window.size = Some(size);
        config.window.position = Some([placement.x, placement.y]);
        Ok(())
    })?;
    home.size = physical;
    home.position = placement;
    Ok(())
}

#[tauri::command]
pub fn window_settings(store: State<'_, Mutex<Store>>) -> WindowSettings {
    store.lock().unwrap().config().window.clone()
}

#[tauri::command]
pub fn display_prefs(store: State<'_, Mutex<Store>>) -> DisplayPrefs {
    store.lock().unwrap().config().display.clone()
}

#[tauri::command]
pub fn set_display_prefs(
    store: State<'_, Mutex<Store>>,
    prefs: DisplayPrefs,
) -> Result<DisplayPrefs, String> {
    store
        .lock()
        .unwrap()
        .edit(|config| {
            config.display = prefs.clone();
            Ok(config.display.clone())
        })
}

#[tauri::command]
pub fn set_window_settings(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    always_on_top: bool,
    opacity: u8,
) -> Result<WindowSettings, String> {
    if !(MIN_OPACITY..=100).contains(&opacity) {
        return Err("不透明度必须在 45% 到 100% 之间".into());
    }
    let old = store.lock().unwrap().config().window.always_on_top;
    window
        .set_always_on_top(always_on_top)
        .map_err(|e| e.to_string())?;
    let result = store.lock().unwrap().edit(|config| {
        config.window.always_on_top = always_on_top;
        config.window.opacity = opacity;
        Ok(config.window.clone())
    });
    if result.is_err() {
        let _ = window.set_always_on_top(old);
    }
    result
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Minimize,
    Exit,
}

#[tauri::command]
pub fn control_window(window: WebviewWindow, action: WindowAction) -> Result<(), String> {
    match action {
        WindowAction::Minimize => window.minimize().map_err(|error| error.to_string()),
        WindowAction::Exit => {
            exit_app(window.app_handle());
            Ok(())
        }
    }
}

pub fn exit_app(app: &tauri::AppHandle) {
    if let Err(error) = save_before_exit(app) {
        eprintln!("无法保存窗口位置：{error}");
    }
    app.exit(0);
}

pub fn save_before_exit(app: &tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let saved = *window.state::<Panels>().0.lock().unwrap();
        if let Some(home) = saved {
            let logical = home.size.to_logical::<u32>(home.scale);
            let store = app.state::<Mutex<Store>>();
            return store.lock().unwrap().edit(|c| {
                c.window.position = Some([home.position.x, home.position.y]);
                c.window.size = Some([logical.width, logical.height]);
                Ok(())
            });
        }
        return persist_current_position(&window);
    }
    Ok(())
}

pub fn setup(app: &App) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    app.manage(Panels::default());
    let settings = window_settings(app.state());
    window.set_always_on_top(settings.always_on_top)?;
    let size = settings.size.unwrap_or([312, 180]);
    let logical = tauri::LogicalSize::new(size[0].clamp(280, 16384), size[1].clamp(140, 16384));
    window.set_size(logical)?;
    if let Some(saved) = settings.position {
        let logical_size = window
            .outer_size()?
            .to_logical::<f64>(window.scale_factor()?);
        let monitors = window.available_monitors()?;
        let place_on = |monitor: &tauri::Monitor, keep_monitor| {
            let size = logical_size.to_physical::<u32>(monitor.scale_factor());
            let area = monitor.work_area();
            fit_window(
                saved,
                [size.width, size.height],
                [area.position.x, area.position.y],
                [area.size.width, area.size.height],
                keep_monitor,
            )
        };
        let position = monitors
            .iter()
            .find(|monitor| {
                let origin = monitor.position();
                let size = monitor.size();
                contains_point(saved, [origin.x, origin.y], [size.width, size.height])
            })
            .and_then(|monitor| place_on(monitor, true))
            .or_else(|| monitors.iter().find_map(|monitor| place_on(monitor, false)));
        if let Some([x, y]) = position {
            window.set_position(PhysicalPosition::new(x, y))?;
            window.set_size(logical)?;
        } else {
            window.center()?;
        }
    }
    let (positions, mut changes) = tokio::sync::watch::channel(());
    let moved_window = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) if position.x > -30_000 && position.y > -30_000 => {
            positions.send_replace(());
        }
        WindowEvent::Resized(_) => {
            if let Ok(minimized) = moved_window.is_minimized() {
                let _ = moved_window.emit("trend-minimized", minimized);
            }
            positions.send_replace(());
        }
        WindowEvent::CloseRequested { .. } => save_current_position(&moved_window),
        _ => {}
    });
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            while tokio::time::timeout(Duration::from_millis(250), changes.changed())
                .await
                .is_ok_and(|result| result.is_ok())
            {}
            changes.borrow_and_update();
            if let Some(window) = handle.get_webview_window("main") {
                save_current_position(&window);
            }
        }
    });
    Ok(())
}

fn save_current_position(window: &WebviewWindow) {
    if let Err(error) = persist_current_position(window) {
        eprintln!("无法保存窗口位置：{error}");
    }
}

fn persist_current_position(window: &WebviewWindow) -> Result<(), String> {
    if window.state::<Panels>().0.lock().unwrap().is_some() || window.is_minimized().unwrap_or(true)
    {
        return Ok(());
    }
    let Ok(position) = window.outer_position() else {
        return Ok(());
    };
    if position.x <= -30_000 || position.y <= -30_000 {
        return Ok(());
    }
    let (Ok(client), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return Ok(());
    };
    let logical = client.to_logical::<u32>(scale);
    let state = window.state::<Mutex<Store>>();
    let result = state.lock().unwrap().edit(|config| {
        config.window.position = Some([position.x, position.y]);
        config.window.size = Some([logical.width, logical.height]);
        Ok(())
    });
    result
}

fn contains_point(point: [i32; 2], origin: [i32; 2], size: [u32; 2]) -> bool {
    (0..2).all(|axis| {
        let offset = i64::from(point[axis]) - i64::from(origin[axis]);
        (0..i64::from(size[axis])).contains(&offset)
    })
}

fn fit_window(
    saved: [i32; 2],
    window: [u32; 2],
    origin: [i32; 2],
    area: [u32; 2],
    keep_monitor: bool,
) -> Option<[i32; 2]> {
    let fit = |axis: usize| {
        let start = i64::from(origin[axis]);
        let end = start + i64::from(area[axis]);
        let anchor = i64::from(saved[axis]);
        let length = i64::from(window[axis]);
        if !keep_monitor && (anchor >= end || anchor + length <= start) {
            return None;
        }
        i32::try_from(anchor.clamp(start, (end - length).max(start))).ok()
    };
    Some([fit(0)?, fit(1)?])
}

#[cfg(test)]
mod tests {
    use super::{contains_point, fit_window};
    use tauri::LogicalSize;

    #[test]
    fn restores_negative_monitor_positions_and_clamps_edges() {
        assert_eq!(
            fit_window([-1000, 80], [390, 480], [-1440, 0], [1440, 864], false),
            Some([-1000, 80])
        );
        assert_eq!(
            fit_window([1000, 680], [390, 480], [0, 0], [1200, 800], false),
            Some([810, 320])
        );
        assert_eq!(
            fit_window([-3000, 100], [390, 480], [0, 0], [1200, 800], false),
            None
        );
    }

    #[test]
    fn restores_in_destination_scale_and_preserves_the_anchor_monitor() {
        let saved = [5080, 1010];
        let size = LogicalSize::new(406.0, 489.0).to_physical::<u32>(2.0);
        assert_eq!(
            fit_window(
                saved,
                [size.width, size.height],
                [2560, 0],
                [3072, 1824],
                true
            ),
            Some([4820, 846])
        );
        let boundary = [2480, 170];
        assert!(contains_point(boundary, [0, 0], [2560, 1440]));
        assert!(!contains_point(boundary, [2560, 0], [3072, 1920]));
        assert_eq!(
            fit_window(boundary, [406, 489], [0, 0], [2560, 1392], true),
            Some([2154, 170])
        );
        assert_eq!(
            fit_window([40, 1410], [406, 489], [0, 0], [2560, 1392], true),
            Some([40, 903])
        );
    }
}
