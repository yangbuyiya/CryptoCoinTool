use crypto_coin_tool::store::{Store, WindowSettings};
use serde::Deserialize;
use std::{sync::Mutex, time::Duration};
use tauri::{App, AppHandle, Manager, PhysicalPosition, State, WebviewWindow, WindowEvent};

const MIN_OPACITY: u8 = 45;

#[tauri::command]
pub fn window_settings(store: State<'_, Mutex<Store>>) -> WindowSettings {
    store.lock().unwrap().config().window.clone()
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
            save_current_position(&window);
            window.app_handle().exit(0);
            Ok(())
        }
    }
}

pub fn setup(app: &App) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let settings = window_settings(app.state());
    window.set_always_on_top(settings.always_on_top)?;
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
        } else {
            window.center()?;
        }
    }
    let (positions, mut changes) = tokio::sync::watch::channel(None::<[i32; 2]>);
    let moved_window = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) if position.x > -30_000 && position.y > -30_000 => {
            positions.send_replace(Some([position.x, position.y]));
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
            let position = *changes.borrow_and_update();
            if let (Some(position), Some(window)) = (position, handle.get_webview_window("main")) {
                if !window.is_minimized().unwrap_or(true) {
                    save_position(&handle, position);
                }
            }
        }
    });
    Ok(())
}

pub fn save_current_position(window: &WebviewWindow) {
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    if let Ok(position) = window.outer_position() {
        save_position(window.app_handle(), [position.x, position.y]);
    }
}

fn save_position(app: &AppHandle, position: [i32; 2]) {
    let state = app.state::<Mutex<Store>>();
    let result = state.lock().unwrap().edit(|config| {
        config.window.position = Some(position);
        Ok(())
    });
    if let Err(error) = result {
        eprintln!("无法保存窗口位置：{error}");
    }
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
