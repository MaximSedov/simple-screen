use crate::{
    annotation::{Annotation, Document},
    bitmap::{Bitmap, Result},
    caption::Caption,
    geometry::{Area, Point},
    ui::*,
};
use native_windows_gui as nwg;
use std::cell::{Cell, RefCell};
use winapi::{
    shared::windef::{HDC, HWND},
    um::winuser::*,
};

pub const COLORS: [(&str, [u8; 3]); 8] = [
    ("Коралловый", [236, 77, 64]),
    ("Янтарный", [243, 167, 24]),
    ("Зелёный", [35, 155, 89]),
    ("Бирюзовый", [15, 167, 169]),
    ("Синий", [52, 104, 235]),
    ("Фиолетовый", [140, 79, 210]),
    ("Белый", [255, 255, 255]),
    ("Чёрный", [20, 20, 20]),
];
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Move,
    Arrow,
    Text,
    Blur,
}
#[derive(Clone, Copy)]
struct Drag {
    start: Point,
    end: Point,
    moving: Option<usize>,
}
enum Undo {
    Added,
    Moved(usize, Annotation),
}

// An unchanged prefix only needs rasterizing once, even during a drag.
// Coordinates in the document always refer to original screenshot pixels.
struct Preview {
    base: Bitmap,
    count: usize,
    work: Option<Bitmap>,
}
pub struct Editor {
    pub window: nwg::Window,
    pub caption: Caption,
    pub tool: Cell<Tool>,
    pub style: Cell<usize>,
    pub color: Cell<usize>,
    pub doc: RefCell<Option<Document>>,
    selection: Cell<Option<usize>>,
    undo: RefCell<Option<Undo>>,
    preview: RefCell<Option<Preview>>,
    drag: Cell<Option<Drag>>,
    frame: RefCell<Option<Bitmap>>,
    pub dirty: Cell<bool>,
    pub status: RefCell<String>,
}
impl Editor {
    pub fn new() -> std::result::Result<Self, nwg::NwgError> {
        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .title("Simple Screen · Холст")
            .flags(nwg::WindowFlags::POPUP)
            .size((640, 420))
            .build(&mut window)?;
        Ok(Self {
            caption: Caption::new(&window)?,
            window,
            tool: Cell::new(Tool::Arrow),
            style: Cell::new(0),
            color: Cell::new(0),
            doc: RefCell::default(),
            selection: Cell::default(),
            undo: RefCell::default(),
            preview: RefCell::default(),
            drag: Cell::default(),
            frame: RefCell::default(),
            dirty: Cell::default(),
            status: RefCell::default(),
        })
    }
    pub fn hwnd(&self) -> HWND {
        hwnd(&self.window.handle)
    }
    pub fn install(&self, image: Bitmap) {
        self.clear();
        *self.doc.borrow_mut() = Some(Document::new(image));
        self.hint();
    }
    pub fn clear(&self) {
        self.caption.end();
        self.doc.borrow_mut().take();
        self.frame.borrow_mut().take();
        self.preview.borrow_mut().take();
        self.undo.borrow_mut().take();
        self.drag.set(None);
        self.selection.set(None);
        self.dirty.set(false);
    }
    pub fn message(&self, text: &str) {
        *self.status.borrow_mut() = text.into();
        redraw(self.hwnd())
    }
    pub fn hint(&self) {
        let t = self.tool.get();
        self.message(match t {
            Tool::Arrow => "Протяните от начала к острию",
            Tool::Text => "Щёлкните на снимке и печатайте",
            Tool::Blur => "Обведите участок для размытия",
            Tool::Move => "Перетащите стрелку, подпись или размытие",
        });
    }
    pub fn select_tool(&self, tool: Tool) {
        self.cancel_drag();
        self.tool.set(tool);
        self.selection.set(None);
        self.hint();
    }
    pub fn can_undo(&self) -> bool {
        self.undo.borrow().is_some()
    }
    fn view(&self, image: &Bitmap) -> Area {
        let h = self.hwnd();
        let d = dpi(h);
        let r = client(h);
        Area::new(px(20, d), px(16, d), r.w - px(40, d), r.h - px(32, d)).fit(image.w, image.h)
    }
    fn pending(&self, doc: &Document, drag: Drag) -> Option<Annotation> {
        let a = drag.start;
        let b = drag.end;
        if let Some(i) = drag.moving {
            return Some(doc.objects[i].moved(
                Point::new(b.x - a.x, b.y - a.y),
                doc.original.w,
                doc.original.h,
            ));
        }
        if a == b {
            return None;
        }
        match self.tool.get() {
            Tool::Arrow => Some(Annotation::Arrow {
                from: a,
                to: b,
                style: self.style.get(),
                color: COLORS[self.color.get()].1,
            }),
            Tool::Blur => {
                let r = Area::between(a, b);
                (r.w > 0 && r.h > 0).then_some(Annotation::Blur(r))
            }
            _ => None,
        }
    }
    fn draw_image(&self, dc: HDC, doc: &Document) -> Result<()> {
        let v = self.view(&doc.original);
        let drag = self.drag.get();
        let moving = drag.and_then(|m| m.moving);
        let count = moving.unwrap_or(doc.objects.len());
        let mut cache = self.preview.borrow_mut();
        if !cache
            .as_ref()
            .is_some_and(|p| p.count == count && p.base.w == v.w && p.base.h == v.h)
        {
            *cache = Some(Preview {
                base: doc.prefix(v.w, v.h, count)?,
                count,
                work: None,
            });
        }
        let preview = cache.as_mut().unwrap();
        let pending = drag.and_then(|m| self.pending(doc, m));
        if let Some(object) = &pending {
            if preview.work.is_none() {
                preview.work = Some(Bitmap::new(v.w, v.h)?);
            }
            let work = preview.work.as_mut().unwrap();
            work.restore(&preview.base, Point::default());
            object.render(work, doc.size())?;
            if let Some(i) = moving {
                for object in &doc.objects[i + 1..] {
                    object.render(work, doc.size())?;
                }
            }
            work.paint(dc, v);
        } else {
            preview.base.paint(dc, v);
        }
        let selected = if moving.is_some() {
            pending.as_ref()
        } else {
            self.selection.get().and_then(|i| doc.objects.get(i))
        };
        if let Some(object) = selected {
            let b = object.bounds();
            let sx = v.w as f32 / doc.original.w as f32;
            let sy = v.h as f32 / doc.original.h as f32;
            let bounds = Area::new(
                v.x + (b.x as f32 * sx) as i32 - 2,
                v.y + (b.y as f32 * sy) as i32 - 2,
                (b.w as f32 * sx) as i32 + 5,
                (b.h as f32 * sy) as i32 + 5,
            );
            border(dc, bounds, ACCENT);
        }
        Ok(())
    }
    pub fn paint(&self, dc: HDC) {
        let r = client(self.hwnd());
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let mut back = self.frame.borrow_mut();
        if !back.as_ref().is_some_and(|f| f.w == r.w && f.h == r.h) {
            *back = Bitmap::new(r.w, r.h).ok();
        }
        let Some(frame) = back.as_ref() else { return };
        let canvas = frame.dc();
        fill(
            canvas,
            r,
            if crate::preferences::current().theme == crate::preferences::Theme::Dark {
                0x292522
            } else {
                BOARD
            },
        );
        if let Some(doc) = self.doc.borrow().as_ref() {
            if let Err(e) = self.draw_image(canvas, doc).and_then(|_| {
                self.caption.paint(
                    frame,
                    self.view(&doc.original),
                    doc.size(),
                    COLORS[self.color.get()].1,
                )
            }) {
                label(
                    canvas,
                    crate::preferences::tr(&e),
                    r,
                    16,
                    500,
                    INK,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );
            }
        }
        frame.paint(dc, r);
    }
    fn coordinate(&self, doc: &Document, p: Point) -> Point {
        let im = &doc.original;
        let mut q = self.view(im).image_edge(p, im.w, im.h);
        if self.tool.get() != Tool::Blur {
            q.x = q.x.min(im.w - 1);
            q.y = q.y.min(im.h - 1);
        }
        q
    }
    pub fn canvas_cursor(&self) -> bool {
        let binding = self.doc.borrow();
        let Some(doc) = binding.as_ref() else {
            return false;
        };
        let mut p = unsafe { std::mem::zeroed() };
        unsafe {
            GetCursorPos(&mut p);
            ScreenToClient(self.hwnd(), &mut p);
        }
        let p = Point::new(p.x, p.y);
        let view = self.view(&doc.original);
        if !view.contains(p) {
            return false;
        }
        let cursor = match self.tool.get() {
            Tool::Move => {
                let at = self.coordinate(doc, p);
                let tolerance = 5.0 * doc.original.w as f32 / view.w as f32;
                if doc.objects.iter().rev().any(|o| o.hit(at, tolerance)) {
                    IDC_SIZEALL
                } else {
                    IDC_ARROW
                }
            }
            Tool::Text => IDC_IBEAM,
            _ => IDC_CROSS,
        };
        unsafe {
            SetCursor(LoadCursorW(std::ptr::null_mut(), cursor));
        }
        true
    }
    pub fn finish_caption(&self) -> Result<()> {
        let Some(at) = self.caption.anchor.get() else {
            return Ok(());
        };
        let value = self.caption.input.text();
        if !value.trim().is_empty() {
            if let Some(doc) = self.doc.borrow_mut().as_mut() {
                let size = doc.original.text_size(&value)?;
                doc.objects.push(Annotation::Text {
                    at,
                    size,
                    value,
                    color: COLORS[self.color.get()].1,
                });
                self.changed(Undo::Added);
            }
        }
        self.cancel_caption();
        Ok(())
    }
    pub fn cancel_caption(&self) {
        self.caption.end();
        self.hint();
    }
    pub fn down(&self, p: Point) -> Result<()> {
        self.finish_caption()?;
        let mut binding = self.doc.borrow_mut();
        let Some(doc) = binding.as_mut() else {
            return Ok(());
        };
        let view = self.view(&doc.original);
        if !view.contains(p) {
            return Ok(());
        }
        let q = self.coordinate(doc, p);
        if self.tool.get() == Tool::Text {
            drop(binding);
            self.caption.begin(q, p);
            self.message("Enter — готово, Esc — отмена");
            return Ok(());
        }
        let moving = if self.tool.get() == Tool::Move {
            let slop = 5.0 * doc.original.w as f32 / view.w as f32;
            let hit = doc.objects.iter().rposition(|obj| obj.hit(q, slop));
            self.selection.set(hit);
            if hit.is_none() {
                drop(binding);
                redraw(self.hwnd());
                return Ok(());
            }
            hit
        } else {
            None
        };
        self.drag.set(Some(Drag {
            start: q,
            end: q,
            moving,
        }));
        drop(binding);
        unsafe {
            SetCapture(self.hwnd());
        }
        redraw(self.hwnd());
        Ok(())
    }
    pub fn motion(&self, p: Point) {
        if let Some(mut drag) = self.drag.get() {
            if let Some(doc) = self.doc.borrow().as_ref() {
                let next = self.coordinate(doc, p);
                if drag.end != next {
                    drag.end = next;
                    self.drag.set(Some(drag));
                    redraw(self.hwnd());
                }
            }
        }
    }
    pub fn up(&self, p: Point) -> Result<()> {
        let Some(mut drag) = self.drag.take() else {
            return Ok(());
        };
        unsafe {
            ReleaseCapture();
        }
        let mut binding = self.doc.borrow_mut();
        let Some(doc) = binding.as_mut() else {
            return Ok(());
        };
        drag.end = self.coordinate(doc, p);
        if let Some(object) = self.pending(doc, drag) {
            let undo = if let Some(i) = drag.moving {
                if object == doc.objects[i] {
                    redraw(self.hwnd());
                    return Ok(());
                }
                Undo::Moved(i, std::mem::replace(&mut doc.objects[i], object))
            } else {
                doc.objects.push(object);
                Undo::Added
            };
            drop(binding);
            self.changed(undo);
        } else {
            redraw(self.hwnd())
        }
        Ok(())
    }
    fn changed(&self, undo: Undo) {
        self.preview.borrow_mut().take();
        *self.undo.borrow_mut() = Some(undo);
        self.dirty.set(true);

        redraw(self.hwnd());
    }
    pub fn cancel_drag(&self) {
        if self.drag.take().is_some() {
            self.preview.borrow_mut().take();
            redraw(self.hwnd());
        }
    }
    pub fn undo(&self) {
        if let (Some(undo), Some(doc)) = (
            self.undo.borrow_mut().take(),
            self.doc.borrow_mut().as_mut(),
        ) {
            match undo {
                Undo::Added => {
                    doc.objects.pop();
                }
                Undo::Moved(i, old) => doc.objects[i] = old,
            };
        }
        self.selection.set(None);
        self.preview.borrow_mut().take();

        self.dirty.set(true);
        self.message("Последняя правка отменена.");
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
