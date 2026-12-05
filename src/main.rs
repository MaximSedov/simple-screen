#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bitmap;
mod editor;
mod export;
mod geometry;
mod hotkeys;
mod ui;

fn main() {
    if let Err(e) = app::run() {
        ui::warn(std::ptr::null_mut(), &e.to_string());
    }
}
