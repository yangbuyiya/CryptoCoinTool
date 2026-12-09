use crypto_coin_tool::store::{Store, WindowSettings};
use serde::Deserialize;
use std::{sync::Mutex, time::Duration};
use tauri::{
    App, AppHandle, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalRect,
    Position, State, WebviewWindow, WindowEvent,
};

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
    let macos = cfg!(target_os = "macos");
    let saved = saved_position(&settings, macos);
    if let Some(saved) = saved {
        let logical_size = window
            .outer_size()?
            .to_logical::<f64>(window.scale_factor()?);
        let screens: Vec<_> = window
            .available_monitors()?
            .iter()
            .map(|monitor| Screen {
                bounds: PhysicalRect {
                    position: *monitor.position(),
                    size: *monitor.size(),
                },
                work_area: *monitor.work_area(),
                scale: monitor.scale_factor(),
            })
            .collect();
        if let Some(position) = restored_position(saved, logical_size, &screens, macos) {
            window.set_position(position)?;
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

pub fn save_current_position(window: &WebviewWindow) {
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    if let Ok(position) = window.outer_position() {
        if position.x <= -30_000 || position.y <= -30_000 {
            return;
        }
        let logical_position = if cfg!(target_os = "macos") {
            window.scale_factor().ok().map(|scale| {
                let logical = position.to_logical::<i32>(scale);
                [logical.x, logical.y]
            })
        } else {
            None
        };
        save_position(
            window.app_handle(),
            [position.x, position.y],
            logical_position,
        );
    }
}

fn save_position(app: &AppHandle, position: [i32; 2], logical_position: Option<[i32; 2]>) {
    let state = app.state::<Mutex<Store>>();
    let result = state.lock().unwrap().edit(|config| {
        config.window.position = Some(position);
        config.window.logical_position = logical_position;
        Ok(())
    });
    if let Err(error) = result {
        eprintln!("无法保存窗口位置：{error}");
    }
}

fn saved_position(settings: &WindowSettings, macos: bool) -> Option<Position> {
    if macos {
        if let Some([x, y]) = settings.logical_position {
            return Some(LogicalPosition::new(f64::from(x), f64::from(y)).into());
        }
    }
    settings
        .position
        .map(|[x, y]| PhysicalPosition::new(x, y).into())
}

struct Screen {
    bounds: PhysicalRect<i32, u32>,
    work_area: PhysicalRect<i32, u32>,
    scale: f64,
}

fn restored_position(
    saved: Position,
    logical_size: LogicalSize<f64>,
    screens: &[Screen],
    macos: bool,
) -> Option<Position> {
    let place_on = |screen: &Screen, keep_screen| {
        let saved = saved.to_physical::<i32>(screen.scale);
        let size = logical_size.to_physical::<u32>(screen.scale);
        let area = &screen.work_area;
        let [x, y] = fit_window(
            [saved.x, saved.y],
            [size.width, size.height],
            [area.position.x, area.position.y],
            [area.size.width, area.size.height],
            keep_screen,
        )?;
        let position = PhysicalPosition::new(x, y);
        // AppKit uses desktop points. Tao converts a physical argument using the
        // window's current screen, which can differ from the chosen screen.
        Some(if macos {
            position.to_logical::<f64>(screen.scale).into()
        } else {
            position.into()
        })
    };
    screens
        .iter()
        .find(|screen| {
            let saved = saved.to_physical::<i32>(screen.scale);
            let origin = screen.bounds.position;
            let size = screen.bounds.size;
            contains_point(
                [saved.x, saved.y],
                [origin.x, origin.y],
                [size.width, size.height],
            )
        })
        .and_then(|screen| place_on(screen, true))
        .or_else(|| screens.iter().find_map(|screen| place_on(screen, false)))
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
    use super::{contains_point, fit_window, restored_position, saved_position, Screen};
    use crypto_coin_tool::store::WindowSettings;
    use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalRect, PhysicalSize};

    #[test]
    fn restores_macos_points_on_the_original_screen_when_pixel_bounds_overlap() {
        let retina_bounds = PhysicalRect {
            position: PhysicalPosition::new(0, 0),
            size: PhysicalSize::new(2880, 1800),
        };
        let external_bounds = PhysicalRect {
            position: PhysicalPosition::new(1440, 0),
            size: PhysicalSize::new(1920, 1080),
        };
        let screens = [
            Screen {
                bounds: retina_bounds,
                work_area: retina_bounds,
                scale: 2.0,
            },
            Screen {
                bounds: external_bounds,
                work_area: external_bounds,
                scale: 1.0,
            },
        ];
        let settings = WindowSettings {
            position: Some([1600, 120]),
            logical_position: Some([1600, 120]),
            ..WindowSettings::default()
        };
        let window = LogicalSize::new(390.0, 480.0);
        let saved = saved_position(&settings, true).unwrap();
        assert_eq!(
            restored_position(saved, window, &screens, true),
            Some(LogicalPosition::new(1600.0, 120.0).into())
        );
        assert_eq!(restored_position(saved, window, &screens[..1], true), None);
    }

    #[test]
    fn converts_legacy_macos_pixels_with_the_destination_scale() {
        let bounds = PhysicalRect {
            position: PhysicalPosition::new(3840, 0),
            size: PhysicalSize::new(2880, 1800),
        };
        let screen = Screen {
            bounds,
            work_area: bounds,
            scale: 2.0,
        };
        let settings: WindowSettings = serde_json::from_str(r#"{"position":[4200,240]}"#).unwrap();
        let saved = saved_position(&settings, true).unwrap();
        assert_eq!(
            restored_position(saved, LogicalSize::new(390.0, 480.0), &[screen], true),
            Some(LogicalPosition::new(2100.0, 120.0).into())
        );
    }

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
