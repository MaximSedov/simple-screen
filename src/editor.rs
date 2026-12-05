use crate::{
    bitmap::{Bitmap, Result},
    geometry::{Area, Point},
    ui::*,
};
use native_windows_gui as nwg;
use std::cell::{Cell, RefCell};
use winapi::{
    shared::windef::{HDC, HWND},
    um::{wingdi::*, winuser::*},
};

const COLORS: [(&str, [u8; 3]); 8] = [
    ("Коралловый", [236, 77, 64]),
    ("Янтарный", [243, 167, 24]),
    ("Зелёный", [35, 155, 89]),
    ("Бирюзовый", [15, 167, 169]),
    ("Синий", [52, 104, 235]),
    ("Фиолетовый", [140, 79, 210]),
    ("Белый", [255, 255, 255]),
    ("Чёрный", [20, 20, 20]),
];
pub const SAVE: usize = 0;
pub const COPY: usize = 1;
pub const UNDO: usize = 2;
pub const BACK: usize = 3;

pub struct Editor {
    pub window: nwg::Window,
    pub buttons: Vec<nwg::Button>,
    pub tool: nwg::ComboBox<String>,
    style: nwg::ComboBox<String>,
    color: nwg::ComboBox<String>,
    text: nwg::TextInput,
    pub image: RefCell<Option<Bitmap>>,
    undo: RefCell<Option<(Point, Bitmap)>>,
    drag: Cell<Option<(Point, Point)>>,
    drag_preview: RefCell<Option<Bitmap>>,
    pub dirty: Cell<bool>,
    status: RefCell<String>,
}
impl Editor {
    pub fn new() -> std::result::Result<Self, nwg::NwgError> {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .title("Simple Screen · Редактор")
            .flags(nwg::WindowFlags::MAIN_WINDOW)
            .size((960, 540))
            .center(true)
            .build(&mut window)?;
        let buttons = [
            "Сохранить PNG…",
            "Скопировать",
            "Отменить правку",
            "К захвату",
        ]
        .iter()
        .map(|s| button(&window, s))
        .collect::<std::result::Result<_, _>>()?;
        Ok(Self {
            buttons,
            tool: combo(&window, &["Стрелка", "Текст", "Размытие"])?,
            style: combo(&window, &["Прямая", "Изогнутая", "Двусторонняя"])?,
            color: combo(&window, &COLORS.iter().map(|(s, _)| *s).collect::<Vec<_>>())?,
            text: edit(&window, "")?,
            window,
            image: RefCell::new(None),
            undo: RefCell::new(None),
            drag: Cell::new(None),
            drag_preview: RefCell::new(None),
            dirty: Cell::new(false),
            status: RefCell::new(String::new()),
        })
    }
    pub fn hwnd(&self) -> HWND {
        hwnd(&self.window.handle)
    }
    pub fn install(&self, image: Bitmap) {
        self.clear();
        *self.image.borrow_mut() = Some(image);
        self.hint();
    }
    pub fn clear(&self) {
        self.image.borrow_mut().take();
        self.undo.borrow_mut().take();
        self.drag.set(None);
        self.drag_preview.borrow_mut().take();
        self.dirty.set(false);
        self.buttons[UNDO].set_enabled(false);
    }
    fn mode(&self) -> usize {
        self.tool.selection().unwrap_or(0)
    }
    pub fn message(&self, text: &str) {
        *self.status.borrow_mut() = text.into();
        redraw(self.hwnd())
    }
    pub fn hint(&self) {
        let mode = self.mode();
        self.style.set_visible(mode == 0);
        self.text.set_visible(mode == 1);
        self.color.set_visible(mode != 2);
        self.message(match mode {
            0 => "Протяните стрелку от начала к острию.",
            1 => "Введите подпись и щёлкните на снимке.",
            _ => "Обведите участок, который нужно размыть.",
        });
    }
    pub fn layout(&self) {
        let d = dpi(self.hwnd());
        let set = |h: &nwg::ControlHandle, x, y, w, height| {
            place(hwnd(h), scaled(Area::new(x, y, w, height), d))
        };
        set(&self.tool.handle, 18, 88, 176, 170);
        set(&self.style.handle, 18, 153, 176, 170);
        set(&self.text.handle, 18, 153, 176, 30);
        set(&self.color.handle, 18, 218, 176, 250);
        let bottom = client(self.hwnd()).h * 96 / d;
        for (i, y) in [bottom - 164, bottom - 124, bottom - 84, bottom - 44]
            .into_iter()
            .enumerate()
        {
            set(&self.buttons[i].handle, 18, y, 176, 32);
        }
        redraw(self.hwnd());
    }
    fn view(&self, image: &Bitmap) -> Area {
        let d = dpi(self.hwnd());
        let r = client(self.hwnd());
        Area::new(px(230, d), px(18, d), r.w - px(248, d), r.h - px(76, d)).fit(image.w, image.h)
    }
    pub fn paint(&self, dc: HDC) {
        let h = self.hwnd();
        let d = dpi(h);
        let r = client(h);
        let sidebar = px(212, d);
        fill(dc, r, BOARD);
        fill(dc, Area::new(0, 0, sidebar, r.h), WHITE);
        fill(dc, Area::new(sidebar - 1, 0, 1, r.h), LINE);
        caption(dc, "Разметка", Area::new(18, 16, 176, 38), 25, INK, d);
        caption(dc, "Инструмент", Area::new(18, 62, 176, 24), 14, MUTED, d);
        match self.mode() {
            0 => caption(
                dc,
                "Форма стрелки",
                Area::new(18, 127, 176, 24),
                14,
                MUTED,
                d,
            ),
            1 => caption(dc, "Подпись", Area::new(18, 127, 176, 24), 14, MUTED, d),
            _ => (),
        }
        if self.mode() != 2 {
            caption(dc, "Цвет", Area::new(18, 192, 176, 24), 14, MUTED, d)
        }
        let foot = Area::new(sidebar, r.h - px(42, d), r.w - sidebar, px(42, d));
        fill(dc, foot, PAPER);
        if let Some(image) = self.image.borrow().as_ref() {
            let v = self.view(image);
            let cached = self.drag_preview.borrow();
            cached
                .as_ref()
                .filter(|b| b.w == v.w && b.h == v.h)
                .unwrap_or(image)
                .paint(dc, v);
            let meta = format!("{} × {}", image.w, image.h);
            label(
                dc,
                &meta,
                Area::new(foot.x + foot.w - px(140, d), foot.y, px(126, d), foot.h),
                px(13, d),
                400,
                MUTED,
                DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
            );
            if let Some((a, b)) = self.drag.get() {
                if self.mode() == 0 {
                    let delta = Point::new(b.x - a.x, b.y - a.y);
                    let color = COLORS[self.color.selection().unwrap_or(0)].1;
                    let ink = RGB(color[0], color[1], color[2]);
                    let bend = if self.style.selection() == Some(1) {
                        0.25
                    } else {
                        0.0
                    };
                    let mut prev = a;
                    for i in 1..=12 {
                        let t = i as f32 / 12.0;
                        let k = 2.0 * (1.0 - t) * t * bend;
                        let p = Point::new(
                            a.x + (delta.x as f32 * t - delta.y as f32 * k) as i32,
                            a.y + (delta.y as f32 * t + delta.x as f32 * k) as i32,
                        );
                        line(dc, prev, p, ink, 2);
                        prev = p;
                    }
                } else {
                    unsafe {
                        DrawFocusRect(dc, &Area::between(a, b).rect());
                    }
                }
            }
        }
        label(
            dc,
            &self.status.borrow(),
            Area::new(
                sidebar + px(14, d),
                foot.y,
                (foot.w - px(160, d)).max(1),
                foot.h,
            ),
            px(13, d),
            400,
            INK,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
    pub fn down(&self, p: Point) -> Result<()> {
        let v = {
            let img = self.image.borrow();
            let Some(img) = img.as_ref() else {
                return Ok(());
            };
            self.view(img)
        };
        if !v.contains(p) {
            return Ok(());
        }
        if self.mode() == 1 {
            if self.text.text().trim().is_empty() {
                self.message("Сначала введите подпись слева.");
                self.text.set_focus();
                return Ok(());
            }
            self.apply(p, p)?;
        } else {
            // Reuse a screen-sized preview while dragging over a large source.
            if let Some(img) = self.image.borrow().as_ref() {
                if v.w < img.w && i64::from(v.w) * i64::from(v.h) <= 1_048_576 {
                    *self.drag_preview.borrow_mut() = img.thumbnail(v.w, v.h).ok();
                }
            }
            self.drag.set(Some((p, p)));
            unsafe {
                SetCapture(self.hwnd());
            }
        }
        Ok(())
    }
    pub fn motion(&self, p: Point) {
        if let Some((a, _)) = self.drag.get() {
            if let Some(img) = self.image.borrow().as_ref() {
                self.drag.set(Some((a, self.view(img).clamp_edge(p))));
                redraw(self.hwnd());
            }
        }
    }
    pub fn up(&self, p: Point) -> Result<()> {
        if let Some((a, _)) = self.drag.take() {
            self.drag_preview.borrow_mut().take();
            unsafe {
                ReleaseCapture();
            }
            self.apply(a, p)?;
            redraw(self.hwnd())
        }
        Ok(())
    }
    pub fn cancel_drag(&self) {
        if self.drag.take().is_some() {
            self.drag_preview.borrow_mut().take();
            redraw(self.hwnd())
        }
    }
    fn apply(&self, from: Point, to: Point) -> Result<()> {
        let mode = self.mode();
        let text = self.text.text();
        let color = COLORS[self.color.selection().unwrap_or(0)].1;
        let mut doc = self.image.borrow_mut();
        let Some(img) = doc.as_mut() else {
            return Ok(());
        };
        let view = self.view(img);
        let mut a = view.image_edge(from, img.w, img.h);
        let mut b = view.image_edge(to, img.w, img.h);
        if mode != 2 {
            a.x = a.x.min(img.w - 1);
            a.y = a.y.min(img.h - 1);
            b.x = b.x.min(img.w - 1);
            b.y = b.y.min(img.h - 1);
        }
        let rect = Area::between(a, b);
        let bounds = Area::new(0, 0, img.w, img.h);
        let affected = match mode {
            0 => {
                if a == b {
                    return Ok(());
                }
                let pad = 22 + (rect.w.max(rect.h) + 3) / 4;
                Area::between(
                    bounds.clamp_edge(Point::new(rect.x - pad, rect.y - pad)),
                    bounds.clamp_edge(Point::new(rect.x + rect.w + pad, rect.y + rect.h + pad)),
                )
            }
            1 => Area::between(
                bounds.clamp_edge(Point::new(a.x - 4, a.y)),
                bounds.clamp_edge(Point::new(
                    a.x + text.encode_utf16().count() as i32 * 64 + 8,
                    a.y + 64,
                )),
            ),
            _ => rect,
        };
        if affected.w == 0 || affected.h == 0 {
            return Ok(());
        }
        // Retain just the affected pixels of the most recent operation.
        let patch = img.crop(affected)?;
        match mode {
            0 => img.arrow(a, b, self.style.selection().unwrap_or(0), color),
            1 => img.text(a, &text, color)?,
            _ => img.blur(rect),
        }
        *self.undo.borrow_mut() = Some((Point::new(affected.x, affected.y), patch));
        drop(doc);
        self.dirty.set(true);
        self.buttons[UNDO].set_enabled(true);
        redraw(self.hwnd());
        Ok(())
    }
    pub fn undo(&self) {
        if let Some((at, patch)) = self.undo.borrow_mut().take() {
            if let Some(img) = self.image.borrow_mut().as_mut() {
                img.restore(&patch, at);
            }
            self.buttons[UNDO].set_enabled(false);
            self.dirty.set(true);
            self.message("Последняя правка отменена.");
        }
    }
}
