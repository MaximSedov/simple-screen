mod annotation;
pub(crate) mod bitmap;
mod document;

use self::{annotation::Annotation, bitmap::Bitmap, document::Document};
use crate::{
    geometry::{Area, Point},
    AppResult,
};
use std::cell::{Cell, RefCell};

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
    RoundedRect,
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
    pub viewport: Cell<Area>,
    pub revision: Cell<u64>,
    pub anchor: Cell<Option<Point>>,
    pub draft: RefCell<String>,
    pub tool: Cell<Tool>,
    pub style: Cell<usize>,
    pub color: Cell<usize>,
    pub doc: RefCell<Option<Document>>,
    selection: Cell<Option<usize>>,
    undo: RefCell<Option<Undo>>,
    preview: RefCell<Option<Preview>>,
    drag: Cell<Option<Drag>>,
    pub dirty: Cell<bool>,
    pub status: RefCell<String>,
}
impl Editor {
    pub fn new() -> Self {
        Self {
            viewport: Cell::new(Area::new(0, 0, 640, 420)),
            revision: Cell::default(),
            anchor: Cell::default(),
            draft: RefCell::default(),
            tool: Cell::new(Tool::Arrow),
            style: Cell::new(0),
            color: Cell::new(0),
            doc: RefCell::default(),
            selection: Cell::default(),
            undo: RefCell::default(),
            preview: RefCell::default(),
            drag: Cell::default(),
            dirty: Cell::default(),
            status: RefCell::default(),
        }
    }
    pub fn invalidate(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }
    pub fn install(&self, image: Bitmap) {
        self.clear();
        *self.doc.borrow_mut() = Some(Document::new(image));
        self.hint();
    }
    pub fn clear(&self) {
        self.anchor.set(None);
        self.draft.borrow_mut().clear();
        self.doc.borrow_mut().take();
        self.invalidate();
        self.preview.borrow_mut().take();
        self.undo.borrow_mut().take();
        self.drag.set(None);
        self.selection.set(None);
        self.dirty.set(false);
    }
    pub fn message(&self, text: &str) {
        *self.status.borrow_mut() = text.into();
        self.invalidate()
    }
    pub fn hint(&self) {
        let t = self.tool.get();
        self.message(match t {
            Tool::Arrow => "Протяните от начала к острию",
            Tool::Text => "Щёлкните на снимке и печатайте",
            Tool::Blur => "Обведите участок для размытия",
            Tool::RoundedRect => "Протяните от угла до угла, чтобы нарисовать рамку",
            Tool::Move => "Перетащите объект на новое место",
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
    pub fn view(&self, image: &Bitmap) -> Area {
        let r = self.viewport.get();
        Area::new(20, 16, (r.w - 40).max(1), (r.h - 32).max(1)).fit(image.w, image.h)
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
            Tool::RoundedRect => {
                let area = Area::between(a, b);
                (area.w > 0 && area.h > 0).then_some(Annotation::RoundedRect {
                    area,
                    color: COLORS[self.color.get()].1,
                })
            }
            Tool::Blur => {
                let r = Area::between(a, b);
                (r.w > 0 && r.h > 0).then_some(Annotation::Blur(r))
            }
            _ => None,
        }
    }
    pub fn preview_bytes(&self) -> AppResult<Vec<u8>> {
        let binding = self.doc.borrow();
        let doc = binding.as_ref().ok_or("No screenshot")?;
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
            Ok(work.bmp())
        } else {
            Ok(preview.base.bmp())
        }
    }
    pub fn selected_bounds(&self) -> Option<Area> {
        let binding = self.doc.borrow();
        let doc = binding.as_ref()?;
        if let Some(drag) = self.drag.get().filter(|d| d.moving.is_some()) {
            return self.pending(doc, drag).map(|object| object.bounds());
        }
        doc.objects
            .get(self.selection.get()?)
            .map(Annotation::bounds)
    }
    fn coordinate(&self, doc: &Document, p: Point) -> Point {
        let im = &doc.original;
        let mut q = self.view(im).image_edge(p, im.w, im.h);
        if !matches!(self.tool.get(), Tool::Blur | Tool::RoundedRect) {
            q.x = q.x.min(im.w - 1);
            q.y = q.y.min(im.h - 1);
        }
        q
    }
    pub fn finish_caption(&self) -> AppResult<()> {
        let Some(at) = self.anchor.get() else {
            return Ok(());
        };
        let value = self.draft.borrow().clone();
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
        self.anchor.set(None);
        self.draft.borrow_mut().clear();
        self.hint();
    }
    pub fn down(&self, p: Point) -> AppResult<()> {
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
            self.anchor.set(Some(q));
            self.message("Enter — готово, Esc — отмена");
            return Ok(());
        }
        let moving = if self.tool.get() == Tool::Move {
            let slop = 5.0 * doc.original.w as f32 / view.w as f32;
            let hit = doc.objects.iter().rposition(|obj| obj.hit(q, slop));
            self.selection.set(hit);
            if hit.is_none() {
                drop(binding);
                self.invalidate();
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
        self.invalidate();
        Ok(())
    }
    pub fn motion(&self, p: Point) -> bool {
        if let Some(mut drag) = self.drag.get() {
            if let Some(doc) = self.doc.borrow().as_ref() {
                let next = self.coordinate(doc, p);
                if drag.end != next {
                    drag.end = next;
                    self.drag.set(Some(drag));
                    self.invalidate();
                    return true;
                }
            }
        }
        false
    }
    pub fn up(&self, p: Point) -> AppResult<()> {
        let Some(mut drag) = self.drag.take() else {
            return Ok(());
        };
        let mut binding = self.doc.borrow_mut();
        let Some(doc) = binding.as_mut() else {
            return Ok(());
        };
        drag.end = self.coordinate(doc, p);
        if let Some(object) = self.pending(doc, drag) {
            let undo = if let Some(i) = drag.moving {
                if object == doc.objects[i] {
                    self.invalidate();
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
            self.invalidate()
        }
        Ok(())
    }
    fn changed(&self, undo: Undo) {
        self.preview.borrow_mut().take();
        *self.undo.borrow_mut() = Some(undo);
        self.dirty.set(true);

        self.invalidate();
    }
    pub fn cancel_drag(&self) {
        if self.drag.take().is_some() {
            self.preview.borrow_mut().take();
            self.invalidate();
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
mod tests;
