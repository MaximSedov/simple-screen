use super::{annotation::Annotation, bitmap::Bitmap};
use crate::{platform::export::screenshot_name, AppResult};

pub struct Document {
    pub original: Bitmap,
    pub filename: String,
    pub objects: Vec<Annotation>,
}
impl Document {
    pub fn new(original: Bitmap) -> Self {
        Self {
            original,
            objects: Vec::new(),
            filename: screenshot_name(),
        }
    }
    pub fn size(&self) -> (i32, i32) {
        (self.original.w, self.original.h)
    }
    pub fn prefix(&self, w: i32, h: i32, count: usize) -> AppResult<Bitmap> {
        let mut image = self.original.thumbnail(w, h)?;
        for object in &self.objects[..count] {
            object.render(&mut image, self.size())?;
        }
        Ok(image)
    }
    pub fn export(&self, action: impl FnOnce(&Bitmap) -> AppResult<()>) -> AppResult<()> {
        if self.objects.is_empty() {
            return action(&self.original);
        }
        let image = self.prefix(self.original.w, self.original.h, self.objects.len())?;
        action(&image)
    }
}
