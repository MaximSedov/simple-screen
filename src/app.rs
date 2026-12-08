use crate::preferences::{current, tr, Preferences, Theme};
use crate::{
    editor::{bitmap::Bitmap, Editor},
    platform::{
        export,
        hotkeys::{self, Hotkeys, Shortcut},
        selection::{self, Selection},
        tray, wide,
        window::*,
    },
    AppResult,
};
use futures_channel::oneshot;
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    io::Read,
    mem::size_of,
    ptr::null_mut,
    rc::Rc,
    sync::Arc,
};
use winapi::{
    shared::windef::HWND,
    um::{dwmapi::*, winuser::*},
};

struct Startup {
    host: HWND,
    action: usize,
    frame: Option<oneshot::Receiver<AppResult<Option<Vec<u8>>>>>,
}
thread_local! {
    static STARTUP: RefCell<Option<Startup>> = const { RefCell::new(None) };
}
pub fn prepare_window(host: HWND, action: usize, cropped: bool) {
    let frame = (action == tray::FULL).then(|| {
        let (sender, receiver) = oneshot::channel();
        // While WebView2 starts, freeze the desktop or wait for the crop from the tray.
        std::thread::spawn(move || {
            let frame = if cropped {
                let mut packet = Vec::new();
                std::io::stdin()
                    .lock()
                    .read_to_end(&mut packet)
                    .map(|_| (!packet.is_empty()).then_some(packet))
                    .map_err(|e| e.to_string())
            } else {
                Bitmap::capture().map(|(image, _)| Some(image.capture_packet()))
            };
            let _ = sender.send(frame);
        });
        receiver
    });
    STARTUP.with(|slot| {
        *slot.borrow_mut() = Some(Startup {
            host,
            action,
            frame,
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

pub struct App {
    host: HWND,
    frozen: RefCell<Option<AppResult<Bitmap>>>,
    parent: HWND,
    selection: RefCell<Option<Selection>>,
    pub prompt: RefCell<Option<Prompt>>,
    pub editor: Editor,
    hotkeys: RefCell<Hotkeys>,
    pub shortcuts: RefCell<[String; 2]>,
    pub recording: Cell<Option<usize>>,
    pub notice: RefCell<String>,
    busy: Cell<bool>,
    was_visible: Cell<bool>,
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
        let (host, action, frame) = startup.map_or((null_mut(), tray::OPEN, None), |s| {
            (s.host, s.action, s.frame)
        });
        let app = Rc::new(Self {
            host,
            frozen: RefCell::default(),
            parent,
            selection: RefCell::default(),
            prompt: RefCell::default(),
            editor,
            hotkeys: RefCell::new(Hotkeys::new(parent)),
            shortcuts: RefCell::new(names),
            recording: Cell::default(),
            notice: RefCell::default(),
            busy: Cell::default(),
            was_visible: Cell::default(),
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
        app.apply_appearance();
        if let Some(frame) = frame {
            let app = Rc::clone(&app);
            dioxus::prelude::spawn(async move {
                let bitmap = match frame.await {
                    Ok(Ok(Some(packet))) => Bitmap::read_capture(packet.as_slice()),
                    Ok(Ok(None)) => {
                        // The selection was cancelled before a screenshot was sent.
                        unsafe { PostMessageW(app.parent, WM_CLOSE, 0, 0) };
                        return;
                    }
                    Ok(Err(e)) => Err(e),
                    Err(_) => Err("Рабочий стол недоступен".into()),
                };
                app.frozen.replace(Some(bitmap));
                if let Err(e) = app.connect(action, loaded) {
                    app.report(e);
                }
            });
        } else {
            app.connect(action, loaded)?;
        }
        Ok(app)
    }

    fn connect(&self, action: usize, loaded: AppResult<[String; 2]>) -> AppResult<()> {
        if !self.host.is_null() {
            // The hidden editor must not interrupt a drag while WebView2 starts.
            dioxus::desktop::window().set_focusable(true);
            if unsafe { SendMessageW(self.host, tray::READY, self.parent as _, action as _) } == 0 {
                return Err("Не удалось связаться со значком Simple Screen в трее.".into());
            }
        }
        *self.notice.borrow_mut() = match self
            .hotkeys
            .borrow_mut()
            .apply(&self.shortcuts.borrow(), false)
        {
            Ok(()) => "Сочетания работают и в трее.".into(),
            Err(e) => e,
        };
        if let Err(e) = loaded {
            *self.notice.borrow_mut() = e;
        }
        Ok(())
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
        if self.selection.borrow().is_some() || !self.may_discard(NextAction::Capture(mode)) {
            return Ok(());
        }
        self.begin_capture(mode)
    }
    fn begin_capture(&self, mode: usize) -> AppResult<()> {
        self.stop_recording();
        let visible = unsafe { IsWindowVisible(self.parent) != 0 };
        let minimized = unsafe { IsIconic(self.parent) != 0 };
        self.was_visible.set(visible);
        self.was_minimized.set(minimized);
        if visible {
            unsafe {
                ShowWindow(self.parent, SW_HIDE);
                if !minimized {
                    DwmFlush();
                }
            }
        }
        if mode == 0 {
            let image = self
                .frozen
                .borrow_mut()
                .take()
                .unwrap_or_else(|| Bitmap::capture().map(|(image, _)| image))?;
            self.open_editor(image);
        } else {
            let (image, area) = Bitmap::capture()?;
            let selection = Selection::start(image, area, self.parent)?;
            self.selection.replace(Some(selection));
        }
        Ok(())
    }
    fn open_editor(&self, image: Bitmap) {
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
    fn finish_selection(&self, selection: Selection) -> AppResult<()> {
        match selection.crop()? {
            Some(image) => self.open_editor(image),
            None if !self.was_visible.get() => (),
            None if self.was_minimized.get() => unsafe {
                ShowWindow(self.parent, SW_SHOWMINNOACTIVE);
            },
            None => self.show(self.parent),
        }
        Ok(())
    }
    fn event(&self, h: HWND, msg: u32, w: usize, l: isize) -> Option<isize> {
        if h == self.parent {
            match msg {
                tray::ACTION => {
                    match w {
                        tray::OPEN if self.selection.borrow().is_none() => {
                            self.show(self.parent);
                        }
                        tray::FULL | tray::REGION => {
                            self.guard(|| self.capture(w - tray::FULL));
                        }
                        tray::EXIT if !self.busy.get() && self.may_discard(NextAction::Exit) => unsafe {
                            self.selection.take();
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
                selection::COMPLETE => {
                    if self
                        .selection
                        .borrow()
                        .as_ref()
                        .is_some_and(|s| s.handle() == w as HWND)
                    {
                        if let Some(selection) = self.selection.take() {
                            self.guard(|| self.finish_selection(selection));
                        }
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
                WM_ACTIVATE if w as u16 == WA_INACTIVE => self.stop_recording(),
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
