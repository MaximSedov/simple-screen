#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod annotation;
mod app;
mod bitmap;
mod caption;
mod components;
mod editor;
mod export;
mod frontend;
mod geometry;
mod hotkeys;
mod preferences;
mod tray;
mod ui;
// Group icon resource defined in app-icon.rc.
const APP_ICON_ID: u16 = 1;
fn main() {
    unsafe {
        winapi::um::winuser::SetProcessDpiAwarenessContext(
            winapi::shared::windef::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    if let Err(e) = native_windows_gui::init() {
        ui::warn(std::ptr::null_mut(), &e.to_string());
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
            app::prepare_window(host, action);
            frontend::launch();
        }
    } else if let Err(e) = tray::run() {
        ui::warn(std::ptr::null_mut(), &e);
    }
}
