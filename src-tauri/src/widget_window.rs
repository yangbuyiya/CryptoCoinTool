use crypto_coin_tool::store::{DisplayPrefs, Presentation, Store, WindowSettings};
use serde::Deserialize;
use std::{sync::Mutex, time::Duration};
use tauri::{
    App, AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewWindow,
    WindowEvent,
};

const MIN_OPACITY: u8 = 45;
/// 悬停卡片申报尺寸缺失时的兜底尺寸。
const CARD_DEFAULT: [f64; 2] = [300.0, 220.0];

#[derive(Clone, Copy)]
struct QuoteGeometry {
    position: PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
    scale: f64,
}

#[derive(Default)]
struct Panels(Mutex<PanelState>);

#[derive(Default)]
struct PanelState {
    home: Option<QuoteGeometry>,
    chart: Option<QuoteGeometry>,
    showing_chart: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Panel {
    Quotes,
    Card,
    Manage,
    Settings,
    Account,
    Rules,
    Chart,
    Focus,
    Editor,
    History,
}

/// 当前生效的展示模式：默认模式走原有几何，其余按右上角对齐。
fn presentation_of(store: State<'_, Mutex<Store>>) -> Presentation {
    store.lock().unwrap().config().display.presentation
}

fn window_minimum(free_resize: bool, chart: bool) -> Option<LogicalSize<u32>> {
    if free_resize {
        None
    } else if chart {
        Some(LogicalSize::new(640, 460))
    } else {
        Some(LogicalSize::new(280, 140))
    }
}

#[tauri::command]
pub fn set_panel(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    panel: Panel,
    size: Option<[f64; 2]>,
) -> tauri::Result<()> {
    let free_resize = window_settings(window.state()).free_resize;
    let stealth_anchor = presentation_of(store) != Presentation::Default;
    let panels = window.state::<Panels>();
    let mut saved = panels.0.lock().unwrap();
    let maximized = window.is_maximized()?;
    if saved.showing_chart && maximized {
        if matches!(panel, Panel::Focus) {
            return Ok(());
        }
        // Measure both frame and client in the restored state.
        window.unmaximize()?;
    }
    let current = QuoteGeometry {
        position: window.outer_position()?,
        size: window.inner_size()?,
        scale: window.scale_factor()?,
    };
    if saved.showing_chart && !window.is_minimized()? && !maximized {
        saved.chart = Some(current);
    }
    if saved.home.is_none() && matches!(panel, Panel::Quotes) {
        return Ok(());
    }
    let home = *saved.home.get_or_insert(current);
    let chart = matches!(panel, Panel::Chart | Panel::Focus);
    let previous = match panel {
        Panel::Quotes => Some(home),
        Panel::Chart | Panel::Focus => saved.chart,
        _ => None,
    };
    let anchor = if stealth_anchor {
        // 非默认模式：始终按「当前」右上角对齐。悬停展开卡片时记录的 home
        // 还是拖动前的位置；拖动卡片（或对话框）之后若沿用 home，收起时
        // 就会跳回拖动前，丢掉这次拖动。
        current
    } else {
        previous.unwrap_or(home)
    };
    let target = match panel {
        Panel::Quotes => home.logical(),
        Panel::Card => size
            .filter(|[width, height]| *width >= 80.0 && *height >= 40.0)
            .unwrap_or(CARD_DEFAULT),
        Panel::Chart | Panel::Focus => previous
            .map(QuoteGeometry::logical)
            .unwrap_or([800.0, 560.0]),
        Panel::Manage => [420.0, 340.0],
        Panel::Settings => [320.0, 290.0],
        Panel::Account => [540.0, 448.0],
        Panel::Rules | Panel::History => [420.0, 388.0],
        Panel::Editor => [340.0, 300.0],
    };
    let inner = current.size;
    let outer = window.outer_size()?;
    let monitors = window.available_monitors()?;
    let preferred = monitors.iter().find(|m| {
        contains_point(
            [anchor.position.x, anchor.position.y],
            [m.position().x, m.position().y],
            [m.size().width, m.size().height],
        )
    });
    let monitor = preferred
        .cloned()
        .or(window.current_monitor()?)
        .or(window.primary_monitor()?);
    let scale = monitor.as_ref().map_or(current.scale, |m| m.scale_factor());
    let mut size = LogicalSize::new(target[0], target[1]).to_physical::<u32>(scale);
    let mut minimum = window_minimum(free_resize, chart).map(|size| size.to_physical::<u32>(scale));
    if minimum.is_some() {
        window.set_min_size(None::<tauri::PhysicalSize<u32>>)?;
    }
    let anchor_width = anchor.size.width;
    let mut anchor = [anchor.position.x, anchor.position.y];
    if stealth_anchor {
        // 非默认模式与其卡片、对话框都按右上角对齐，顶部保持不动。
        anchor[0] = right_aligned_anchor(anchor[0], anchor_width, size.width);
    }
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let frame = [
            outer.width.saturating_sub(inner.width),
            outer.height.saturating_sub(inner.height),
        ];
        let work_width = area.size.width.saturating_sub(frame[0]);
        let work_height = area.size.height.saturating_sub(frame[1]);
        if let Some(minimum) = &mut minimum {
            minimum.width = minimum.width.min(work_width);
            minimum.height = minimum.height.min(work_height);
            size.width = size.width.max(minimum.width);
            size.height = size.height.max(minimum.height);
        }
        if previous.is_none() || minimum.is_some() {
            size.width = size.width.min(work_width);
            size.height = size.height.min(work_height);
        }
        if let Some([x, y]) = fit_window(
            anchor,
            [size.width + frame[0], size.height + frame[1]],
            [area.position.x, area.position.y],
            [area.size.width, area.size.height],
            true,
        ) {
            // Shrink before moving near a monitor edge. Moving the previous
            // large rectangle first can switch DPI on the adjacent display.
            if maximized || current.size.width > size.width || current.size.height > size.height {
                window.set_size(size)?;
            }
            window.set_position(PhysicalPosition::new(x, y))?;
        }
    }
    window.set_size(size)?;
    if minimum.is_some() {
        window.set_min_size(minimum)?;
    }
    saved.showing_chart = chart;
    if matches!(panel, Panel::Focus) {
        window.maximize()?;
    }
    if matches!(panel, Panel::Quotes) {
        saved.home = None;
    }
    Ok(())
}

