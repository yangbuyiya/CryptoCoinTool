use chrono::{Local, TimeZone};
use crypto_coin_tool::{market::Market, quotes::Row};
use std::{cell::Cell, io, ptr, slice};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};
use tauri::Manager;
use windows::Win32::{
    Foundation::HWND as ShellHwnd,
    System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    UI::{
        Shell::{
            ITaskbarList3, TaskbarList, THBF_ENABLED, THBF_HIDDEN, THBN_CLICKED, THB_FLAGS,
            THB_ICON, THB_TOOLTIP, THUMBBUTTON,
        },
        WindowsAndMessaging::HICON as ShellIcon,
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, PostMessageW, RegisterWindowMessageW, WM_APP, WM_COMMAND,
};

#[derive(Clone, Default, PartialEq)]
struct Preview {
    first: Option<Row>,
    count: usize,
    /// 隐身模式下只画应用名，不显示任何行情内容。
    neutral: bool,
}
static PREVIEW: Mutex<Preview> = Mutex::new(Preview {
    first: None,
    count: 0,
    neutral: false,
});
const REFRESH_PREVIEW: u32 = WM_APP + 73;
const RETRY_ID: u32 = 41;

struct Toolbar {
    api: ITaskbarList3,
    icon: ShellIcon,
    visible: bool,
}
impl Drop for Toolbar {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.icon.0);
        }
    }
}
thread_local! {
    static TOOLBAR: RefCell<Option<Toolbar>> = const { RefCell::new(None) };
    static MARKET: RefCell<Option<Arc<Market>>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub fn update(window: &tauri::WebviewWindow, rows: &[Row], neutral: bool) {
    let data = Preview {
        first: rows.first().cloned(),
        count: rows.len(),
        neutral,
    };
    let mut current = PREVIEW.lock().unwrap();
    if *current == data {
        return;
    }
    *current = data;
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            PostMessageW(hwnd.0, REFRESH_PREVIEW, 0, 0);
        }
    }
}

fn retry_icon() -> ShellIcon {
    let pattern: [u16; 16] = [
        0, 0x07c0, 0x1ff0, 0x3838, 0x300c, 0x600e, 0x600f, 0x003f, 0x001e, 0x000c, 0x6000, 0x300c,
        0x3838, 0x1ff0, 0x07c0, 0,
    ];
    let xor: Vec<u8> = pattern.iter().flat_map(|v| v.to_be_bytes()).collect();
    let mask: Vec<u8> = xor.iter().map(|v| !v).collect();
    ShellIcon(unsafe { CreateIcon(ptr::null_mut(), 16, 16, 1, 1, mask.as_ptr(), xor.as_ptr()) })
}

fn refresh_toolbar(hwnd: HWND, stale: bool) {
    TOOLBAR.with_borrow_mut(|slot| unsafe {
        let mut btn = THUMBBUTTON {
            dwMask: THB_FLAGS | THB_TOOLTIP | THB_ICON,
            iId: RETRY_ID,
            dwFlags: if stale { THBF_ENABLED } else { THBF_HIDDEN },
            ..Default::default()
        };
        let mut tip = [0_u16; 260];
        for (to, from) in tip.iter_mut().zip("重试行情连接".encode_utf16()) {
            *to = from;
        }
        btn.szTip = tip;
        if let Some(bar) = slot {
            if bar.visible != stale {
                btn.hIcon = bar.icon;
                if bar
                    .api
                    .ThumbBarUpdateButtons(ShellHwnd(hwnd), &[btn])
                    .is_ok()
                {
                    bar.visible = stale;
                }
            }
        } else if let Ok(api) =
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            if api.HrInit().is_err() {
                return;
            }
            let bar = Toolbar {
                api,
                icon: retry_icon(),
                visible: stale,
            };
            btn.hIcon = bar.icon;
            if bar.api.ThumbBarAddButtons(ShellHwnd(hwnd), &[btn]).is_ok() {
                *slot = Some(bar);
            }
        }
    });
}

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DwmInvalidateIconicBitmaps, DwmSetIconicLivePreviewBitmap, DwmSetIconicThumbnail,
            DwmSetWindowAttribute, DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP,
        },
        Gdi::{
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
            GdiFlush, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO,
            BI_RGB, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX,
            DT_RIGHT, DT_SINGLELINE, FW_SEMIBOLD, HBITMAP, HDC, TRANSPARENT,
        },
    },
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            SIZE_MINIMIZED, WM_DWMSENDICONICLIVEPREVIEWBITMAP, WM_DWMSENDICONICTHUMBNAIL,
            WM_NCDESTROY, WM_SETTEXT, WM_SIZE,
        },
    },
};

