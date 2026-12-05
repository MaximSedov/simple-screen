use crate::{
    bitmap::{wide, Bitmap, Result},
    geometry::{Area, Point},
    ui::{hwnd, place},
};
use native_windows_gui as nwg;
use std::{cell::Cell, mem::zeroed, ptr::null_mut};
use winapi::{
    shared::windef::HWND,
    um::{wingdi::*, winuser::*},
};

// The system edit control handles Unicode, paste, selection and keyboard navigation.
// The canvas paints its text and caret over the image, using the same font as export.
pub struct Caption {
    pub input: nwg::TextInput,
    pub anchor: Cell<Option<Point>>,
}
impl Caption {
    pub fn new(parent: &nwg::Window) -> std::result::Result<Self, nwg::NwgError> {
        let mut input = nwg::TextInput::default();
        nwg::TextInput::builder()
            .parent(parent)
            .flags(nwg::TextInputFlags::AUTO_SCROLL)
            .size((1, 1))
            .build(&mut input)?;
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            if region.is_null() || SetWindowRgn(hwnd(&input.handle), region, 0) == 0 {
                if !region.is_null() {
                    DeleteObject(region as _);
                }
                return Err(nwg::NwgError::control_create(
                    "Could not initialize inline text input",
                ));
            }
        }
        Ok(Self {
            input,
            anchor: Cell::default(),
        })
    }
    pub fn hwnd(&self) -> HWND {
        hwnd(&self.input.handle)
    }
    pub fn begin(&self, image: Point, screen: Point) {
        self.input.set_text("");
        self.anchor.set(Some(image));
        place(self.hwnd(), Area::new(screen.x, screen.y, 1, 1));
        self.input.set_visible(true);
        self.input.set_focus();
    }
    pub fn end(&self) {
        self.anchor.set(None);
        self.input.set_visible(false);
    }
    pub fn paint(
        &self,
        frame: &Bitmap,
        view: Area,
        original: (i32, i32),
        color: [u8; 3],
    ) -> Result<()> {
        let Some(anchor) = self.anchor.get() else {
            return Ok(());
        };
        let sx = view.w as f32 / original.0 as f32;
        let sy = view.h as f32 / original.1 as f32;
        let x = view.x + (anchor.x as f32 * sx).round() as i32;
        let y = view.y + (anchor.y as f32 * sy).round() as i32;
        let content = wide(&self.input.text());
        let len = content.len() - 1;
        let range = self.input.selection();
        frame.with_text_font((32. * sx.min(sy)).round().max(1.) as i32, |dc| unsafe {
            let state = SaveDC(dc);
            IntersectClipRect(dc, view.x, view.y, view.x + view.w, view.y + view.h);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, RGB(color[0], color[1], color[2]));
            TextOutW(dc, x, y, content.as_ptr(), len as i32);
            let extent = |n: u32| {
                let mut size = zeroed();
                GetTextExtentPoint32W(
                    dc,
                    content.as_ptr(),
                    (n as usize).min(len) as i32,
                    &mut size,
                );
                size.cx
            };
            let mut metrics = zeroed();
            GetTextMetricsW(dc, &mut metrics);
            let start = x + extent(range.start);
            let end = x + extent(range.end);
            if start != end {
                let rect = Area::new(start, y, end - start, metrics.tmHeight).rect();
                SetBkColor(dc, GetSysColor(COLOR_HIGHLIGHT));
                SetTextColor(dc, GetSysColor(COLOR_HIGHLIGHTTEXT));
                ExtTextOutW(
                    dc,
                    x,
                    y,
                    ETO_CLIPPED | ETO_OPAQUE,
                    &rect,
                    content.as_ptr(),
                    len as u32,
                    null_mut(),
                );
            } else if GetFocus() == self.hwnd() {
                let rect = Area::new(start, y, 2, metrics.tmHeight).rect();
                InvertRect(dc, &rect);
            }
            RestoreDC(dc, state);
        })
    }
}