impl QuoteGeometry {
    fn logical(self) -> [f64; 2] {
        let size = self.size.to_logical::<f64>(self.scale);
        [size.width, size.height]
    }
}

#[tauri::command]
pub fn set_quote_preset(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    size: [u32; 2],
) -> Result<(), String> {
    if presentation_of(store.clone()) != Presentation::Default {
        return Err("请先切换回默认模式，再调整窗口尺寸".into());
    }
    if !matches!(size, [312, 180] | [280, 140]) {
        return Err("不支持的窗口尺寸".into());
    }
    let panels = window.state::<Panels>();
    let mut panel = panels.0.lock().unwrap();
    let home = panel.home.as_mut().ok_or("请从窗口设置选择尺寸")?;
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

/// 非默认模式由前端按内容申报窗口尺寸：右上角保持不动，夹紧到工作区。
#[tauri::command]
pub fn fit_presentation(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    size: [f64; 2],
) -> Result<(), String> {
    if presentation_of(store.clone()) == Presentation::Default {
        return Err("默认模式不支持内容申报尺寸".into());
    }
    // 卡片或对话框打开时以面板尺寸为准，忽略申报。
    if window.state::<Panels>().0.lock().unwrap().home.is_some() {
        return Ok(());
    }
    let width = size[0].clamp(60.0, 640.0);
    let height = size[1].clamp(12.0, 240.0);
    resize_top_right(&window, LogicalSize::new(width, height))
}

/// 切换展示模式：保存配置、重排窗口、更新托盘菜单并广播事件。
pub fn switch_presentation(
    app: &AppHandle,
    presentation: Presentation,
) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("行情窗口不存在")?
        .clone();
    let store = app.state::<Mutex<Store>>();
    let previous = store.lock().unwrap().config().display.presentation;
    if previous == presentation {
        // 重复选择当前模式（托盘或设置页）：不重排，避免窗口跳回默认面板位置。
        return Ok(());
    }
    store.lock().unwrap().edit(|config| {
        config.display.presentation = presentation;
        Ok(())
    })?;
    window.state::<crate::account::Account>().stop(false);
    apply_presentation(&window, presentation, previous == Presentation::Default)?;
    crate::desktop::rebuild_tray_menu(app);
    let _ = app.emit("presentation-changed", presentation);
    Ok(())
}

