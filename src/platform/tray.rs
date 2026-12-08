use crate::{
    editor::bitmap::Bitmap,
    platform::{
        hotkeys::{self, Hotkeys},
        selection::{self, Selection},
        wide,
        window::{hwnd, warn},
    },
    AppResult,
};
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    io::Write,
    mem::{size_of, zeroed},
    process::{ChildStdin, Command, Stdio},
    ptr::{null, null_mut},
    rc::Rc,
};
use winapi::{
    shared::{
        windef::{HICON, HWND, POINT},
        winerror::ERROR_ALREADY_EXISTS,
    },
    um::{
        errhandlingapi::GetLastError, handleapi::CloseHandle, shellapi::*, synchapi::CreateMutexW,
        winuser::*,
    },
};

const HOST_TITLE: &str = "Simple Screen · Tray Host";
const TRAY_EVENT: u32 = WM_APP + 70;
pub const ACTION: u32 = WM_APP + 71;
pub const READY: u32 = WM_APP + 72;
pub const EXIT_ACCEPTED: u32 = WM_APP + 73;
const WORKER_ENDED: u32 = WM_APP + 74;

pub const OPEN: usize = 1;
pub const FULL: usize = 2;
pub const REGION: usize = 3;
pub const EXIT: usize = 4;

struct Tray {
    window: nwg::Window,
    icon: HICON,
    taskbar_created: u32,
    hotkeys: RefCell<Hotkeys>,
    child_pid: Cell<u32>,
    child_window: Cell<HWND>,
    pending: Cell<Option<usize>>,
    selection: RefCell<Option<Selection>>,
    crop_input: RefCell<Option<ChildStdin>>,
    cancelling_crop: Cell<bool>,
    quitting: Cell<bool>,
}

impl Tray {
    fn handle(&self) -> HWND {
        hwnd(&self.window.handle)
    }

    fn register_keys(&self) -> AppResult<()> {
        let keys = hotkeys::load().unwrap_or_else(|_| hotkeys::DEFAULTS.map(str::to_owned));
        self.hotkeys.borrow_mut().apply(&keys, false)
    }

