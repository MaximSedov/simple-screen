use crate::{
    bitmap::wide,
    geometry::{Area, Point},
};
use native_windows_gui as nwg;
use std::{
    mem::zeroed,
    ptr::{null, null_mut},
};
use winapi::{
    shared::windef::{HDC, HWND, RECT},
    um::{wingdi::*, winuser::*},
};

pub const WHITE: u32 = 0xffffff;
pub const INK: u32 = 0x33231e;
pub const MUTED: u32 = 0x74675e;
pub const ACCENT: u32 = 0xae473d;
pub const PAPER: u32 = 0xfaf9f8;
pub const LINE: u32 = 0xe6dfdb;
pub const BOARD: u32 = 0xeae7e4;

pub fn hwnd(h: &nwg::ControlHandle) -> HWND {
    h.hwnd().unwrap()
}
pub fn dpi(h: HWND) -> i32 {
    unsafe { GetDpiForWindow(h) }.max(96) as i32
}
pub fn px(n: i32, d: i32) -> i32 {
    (n * d + 48) / 96
}
pub fn scaled(a: Area, d: i32) -> Area {
    Area::new(px(a.x, d), px(a.y, d), px(a.w, d), px(a.h, d))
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
pub fn caption(dc: HDC, s: &str, area: Area, size: i32, color: u32, d: i32) {
    label(
        dc,
        s,
        scaled(area, d),
        px(size, d),
        if size >= 18 { 600 } else { 400 },
        color,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
}
pub fn button(parent: &nwg::Window, text: &str) -> std::result::Result<nwg::Button, nwg::NwgError> {
    let mut button = nwg::Button::default();
    nwg::Button::builder()
        .parent(parent)
        .text(text)
        .size((1, 1))
        .build(&mut button)?;
    unsafe {
        SendMessageW(hwnd(&button.handle), BM_SETSTYLE, BS_OWNERDRAW as _, 0);
    }
    Ok(button)
}
pub fn draw_button(item: &DRAWITEMSTRUCT, primary: bool, button: &nwg::Button) {
    let d = dpi(item.hwndItem);
    let r = item.rcItem;
    let a = Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
    let pushed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let (bg, fg) = if disabled {
        (PAPER, MUTED)
    } else if primary {
        (if pushed { 0x823732 } else { ACCENT }, WHITE)
    } else {
        (if pushed { LINE } else { WHITE }, INK)
    };
    fill(item.hDC, a, if primary { bg } else { LINE });
    fill(item.hDC, Area::new(a.x + 1, a.y + 1, a.w - 2, a.h - 2), bg);
    label(
        item.hDC,
        &button.text(),
        a,
        px(14, d),
        600,
        fg,
        DT_SINGLELINE | DT_CENTER | DT_VCENTER,
    );
    if item.itemState & ODS_FOCUS != 0 {
        let r = Area::new(a.x + 4, a.y + 4, a.w - 8, a.h - 8);
        unsafe {
            DrawFocusRect(item.hDC, &r.rect());
        }
    }
}
pub fn border(dc: HDC, a: Area, c: u32) {
    fill(dc, Area::new(a.x, a.y, a.w, 1), c);
    fill(dc, Area::new(a.x, a.y + a.h - 1, a.w, 1), c);
    fill(dc, Area::new(a.x, a.y, 1, a.h), c);
    fill(dc, Area::new(a.x + a.w - 1, a.y, 1, a.h), c);
}
pub fn line(dc: HDC, a: Point, b: Point, color: u32, width: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID as i32, width, color);
        let old = SelectObject(dc, pen as _);
        MoveToEx(dc, a.x, a.y, null_mut());
        LineTo(dc, b.x, b.y);
        SelectObject(dc, old);
        DeleteObject(pen as _);
    }
}
pub fn edit(
    parent: &nwg::Window,
    text: &str,
) -> std::result::Result<nwg::TextInput, nwg::NwgError> {
    let mut input = nwg::TextInput::default();
    nwg::TextInput::builder()
        .parent(parent)
        .text(text)
        .size((1, 1))
        .build(&mut input)?;
    Ok(input)
}
pub fn combo(
    parent: &nwg::Window,
    options: &[&str],
) -> std::result::Result<nwg::ComboBox<String>, nwg::NwgError> {
    let mut c = nwg::ComboBox::default();
    nwg::ComboBox::builder()
        .parent(parent)
        .size((1, 1))
        .collection(options.iter().map(|s| s.to_string()).collect())
        .selected_index(Some(0))
        .build(&mut c)?;
    unsafe {
        SendMessageW(
            hwnd(&c.handle),
            winapi::um::commctrl::CB_SETMINVISIBLE,
            8,
            0,
        );
    }
    Ok(c)
}
pub fn warn(h: HWND, text: &str) {
    unsafe {
        MessageBoxW(
            h,
            wide(text).as_ptr(),
            wide("Simple Screen").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub fn suggested(h: HWND, r: &RECT) {
    place(
        h,
        Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top),
    );
}