/// 应用展示模式的窗口外观与几何：非默认模式关闭自由缩放和描边；
/// 面板栈复位，前端同步关闭对话框。从默认模式进入时与默认面板记录的
/// 右上角对齐；隐身形态之间切换时保持当前右上角，不跳位置。
fn apply_presentation(
    window: &WebviewWindow,
    presentation: Presentation,
    from_default: bool,
) -> Result<(), String> {
    {
        let panels = window.state::<Panels>();
        *panels.0.lock().unwrap() = PanelState::default();
    }
    match presentation.baseline_size() {
        Some((width, height)) => {
            window.set_resizable(false).map_err(|e| e.to_string())?;
            window.set_shadow(false).map_err(|e| e.to_string())?;
            window
                .set_min_size(None::<LogicalSize<u32>>)
                .map_err(|e| e.to_string())?;
            let (right, top) = if from_default {
                let settings = window_settings(window.state());
                saved_anchor(window, &settings)?
            } else {
                current_anchor(window)?
            };
            place_right_aligned(
                window,
                LogicalSize::new(f64::from(width), f64::from(height)),
                right,
                top,
            )
        }
        None => restore_default_geometry(window),
    }
}

/// 当前窗口的右上角（内尺寸口径，与 `resize_top_right` 一致）。
fn current_anchor(window: &WebviewWindow) -> Result<(i64, i32), String> {
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let inner = window.inner_size().map_err(|e| e.to_string())?;
    Ok((i64::from(position.x) + i64::from(inner.width), position.y))
}

/// 默认面板记录的右上角锚点：`config.window` 表示默认模式几何。
fn saved_anchor(
    window: &WebviewWindow,
    settings: &WindowSettings,
) -> Result<(i64, i32), String> {
    if let Some([x, y]) = settings.position {
        let width = settings.size.map_or(312, |[width, _]| width);
        return Ok((i64::from(x) + i64::from(width), y));
    }
    // 首次运行没有记录：用主显示器工作区右上角。
    let monitor = window.primary_monitor().map_err(|e| e.to_string())?;
    let area = monitor.as_ref().map(|monitor| monitor.work_area().clone());
    Ok(match area {
        Some(area) => (
            i64::from(area.position.x) + i64::from(area.size.width),
            area.position.y + 48,
        ),
        None => (1200, 48),
    })
}

/// 把窗口缩放到 logical 尺寸并让右上角对齐到 (right, top)，夹紧到所在工作区。
fn place_right_aligned(
    window: &WebviewWindow,
    logical: LogicalSize<f64>,
    right: i64,
    top: i32,
) -> Result<(), String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    resize_top_right_inner(window, logical.to_physical::<u32>(scale), right, top)
}

/// 行情主面板上按内容申报尺寸：右上角保持不动。
fn resize_top_right(window: &WebviewWindow, logical: LogicalSize<f64>) -> Result<(), String> {
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let size = logical.to_physical::<u32>(scale);
    let position = window.outer_position().map_err(|e| e.to_string())?;
    let current = window.inner_size().map_err(|e| e.to_string())?;
    let right = i64::from(position.x) + i64::from(current.width);
    resize_top_right_inner(window, size, right, position.y)
}

