pub mod export;
pub mod hotkeys;
pub mod selection;
pub mod tray;
pub mod window;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
