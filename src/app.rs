use crate::{
    bitmap::{wide, Bitmap, Result},
    editor::{Editor, BACK, COPY, SAVE, UNDO},
    export,
    geometry::{Area, Point},
    hotkeys::{self, Hotkeys},
    ui::*,
};
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::null_mut,
    rc::Rc,
};
use winapi::{
    shared::windef::{HDC, HWND, POINT, RECT},
    um::{dwmapi::*, winuser::*},
};

pub struct App {
    home: nwg::Window,
    selector: nwg::Window,
    buttons: Vec<nwg::Button>,
    keys: [nwg::TextInput; 2],
    editor: Editor,
    hotkeys: RefCell<Hotkeys>,
    notice: RefCell<String>,
    pending: RefCell<Option<Bitmap>>,
    selection: Cell<Option<(Point, Point)>>,
    busy: Cell<bool>,
    was_minimized: Cell<bool>,
}

impl App {
    fn new(names: &[String; 2]) -> std::result::Result<Self, nwg::NwgError> {
        let mut home = nwg::Window::default();
        nwg::Window::builder()
            .title("Simple Screen")
            .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::MINIMIZE_BOX)
            .size((562, 378))
            .center(true)
            .build(&mut home)?;
        let mut selector = nwg::Window::default();
        nwg::Window::builder()
            .title("Simple Screen · Выбор области")
            .flags(nwg::WindowFlags::POPUP)
            .ex_flags(WS_EX_TOOLWINDOW)
            .topmost(true)
            .size((1, 1))
            .build(&mut selector)?;
        let buttons = ["Весь экран", "Выбрать область", "Применить"]
            .iter()
            .map(|s| button(&home, s))
            .collect::<std::result::Result<_, _>>()?;
        Ok(Self {
            buttons,
            keys: [edit(&home, &names[0])?, edit(&home, &names[1])?],
            hotkeys: RefCell::new(Hotkeys::new(hwnd(&home.handle))),
            home,
            selector,
            editor: Editor::new()?,
            notice: RefCell::default(),
            pending: RefCell::default(),
            selection: Cell::default(),
            busy: Cell::new(false),
            was_minimized: Cell::new(false),
        })
    }
    fn main_hwnd(&self) -> HWND {
        hwnd(&self.home.handle)
    }
    fn overlay(&self) -> HWND {
        hwnd(&self.selector.handle)
    }
    fn current(&self) -> HWND {
        if self.editor.image.borrow().is_some() {
            self.editor.hwnd()
        } else {
            self.main_hwnd()
        }
    }
    fn layout_home(&self) {
        let d = dpi(self.main_hwnd());
        for (h, a) in [
            (&self.buttons[0].handle, Area::new(28, 85, 244, 48)),
            (&self.buttons[1].handle, Area::new(288, 85, 246, 48)),
            (&self.keys[0].handle, Area::new(28, 238, 244, 30)),
            (&self.keys[1].handle, Area::new(288, 238, 246, 30)),
            (&self.buttons[2].handle, Area::new(408, 316, 126, 35)),
        ] {
            place(hwnd(h), scaled(a, d))
        }
        redraw(self.main_hwnd());
    }
    fn home_paint(&self, dc: HDC) {
        let h = self.main_hwnd();
        let d = dpi(h);
        fill(dc, client(h), WHITE);
        fill(dc, scaled(Area::new(28, 30, 4, 34), d), ACCENT);
        caption(dc, "Снимок экрана", Area::new(44, 20, 470, 52), 32, INK, d);
        fill(dc, scaled(Area::new(28, 159, 506, 1), d), LINE);
        caption(
            dc,
            "Горячие клавиши",
            Area::new(28, 171, 500, 35),
            20,
            INK,
            d,
        );
        caption(dc, "Весь экран", Area::new(28, 209, 244, 26), 14, MUTED, d);
        caption(
            dc,
            "Выбранная область",
            Area::new(288, 209, 246, 26),
            14,
            MUTED,
            d,
        );
        caption(
            dc,
            "Например, Ctrl+Alt+S, F8 или PrintScreen",
            Area::new(28, 272, 506, 27),
            13,
            MUTED,
            d,
        );
        label(
            dc,
            &self.notice.borrow(),
            scaled(Area::new(28, 305, 365, 61), d),
            px(13, d),
            400,
            INK,
            DT_WORDBREAK,
        );
    }
    fn register(&self, names: &[String; 2], persist: bool) {
        let result = self.hotkeys.borrow_mut().apply(names, persist);
        *self.notice.borrow_mut() = match result {
            Ok(_) if persist => "Сочетания сохранены.".into(),
            Ok(_) => "Горячие клавиши работают и при свёрнутом окне.".into(),
            Err(e) => e,
        };
        redraw(self.main_hwnd());
    }
    fn may_discard(&self) -> bool {
        !self.editor.dirty.get()
            || unsafe {
                MessageBoxW(
                    self.editor.hwnd(),
                    wide("Закрыть текущий снимок без сохранения правок?").as_ptr(),
                    wide("Simple Screen").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
            }
    }
    fn guard(&self, f: impl FnOnce() -> Result<()>) {
        if self.busy.replace(true) {
            return;
        }
        if let Err(e) = f() {
            warn(self.current(), &e)
        }
        self.busy.set(false);
    }
    fn show(&self, h: HWND) {
        unsafe {
            ShowWindow(
                h,
                if IsIconic(h) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(h);
        }
    }
    fn capture(&self, mode: usize) -> Result<()> {
        if self.pending.borrow().is_some() || !self.may_discard() {
            return Ok(());
        }
        let current = self.current();
        self.was_minimized.set(unsafe { IsIconic(current) != 0 });
        unsafe {
            ShowWindow(current, SW_HIDE);
            DwmFlush();
        }
        let (image, area) = match Bitmap::capture() {
            Ok(r) => r,
            Err(e) => {
                self.show(current);
                return Err(e);
            }
        };
        if mode == 0 {
            self.editor.install(image);
            self.show(self.editor.hwnd());
        } else {
            *self.pending.borrow_mut() = Some(image);
            self.selection.set(None);
            unsafe {
                SetWindowPos(
                    self.overlay(),
                    HWND_TOPMOST,
                    area.x,
                    area.y,
                    area.w,
                    area.h,
                    SWP_SHOWWINDOW,
                );
                SetForegroundWindow(self.overlay());
                SetFocus(self.overlay());
            }
            redraw(self.overlay());
        }
        Ok(())
    }
    fn finish_selection(&self, crop: Option<Area>) -> Result<()> {
        let Some(full) = self.pending.borrow_mut().take() else {
            return Ok(());
        };
        self.selection.set(None);
        unsafe {
            if GetCapture() == self.overlay() {
                ReleaseCapture();
            }
            ShowWindow(self.overlay(), SW_HIDE);
        }
        let result = crop.map(|r| full.crop(r)).transpose();
        drop(full);
        match result {
            Ok(Some(image)) => {
                self.editor.install(image);
                self.show(self.editor.hwnd());
                Ok(())
            }
            Ok(None) => {
                if self.was_minimized.get() {
                    unsafe {
                        ShowWindow(self.current(), SW_SHOWMINNOACTIVE);
                    }
                } else {
                    self.show(self.current())
                }
                Ok(())
            }
            Err(e) => {
                self.show(self.current());
                Err(e)
            }
        }
    }
    fn selection_label(all: Area, anchor: Point, width: i32, d: i32) -> Area {
        let w = px(width, d).min(all.w);
        let h = px(32, d).min(all.h);
        let y = if anchor.y + h + 22 < all.h {
            anchor.y + 18
        } else {
            anchor.y - h - 8
        };
        Area::new(
            (anchor.x + 16).clamp(0, all.w - w),
            y.clamp(0, all.h - h),
            w,
            h,
        )
    }
    fn invalidate_outline(&self, a: Point, b: Point, all: Area, d: i32) {
        let h = self.overlay();
        let r = Area::between(a, b);
        for area in [
            Area::new(r.x, r.y, r.w, 2),
            Area::new(r.x, r.y + r.h - 2, r.w, 2),
            Area::new(r.x, r.y, 2, r.h),
            Area::new(r.x + r.w - 2, r.y, 2, r.h),
            Self::selection_label(all, b, 132, d),
        ] {
            unsafe {
                InvalidateRect(h, &area.rect(), 0);
            }
        }
    }
    fn overlay_paint(&self, dc: HDC) {
        let binding = self.pending.borrow();
        let Some(img) = binding.as_ref() else { return };
        let all = Area::new(0, 0, img.w, img.h);
        img.paint(dc, all);
        let d = dpi(self.overlay());
        let (msg, anchor) = if let Some((a, b)) = self.selection.get() {
            let r = Area::between(a, b);
            if r.w > 0 && r.h > 0 {
                border(dc, r, WHITE);
                if r.w > 2 && r.h > 2 {
                    border(dc, Area::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2), ACCENT);
                }
            }
            (format!("{} × {}", r.w, r.h), b)
        } else {
            let mut p: POINT = unsafe { zeroed() };
            unsafe {
                GetCursorPos(&mut p);
                ScreenToClient(self.overlay(), &mut p);
            }
            (
                "Выделите область мышью  ·  Esc для отмены".into(),
                Point::new(p.x, p.y),
            )
        };
        let pill = Self::selection_label(
            all,
            anchor,
            if self.selection.get().is_some() {
                132
            } else {
                336
            },
            d,
        );
        fill(dc, pill, INK);
        label(
            dc,
            &msg,
            pill,
            px(14, d),
            500,
            WHITE,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    fn selector_event(&self, msg: u32, w: usize, l: isize) -> Option<isize> {
        let h = self.overlay();
        let p = Point::from_message(l);
        match msg {
            WM_PAINT => paint(h, |dc| self.overlay_paint(dc)),
            WM_ERASEBKGND => return Some(1),
            WM_SETCURSOR => {
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
                }
                return Some(1);
            }
            WM_LBUTTONDOWN => {
                self.selection.set(Some((p, p)));
                unsafe {
                    SetCapture(h);
                }
                redraw(h);
            }
            WM_MOUSEMOVE => {
                if let Some((a, old)) = self.selection.get() {
                    let all = client(h);
                    let next = all.clamp_edge(p);
                    if next != old {
                        let d = dpi(h);
                        self.invalidate_outline(a, old, all, d);
                        self.selection.set(Some((a, next)));
                        self.invalidate_outline(a, next, all, d);
                    }
                }
            }
            WM_LBUTTONUP => {
                if let Some((a, _)) = self.selection.take() {
                    let r = Area::between(a, client(h).clamp_edge(p));
                    unsafe {
                        ReleaseCapture();
                    }
                    if r.w > 0 && r.h > 0 {
                        self.guard(|| self.finish_selection(Some(r)))
                    } else {
                        redraw(h)
                    }
                }
            }
            WM_CAPTURECHANGED => {
                self.selection.set(None);
                redraw(h)
            }
            WM_ACTIVATE if w as u16 == WA_INACTIVE && self.pending.borrow().is_some() => unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            },
            WM_KEYDOWN if w == VK_ESCAPE as usize => self.guard(|| self.finish_selection(None)),
            WM_COMMAND if w as u16 == IDCANCEL as u16 => self.guard(|| self.finish_selection(None)),
            WM_CLOSE | WM_RBUTTONDOWN => self.guard(|| self.finish_selection(None)),
            _ => return None,
        }
        Some(0)
    }
    fn editor_action(&self, i: usize) -> Result<()> {
        let ed = &self.editor;
        match i {
            SAVE => {
                if let Some(path) = export::choose_path(ed.hwnd())? {
                    if let Some(img) = ed.image.borrow().as_ref() {
                        export::save(&path, img)?;
                    }
                    ed.dirty.set(false);
                    ed.message("PNG сохранён.");
                }
            }
            COPY => {
                if let Some(img) = ed.image.borrow().as_ref() {
                    export::copy(ed.hwnd(), img)?;
                }
                ed.dirty.set(false);
                ed.message("Снимок скопирован в буфер обмена.");
            }
            UNDO => ed.undo(),
            BACK if self.may_discard() => {
                unsafe {
                    ShowWindow(ed.hwnd(), SW_HIDE);
                }
                ed.clear();
                self.show(self.main_hwnd());
            }
            _ => (),
        }
        Ok(())
    }
    fn event(&self, h: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        if h == self.overlay() {
            return self.selector_event(msg, w, l);
        }
        let home = h == self.main_hwnd();
        let ed = &self.editor;
        let buttons = if home { &self.buttons } else { &ed.buttons };
        match msg {
            WM_HOTKEY => {
                let mode = self.hotkeys.borrow().mode(w as i32);
                if let Some(m) = mode {
                    self.guard(|| self.capture(m))
                }
            }
            WM_DRAWITEM if l != 0 => {
                let item = unsafe { &*(l as *const DRAWITEMSTRUCT) };
                let i = buttons
                    .iter()
                    .position(|b| hwnd(&b.handle) == item.hwndItem)?;
                draw_button(item, i == 0, &buttons[i]);
                return Some(1);
            }
            WM_COMMAND => {
                if let Some(i) = buttons.iter().position(|b| hwnd(&b.handle) == l as HWND) {
                    if (w >> 16) == BN_CLICKED as usize {
                        if home && i == 2 {
                            self.register(&[self.keys[0].text(), self.keys[1].text()], true)
                        } else if home {
                            self.guard(|| self.capture(i))
                        } else {
                            self.guard(|| self.editor_action(i))
                        }
                    }
                } else if !home
                    && l as HWND == hwnd(&ed.tool.handle)
                    && w >> 16 == CBN_SELCHANGE as usize
                {
                    ed.hint()
                } else {
                    return None;
                }
            }
            WM_PAINT => paint(h, |dc| {
                if home {
                    self.home_paint(dc)
                } else {
                    ed.paint(dc)
                }
            }),
            WM_ERASEBKGND => return Some(1),
            WM_SIZE => {
                if w != SIZE_MINIMIZED {
                    if home {
                        self.layout_home()
                    } else {
                        ed.layout()
                    }
                }
            }
            WM_DPICHANGED => {
                suggested(h, unsafe { &*(l as *const RECT) });
                if home {
                    self.layout_home()
                } else {
                    ed.layout()
                }
            }
            WM_GETMINMAXINFO if !home => {
                let info = unsafe { &mut *(l as *mut MINMAXINFO) };
                let d = dpi(h);
                info.ptMinTrackSize = POINT {
                    x: px(680, d),
                    y: px(480, d),
                };
            }
            WM_LBUTTONDOWN if !home => self.guard(|| ed.down(Point::from_message(l))),
            WM_MOUSEMOVE if !home => ed.motion(Point::from_message(l)),
            WM_LBUTTONUP if !home => self.guard(|| ed.up(Point::from_message(l))),
            WM_CAPTURECHANGED if !home => ed.cancel_drag(),
            WM_CLOSE => self.guard(|| {
                if self.may_discard() {
                    nwg::stop_thread_dispatch()
                }
                Ok(())
            }),
            _ => return None,
        }
        Some(0)
    }
}
pub fn run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    unsafe {
        SetProcessDpiAwarenessContext(
            winapi::shared::windef::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    nwg::init()?;
    nwg::Font::set_global_family("Segoe UI")?;
    let settings = hotkeys::load();
    let names = settings
        .as_ref()
        .cloned()
        .unwrap_or_else(|_| hotkeys::DEFAULTS.map(str::to_owned));
    let app = Rc::new(App::new(&names)?);
    let mut handlers = Vec::new();
    for window in [&app.home, &app.editor.window, &app.selector] {
        let weak = Rc::downgrade(&app);
        handlers.push(nwg::bind_raw_event_handler(
            &window.handle,
            0x10001,
            move |h, m, w, l| weak.upgrade()?.event(h, m, w, l),
        )?);
        let disable: i32 = 1;
        unsafe {
            DwmSetWindowAttribute(
                hwnd(&window.handle),
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disable as *const _ as _,
                size_of::<i32>() as _,
            );
        }
    }
    size_client(app.main_hwnd(), 562, 378);
    size_client(app.editor.hwnd(), 960, 540);
    app.layout_home();
    app.editor.layout();
    app.editor.hint();
    app.register(&names, false);
    if let Err(e) = settings {
        *app.notice.borrow_mut() = format!("{e} Проверьте сочетания.");
    }
    app.show(app.main_hwnd());
    nwg::dispatch_thread_events();
    for h in handlers {
        nwg::unbind_raw_event_handler(&h)?;
    }
    Ok(())
}
