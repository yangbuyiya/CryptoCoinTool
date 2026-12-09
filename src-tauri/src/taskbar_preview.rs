use std::{cell::Cell, io, ptr, slice};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DwmInvalidateIconicBitmaps, DwmSetIconicThumbnail, DwmSetWindowAttribute,
            DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP,
        },
        Gdi::{
            CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
            GdiFlush, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO,
            BI_RGB, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER, DT_NOPREFIX,
            DT_WORDBREAK, FW_SEMIBOLD, HBITMAP, HDC, TRANSPARENT,
        },
    },
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowTextW, SIZE_MINIMIZED, WM_DWMSENDICONICTHUMBNAIL, WM_NCDESTROY, WM_SETTEXT,
            WM_SIZE,
        },
    },
};

const SUBCLASS: usize = 1;
const TEXT_FLAGS: u32 = DT_CENTER | DT_NOPREFIX | DT_WORDBREAK;

// Only the main window installs this callback, on its owning UI thread.
thread_local! {
    static ICONIC: Cell<bool> = const { Cell::new(false) };
}

pub fn install(window: &tauri::WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    let hwnd = window.hwnd()?.0;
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
        if msg == WM_DWMSENDICONICTHUMBNAIL && ICONIC.get() {
            let mut title = [0_u16; 256];
            let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
            let max_size = thumbnail_bounds(lparam);
            if len > 0 {
                if let Some(bitmap) =
                    render(&title[..len as usize], max_size, GetDpiForWindow(hwnd))
                {
                    if DwmSetIconicThumbnail(hwnd, bitmap.0, 0) >= 0 {
                        return 0;
                    }
                }
            }
            // Let the system provide its normal thumbnail if this request cannot be rendered.
            ICONIC.set(false);
            set_iconic(hwnd, false);
            let _ = DwmInvalidateIconicBitmaps(hwnd);
        }
        if msg == WM_NCDESTROY {
            ICONIC.set(false);
            RemoveWindowSubclass(hwnd, Some(window_message), subclass);
        }
        let result = DefSubclassProc(hwnd, msg, wparam, lparam);
        match msg {
            WM_SIZE => {
                let minimized = wparam == SIZE_MINIMIZED as usize;
                if minimized != ICONIC.get() {
                    let enabled = set_iconic(hwnd, minimized);
                    ICONIC.set(minimized && enabled);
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

fn render(title: &[u16], max_size: [u32; 2], dpi: u32) -> Option<Bitmap> {
    let scale = |value| value * dpi.clamp(96, 384) / 96;
    let width = scale(320).min(max_size[0]) as i32;
    let height = scale(100).min(max_size[1]) as i32;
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
        slice::from_raw_parts_mut(bits.cast::<u8>(), len)
            .as_chunks_mut::<4>()
            .0
            .fill([32, 24, 18, 255]);

        SetBkMode(dc.0, TRANSPARENT as i32);
        SetTextColor(dc.0, 0x00f9f5f1);
        let content = RECT {
            left: pad,
            top: pad,
            right: width - pad,
            bottom: height - pad,
        };
        let drawn = draw_fitted(dc.0, title, content, scale(22) as i32);
        SelectObject(dc.0, previous);
        GdiFlush();
        for pixel in slice::from_raw_parts_mut(bits.cast::<u8>(), len)
            .as_chunks_mut::<4>()
            .0
        {
            pixel[3] = 255;
        }
        drawn.then_some(bitmap)
    }
}

fn draw_fitted(dc: HDC, title: &[u16], content: RECT, max_font: i32) -> bool {
    let face: Vec<_> = "Segoe UI\0".encode_utf16().collect();
    let length = title.len() as i32;
    for px in (10..=max_font).rev().step_by(2) {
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
                DrawTextW(dc, title.as_ptr(), length, &mut aligned, TEXT_FLAGS) > 0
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
        let title: Vec<_> = "BTC 123,456.789123 +23.45% · 已过期"
            .encode_utf16()
            .collect();
        for (dpi, width, height) in [(96, 150, 94), (144, 225, 141), (192, 300, 188)] {
            let bounds = thumbnail_bounds(((width << 16) | height) as isize);
            let bitmap = render(&title, bounds, dpi).expect("完整报价应可渲染");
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
            let image = render(&title[..title.len() - 1], [150, 94], dpi).unwrap();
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