    fn icon_data(&self) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.handle();
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.hIcon = self.icon;
        data.uCallbackMessage = TRAY_EVENT;
        let tip = wide("Simple Screen");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }

    fn add_icon(&self) -> AppResult<()> {
        let mut data = self.icon_data();
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &mut data) == 0 {
                return Err("Не удалось добавить значок в область уведомлений Windows.".into());
            }
            *data.u.uVersion_mut() = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &mut data);
        }
        Ok(())
    }

    fn menu(&self, x: i32, y: i32) {
        crate::preferences::reload();
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            for (id, name) in [
                (OPEN, "Открыть Simple Screen"),
                (FULL, "Снять весь экран"),
                (REGION, "Выбрать область"),
                (EXIT, "Выход"),
            ] {
                if id == EXIT {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                AppendMenuW(
                    menu,
                    MF_STRING,
                    id,
                    wide(crate::preferences::tr(name)).as_ptr(),
                );
            }
            SetMenuDefaultItem(menu, OPEN as _, 0);
            let mut p = POINT { x, y };
            if x == -1 && y == -1 {
                GetCursorPos(&mut p);
            }
            SetForegroundWindow(self.handle());
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                p.x,
                p.y,
                0,
                self.handle(),
                null(),
            ) as usize;
            DestroyMenu(menu);
            PostMessageW(self.handle(), WM_NULL, 0, 0);
            self.command(command);
        }
    }

    fn command(&self, action: usize) {
        if !(OPEN..=EXIT).contains(&action) || self.quitting.get() {
            return;
        }
        if self.selection.borrow().is_some() {
            if action == EXIT {
                self.selection.take();
                self.cancel_crop();
                if self.child_pid.get() == 0 {
                    nwg::stop_thread_dispatch();
                } else {
                    self.quitting.set(true);
                }
            }
            return;
        }
        let pid = self.child_pid.get();
        if pid != 0 {
            let window = self.child_window.get();
            unsafe {
                AllowSetForegroundWindow(pid);
            }
            if window.is_null() || unsafe { IsWindow(window) } == 0 {
                self.pending.set(Some(action));
            } else {
                unsafe {
                    PostMessageW(window, ACTION, action, 0);
                }
            }
        } else if action == EXIT {
            nwg::stop_thread_dispatch();
        } else {
            let result = if action == REGION {
                self.select_region()
            } else {
                self.launch(action, false)
            };
            if let Err(e) = result {
                warn(self.handle(), &e);
            }
        }
    }

    fn select_region(&self) -> AppResult<()> {
        crate::preferences::reload();
        let (image, area) = Bitmap::capture()?;
        let selection = Selection::start(image, area, self.handle())?;
        self.selection.replace(Some(selection));
        Ok(())
    }

    fn finish_selection(&self, handle: HWND) -> AppResult<()> {
        if self
            .selection
            .borrow()
            .as_ref()
            .is_some_and(|s| s.handle() == handle)
        {
            match self.selection.take().unwrap().crop() {
                Ok(Some(image)) => self.send_crop(image)?,
                result => {
                    self.cancel_crop();
                    result?;
                }
            }
        }
        Ok(())
    }

    fn cancel_crop(&self) {
        if self.crop_input.take().is_some() {
            self.cancelling_crop.set(true);
        }
    }

    fn send_crop(&self, image: Bitmap) -> AppResult<()> {
        if self.child_pid.get() == 0 {
            self.launch(FULL, true)?;
        }
        let mut input = self
            .crop_input
            .take()
            .ok_or("Не удалось открыть интерфейс.")?;
        unsafe {
            AllowSetForegroundWindow(self.child_pid.get());
        }
        let packet = image.capture_packet();
        std::thread::spawn(move || {
            let _ = input.write_all(&packet);
        });
        Ok(())
    }

    fn launch(&self, action: usize, cropped: bool) -> AppResult<()> {
        let host = self.handle() as usize;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut command = Command::new(exe);
        command
            .arg("--window")
            .arg(host.to_string())
            .arg(action.to_string());
        // Pass a selected region to the editor without saving the screenshot to disk.
        if cropped {
            command.arg("--cropped").stdin(Stdio::piped());
        }
        let mut child = command.spawn().map_err(|e| {
            format!(
                "{} {e}",
                crate::preferences::tr("Не удалось открыть интерфейс.")
            )
        })?;
        let pid = child.id();
        self.child_pid.set(pid);
        self.crop_input.replace(child.stdin.take());
        unsafe {
            AllowSetForegroundWindow(pid);
        }
        std::thread::spawn(move || {
            let failed = child.wait().map_or(true, |s| !s.success());
            unsafe {
                PostMessageW(host as HWND, WORKER_ENDED, pid as _, failed as isize);
            }
        });
        Ok(())
    }

    fn event(&self, msg: u32, w: usize, l: isize) -> Option<isize> {
        match msg {
            TRAY_EVENT => match (l as u32) & 0xffff {
                NIN_SELECT | NIN_KEYSELECT => self.command(OPEN),
                WM_CONTEXTMENU => self.menu(w as i16 as i32, (w >> 16) as i16 as i32),
                _ => (),
            },
            WM_HOTKEY => {
                let mode = self.hotkeys.borrow().mode(w as i32);
                if let Some(mode) = mode {
                    if self.child_pid.get() == 0 || self.cancelling_crop.get() {
                        self.command([FULL, REGION][mode]);
                    }
                }
            }
            ACTION => self.command(w),
            selection::DRAG_STARTED if self.child_pid.get() == 0 => {
                if self
                    .selection
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| s.handle() == w as HWND)
                {
                    // Start WebView2 while the user is drawing the rectangle.
                    let _ = self.launch(FULL, true);
                }
            }
            selection::COMPLETE => {
                if let Err(e) = self.finish_selection(w as HWND) {
                    warn(self.handle(), &e);
                }
            }
            READY => {
                let mut pid = 0;
                let window = w as HWND;
                unsafe {
                    GetWindowThreadProcessId(window, &mut pid);
                }
                if pid == 0 || pid != self.child_pid.get() {
                    return Some(0);
                }
                self.child_window.set(window);
                // The editor now handles shortcuts, including recording an already active chord.
                *self.hotkeys.borrow_mut() = Hotkeys::new(self.handle());
                unsafe {
                    PostMessageW(window, ACTION, l as usize, 0);
                }
                if let Some(next) = self.pending.take() {
                    unsafe {
                        PostMessageW(window, ACTION, next, 0);
                    }
                }
                return Some(1);
            }
            EXIT_ACCEPTED if w == self.child_pid.get() as usize => self.quitting.set(true),
            WORKER_ENDED if w == self.child_pid.get() as usize => {
                self.child_pid.set(0);
                self.child_window.set(null_mut());
                self.crop_input.take();
                self.cancelling_crop.set(false);
                if self.quitting.get() {
                    nwg::stop_thread_dispatch();
                } else {
                    if let Err(e) = self.register_keys() {
                        warn(self.handle(), &e);
                    }
                    if l != 0 && self.selection.borrow().is_none() {
                        warn(self.handle(), "Окно Simple Screen завершилось с ошибкой. Его можно открыть снова из трея.");
                    }
                    if let Some(action) = self.pending.take() {
                        self.command(action);
                    }
                }
            }
            m if m == self.taskbar_created => {
                let _ = self.add_icon();
            }
            _ => return None,
        }
        Some(0)
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &mut self.icon_data());
            DestroyIcon(self.icon);
        }
    }
}

