use std::{
    cell::Cell,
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
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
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
                match line.trim() {
                    "theme=dark" => p.theme = Theme::Dark,
                    "language=en" => p.language = Language::English,
                    _ => (),
                }
            }
        }
        p
    }
    pub fn theme_id(self) -> &'static str {
        match self.theme {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }
    pub fn lang(self) -> &'static str {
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
        file.persist(path)?;
        CURRENT.set(self);
        Ok(())
    }
}
thread_local! {static CURRENT:Cell<Preferences>=Cell::new(Preferences::load());}
pub fn current() -> Preferences {
    CURRENT.get()
}
pub fn reload() {
    CURRENT.set(Preferences::load());
}
pub fn tr(s: &str) -> &str {
    if current().language == Language::Russian {
        return s;
    }
    match s {
        "Снимок экрана" => "Screen capture",
        "Весь экран" => "Full screen",
        "Выбрать область" => "Select area",
        "Горячие клавиши" => "Keyboard shortcuts",
        "Нажмите сочетание, чтобы изменить" => {
            "Click a shortcut to change it"
        }
        "Выбранная область" => "Selected area",
        "Нажмите клавиши…" => "Press keys…",
        "Нажмите сочетание. Esc отменяет запись." => {
            "Press a shortcut. Esc cancels."
        }
        "Применить" => "Apply",
        "Выбор" => "Select",
        "Стрелка" => "Arrow",
        "Текст" => "Text",
        "Размытие" => "Blur",
        "Разметка" => "Editor",
        "Инструменты" => "Tools",
        "Настройки инструмента" => "Tool options",
        "Форма стрелки" => "Arrow style",
        "Прямая" => "Straight",
        "Дуга" => "Curved",
        "Двойная" => "Double-ended",
        "Цвет" => "Color",
        "Коралловый" => "Coral",
        "Янтарный" => "Amber",
        "Зелёный" => "Green",
        "Бирюзовый" => "Teal",
        "Синий" => "Blue",
        "Фиолетовый" => "Purple",
        "Белый" => "White",
        "Чёрный" => "Black",
        "Обведите участок снимка мышью" => "Drag over the area to blur",
        "Перетащите объект на новое место" => {
            "Drag an object to move it"
        }
        "Холст снимка" => "Screenshot canvas",
        "К захвату" => "Back to capture",
        "Отменить" => "Undo",
        "Скопировать" => "Copy",
        "Сохранить PNG…" => "Save PNG…",
        "Сохранить снимок" => "Save screenshot",
        "Снимок.png" => "Screenshot.png",
        "Изображение PNG (*.png)" => "PNG image (*.png)",
        "Интерфейс" => "Interface",
        "Тема" => "Theme",
        "Светлая" => "Light",
        "Тёмная" => "Dark",
        "Язык" => "Language",
        "Simple Screen · Редактор" => "Simple Screen · Editor",
        "Simple Screen · Холст" => "Simple Screen · Canvas",
        "Simple Screen · Выбор области" => "Simple Screen · Select area",
        "Запись сочетания" => "Record shortcut",
        "Закрыть текущий снимок без сохранения правок?" => {
            "Discard your unsaved changes?"
        }
        "Протяните от начала к острию" => {
            "Drag from the tail to the arrowhead"
        }
        "Щёлкните на снимке и печатайте" => {
            "Click the image and start typing"
        }
        "Обведите участок для размытия" => "Drag over the area to blur",
        "Перетащите стрелку, подпись или размытие" => {
            "Drag an arrow, caption or blur to move it"
        }
        "Enter — готово, Esc — отмена" => "Enter to finish, Esc to cancel",
        "Последняя правка отменена." => "Last edit undone.",
        "Открыть Simple Screen" => "Open Simple Screen",
        "Снять весь экран" => "Capture full screen",
        "Выход" => "Quit",
        "Сочетания сохранены." => "Shortcuts saved.",
        "Сочетания работают и в трее." => {
            "Shortcuts work while Simple Screen is in the tray."
        }
        "Нажмите «Применить», чтобы сохранить." => {
            "Click Apply to save your shortcuts."
        }
        "PNG сохранён." => "PNG saved.",
        "Снимок скопирован." => "Screenshot copied.",
        "Выделите область мышью  ·  Esc для отмены" => {
            "Drag to select an area  ·  Esc to cancel"
        }
        "Не удалось открыть интерфейс." => "Could not open the interface.",
        "Окно Simple Screen завершилось с ошибкой. Его можно открыть снова из трея." => {
            "The editor closed unexpectedly. Open it again from the tray."
        }
        "Не удалось добавить значок в область уведомлений Windows." => {
            "Could not add the notification icon."
        }
        "Не удалось загрузить значок Simple Screen." => {
            "Could not load the tray icon."
        }
        "Не удалось связаться со значком Simple Screen в трее." => {
            "Could not connect to Simple Screen in the tray."
        }
        "Не удалось создать дочернее окно Windows" => {
            "Could not create the editor window."
        }
        "Недопустимый размер изображения" => {
            "Invalid image dimensions."
        }
        "Не удалось создать контекст рисования Windows" => {
            "Could not initialize the drawing surface."
        }
        "Недостаточно памяти для снимка" => {
            "There is not enough memory for the screenshot."
        }
        "Не удалось подготовить изображение" => {
            "Could not prepare the image."
        }
        "Рабочий стол недоступен" => "The desktop is unavailable.",
        "Windows не удалось получить изображение рабочего стола" => {
            "Windows could not capture the desktop."
        }
        "Не удалось скопировать область" => {
            "Could not copy the selected area."
        }
        "Не удалось открыть шрифт" => "Could not load the font.",
        "Не удалось измерить подпись" => "Could not measure the caption.",
        "Укажите сочетание клавиш, например Ctrl+Alt+S или F8." => {
            "Choose a shortcut such as Ctrl+Alt+S or F8."
        }
        "В сочетании нужна клавиша F1–F24, буква, цифра или PrintScreen." => {
            "Include a letter, digit, F1–F24 or PrintScreen."
        }
        "Добавьте к букве или цифре Ctrl, Alt, Shift или Win." => {
            "Add Ctrl, Alt, Shift or Win to the letter or digit."
        }
        "Недоступна папка настроек Windows" => {
            "The Windows settings folder is unavailable."
        }
        "Повреждён файл настроек горячих клавиш." => {
            "The keyboard shortcut settings file is damaged."
        }
        "Для двух режимов нужны разные сочетания." => {
            "Use different shortcuts for the two capture modes."
        }
        "Недопустимый путь к файлу" => "Invalid file path.",
        "Недостаточно памяти для буфера обмена" => {
            "There is not enough memory for the clipboard."
        }
        "Не удалось подготовить буфер обмена" => {
            "Could not prepare the clipboard."
        }
        "Буфер обмена занят. Попробуйте ещё раз." => {
            "The clipboard is busy. Try again."
        }
        "Windows не удалось скопировать снимок" => {
            "Windows could not copy the screenshot."
        }
        "Сочетание занято или недоступно" => {
            "Shortcut in use or unavailable"
        }
        "Ошибка диалога сохранения Windows" => "Windows save dialog error",
        _ => s,
    }
}
