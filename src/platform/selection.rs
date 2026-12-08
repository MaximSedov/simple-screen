use crate::{
    editor::bitmap::Bitmap,
    geometry::{Area, Point},
    platform::window::hwnd,
    preferences::tr,
    AppResult,
};
use native_windows_gui as nwg;
use std::{cell::Cell, mem::zeroed, ptr::null_mut, rc::Rc};
use winapi::{
    shared::windef::{HDC, HWND},
    um::{dwmapi::*, wingdi::*, winuser::*},
};

pub const COMPLETE: u32 = WM_APP + 75;
pub const DRAG_STARTED: u32 = WM_APP + 76;

pub struct Selection {
    window: nwg::Window,
    handler: nwg::RawEventHandler,
    state: Rc<State>,
}

struct State {
    image: Bitmap,
    bounds: Area,
    receiver: HWND,
    drag: Cell<Option<(Point, Point)>>,
    result: Cell<Option<Area>>,
    closed: Cell<bool>,
}

impl Selection {
    pub fn start(image: Bitmap, desktop: Area, receiver: HWND) -> AppResult<Self> {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .title(tr("Simple Screen · Выбор области"))
            .flags(nwg::WindowFlags::POPUP)
            .ex_flags(WS_EX_TOOLWINDOW)
            .build(&mut window)
            .map_err(|e| e.to_string())?;
        let h = hwnd(&window.handle);
        let state = Rc::new(State {
            image,
            bounds: Area::new(0, 0, desktop.w, desktop.h),
            receiver,
            drag: Cell::new(None),
            result: Cell::new(None),
            closed: Cell::new(false),
        });
        let weak = Rc::downgrade(&state);
        let handler = nwg::bind_raw_event_handler(&window.handle, 0x10003, move |h, msg, w, l| {
            weak.upgrade()?.event(h, msg, w, l)
        })
        .map_err(|e| e.to_string())?;
        let selection = Self {
            window,
            handler,
            state,
        };
        unsafe {
            let enabled = 1i32;
            DwmSetWindowAttribute(
                h,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&enabled as *const i32).cast(),
                4,
            );
            if DwmSetWindowAttribute(h, DWMWA_CLOAK, (&enabled as *const i32).cast(), 4) < 0 {
                return Err("Не удалось показать область захвата.".into());
            }
            if SetWindowPos(
                h,
                HWND_TOPMOST,
                desktop.x,
                desktop.y,
                desktop.w,
                desktop.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
            {
                return Err("Не удалось показать область захвата.".into());
            }
            UpdateWindow(h);
            DwmFlush();
            let disabled = 0i32;
            if DwmSetWindowAttribute(h, DWMWA_CLOAK, (&disabled as *const i32).cast(), 4) < 0 {
                return Err("Не удалось показать область захвата.".into());
            }
            if SetForegroundWindow(h) != 0 {
                SetFocus(h);
            }
        }
        Ok(selection)
    }

    pub fn handle(&self) -> HWND {
        hwnd(&self.window.handle)
    }

    pub fn crop(self) -> AppResult<Option<Bitmap>> {
        self.state
            .result
            .get()
            .map(|area| self.state.image.crop(area))
            .transpose()
    }
}

impl Drop for Selection {
    fn drop(&mut self) {
        let _ = nwg::unbind_raw_event_handler(&self.handler);
    }
}

impl State {
    fn close(&self, h: HWND, result: Option<Area>) {
        if self.closed.replace(true) {
            return;
        }
        self.result.set(result);
        unsafe {
            if GetCapture() == h {
                ReleaseCapture();
            }
            ShowWindow(h, SW_HIDE);
            PostMessageW(self.receiver, COMPLETE, h as _, 0);
        }
    }

    fn point(&self, l: isize) -> Point {
        self.bounds
            .clamp_edge(Point::new(l as i16 as i32, (l >> 16) as i16 as i32))
    }

    fn event(&self, h: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        unsafe {
            match msg {
                WM_PAINT => {
                    let mut paint = zeroed();
                    let dc = BeginPaint(h, &mut paint);
                    self.paint(dc);
                    EndPaint(h, &paint);
                }
                WM_ERASEBKGND => return Some(1),
                WM_GETDLGCODE => return Some(DLGC_WANTALLKEYS as _),
                WM_SETCURSOR => {
                    SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
                    return Some(1);
                }
                WM_LBUTTONDOWN => {
                    let at = self.point(l);
                    self.drag.set(Some((at, at)));
                    SetCapture(h);
                    PostMessageW(self.receiver, DRAG_STARTED, h as _, 0);
                }
                WM_MOUSEMOVE => {
                    if let Some((start, _)) = self.drag.get() {
                        self.drag.set(Some((start, self.point(l))));
                        InvalidateRect(h, null_mut(), 0);
                    }
                }
                WM_LBUTTONUP => {
                    if let Some((start, _)) = self.drag.take() {
                        let area = Area::between(start, self.point(l));
                        if area.w > 0 && area.h > 0 {
                            self.close(h, Some(area));
                        } else {
                            ReleaseCapture();
                            InvalidateRect(h, null_mut(), 0);
                        }
                    }
                }
                WM_CAPTURECHANGED => {
                    if self.drag.take().is_some() {
                        InvalidateRect(h, null_mut(), 0);
                    }
                }
                WM_CLOSE | WM_RBUTTONUP => self.close(h, None),
                WM_KEYDOWN if w == VK_ESCAPE as usize => self.close(h, None),
                WM_ACTIVATE if w as u16 == WA_INACTIVE => self.close(h, None),
                _ => return None,
            }
        }
        Some(0)
    }

    fn paint(&self, dc: HDC) {
        self.image.paint(dc, self.bounds);
        let area = self
            .drag
            .get()
            .map(|(start, end)| Area::between(start, end));
        let label = if let Some(area) = area {
            outline(dc, area);
            format!("{} × {} px", area.w, area.h)
        } else {
            tr("Выделите область мышью  ·  Esc для отмены").to_owned()
        };
        unsafe {
            let text: Vec<u16> = label.encode_utf16().collect();
            let previous = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT as _));
            let mut size = zeroed();
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
            let left = (self.bounds.w - size.cx) / 2;
            let background = CreateSolidBrush(RGB(40, 28, 54));
            FillRect(
                dc,
                &Area::new(left - 12, 16, size.cx + 24, size.cy + 12).rect(),
                background,
            );
            DeleteObject(background as _);
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, RGB(255, 255, 255));
            TextOutW(dc, left, 22, text.as_ptr(), text.len() as i32);
            SelectObject(dc, previous);
        }
    }
}

fn outline(dc: HDC, area: Area) {
    unsafe {
        FrameRect(dc, &area.rect(), GetStockObject(WHITE_BRUSH as _) as _);
        if area.w > 2 && area.h > 2 {
            let inset = Area::new(area.x + 1, area.y + 1, area.w - 2, area.h - 2);
            let purple = CreateSolidBrush(RGB(121, 60, 197));
            FrameRect(dc, &inset.rect(), purple);
            DeleteObject(purple as _);
        }
    }
}