const SUBCLASS: usize = 1;
const TEXT_FLAGS: u32 = DT_NOPREFIX | DT_SINGLELINE;

// Only the main window installs this callback, on its owning UI thread.
thread_local! {
    static ICONIC: Cell<bool> = const { Cell::new(false) };
    static PROTECTED: Cell<bool> = const { Cell::new(false) };
}

// The subclass and this callback both run on the HWND's owning thread.
pub fn protect(window: &tauri::WebviewWindow, enabled: bool) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        let Ok(hwnd) = target.hwnd() else { return };
        PROTECTED.set(enabled);
        let iconic = enabled || target.is_minimized().unwrap_or(true);
        ICONIC.set(set_iconic(hwnd.0, iconic) && iconic);
        unsafe {
            let _ = DwmInvalidateIconicBitmaps(hwnd.0);
        }
    });
}

pub fn install(window: &tauri::WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = window.hwnd()?.0;
    MARKET.with_borrow_mut(|m| *m = Some(window.state::<Arc<Market>>().inner().clone()));
    let message: Vec<_> = "TaskbarButtonCreated\0".encode_utf16().collect();
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(message.as_ptr()) });
    // setup runs on the UI thread, which owns this HWND and dispatches its messages.
    if unsafe { SetWindowSubclass(hwnd, Some(window_message), SUBCLASS, 0) } == 0 {
        return Err(io::Error::other("无法安装任务栏预览回调").into());
    }
    Ok(())
}

unsafe extern "system" fn window_message(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    _data: usize,
) -> LRESULT {
    // For WM_SETTEXT, read the title only after the original window procedure has applied it.
    unsafe {
        if msg == TASKBAR_CREATED.get() && msg != 0 {
            TOOLBAR.with_borrow_mut(|slot| *slot = None);
            refresh_toolbar(
                hwnd,
                PREVIEW
                    .lock()
                    .unwrap()
                    .first
                    .as_ref()
                    .is_some_and(|r| r.stale),
            );
        }
        if msg == REFRESH_PREVIEW {
            if ICONIC.get() {
                refresh_toolbar(
                    hwnd,
                    PREVIEW
                        .lock()
                        .unwrap()
                        .first
                        .as_ref()
                        .is_some_and(|r| r.stale),
                );
                let _ = DwmInvalidateIconicBitmaps(hwnd);
            }
            return 0;
        }
        if msg == WM_COMMAND
            && wparam as u32 & 0xffff == RETRY_ID
            && (wparam >> 16) as u32 == THBN_CLICKED
        {
            MARKET.with_borrow(|m| {
                if let Some(m) = m {
                    m.retry();
                }
            });
            return 0;
        }
        if msg == WM_DWMSENDICONICLIVEPREVIEWBITMAP && PROTECTED.get() {
            let data = Preview {
                neutral: true,
                ..Default::default()
            };
            if let Some(bitmap) = render(&data, [280, 140], GetDpiForWindow(hwnd)) {
                let _ = DwmSetIconicLivePreviewBitmap(hwnd, bitmap.0, ptr::null(), 0);
            }
            return 0;
        }
        if msg == WM_DWMSENDICONICTHUMBNAIL && ICONIC.get() {
            let data = if PROTECTED.get() {
                Preview {
                    neutral: true,
                    ..Default::default()
                }
            } else {
                PREVIEW.lock().unwrap().clone()
            };
            if let Some(bitmap) = render(&data, thumbnail_bounds(lparam), GetDpiForWindow(hwnd)) {
                if DwmSetIconicThumbnail(hwnd, bitmap.0, 0) >= 0 {
                    #[cfg(debug_assertions)]
                    if let Some(config) = std::env::var_os("CRYPTO_COIN_TOOL_TEST_CONFIG")
                        .filter(|_| std::env::var_os("CRYPTO_COIN_TOOL_TRACE_PREVIEW").is_some())
                    {
                        let path =
                            std::path::PathBuf::from(config).with_file_name("taskbar-preview.json");
                        let toolbar = TOOLBAR.with_borrow(|s| s.as_ref().map(|b| b.visible));
                        let trace = serde_json::json!({"first": data.first, "count":data.count, "neutral":data.neutral, "bounds":thumbnail_bounds(lparam),"dpi":GetDpiForWindow(hwnd),"retry":toolbar});
                        let _ = std::fs::write(path, trace.to_string());
                    }
                    return 0;
                }
            }
            if PROTECTED.get() {
                return 0;
            }
            // Let the system provide its normal thumbnail if this request cannot be rendered.
            ICONIC.set(false);
            set_iconic(hwnd, false);
            let _ = DwmInvalidateIconicBitmaps(hwnd);
        }
        if msg == WM_NCDESTROY {
            ICONIC.set(false);
            TOOLBAR.with_borrow_mut(|s| *s = None);
            MARKET.with_borrow_mut(|m| *m = None);
            RemoveWindowSubclass(hwnd, Some(window_message), subclass);
        }
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        match msg {
            WM_SIZE => {
                let minimized = wparam == SIZE_MINIMIZED as usize;
                let iconic = minimized || PROTECTED.get();
                if iconic != ICONIC.get() {
                    let enabled = set_iconic(hwnd, iconic);
                    ICONIC.set(iconic && enabled);
                    if minimized {
                        refresh_toolbar(
                            hwnd,
                            PREVIEW
                                .lock()
                                .unwrap()
                                .first
                                .as_ref()
                                .is_some_and(|r| r.stale),
                        );
                    }
                    let _ = DwmInvalidateIconicBitmaps(hwnd);
                }
            }
            WM_SETTEXT if ICONIC.get() => {
                let _ = DwmInvalidateIconicBitmaps(hwnd);
            }
            _ => {}
        }
        result
    }
}

