use crate::AppResult;
use std::{
    fs,
    io::{ErrorKind, Write},
    path::PathBuf,
};
use winapi::{shared::windef::HWND, um::winuser::*};

pub const DEFAULTS: [&str; 2] = ["Ctrl+Shift+F8", "Ctrl+Shift+F9"];
// Capture modes use IDs 1 through 4 while swapping bindings.
const RECORD_PRINT_SCREEN: i32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    mods: u32,
    key: u32,
}

impl Shortcut {
    pub fn from_keys(key: usize, mods: u32) -> Option<Self> {
        let key = u32::try_from(key).ok()?;
        let candidate = Self { key, mods };
        candidate.key_name().map(|_| candidate)
    }
    fn key_name(self) -> Option<String> {
        match self.key {
            0x30..=0x39 | 0x41..=0x5a => Some(char::from_u32(self.key)?.to_string()),
            k if (VK_F1 as u32..=VK_F24 as u32).contains(&k) => {
                Some(format!("F{}", k - VK_F1 as u32 + 1))
            }
            k if k == VK_SNAPSHOT as u32 => Some("PrintScreen".into()),
            _ => None,
        }
    }
    pub fn display(self) -> String {
        let mut parts = Vec::new();
        for (flag, name) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
            (MOD_WIN, "Win"),
        ] {
            if self.mods & flag as u32 != 0 {
                parts.push(name.to_string());
            }
        }
        parts.push(self.key_name().unwrap_or_default());
        parts.join("+")
    }
    pub fn valid_for_capture(self) -> AppResult<String> {
        let value = self.display();
        Self::parse(&value)?;
        Ok(value)
    }
    fn parse(text: &str) -> AppResult<Self> {
        let mut mods = 0;
        let mut key = None;
        for token in text.split('+').map(|s| s.trim().to_ascii_uppercase()) {
            let flag = match token.as_str() {
                "CTRL" => MOD_CONTROL,
                "SHIFT" => MOD_SHIFT,
                "ALT" => MOD_ALT,
                "WIN" => MOD_WIN,
                _ => 0,
            };
            if flag != 0 && mods & flag == 0 {
                mods |= flag;
                continue;
            }
            let code = match token.as_str() {
                "PRINTSCREEN" | "PRTSC" => Some(VK_SNAPSHOT as u32),
                s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                    Some(s.as_bytes()[0] as u32)
                }
                s => s
                    .strip_prefix('F')
                    .and_then(|n| n.parse::<u32>().ok())
                    .filter(|n| (1..=24).contains(n))
                    .map(|n| VK_F1 as u32 + n - 1),
            };
            if code.is_none() || key.is_some() {
                return Err("Укажите сочетание клавиш, например Ctrl+Alt+S или F8.".into());
            }
            key = code;
        }
        let key = key.ok_or("В сочетании нужна клавиша F1–F24, буква, цифра или PrintScreen.")?;
        if mods == 0 && key < VK_F1 as u32 && key != VK_SNAPSHOT as u32 {
            return Err("Добавьте к букве или цифре Ctrl, Alt, Shift или Win.".into());
        }
        Ok(Self {
            mods: mods as u32,
            key,
        })
    }
}

#[cfg(test)]
fn settings_path() -> AppResult<PathBuf> {
    thread_local! { static TEST_DIR: tempfile::TempDir = tempfile::tempdir().unwrap(); }
    Ok(TEST_DIR.with(|dir| dir.path().join("hotkeys.txt")))
}

