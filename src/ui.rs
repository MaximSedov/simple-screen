use crate::{bitmap::wide, geometry::Area};
use native_windows_gui as nwg;
use std::{
    mem::zeroed,
    ptr::{null, null_mut},
};
use winapi::{
    shared::windef::{HDC, HWND},
    um::{wingdi::*, winuser::*},
};

pub const WHITE: u32 = 0xffffff;
pub const INK: u32 = 0x382231;
pub const ACCENT: u32 = 0xd83972;
pub const BOARD: u32 = 0xeee9ec;

pub fn hwnd(h: &nwg::ControlHandle) -> HWND {
    h.hwnd().unwrap()
}
pub fn dpi(h: HWND) -> i32 {
    unsafe { GetDpiForWindow(h) }.max(96) as i32
}
pub fn px(n: i32, d: i32) -> i32 {
    (n * d + 48) / 96
}
pub fn client(h: HWND) -> Area {
    unsafe {
        let mut r = zeroed();
        GetClientRect(h, &mut r);
        Area::new(0, 0, r.right, r.bottom)
    }
}
pub fn redraw(h: HWND) {
    unsafe {
        InvalidateRect(h, null(), 0);
    }
}
// WebView2 can composite over sibling HWNDs even when the canvas is first in z-order.
// The webview fills the parent client area, so both regions use client pixels.
pub fn clip_webview_around_canvas(webview: HWND, client: Area, canvas: Area) {
    unsafe {
        let region = CreateRectRgnIndirect(&client.rect());
        if region.is_null() {
            return;
        }
        let hole = CreateRectRgnIndirect(&canvas.rect());
        if !hole.is_null() {
            let combined = CombineRgn(region, region, hole, RGN_DIFF);
            DeleteObject(hole as _);
            if combined != 0 && SetWindowRgn(webview, region, 1) != 0 {
                return; // Windows owns the installed region.
            }
        }
        DeleteObject(region as _);
    }
}
pub fn place(h: HWND, area: Area) {
    unsafe {
        SetWindowPos(
            h,
            null_mut(),
            area.x,
            area.y,
            area.w,
            area.h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
pub fn size_client(h: HWND, w: i32, height: i32) {
    let d = dpi(h);
    unsafe {
        let mut r = Area::new(0, 0, px(w, d), px(height, d)).rect();
        AdjustWindowRectExForDpi(
            &mut r,
            GetWindowLongW(h, GWL_STYLE) as _,
            0,
            GetWindowLongW(h, GWL_EXSTYLE) as _,
            d as _,
        );
        let mut mon: MONITORINFO = zeroed();
        mon.cbSize = std::mem::size_of::<MONITORINFO>() as _;
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mon);
        let work = mon.rcWork;
        let width = (r.right - r.left).min(work.right - work.left);
        let height = (r.bottom - r.top).min(work.bottom - work.top);
        place(
            h,
            Area::new(
                work.left + (work.right - work.left - width) / 2,
                work.top + (work.bottom - work.top - height) / 2,
                width,
                height,
            ),
        );
    }
}
pub fn paint(h: HWND, draw: impl FnOnce(HDC)) {
    unsafe {
        let mut ps = zeroed();
        let dc = BeginPaint(h, &mut ps);
        if !dc.is_null() {
            draw(dc);
        }
        EndPaint(h, &ps);
    }
}
pub fn fill(dc: HDC, r: Area, color: u32) {
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &r.rect(), GetStockObject(DC_BRUSH as i32) as _);
    }
}
pub fn label(dc: HDC, s: &str, r: Area, height: i32, weight: i32, color: u32, flags: u32) {
    unsafe {
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            wide("Segoe UI").as_ptr(),
        );
        let old = SelectObject(dc, font as _);
        SetTextColor(dc, color);
        SetBkMode(dc, TRANSPARENT as _);
        let mut text = wide(s);
        let mut rect = r.rect();
        DrawTextW(dc, text.as_mut_ptr(), -1, &mut rect, flags | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(font as _);
    }
}
pub fn border(dc: HDC, a: Area, c: u32) {
    fill(dc, Area::new(a.x, a.y, a.w, 1), c);
    fill(dc, Area::new(a.x, a.y + a.h - 1, a.w, 1), c);
    fill(dc, Area::new(a.x, a.y, 1, a.h), c);
    fill(dc, Area::new(a.x + a.w - 1, a.y, 1, a.h), c);
}
pub fn warn(h: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(crate::preferences::tr(text)).as_ptr(),
            wide("Simple Screen").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
