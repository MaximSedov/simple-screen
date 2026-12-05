use crate::preferences::{current, tr, Preferences, Theme};
use crate::{
    bitmap::{wide, Bitmap, Result},
    editor::Editor,
    export,
    geometry::{Area, Point},
    hotkeys::{self, Hotkeys, Shortcut},
    tray,
    ui::*,
};
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::null_mut,
    rc::Rc,
    sync::Arc,
};
use winapi::{
    shared::windef::{HDC, HWND, POINT},
    um::{dwmapi::*, winuser::*},
};

struct Startup {
    host: HWND,
    action: usize,
    frozen: Option<Result<(Bitmap, Area)>>,
}
thread_local! {
    static STARTUP: RefCell<Option<Startup>> = const { RefCell::new(None) };
}
pub fn prepare_window(host: HWND, action: usize) {
    // Freeze the desktop before starting WebView2, even on a cold launch.
    let frozen = matches!(action, tray::FULL | tray::REGION).then(Bitmap::capture);
    STARTUP.with(|slot| {
        *slot.borrow_mut() = Some(Startup {
            host,
            action,
            frozen,
        })
    });
}

pub struct App {
    host: HWND,
    frozen: RefCell<Option<Result<(Bitmap, Area)>>>,
    return_to_tray: Cell<bool>,
    parent: HWND,
    webview_host: HWND,
    recorder: nwg::Window,
    previous_focus: Cell<HWND>,
    selector: nwg::Window,
    pub editor: Editor,
    hotkeys: RefCell<Hotkeys>,
    pub proposed: RefCell<[String; 2]>,
    pub recording: Cell<Option<usize>>,
    pub notice: RefCell<String>,
    pending: RefCell<Option<Bitmap>>,
    selection: Cell<Option<(Point, Point)>>,
    busy: Cell<bool>,
    was_minimized: Cell<bool>,
    handlers: RefCell<Vec<nwg::RawEventHandler>>,
    refresh: Arc<dyn Fn() + Send + Sync>,
}
impl App {
    pub fn attach(
        parent: HWND,
        webview_host: HWND,
        refresh: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Rc<Self>> {
        let mut selector = nwg::Window::default();
        nwg::Window::builder()
            .title("Simple Screen · Выбор области")
            .flags(nwg::WindowFlags::POPUP)
            .ex_flags(WS_EX_TOOLWINDOW)
            .topmost(true)
            .size((1, 1))
            .build(&mut selector)
            .map_err(|e| e.to_string())?;
        let mut recorder = nwg::Window::default();
        nwg::Window::builder()
            .title("Запись сочетания")
            .flags(nwg::WindowFlags::POPUP)
            .size((1, 1))
            .build(&mut recorder)
            .map_err(|e| e.to_string())?;
        let editor = Editor::new().map_err(|e| e.to_string())?;
        unsafe {
            for child in [editor.hwnd(), hwnd(&recorder.handle)] {
                SetWindowLongW(child, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS) as i32);
                winapi::um::errhandlingapi::SetLastError(0);
                if SetParent(child, parent).is_null()
                    && winapi::um::errhandlingapi::GetLastError() != 0
                {
                    return Err("Не удалось создать дочернее окно Windows".into());
                }
            }
            let disable = 1i32;
            DwmSetWindowAttribute(
                parent,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disable as *const _ as _,
                size_of::<i32>() as _,
            );
        }
        let loaded = hotkeys::load();
        let names = loaded
            .as_ref()
            .cloned()
            .unwrap_or_else(|_| hotkeys::DEFAULTS.map(str::to_owned));
        let startup = STARTUP.with(|s| s.borrow_mut().take());
        let (host, action, frozen) = startup.map_or((null_mut(), tray::OPEN, None), |s| {
            (s.host, s.action, s.frozen)
        });
        let app = Rc::new(Self {
            host,
            frozen: RefCell::new(frozen),
            return_to_tray: Cell::new(false),
            parent,
            webview_host,
            recorder,
            previous_focus: Cell::new(null_mut()),
            selector,
            editor,
            hotkeys: RefCell::new(Hotkeys::new(parent)),
            proposed: RefCell::new(names),
            recording: Cell::default(),
            notice: RefCell::default(),
            pending: RefCell::default(),
            selection: Cell::default(),
            busy: Cell::default(),
            was_minimized: Cell::default(),
            handlers: RefCell::default(),
            refresh,
        });
        for handle in [
            nwg::ControlHandle::Hwnd(parent),
            app.editor.window.handle,
            app.editor.caption.input.handle,
            app.selector.handle,
            app.recorder.handle,
        ] {
            let weak = Rc::downgrade(&app);
            let handler = nwg::bind_raw_event_handler(&handle, 0x10001, move |h, m, w, l| {
                weak.upgrade()?.event(h, m, w, l)
            })
            .map_err(|e| e.to_string())?;
            app.handlers.borrow_mut().push(handler);
        }
        if !host.is_null()
            && unsafe { SendMessageW(host, tray::READY, parent as _, action as _) } == 0
        {
            return Err("Не удалось связаться со значком Simple Screen в трее.".into());
        }
        app.apply_appearance();
        app.register(false);
        if let Err(e) = loaded {
            *app.notice.borrow_mut() = e;
        }
        Ok(app)
    }
    fn overlay(&self) -> HWND {
        hwnd(&self.selector.handle)
    }
    fn apply_appearance(&self) {
        let dark: i32 = (current().theme == Theme::Dark).into();
        unsafe {
            // DWMWA_USE_IMMERSIVE_DARK_MODE.
            DwmSetWindowAttribute(
                self.parent,
                20,
                &dark as *const _ as _,
                size_of::<i32>() as _,
            );
            for (window, title) in [
                (self.overlay(), "Simple Screen · Выбор области"),
                (hwnd(&self.recorder.handle), "Запись сочетания"),
                (self.editor.hwnd(), "Simple Screen · Холст"),
            ] {
                SetWindowTextW(window, wide(tr(title)).as_ptr());
            }
        }
        redraw(self.editor.hwnd());
    }
    pub fn set_preferences(&self, p: Preferences) {
        match p.save() {
            Ok(()) => self.apply_appearance(),
            Err(e) => warn(self.parent, &e.to_string()),
        }
    }
    pub fn register(&self, persist: bool) {
        *self.notice.borrow_mut() = match self
            .hotkeys
            .borrow_mut()
            .apply(&self.proposed.borrow(), persist)
        {
            Ok(()) if persist => "Сочетания сохранены.".into(),
            Ok(()) => "Сочетания работают и в трее.".into(),
            Err(e) => e,
        };
    }
    pub fn update(&self) {
        (self.refresh)();
    }
    pub fn start_recording(&self, i: usize) {
        let h = hwnd(&self.recorder.handle);
        self.recording.set(Some(i));
        unsafe {
            let last = GetFocus();
            if last != h {
                self.previous_focus.set(last);
            }
            SetWindowPos(h, HWND_TOP, -2, -2, 1, 1, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            SetFocus(h);
        }
    }
    fn stop_recording(&self, restore_focus: bool) {
        if self.recording.take().is_none() {
            return;
        }
        let previous = self.previous_focus.replace(null_mut());
        unsafe {
            if restore_focus && !previous.is_null() {
                SetFocus(previous);
            }
            ShowWindow(hwnd(&self.recorder.handle), SW_HIDE);
        }
        self.update();
    }
    fn record_event(&self, msg: u32, key: usize) -> Option<isize> {
        match msg {
            WM_GETDLGCODE => return Some(DLGC_WANTALLKEYS),
            WM_KILLFOCUS => {
                self.stop_recording(false);
                return None;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP
                if self.recording.get().is_some() =>
            {
                if key == VK_ESCAPE as usize || key == VK_TAB as usize {
                    self.stop_recording(true);
                    return Some(0);
                }
                if matches!(msg, WM_KEYUP | WM_SYSKEYUP) && key != VK_SNAPSHOT as usize {
                    return Some(0);
                }
                let mut mods = 0;
                for (vk, flag) in [
                    (VK_CONTROL, MOD_CONTROL),
                    (VK_SHIFT, MOD_SHIFT),
                    (VK_MENU, MOD_ALT),
                    (VK_LWIN, MOD_WIN),
                    (VK_RWIN, MOD_WIN),
                ] {
                    if unsafe { GetKeyState(vk) } < 0 {
                        mods |= flag
                    }
                }
                if let Some(shortcut) = Shortcut::from_keys(key, mods as u32) {
                    if !self.hotkeys.borrow().registered(shortcut) {
                        self.accept_key(shortcut)
                    }
                }
            }
            WM_CHAR | WM_SYSCHAR => (),
            _ => return None,
        }
        Some(0)
    }
    pub fn accept_key(&self, shortcut: Shortcut) {
        if let Some(i) = self.recording.get() {
            match shortcut.valid_for_capture() {
                Ok(value) => {
                    self.proposed.borrow_mut()[i] = value;
                    self.stop_recording(true);
                    *self.notice.borrow_mut() = "Нажмите «Применить», чтобы сохранить.".into();
                }
                Err(e) => *self.notice.borrow_mut() = e,
            }
            self.update();
        }
    }
    fn may_discard(&self) -> bool {
        if let Err(e) = self.editor.finish_caption() {
            warn(self.parent, &e);
            return false;
        }
        !self.editor.dirty.get()
            || unsafe {
                MessageBoxW(
                    self.parent,
                    wide(tr("Закрыть текущий снимок без сохранения правок?")).as_ptr(),
                    wide("Simple Screen").as_ptr(),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                ) == IDYES
            }
    }
    pub fn guard(&self, f: impl FnOnce() -> Result<()>) {
        if self.busy.replace(true) {
            return;
        }
        if let Err(e) = f() {
            warn(self.parent, &e);
        }
        self.busy.set(false);
        self.update();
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
    pub fn capture(&self, mode: usize) -> Result<()> {
        if self.pending.borrow().is_some() || !self.may_discard() {
            return Ok(());
        }
        self.stop_recording(false);
        self.was_minimized
            .set(unsafe { IsIconic(self.parent) != 0 });
        unsafe {
            ShowWindow(self.parent, SW_HIDE);
            DwmFlush();
        }
        let capture = self
            .frozen
            .borrow_mut()
            .take()
            .unwrap_or_else(Bitmap::capture);
        let (image, area) = match capture {
            Ok(r) => r,
            Err(e) => {
                self.show(self.parent);
                return Err(e);
            }
        };
        if mode == 0 {
            self.open_editor(image);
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
    fn open_editor(&self, image: Bitmap) {
        self.return_to_tray.set(false);
        let first = self.editor.doc.borrow().is_none();
        self.editor.install(image);
        if first {
            size_client(self.parent, 1020, 624);
        }
        self.position_canvas();
        unsafe {
            SetWindowTextW(self.parent, wide(tr("Simple Screen · Редактор")).as_ptr());
        }
        self.show(self.parent);
        self.update();
    }
    fn position_canvas(&self) {
        if self.editor.doc.borrow().is_none() {
            return;
        }
        let r = client(self.parent);
        let d = dpi(self.parent);
        let top = px(112, d);
        let bottom = px(64, d);
        let canvas = Area::new(0, top, r.w, (r.h - top - bottom).max(1));
        clip_webview_around_canvas(self.webview_host, r, canvas);
        unsafe {
            SetWindowPos(
                self.editor.hwnd(),
                HWND_TOP,
                canvas.x,
                canvas.y,
                canvas.w,
                canvas.h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        redraw(self.editor.hwnd());
    }
    pub fn back(&self) {
        if self.may_discard() {
            unsafe {
                ShowWindow(self.editor.hwnd(), SW_HIDE);
                SetWindowRgn(self.webview_host, null_mut(), 1);
                SetWindowTextW(self.parent, wide("Simple Screen").as_ptr());
            }
            self.editor.clear();
            size_client(self.parent, 600, 540);
            self.update();
        }
    }
    pub fn save(&self) -> Result<()> {
        self.editor.finish_caption()?;
        if let Some(path) = export::choose_path(self.parent)? {
            if let Some(doc) = self.editor.doc.borrow().as_ref() {
                doc.export(|img| export::save(&path, img))?;
            }
            self.editor.dirty.set(false);
            self.editor.message("PNG сохранён.");
        }
        Ok(())
    }
    pub fn copy(&self) -> Result<()> {
        self.editor.finish_caption()?;
        if let Some(doc) = self.editor.doc.borrow().as_ref() {
            doc.export(|img| export::copy(self.parent, img))?;
        }
        self.editor.dirty.set(false);
        self.editor.message("Снимок скопирован.");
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
            Ok(Some(image)) => self.open_editor(image),
            Ok(None) if self.return_to_tray.replace(false) => unsafe {
                PostMessageW(self.parent, WM_CLOSE, 0, 0);
            },
            Ok(None) if self.was_minimized.get() => unsafe {
                ShowWindow(self.parent, SW_SHOWMINNOACTIVE);
            },
            Ok(None) => self.show(self.parent),
            Err(e) => {
                self.show(self.parent);
                return Err(e);
            }
        }
        Ok(())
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
                tr("Выделите область мышью  ·  Esc для отмены").into(),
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

    fn event(&self, h: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        let ed = &self.editor;
        if h == ed.caption.hwnd() {
            match msg {
                WM_GETDLGCODE => return Some(DLGC_WANTALLKEYS),
                WM_KEYDOWN if w == VK_RETURN as usize || w == VK_ESCAPE as usize => {
                    if w == VK_RETURN as usize {
                        self.guard(|| ed.finish_caption())
                    } else {
                        ed.cancel_caption();
                        self.update();
                    }
                    unsafe {
                        SetFocus(ed.hwnd());
                    }
                    return Some(0);
                }
                WM_CHAR if matches!(w, 13 | 27) => return Some(0),
                WM_KEYUP | WM_SETFOCUS | WM_KILLFOCUS => redraw(ed.hwnd()),
                _ => (),
            }
            return None;
        }
        if h == hwnd(&self.recorder.handle) {
            return self.record_event(msg, w);
        }
        if h == self.overlay() {
            return self.selector_event(msg, w, l);
        }
        if h == self.parent {
            match msg {
                tray::ACTION => {
                    match w {
                        tray::OPEN => {
                            if self.pending.borrow().is_some() {
                                self.show(self.overlay());
                            } else {
                                self.show(self.parent);
                            }
                        }
                        tray::FULL | tray::REGION => {
                            if l == 1 && w == tray::REGION {
                                self.return_to_tray.set(true);
                            }
                            self.guard(|| self.capture(w - tray::FULL));
                        }
                        tray::EXIT if !self.busy.get() && self.may_discard() => unsafe {
                            self.editor.dirty.set(false);
                            PostMessageW(
                                self.host,
                                tray::EXIT_ACCEPTED,
                                std::process::id() as _,
                                0,
                            );
                            PostMessageW(self.parent, WM_CLOSE, 0, 0);
                        },
                        _ => (),
                    }
                    return Some(0);
                }
                WM_SIZE if w == SIZE_MINIMIZED && !self.host.is_null() => {
                    if self.editor.doc.borrow().is_none() {
                        unsafe {
                            PostMessageW(self.parent, WM_CLOSE, 0, 0);
                        }
                    } else {
                        // Keep the open document and its undo history until the editor is closed.
                        unsafe {
                            ShowWindow(self.parent, SW_HIDE);
                        }
                    }
                    return Some(0);
                }
                WM_HOTKEY => {
                    if self.recording.get().is_some() {
                        if let Some(key) =
                            Shortcut::from_keys(((l >> 16) & 0xffff) as usize, (l & 0xffff) as u32)
                        {
                            self.accept_key(key)
                        }
                    } else {
                        let mode = self.hotkeys.borrow().mode(w as i32);
                        if let Some(mode) = mode {
                            self.guard(|| self.capture(mode))
                        }
                    }
                    return Some(0);
                }
                WM_SIZE if w != SIZE_MINIMIZED => self.position_canvas(),
                WM_ACTIVATE if w as u16 == WA_INACTIVE => {
                    self.stop_recording(false);
                }
                WM_CLOSE if self.busy.get() || !self.may_discard() => return Some(0),
                _ => (),
            }
            return None;
        }
        match msg {
            WM_COMMAND if l as HWND == ed.caption.hwnd() && (w >> 16) as u16 == EN_CHANGE => {
                redraw(h)
            }
            WM_PAINT => paint(h, |dc| ed.paint(dc)),
            WM_ERASEBKGND => return Some(1),
            WM_SETCURSOR if ed.canvas_cursor() => return Some(1),
            WM_LBUTTONDOWN => self.guard(|| ed.down(Point::from_message(l))),
            WM_MOUSEMOVE => ed.motion(Point::from_message(l)),
            WM_LBUTTONUP => self.guard(|| ed.up(Point::from_message(l))),
            WM_CAPTURECHANGED => ed.cancel_drag(),
            _ => return None,
        }
        Some(0)
    }
}
impl Drop for App {
    fn drop(&mut self) {
        for handler in self.handlers.get_mut().drain(..) {
            let _ = nwg::unbind_raw_event_handler(&handler);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_recorder_changes_one_binding_and_escape_preserves_it() {
        nwg::init().unwrap();
        let mut parent = nwg::Window::default();
        nwg::Window::builder()
            .flags(nwg::WindowFlags::POPUP)
            .build(&mut parent)
            .unwrap();
        let app = App::attach(hwnd(&parent.handle), null_mut(), Arc::new(|| {})).unwrap();
        *app.hotkeys.borrow_mut() = Hotkeys::new(app.parent);
        let other = app.proposed.borrow()[1].clone();
        app.start_recording(0);
        let mut saved = [0u8; 256];
        let mut keys = [0u8; 256];
        keys[VK_CONTROL as usize] = 0x80;
        keys[VK_SHIFT as usize] = 0x80;
        unsafe {
            GetKeyboardState(saved.as_mut_ptr());
            SetKeyboardState(keys.as_mut_ptr());
        }
        app.record_event(WM_KEYDOWN, 0x42);
        unsafe {
            SetKeyboardState(saved.as_mut_ptr());
        }
        assert_eq!(app.proposed.borrow()[0], "Ctrl+Shift+B");
        assert_eq!(app.proposed.borrow()[1], other);
        app.start_recording(0);
        app.record_event(WM_KEYDOWN, VK_ESCAPE as usize);
        assert!(app.recording.get().is_none());
        assert_eq!(app.proposed.borrow()[0], "Ctrl+Shift+B");
        app.start_recording(1);
        app.event(
            app.parent,
            WM_HOTKEY,
            1,
            ((VK_F8 as isize) << 16) | MOD_CONTROL | MOD_SHIFT,
        );
        assert_eq!(app.proposed.borrow()[1], "Ctrl+Shift+F8");
        assert!(app.editor.doc.borrow().is_none());
    }
}
