#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod editor;
mod geometry;
mod platform;
mod preferences;
mod ui;

use platform::{tray, window};

type AppResult<T> = std::result::Result<T, String>;

// Group icon resource defined in app-icon.rc.
const APP_ICON_ID: u16 = 1;
fn main() {
    unsafe {
        winapi::um::winuser::SetProcessDpiAwarenessContext(
            winapi::shared::windef::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    if let Err(e) = native_windows_gui::init() {
        window::warn(std::ptr::null_mut(), &e.to_string());
        return;
    }
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--window") {
        let host = args
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or_default() as _;
        let action = args
            .next()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(tray::OPEN);
        if unsafe { winapi::um::winuser::IsWindow(host) } != 0 {
            app::prepare_window(host, action, args.next().as_deref() == Some("--cropped"));
            ui::launch();
        }
    } else if let Err(e) = tray::run() {
        window::warn(std::ptr::null_mut(), &e);
    }
}
