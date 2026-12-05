use crate::{geometry::Area, platform::wide};
use native_windows_gui as nwg;
use std::{mem::zeroed, ptr::null_mut};
use winapi::{shared::windef::HWND, um::winuser::*};

pub const HOME_WIDTH: i32 = 600;
pub const HOME_HEIGHT: i32 = 650;

pub fn hwnd(h: &nwg::ControlHandle) -> HWND {
    h.hwnd().unwrap()
}
pub fn dpi(h: HWND) -> i32 {
    unsafe { GetDpiForWindow(h) }.max(96) as i32
}
pub fn px(n: i32, d: i32) -> i32 {
    (n * d + 48) / 96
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