pub fn run() -> AppResult<()> {
    // The local namespace gives each interactive Windows session its own tray icon.
    let mutex =
        unsafe { CreateMutexW(null_mut(), 0, wide("Local\\SimpleScreen.Tray.v1").as_ptr()) };
    if mutex.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let existing = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let result = if existing {
        for _ in 0..50 {
            let h = unsafe { FindWindowW(null(), wide(HOST_TITLE).as_ptr()) };
            if !h.is_null() {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(h, &mut pid);
                    AllowSetForegroundWindow(pid);
                    PostMessageW(h, ACTION, OPEN, 0);
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Ok(())
    } else {
        run_host()
    };
    unsafe {
        CloseHandle(mutex);
    }
    result
}

fn run_host() -> AppResult<()> {
    let mut window = nwg::Window::default();
    nwg::Window::builder()
        .title(HOST_TITLE)
        .flags(nwg::WindowFlags::POPUP)
        .ex_flags(WS_EX_TOOLWINDOW)
        .build(&mut window)
        .map_err(|e| e.to_string())?;
    let h = hwnd(&window.handle);
    let icon = unsafe {
        LoadImageW(
            winapi::um::libloaderapi::GetModuleHandleW(null()),
            MAKEINTRESOURCEW(crate::APP_ICON_ID),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        ) as HICON
    };
    if icon.is_null() {
        return Err("Не удалось загрузить значок Simple Screen.".into());
    }
    let tray = Rc::new(Tray {
        window,
        icon,
        taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        hotkeys: RefCell::new(Hotkeys::new(h)),
        child_pid: Cell::new(0),
        child_window: Cell::new(null_mut()),
        pending: Cell::new(None),
        selection: RefCell::default(),
        crop_input: RefCell::default(),
        cancelling_crop: Cell::new(false),
        quitting: Cell::new(false),
    });
    let weak = Rc::downgrade(&tray);
    let handler = nwg::bind_raw_event_handler(&tray.window.handle, 0x10002, move |_, m, w, l| {
        weak.upgrade()?.event(m, w, l)
    })
    .map_err(|e| e.to_string())?;
    tray.add_icon()?;
    if tray.register_keys().is_err() {
        tray.command(OPEN);
    }
    nwg::dispatch_thread_events();
    let _ = nwg::unbind_raw_event_handler(&handler);
    Ok(())
}