#[cfg(not(test))]
fn settings_path() -> AppResult<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Недоступна папка настроек Windows")?)
            .join("SimpleScreen")
            .join("hotkeys.txt"),
    )
}
pub fn load() -> AppResult<[String; 2]> {
    let data = match fs::read_to_string(settings_path()?) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(DEFAULTS.map(str::to_owned)),
        Err(e) => return Err(e.to_string()),
    };
    let mut lines = data.lines();
    match (lines.next(), lines.next(), lines.next()) {
        (Some(a), Some(b), None) => Ok([a.into(), b.into()]),
        _ => Err("Повреждён файл настроек горячих клавиш.".into()),
    }
}
fn save(names: &[String; 2]) -> AppResult<()> {
    let path = settings_path()?;
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    writeln!(file, "{}\n{}", names[0].trim(), names[1].trim()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub struct Hotkeys {
    hwnd: HWND,
    active: Vec<(Shortcut, i32)>,
    listening_for_print_screen: bool,
}
impl Hotkeys {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            active: Vec::new(),
            listening_for_print_screen: false,
        }
    }
    pub fn mode(&self, id: i32) -> Option<usize> {
        self.active.iter().position(|(_, n)| *n == id)
    }
    pub fn registered(&self, key: Shortcut) -> bool {
        self.active.iter().any(|(s, _)| *s == key)
    }
    pub fn listen_for_print_screen(&mut self) {
        let key = Shortcut {
            mods: 0,
            key: VK_SNAPSHOT as u32,
        };
        if !self.listening_for_print_screen && !self.registered(key) {
            // Windows can consume Print Screen before the focused WebView gets a key event.
            self.listening_for_print_screen = unsafe {
                RegisterHotKey(self.hwnd, RECORD_PRINT_SCREEN, MOD_NOREPEAT as u32, key.key) != 0
            };
        }
    }
    pub fn stop_listening_for_print_screen(&mut self) {
        if self.listening_for_print_screen {
            unsafe {
                UnregisterHotKey(self.hwnd, RECORD_PRINT_SCREEN);
            }
            self.listening_for_print_screen = false;
        }
    }
    pub fn apply(&mut self, names: &[String; 2], persist: bool) -> AppResult<()> {
        let desired = [Shortcut::parse(&names[0])?, Shortcut::parse(&names[1])?];
        if desired[0] == desired[1] {
            return Err("Для двух режимов нужны разные сочетания.".into());
        }
        let mut next = Vec::new();
        let mut added = Vec::new();
        let result = (|| {
            for (index, key) in desired.iter().enumerate() {
                if let Some(entry) = self.active.iter().find(|(k, _)| k == key) {
                    next.push(*entry);
                    continue;
                }
                let id = (1..=4)
                    .find(|id| !self.active.iter().any(|(_, n)| n == id) && !added.contains(id))
                    .unwrap();
                if unsafe { RegisterHotKey(self.hwnd, id, key.mods | MOD_NOREPEAT as u32, key.key) }
                    == 0
                {
                    return Err(format!(
                        "{}: {}.",
                        crate::preferences::tr("Сочетание занято или недоступно"),
                        names[index]
                    ));
                }
                next.push((*key, id));
                added.push(id);
            }
            if persist {
                save(names)?
            }
            Ok(())
        })();
        if let Err(e) = result {
            for id in added {
                unsafe {
                    UnregisterHotKey(self.hwnd, id);
                }
            }
            return Err(e);
        }
        for (_, id) in &self.active {
            if !next.iter().any(|(_, n)| n == id) {
                unsafe {
                    UnregisterHotKey(self.hwnd, *id);
                }
            }
        }
        self.active = next;
        Ok(())
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.stop_listening_for_print_screen();
        for (_, id) in &self.active {
            unsafe {
                UnregisterHotKey(self.hwnd, *id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_parser_normalizes_names_and_rejects_ambiguous_chords() {
        assert_eq!(
            Shortcut::parse(" ctrl + ALT + s "),
            Shortcut::parse("Alt+Ctrl+S")
        );
        assert_eq!(Shortcut::parse("PrtSc"), Shortcut::parse("PrintScreen"));
        for text in ["F8", "Shift+F24", "Win+7"] {
            assert!(Shortcut::parse(text).is_ok());
        }
        for text in ["", "Ctrl", "A", "F25", "Ctrl+Ctrl+S", "Alt+X+Y", "Ctrl+"] {
            assert!(Shortcut::parse(text).is_err(), "{text}");
        }
    }
}