fn set_iconic(hwnd: HWND, enabled: bool) -> bool {
    let set = |attribute: i32, value: i32| unsafe {
        DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), 4) >= 0
    };
    let value = i32::from(enabled);
    let has_bitmap = set(DWMWA_HAS_ICONIC_BITMAP, value);
    let force = set(DWMWA_FORCE_ICONIC_REPRESENTATION, value);
    if enabled && !(has_bitmap && force) {
        let _ = set(DWMWA_HAS_ICONIC_BITMAP, 0);
        let _ = set(DWMWA_FORCE_ICONIC_REPRESENTATION, 0);
    }
    has_bitmap && force
}

fn thumbnail_bounds(lparam: LPARAM) -> [u32; 2] {
    // DWM packs max width into HIWORD and max height into LOWORD.
    [((lparam as u32) >> 16) & 0xffff, (lparam as u32) & 0xffff]
}

struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        unsafe { DeleteDC(self.0) };
    }
}

fn render(data: &Preview, max_size: [u32; 2], dpi: u32) -> Option<Bitmap> {
    let scale = |value| value * dpi.clamp(96, 384) / 96;
    let width = scale(312).min(max_size[0]) as i32;
    let height = scale(152).min(max_size[1]) as i32;
    let pad = scale(10).min(width.min(height) as u32 / 8) as i32;
    if width < 35 || height < 22 {
        return None;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let mut bits = ptr::null_mut();

    // The bitmap owns its pixel memory until DeleteObject. GdiFlush completes drawing
    // before the buffer is read directly and made opaque again.
    unsafe {
        let bitmap = CreateDIBSection(
            ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            ptr::null_mut(),
            0,
        );
        if bitmap.is_null() {
            return None;
        }
        let bitmap = Bitmap(bitmap);
        let dc = MemoryDc(CreateCompatibleDC(ptr::null_mut()));
        if dc.0.is_null() || bits.is_null() {
            return None;
        }
        let previous = SelectObject(dc.0, bitmap.0);
        if previous.is_null() {
            return None;
        }
        let len = (width * height * 4) as usize;
        let pixels = slice::from_raw_parts_mut(bits.cast::<u8>(), len)
            .as_chunks_mut::<4>()
            .0;
        pixels.fill([45, 34, 30, 255]);
        let stride = width as usize;
        if data.first.as_ref().is_some_and(|row| row.stale) {
            pixels[..stride * (height * 26 / 152) as usize].fill([23, 44, 58, 255]);
        }
        let divider = stride * (height * 111 / 152) as usize;
        pixels[divider + pad as usize..divider + stride - pad as usize].fill([57, 46, 42, 255]);

        SetBkMode(dc.0, TRANSPARENT as i32);
        let line =
            |text: &str, left: i32, top: i32, right: i32, bottom: i32, size: i32, align, color| {
                let at = |p: i32| p * height / 152;
                let bounds = RECT {
                    left,
                    top: at(top),
                    right,
                    bottom: at(bottom),
                };
                SetTextColor(dc.0, color);
                let wide: Vec<_> = text.encode_utf16().collect();
                draw_fitted(dc.0, &wide, bounds, at(size).max(8), align)
            };
        let fg = 0x00f4edeb;
        let muted = 0x00a79a95;
        let amber = 0x0042b4ff;
        let x = width - pad;
        if data.neutral {
            // 隐身模式：缩略图只有应用名与恢复提示，不出现任何行情内容。
            line("刻度 TICK", pad, 24, x, 68, 16, DT_LEFT, fg);
            line(
                "点击任务栏图标恢复小窗",
                pad,
                78,
                x,
                118,
                11,
                DT_CENTER,
                muted,
            );
            SelectObject(dc.0, previous);
            GdiFlush();
            for pixel in slice::from_raw_parts_mut(bits.cast::<u8>(), len)
                .as_chunks_mut::<4>()
                .0
            {
                pixel[3] = 255;
            }
            return Some(bitmap);
        }
        if let Some(row) = &data.first {
            let time = row
                .time_ms
                .and_then(|ms| Local.timestamp_millis_opt(ms as i64).single())
                .map(|t| t.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "—".into());
            if row.stale {
                line(
                    &format!("行情已过期 · 最后更新 {time}"),
                    pad,
                    2,
                    x,
                    24,
                    10,
                    DT_LEFT,
                    amber,
                );
            } else {
                let status = if row.price.is_none() {
                    "等待报价"
                } else {
                    match row.connection {
                        crypto_coin_tool::market::Connection::Live => "实时",
                        crypto_coin_tool::market::Connection::Snapshot => "快照",
                        _ => "连接中",
                    }
                };
                line(
                    "刻度 TICK",
                    pad,
                    4,
                    width * 40 / 100,
                    24,
                    10,
                    DT_LEFT,
                    muted,
                );
                line(
                    &format!("●  {status} · 自选 {}", data.count),
                    width * 43 / 100,
                    4,
                    x,
                    24,
                    10,
                    DT_LEFT,
                    muted,
                );
            }
            line(
                &format!("{} / USDT · {}", row.base, row.exchange.name()),
                pad,
                29,
                x,
                51,
                12,
                DT_LEFT,
                fg,
            );
            line(
                row.price.as_deref().unwrap_or("等待报价…"),
                pad,
                51,
                x,
                88,
                25,
                DT_RIGHT,
                fg,
            );
            let change = row.change.as_deref().unwrap_or("—").replace('-', "−");
            let tone = if row.stale || row.change.is_none() || change == "+0.00%" {
                muted
            } else if row.negative {
                0x009aa626
            } else {
                0x005053ef
            };
            line(&change, pad, 88, x, 110, 14, DT_RIGHT, tone);
            if row.stale {
                line(
                    "最后价格 · 非实时，报价未刷新",
                    pad,
                    112,
                    x,
                    132,
                    10,
                    DT_LEFT,
                    amber,
                );
            } else {
                line(
                    "24h 涨跌 · 单位 USDT",
                    pad,
                    112,
                    width * 54 / 100,
                    132,
                    10,
                    DT_LEFT,
                    muted,
                );
                line(
                    &format!("更新于 {time}"),
                    width * 54 / 100,
                    112,
                    x,
                    132,
                    10,
                    DT_RIGHT,
                    muted,
                );
            }
            line(
                if row.stale {
                    "保留最后价 · 提醒暂停"
                } else {
                    "点击任务栏图标恢复小窗"
                },
                pad,
                131,
                x,
                150,
                10,
                DT_LEFT,
                if row.stale { amber } else { muted },
            );
        } else {
            line("刻度 TICK", pad, 8, x, 43, 14, DT_LEFT, fg);
            line("还没有自选币种", pad, 44, x, 101, 18, DT_CENTER, fg);
            line(
                "点击任务栏图标添加币种",
                pad,
                107,
                x,
                145,
                11,
                DT_CENTER,
                muted,
            );
        }
        SelectObject(dc.0, previous);
        GdiFlush();
        for pixel in slice::from_raw_parts_mut(bits.cast::<u8>(), len)
            .as_chunks_mut::<4>()
            .0
        {
            pixel[3] = 255;
        }
        Some(bitmap)
    }
}

fn draw_fitted(dc: HDC, title: &[u16], content: RECT, max_font: i32, align: u32) -> bool {
    let face: Vec<_> = "Segoe UI\0".encode_utf16().collect();
    let length = title.len() as i32;
    for px in (5..=max_font).rev() {
        unsafe {
            let font = CreateFontW(
                -px,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                ANTIALIASED_QUALITY.into(),
                0,
                face.as_ptr(),
            );
            if font.is_null() {
                continue;
            }
            let old_font = SelectObject(dc, font);
            if old_font.is_null() {
                DeleteObject(font);
                continue;
            }
            let mut bounds = content;
            let text_height = DrawTextW(
                dc,
                title.as_ptr(),
                length,
                &mut bounds,
                TEXT_FLAGS | DT_CALCRECT,
            );
            let available_height = content.bottom - content.top;
            let fits =
                text_height > 0 && text_height <= available_height && bounds.right <= content.right;
            let drawn = if fits {
                let mut aligned = content;
                aligned.top += (available_height - text_height) / 2;
                DrawTextW(dc, title.as_ptr(), length, &mut aligned, TEXT_FLAGS | align) > 0
            } else {
                false
            };
            SelectObject(dc, old_font);
            DeleteObject(font);
            if drawn {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{GetObjectW, BITMAP};

    #[test]
    fn preview_fits_dwm_limits_at_standard_and_high_dpi() {
        let preview = Preview {
            first: Some(Row {
                exchange: crypto_coin_tool::store::Exchange::Okx,
                symbol: "SHIB-USDT".into(),
                base: "SHIB".into(),
                price: Some("0.00000001234567".into()),
                change: Some("-23.45%".into()),
                negative: true,
                stale: true,
                time_ms: Some(1000),
                connection: crypto_coin_tool::market::Connection::Offline,
                spark: None,
            }),
            count: 3,
            neutral: false,
        };
        for (dpi, width, height) in [(96, 150, 94), (144, 225, 141), (192, 300, 188)] {
            let bounds = thumbnail_bounds(((width << 16) | height) as isize);
            let bitmap = render(&preview, bounds, dpi).expect("完整报价应可渲染");
            let mut size = BITMAP::default();
            unsafe {
                assert_ne!(
                    GetObjectW(
                        bitmap.0,
                        std::mem::size_of_val(&size) as i32,
                        (&raw mut size).cast()
                    ),
                    0
                );
            }
            assert_eq!(size.bmBitsPixel, 32);
            assert!(size.bmWidth <= width && size.bmHeight <= height);
        }
    }

    #[test]
    fn neutral_preview_renders_without_market_content() {
        let preview = Preview {
            first: Some(Row {
                exchange: crypto_coin_tool::store::Exchange::Binance,
                symbol: "BTCUSDT".into(),
                base: "BTC".into(),
                price: Some("123,456.78".into()),
                change: Some("+2.00%".into()),
                negative: false,
                stale: false,
                time_ms: Some(1000),
                connection: crypto_coin_tool::market::Connection::Live,
                spark: None,
            }),
            count: 5,
            neutral: true,
        };
        for dpi in [96, 144, 192] {
            let bitmap = render(&preview, [150, 94], dpi).expect("中性预览应可渲染");
            let mut size = BITMAP::default();
            unsafe {
                assert_ne!(
                    GetObjectW(
                        bitmap.0,
                        std::mem::size_of_val(&size) as i32,
                        (&raw mut size).cast()
                    ),
                    0
                );
            }
            assert!(size.bmWidth <= 150 && size.bmHeight <= 94);
        }
    }

    #[test]
    #[ignore = "requires a Windows Desktop Window Manager session"]
    fn dwm_accepts_thumbnails_for_an_owned_window() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW,
        };
        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        let title: Vec<_> = "BTC 123,456.78 +23.45%\0".encode_utf16().collect();
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                400,
                300,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!window.is_null());
        let enabled = set_iconic(window, true);
        let mut statuses = Vec::new();
        for dpi in [96, 144, 192] {
            // Without a shell thumbnail request DWM uses its default size limit.
            let image = render(&Preview::default(), [150, 94], dpi).unwrap();
            statuses.push(unsafe { DwmSetIconicThumbnail(window, image.0, 0) });
            unsafe { DwmInvalidateIconicBitmaps(window) };
        }
        let restored = set_iconic(window, false);
        unsafe { DestroyWindow(window) };
        assert!(enabled && restored, "设置和清理 DWM 预览属性失败");
        assert!(
            statuses.iter().all(|status| *status >= 0),
            "DWM 拒绝缩略图 {statuses:?}"
        );
    }
}
