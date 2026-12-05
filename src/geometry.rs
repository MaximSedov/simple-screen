#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const FRAME_WIDTH: f32 = 3.5;

impl Area {
    pub fn frame_radius(self) -> f32 {
        (self.w.min(self.h) as f32 * 0.5).min(14.0)
    }
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.x + self.w && p.y < self.y + self.h
    }
    pub fn clamp_edge(self, p: Point) -> Point {
        Point::new(
            p.x.clamp(self.x, self.x + self.w),
            p.y.clamp(self.y, self.y + self.h),
        )
    }
    pub fn rect(self) -> winapi::shared::windef::RECT {
        winapi::shared::windef::RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
    pub fn fit(self, w: i32, h: i32) -> Self {
        let scale = (self.w.max(1) as f64 / w as f64)
            .min(self.h.max(1) as f64 / h as f64)
            .min(1.0);
        let width = (w as f64 * scale).round().max(1.0) as i32;
        let height = (h as f64 * scale).round().max(1.0) as i32;
        Self::new(
            self.x + (self.w - width) / 2,
            self.y + (self.h - height) / 2,
            width,
            height,
        )
    }
    // Pixel edges are mapped separately from pixel indices so the last row/column can be selected.
    pub fn image_edge(self, p: Point, w: i32, h: i32) -> Point {
        let p = self.clamp_edge(p);
        Point::new(
            (((p.x - self.x) as i64 * w as i64 + self.w as i64 / 2) / self.w as i64) as i32,
            (((p.y - self.y) as i64 * h as i64 + self.h as i64 / 2) / self.h as i64) as i32,
        )
    }
}
