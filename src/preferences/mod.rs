mod translations;
pub use translations::tr;

use std::{
    cell::RefCell,
    fs,
    io::{self, Write},
    path::PathBuf,
};
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Russian,
    English,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
    pub close_after_export: bool,
    pub save_folder: Option<PathBuf>,
}
impl Preferences {
    fn path() -> io::Result<PathBuf> {
        let dir = std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("LOCALAPPDATA is unavailable"))?;
        Ok(PathBuf::from(dir)
            .join("SimpleScreen")
            .join("preferences.txt"))
    }
    fn load() -> Self {
        let mut p = Self::default();
        if let Ok(data) = Self::path().and_then(fs::read_to_string) {
            for line in data.lines() {
                match line {
                    "theme=dark" => p.theme = Theme::Dark,
                    "language=en" => p.language = Language::English,
                    "close_after_export=true" => p.close_after_export = true,
                    _ => {
                        if let Some(folder) =
                            line.strip_prefix("save_folder=").filter(|s| !s.is_empty())
                        {
                            p.save_folder = Some(PathBuf::from(folder));
                        }
                    }
                }
            }
        }
        p
    }
    pub fn theme_id(&self) -> &'static str {
        match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
    pub fn lang(&self) -> &'static str {
        match self.language {
            Language::Russian => "ru",
            Language::English => "en",
        }
    }
    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(file, "theme={}\nlanguage={}", self.theme_id(), self.lang())?;
        writeln!(file, "close_after_export={}", self.close_after_export)?;
        if let Some(folder) = &self.save_folder {
            writeln!(file, "save_folder={}", folder.display())?;
        }
        file.persist(path)?;
        CURRENT.replace(self);
        Ok(())
    }
}
thread_local! {
    static CURRENT: RefCell<Preferences> = RefCell::new(Preferences::load());
}
pub fn current() -> Preferences {
    CURRENT.with_borrow(Clone::clone)
}
pub fn reload() {
    CURRENT.replace(Preferences::load());
}
