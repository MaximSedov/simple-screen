use crate::preferences::{current, tr, Preferences, Theme};
use crate::{
    editor::{bitmap::Bitmap, Editor},
    geometry::{Area, Point},
    platform::{
        export,
        hotkeys::{self, Hotkeys, Shortcut},
        tray, wide,
        window::*,
    },
    AppResult,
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
    shared::windef::{HWND, RECT},
    um::{dwmapi::*, winuser::*},
};

struct Startup {
    host: HWND,
    action: usize,
    frozen: Option<AppResult<(Bitmap, Area)>>,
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

#[derive(Clone, Copy, PartialEq)]
pub enum NextAction {
    Close,
    Back,
    Capture(usize),
    Exit,
}

#[derive(Clone, PartialEq)]
pub enum Prompt {
    Discard(NextAction),
    Error(String),
}

struct RegionWindow {
    style: isize,
    rect: RECT,
    topmost: bool,
}

pub struct App {
    host: HWND,
    frozen: RefCell<Option<AppResult<(Bitmap, Area)>>>,
    return_to_tray: Cell<bool>,
    parent: HWND,
    region_window: Cell<Option<RegionWindow>>,
    pub region_id: Cell<u64>,
    pub prompt: RefCell<Option<Prompt>>,
    pub editor: Editor,
    hotkeys: RefCell<Hotkeys>,
    pub shortcuts: RefCell<[String; 2]>,
    pub recording: Cell<Option<usize>>,
    pub notice: RefCell<String>,
    pub pending: RefCell<Option<Bitmap>>,
    pub selection: Cell<Option<(Point, Point)>>,
    busy: Cell<bool>,
    was_minimized: Cell<bool>,
    handlers: RefCell<Vec<nwg::RawEventHandler>>,
    refresh: Arc<dyn Fn() + Send + Sync>,
}
impl App {
    pub fn attach(parent: HWND, refresh: Arc<dyn Fn() + Send + Sync>) -> AppResult<Rc<Self>> {
        let editor = Editor::new();
        unsafe {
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
            region_window: Cell::default(),
            region_id: Cell::default(),
            prompt: RefCell::default(),
            editor,
            hotkeys: RefCell::new(Hotkeys::new(parent)),
            shortcuts: RefCell::new(names),
            recording: Cell::default(),
            notice: RefCell::default(),
            pending: RefCell::default(),
            selection: Cell::default(),
            busy: Cell::default(),
            was_minimized: Cell::default(),
            handlers: RefCell::default(),
            refresh,
        });
        {
            let handle = nwg::ControlHandle::Hwnd(parent);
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
        *app.notice.borrow_mut() = match app
            .hotkeys
            .borrow_mut()
            .apply(&app.shortcuts.borrow(), false)
        {
            Ok(()) => "Сочетания работают и в трее.".into(),
            Err(e) => e,
        };
        if let Err(e) = loaded {
            *app.notice.borrow_mut() = e;
        }
        Ok(app)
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
        }
    }
    pub fn set_preferences(&self, p: Preferences) {
        match p.save() {
            Ok(()) => self.apply_appearance(),
            Err(e) => self.report(e.to_string()),
        }
    }
    pub fn choose_folder(&self) -> AppResult<()> {
        let prefs = current();
        if let Some(folder) = export::choose_path(self.parent, None, prefs.save_folder.as_deref())
            .map_err(|e| e.to_string())?
        {
            self.set_preferences(Preferences {
                save_folder: Some(folder),
                ..prefs
            });
        }
        Ok(())
    }
    pub fn update(&self) {
        (self.refresh)();
    }
    pub fn start_recording(&self, i: usize) {
        self.hotkeys.borrow_mut().listen_for_print_screen();
        self.recording.set(Some(i));
    }
    pub fn stop_recording(&self) {
        if self.recording.take().is_some() {
            self.hotkeys.borrow_mut().stop_listening_for_print_screen();
            self.update();
        }
    }
    fn is_print_screen(event: &dioxus::prelude::KeyboardEvent) -> bool {
        use dioxus::prelude::{Code, Key};
        event.code() == Code::PrintScreen || event.key() == Key::PrintScreen
    }
    pub fn record_key_release(&self, event: dioxus::prelude::KeyboardEvent) {
        if Self::is_print_screen(&event) {
            self.record_key(event);
        }
    }
    pub fn record_key(&self, event: dioxus::prelude::KeyboardEvent) {
        use dioxus::prelude::{Key, Modifiers, ModifiersInteraction};
        if matches!(event.key(), Key::Tab | Key::Escape) {
            self.stop_recording();
            return;
        }
        event.prevent_default();
        let code = event.code().to_string();
        let vk = if Self::is_print_screen(&event) {
            Some(VK_SNAPSHOT as usize)
        } else if let Some(key) = code
            .strip_prefix("Key")
            .or_else(|| code.strip_prefix("Digit"))
        {
            key.bytes().next().map(usize::from)
        } else {
            code.strip_prefix('F')
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|n| (1..=24).contains(n))
                .map(|n| VK_F1 as usize + n - 1)
        };
        let mods = event.modifiers();
        let flags = [
            (Modifiers::CONTROL, MOD_CONTROL),
            (Modifiers::ALT, MOD_ALT),
            (Modifiers::SHIFT, MOD_SHIFT),
            (Modifiers::META, MOD_WIN),
        ]
        .into_iter()
        .filter(|(flag, _)| mods.contains(*flag))
        .fold(0, |bits, (_, val)| bits | val);
        if let Some(shortcut) = vk.and_then(|k| Shortcut::from_keys(k, flags as u32)) {
            if !self.hotkeys.borrow().registered(shortcut) {
                self.accept_key(shortcut);
            }
        }
    }
    pub fn region_point(&self, x: f64, y: f64) -> Point {
        let scale = dpi(self.parent) as f64 / 96.0;
        let p = Point::new((x * scale).round() as i32, (y * scale).round() as i32);
        self.pending
            .borrow()
            .as_ref()
            .map(|b| Area::new(0, 0, b.w, b.h).clamp_edge(p))
            .unwrap_or(p)
    }
    pub fn scale(&self) -> f64 {
        dpi(self.parent) as f64 / 96.0
    }
    pub fn accept_key(&self, shortcut: Shortcut) {
        if let Some(i) = self.recording.get() {
            self.stop_recording();
            match shortcut.valid_for_capture() {
                Ok(value) => {
                    let mut keys = self.shortcuts.borrow().clone();
                    keys[i] = value;
                    *self.notice.borrow_mut() = match self.hotkeys.borrow_mut().apply(&keys, true) {
                        Ok(()) => {
                            self.shortcuts.replace(keys);
                            "Сочетания сохранены.".into()
                        }
                        Err(e) => e,
                    };
                }
                Err(e) => {
                    *self.notice.borrow_mut() = e;
                }
            }
            self.update();
        }
    }
    fn report(&self, message: String) {
        self.prompt.replace(Some(Prompt::Error(message)));
        self.show(self.parent);
        self.update();
    }
    pub fn dismiss(&self) {
        self.prompt.borrow_mut().take();
        self.update();
    }
    fn may_discard(&self, next: NextAction) -> bool {
        if self.prompt.borrow().is_some() {
            return false;
        }
        if let Err(e) = self.editor.finish_caption() {
            self.report(e);
            return false;
        }
        if self.editor.dirty.get() {
            self.prompt.replace(Some(Prompt::Discard(next)));
            self.show(self.parent);
            self.update();
            return false;
        }
        true
    }
    pub fn confirm(&self, next: NextAction) {
        self.dismiss();
        if !matches!(next, NextAction::Capture(_)) {
            self.editor.dirty.set(false);
        }
        match next {
            NextAction::Back => self.back(),
            NextAction::Capture(mode) => self.guard(|| self.begin_capture(mode)),
            NextAction::Close => unsafe {
                PostMessageW(self.parent, WM_CLOSE, 0, 0);
            },
            NextAction::Exit => unsafe {
                PostMessageW(self.parent, tray::ACTION, tray::EXIT, 0);
            },
        }
    }
    pub fn guard(&self, f: impl FnOnce() -> AppResult<()>) {
        if self.busy.replace(true) {
            return;
        }
        if let Err(e) = f() {
            self.report(e);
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
    pub fn capture(&self, mode: usize) -> AppResult<()> {
        if self.pending.borrow().is_some() || !self.may_discard(NextAction::Capture(mode)) {
            return Ok(());
        }
        self.begin_capture(mode)
    }
    fn begin_capture(&self, mode: usize) -> AppResult<()> {
        self.stop_recording();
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
            // Prepare the fullscreen WebView behind the compositor before exposing any of its pixels.
            if let Err(e) = self.cloak_region(true) {
                self.show(self.parent);
                return Err(e);
            }
            self.region_id.set(self.region_id.get().wrapping_add(1));
            *self.pending.borrow_mut() = Some(image);
            self.selection.set(None);
            unsafe {
                let mut rect = zeroed();
                GetWindowRect(self.parent, &mut rect);
                let style = GetWindowLongPtrW(self.parent, GWL_STYLE);
                let topmost =
                    GetWindowLongPtrW(self.parent, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0;
                self.region_window.set(Some(RegionWindow {
                    style,
                    rect,
                    topmost,
                }));
                if IsIconic(self.parent) != 0 {
                    ShowWindow(self.parent, SW_RESTORE);
                }
                SetWindowLongPtrW(
                    self.parent,
                    GWL_STYLE,
                    (style & !(WS_OVERLAPPEDWINDOW as isize)) | WS_POPUP as isize,
                );
                SetWindowTextW(
                    self.parent,
                    wide(tr("Simple Screen · Выбор области")).as_ptr(),
                );
                SetWindowPos(
                    self.parent,
                    HWND_TOPMOST,
                    area.x,
                    area.y,
                    area.w,
                    area.h,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            }
            self.update();
        }
        Ok(())
    }
    fn cloak_region(&self, cloak: bool) -> AppResult<()> {
        let value = i32::from(cloak);
        let hr = unsafe {
            DwmSetWindowAttribute(
                self.parent,
                DWMWA_CLOAK,
                (&value as *const i32).cast(),
                size_of::<i32>() as _,
            )
        };
        if hr < 0 {
            return Err(std::io::Error::from_raw_os_error(hr).to_string());
        }
        Ok(())
    }
    pub fn region_ready(&self, id: u64, ready: bool) {
        if self.region_id.get() != id || self.pending.borrow().is_none() {
            return;
        }
        if ready && self.cloak_region(false).is_ok() {
            unsafe {
                SetForegroundWindow(self.parent);
            }
        } else {
            self.return_to_tray.set(false);
            self.guard(|| {
                self.finish_selection(None)?;
                Err("Не удалось показать область захвата.".into())
            });
        }
    }
    fn open_editor(&self, image: Bitmap) {
        self.return_to_tray.set(false);
        let first = self.editor.doc.borrow().is_none();
        self.editor.install(image);
        if first {
            size_client(self.parent, 1020, 624);
        }
        unsafe {
            SetWindowTextW(self.parent, wide(tr("Simple Screen · Редактор")).as_ptr());
        }
        self.show(self.parent);
        self.update();
    }
    pub fn back(&self) {
        if self.may_discard(NextAction::Back) {
            unsafe {
                SetWindowTextW(self.parent, wide("Simple Screen").as_ptr());
            }
            self.editor.clear();
            size_client(self.parent, HOME_WIDTH, HOME_HEIGHT);
            self.update();
        }
    }
    pub fn save(&self) -> AppResult<()> {
        self.editor.finish_caption()?;
        if let Some(doc) = self.editor.doc.borrow().as_ref() {
            if let Some(path) = export::choose_path(
                self.parent,
                Some(&doc.filename),
                current().save_folder.as_deref(),
            )
            .map_err(|e| e.to_string())?
            {
                doc.export(|img| export::save(&path, img))?;
                self.export_done("PNG сохранён.");
            }
        }
        Ok(())
    }
    pub fn copy(&self) -> AppResult<()> {
        self.editor.finish_caption()?;
        if let Some(doc) = self.editor.doc.borrow().as_ref() {
            doc.export(|img| export::copy(self.parent, img))?;
            self.export_done("Снимок скопирован.");
        }
        Ok(())
    }
    fn export_done(&self, message: &str) {
        self.editor.dirty.set(false);
        self.editor.message(message);
        if current().close_after_export {
            unsafe {
                PostMessageW(self.parent, WM_CLOSE, 0, 0);
            }
        }
    }
    pub fn finish_selection(&self, crop: Option<Area>) -> AppResult<()> {
        let Some(full) = self.pending.borrow_mut().take() else {
            return Ok(());
        };
        self.selection.set(None);
        if let Some(window) = self.region_window.take() {
            unsafe {
                ShowWindow(self.parent, SW_HIDE);
                let _ = self.cloak_region(false);
                SetWindowLongPtrW(self.parent, GWL_STYLE, window.style);
                let rect = window.rect;
                SetWindowPos(
                    self.parent,
                    if window.topmost {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    },
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_FRAMECHANGED | SWP_NOACTIVATE,
                );
                let title = if self.editor.doc.borrow().is_some() {
                    tr("Simple Screen · Редактор")
                } else {
                    "Simple Screen"
                };
                SetWindowTextW(self.parent, wide(title).as_ptr());
            }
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
    fn event(&self, h: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        if h == self.parent {
            match msg {
                tray::ACTION => {
                    match w {
                        tray::OPEN => {
                            self.show(self.parent);
                        }
                        tray::FULL | tray::REGION => {
                            if l == 1 && w == tray::REGION {
                                self.return_to_tray.set(true);
                            }
                            self.guard(|| self.capture(w - tray::FULL));
                        }
                        tray::EXIT if self.pending.borrow().is_some() => {
                            self.guard(|| self.finish_selection(None));
                            unsafe {
                                PostMessageW(self.parent, tray::ACTION, tray::EXIT, 0);
                            }
                        }
                        tray::EXIT if !self.busy.get() && self.may_discard(NextAction::Exit) => unsafe {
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
                WM_CLOSE if self.pending.borrow().is_some() => {
                    self.guard(|| self.finish_selection(None));
                    return Some(0);
                }
                WM_ACTIVATE if w as u16 == WA_INACTIVE => {
                    self.stop_recording();
                    if !self.busy.get() && self.pending.borrow().is_some() {
                        self.guard(|| self.finish_selection(None));
                    }
                }
                WM_CLOSE if self.busy.get() || !self.may_discard(NextAction::Close) => {
                    return Some(0)
                }
                _ => (),
            }
            return None;
        }
        None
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
    fn recorder_handles_print_screen_on_release_without_a_physical_key_code() {
        use dioxus::html::{Code, Key, KeyboardData, Location, Modifiers, SerializedKeyboardData};
        use dioxus::prelude::KeyboardEvent;

        nwg::init().unwrap();
        let mut parent = nwg::Window::default();
        nwg::Window::builder()
            .flags(nwg::WindowFlags::POPUP)
            .build(&mut parent)
            .unwrap();
        let app = App::attach(hwnd(&parent.handle), Arc::new(|| {})).unwrap();
        let release = |key, code| {
            KeyboardEvent::new(
                Rc::new(KeyboardData::new(SerializedKeyboardData::new(
                    key,
                    code,
                    Location::Standard,
                    false,
                    Modifiers::CONTROL,
                    false,
                ))),
                true,
            )
        };

        // A duplicate reaches validation without depending on which keys Windows has reserved.
        app.shortcuts.borrow_mut()[1] = "Ctrl+PrintScreen".into();
        app.start_recording(0);
        app.record_key_release(release(Key::F8, Code::F8));
        assert_eq!(app.recording.get(), Some(0));
        app.record_key_release(release(Key::PrintScreen, Code::Unidentified));
        assert_eq!(app.recording.get(), None);
        assert_eq!(
            &*app.notice.borrow(),
            "Для двух режимов нужны разные сочетания."
        );
    }

    #[test]
    fn shortcut_changes_are_saved_and_cancel_preserves_the_binding() {
        nwg::init().unwrap();
        let mut parent = nwg::Window::default();
        nwg::Window::builder()
            .flags(nwg::WindowFlags::POPUP)
            .build(&mut parent)
            .unwrap();
        let app = App::attach(hwnd(&parent.handle), Arc::new(|| {})).unwrap();
        *app.hotkeys.borrow_mut() = Hotkeys::new(app.parent);
        let other = "Ctrl+Shift+F24".to_string();
        app.shortcuts.borrow_mut()[1] = other.clone();
        app.start_recording(0);
        app.accept_key(Shortcut::from_keys(0x42, (MOD_SHIFT | MOD_CONTROL) as u32).unwrap());
        assert_eq!(app.shortcuts.borrow()[0], "Ctrl+Shift+B");
        assert_eq!(app.shortcuts.borrow()[1], other);
        app.start_recording(0);
        app.stop_recording();
        assert!(app.recording.get().is_none());
        assert_eq!(app.shortcuts.borrow()[0], "Ctrl+Shift+B");
        app.start_recording(1);
        app.event(
            app.parent,
            WM_HOTKEY,
            1,
            (0x42 << 16) | MOD_CONTROL | MOD_SHIFT,
        );
        assert_eq!(app.shortcuts.borrow()[1], other);
        assert_eq!(hotkeys::load().unwrap(), *app.shortcuts.borrow());
        app.start_recording(1);
        app.event(
            app.parent,
            WM_HOTKEY,
            1,
            ((VK_F23 as isize) << 16) | MOD_CONTROL | MOD_SHIFT,
        );
        assert_eq!(app.shortcuts.borrow()[1], "Ctrl+Shift+F23");
        assert_eq!(hotkeys::load().unwrap(), *app.shortcuts.borrow());
        assert!(app.editor.doc.borrow().is_none());
    }
}