fn resize_top_right_inner(
    window: &WebviewWindow,
    size: tauri::PhysicalSize<u32>,
    right: i64,
    top: i32,
) -> Result<(), String> {
    let monitors = window.available_monitors().map_err(|e| e.to_string())?;
    let target_x = i32::try_from(right - i64::from(size.width)).unwrap_or(0);
    let preferred = monitors
        .iter()
        .find(|m| contains_point([target_x, top], [m.position().x, m.position().y], [m.size().width, m.size().height]))
        .cloned()
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    let mut anchor = [target_x, top];
    if let Some(area) = preferred.as_ref().map(|monitor| monitor.work_area()) {
        if let Some([x, y]) = fit_window(
            anchor,
            [size.width, size.height],
            [area.position.x, area.position.y],
            [area.size.width, area.size.height],
            true,
        ) {
            anchor = [x, y];
        }
    }
    window.set_size(size).map_err(|e| e.to_string())?;
    window
        .set_position(PhysicalPosition::new(anchor[0], anchor[1]))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 切回默认模式：恢复自由缩放、描边与 `config.window` 记录的几何。
fn restore_default_geometry(window: &WebviewWindow) -> Result<(), String> {
    let settings = window_settings(window.state());
    window.set_resizable(true).map_err(|e| e.to_string())?;
    window.set_shadow(true).map_err(|e| e.to_string())?;
    match window_minimum(settings.free_resize, false) {
        Some(minimum) => window
            .set_min_size(Some(minimum))
            .map_err(|e| e.to_string())?,
        None => window
            .set_min_size(None::<LogicalSize<u32>>)
            .map_err(|e| e.to_string())?,
    }
    place_at_saved(window, &settings).map_err(|e| e.to_string())
}

/// 按保存的位置与尺寸放置窗口（setup 与切回默认模式共用）。
fn place_at_saved(window: &WebviewWindow, settings: &WindowSettings) -> tauri::Result<()> {
    let [width, height] = settings
        .size
        .filter(|[width, height]| *width > 0 && *height > 0)
        .unwrap_or([312, 180]);
    let logical = LogicalSize::new(width, height);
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
    Ok(())
}

// 更新单个开关时保留其他控件和托盘刚刚写入的值。
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayPatch {
    show_change: Option<bool>,
    show_position_summary: Option<bool>,
    screenshot_protection: Option<bool>,
}

impl DisplayPatch {
    fn apply(self, display: &mut DisplayPrefs) {
        if let Some(value) = self.show_change {
            display.show_change = value;
        }
        if let Some(value) = self.show_position_summary {
            display.show_position_summary = value;
        }
        if let Some(value) = self.screenshot_protection {
            display.screenshot_protection = value;
        }
    }
}

#[tauri::command]
pub fn set_display_prefs(
    store: State<'_, Mutex<Store>>,
    prefs: DisplayPatch,
) -> Result<DisplayPrefs, String> {
    store.lock().unwrap().edit(|config| {
        prefs.apply(&mut config.display);
        Ok(config.display.clone())
    })
}

#[tauri::command]
pub fn set_window_settings(
    window: WebviewWindow,
    store: State<'_, Mutex<Store>>,
    always_on_top: bool,
    opacity: u8,
    global_opacity: bool,
    free_resize: bool,
) -> Result<WindowSettings, String> {
    if !(MIN_OPACITY..=100).contains(&opacity) {
        return Err("不透明度必须在 45% 到 100% 之间".into());
    }
    let old = window_settings(store.clone());
    let chart = window.state::<Panels>().0.lock().unwrap().showing_chart;
    window
        .set_always_on_top(always_on_top)
        .map_err(|e| e.to_string())?;
    if free_resize != old.free_resize {
        if let Err(error) = window.set_min_size(window_minimum(free_resize, chart)) {
            let _ = window.set_always_on_top(old.always_on_top);
            return Err(error.to_string());
        }
    }
    let result = store.lock().unwrap().edit(|config| {
        config.window.always_on_top = always_on_top;
        config.window.opacity = opacity;
        config.window.global_opacity = global_opacity;
        config.window.free_resize = free_resize;
        Ok(config.window.clone())
    });
    if result.is_err() {
        let _ = window.set_always_on_top(old.always_on_top);
        if free_resize != old.free_resize {
            let _ = window.set_min_size(window_minimum(old.free_resize, chart));
        }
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
        WindowAction::Minimize => {
            crate::account::visibility(&window, true);
            if let Err(error) = window.minimize() {
                crate::account::visibility(&window, false);
                return Err(error.to_string());
            }
            window.state::<crate::chart_stream::ChartStream>().stop();
            let _ = window.emit("trend-minimized", true);
            Ok(())
        }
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
        // 非默认模式不触碰 `config.window`：其中保存的是默认模式的几何。
        if window.state::<Mutex<Store>>().lock().unwrap().config().display.presentation
            != Presentation::Default
        {
            return Ok(());
        }
        let saved = window.state::<Panels>().0.lock().unwrap().home;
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
    let presentation = display_prefs(app.state()).presentation;
    window.set_always_on_top(settings.always_on_top)?;
    if let Some((width, height)) = presentation.baseline_size() {
        // 启动即处于非默认模式：关闭自由缩放与描边，与默认位置右上对齐。
        window.set_resizable(false)?;
        window.set_shadow(false)?;
        window.set_min_size(None::<LogicalSize<u32>>)?;
        let (right, top) = saved_anchor(&window, &settings).unwrap_or((1200, 48));
        if let Err(error) = place_right_aligned(
            &window,
            LogicalSize::new(f64::from(width), f64::from(height)),
            right,
            top,
        ) {
            eprintln!("无法按展示模式放置窗口：{error}");
        }
    } else {
        if let Some(minimum) = window_minimum(settings.free_resize, false) {
            window.set_min_size(Some(minimum))?;
        }
        place_at_saved(&window, &settings)?;
    }
    let (positions, mut changes) = tokio::sync::watch::channel(());
    let moved_window = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) if position.x > -30_000 && position.y > -30_000 => {
            positions.send_replace(());
        }
        WindowEvent::Resized(_) => {
            if let Ok(minimized) = moved_window.is_minimized() {
                crate::account::visibility(
                    &moved_window,
                    minimized || !moved_window.is_visible().unwrap_or(false),
                );
                if minimized {
                    moved_window
                        .state::<crate::chart_stream::ChartStream>()
                        .stop();
                }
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
    // 非默认模式的几何不写回：`config.window` 只表示默认模式的面板。
    if window
        .state::<Mutex<Store>>()
        .lock()
        .unwrap()
        .config()
        .display
        .presentation
        != Presentation::Default
    {
        return Ok(());
    }
    if window.state::<Panels>().0.lock().unwrap().home.is_some()
        || window.is_minimized().unwrap_or(true)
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

/// 右上角对齐：保持锚点右上角不动，换算新尺寸下的左上角 x。
fn right_aligned_anchor(anchor_x: i32, anchor_width: u32, new_width: u32) -> i32 {
    i32::try_from(
        i64::from(anchor_x) + i64::from(anchor_width) - i64::from(new_width),
    )
    .unwrap_or(anchor_x)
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
    use super::{contains_point, fit_window, right_aligned_anchor};
    use tauri::LogicalSize;

    #[test]
    fn display_switches_are_independent_of_other_settings() {
        let mut display = super::DisplayPrefs::default();
        assert!(!display.show_position_summary);
        assert!(!display.screenshot_protection);
        for patch in [
            r#"{"screenshotProtection":true}"#,
            r#"{"showPositionSummary":true}"#,
            r#"{"showChange":false}"#,
        ] {
            display.presentation = super::Presentation::Trace;
            serde_json::from_str::<super::DisplayPatch>(patch)
                .unwrap()
                .apply(&mut display);
        }
        assert_eq!(display.presentation, super::Presentation::Trace);
        assert!(display.screenshot_protection);
        serde_json::from_str::<super::DisplayPatch>(r#"{"screenshotProtection":false}"#)
            .unwrap()
            .apply(&mut display);
        assert!(!display.screenshot_protection);
        assert!(!display.show_change);
        assert!(display.show_position_summary);
    }

    #[test]
    fn right_alignment_keeps_the_top_right_corner_fixed() {
        // 默认面板右上角在 1000+312；低调/隐身条/痕迹各自对齐后顶部不动。
        assert_eq!(right_aligned_anchor(1000, 312, 164), 1148);
        assert_eq!(right_aligned_anchor(1000, 312, 156), 1156);
        assert_eq!(right_aligned_anchor(1000, 312, 142), 1170);
        // 卡片比锚点宽时向左扩展，右边缘仍在原处。
        assert_eq!(right_aligned_anchor(1000, 156, 300), 856);
        // 换算溢出时保留原锚点。
        assert_eq!(right_aligned_anchor(i32::MAX, u32::MAX, 1), i32::MAX);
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
