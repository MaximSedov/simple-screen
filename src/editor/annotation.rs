use crate::{
    editor::bitmap::Bitmap,
    geometry::{Area, Point},
    AppResult,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Annotation {
    Arrow {
        from: Point,
        to: Point,
        style: usize,
        color: [u8; 3],
    },
    Text {
        at: Point,
        size: Point,
        value: String,
        color: [u8; 3],
    },
    RoundedRect {
        area: Area,
        color: [u8; 3],
    },
    Blur(Area),
}

impl Annotation {
    pub fn bounds(&self) -> Area {
        match self {
            Self::Arrow {
                from, to, style, ..
            } => {
                let mut r = Area::between(*from, *to);
                if *style == 1 {
                    // Quadratic midpoint contains the maximum perpendicular displacement.
                    let bend = Self::curve(*from, *to, 1, 0.5);
                    let cx = (bend.0 - (from.x + to.x) as f32 * 0.5).round() as i32;
                    let cy = (bend.1 - (from.y + to.y) as f32 * 0.5).round() as i32;
                    r.x += cx.min(0);
                    r.w += cx.abs();
                    r.y += cy.min(0);
                    r.h += cy.abs();
                }
                Area::new(r.x - 5, r.y - 5, r.w + 10, r.h + 10)
            }
            Self::Text { at, size, .. } => Area::new(at.x, at.y, size.x, size.y),
            Self::RoundedRect { area: r, .. } | Self::Blur(r) => *r,
        }
    }
    fn curve(a: Point, b: Point, style: usize, t: f32) -> (f32, f32) {
        let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
        let k = if style == 1 { 0.5 * t * (1.0 - t) } else { 0.0 };
        (a.x as f32 + t * dx - k * dy, a.y as f32 + t * dy + k * dx)
    }
    pub fn hit(&self, p: Point, tolerance: f32) -> bool {
        if let Self::RoundedRect { area, .. } = self {
            let (hw, hh) = (area.w as f32 * 0.5, area.h as f32 * 0.5);
            let radius = area.frame_radius();
            let x = ((p.x - area.x) as f32 - hw).abs() - (hw - radius);
            let y = ((p.y - area.y) as f32 - hh).abs() - (hh - radius);
            let edge = x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - radius;
            return edge <= tolerance && edge >= -tolerance - crate::geometry::FRAME_WIDTH;
        }
        let Self::Arrow {
            from, to, style, ..
        } = self
        else {
            return self.bounds().contains(p);
        };
        let mut a = Self::curve(*from, *to, *style, 0.0);
        let steps = if *style == 1 { 24 } else { 1 };
        for i in 1..=steps {
            let b = Self::curve(*from, *to, *style, i as f32 / steps as f32);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let (px, py) = (p.x as f32 - a.0, p.y as f32 - a.1);
            let t = ((px * dx + py * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0.0, 1.0);
            if (px - dx * t).hypot(py - dy * t) <= tolerance.max(9.0) {
                return true;
            }
            a = b;
        }
        false
    }
    pub fn moved(&self, delta: Point, w: i32, h: i32) -> Self {
        let bounds = match self {
            Self::Arrow { from, to, .. } => {
                let r = Area::between(*from, *to);
                Area::new(r.x, r.y, r.w + 1, r.h + 1)
            }
            _ => self.bounds(),
        };
        // A label may have originally been placed partly outside the image.
        let dx = delta.x.clamp(-bounds.x, (w - bounds.x - bounds.w).max(0));
        let dy = delta.y.clamp(-bounds.y, (h - bounds.y - bounds.h).max(0));
        let shift = |p: Point| Point::new(p.x + dx, p.y + dy);
        let mut result = self.clone();
        match &mut result {
            Self::Arrow { from, to, .. } => {
                *from = shift(*from);
                *to = shift(*to);
            }
            Self::Text { at, .. } => *at = shift(*at),
            Self::RoundedRect { area: r, .. } | Self::Blur(r) => {
                r.x += dx;
                r.y += dy;
            }
        }
        result
    }
    pub fn render(&self, target: &mut Bitmap, original: (i32, i32)) -> AppResult<()> {
        let (sx, sy) = (
            target.w as f32 / original.0 as f32,
            target.h as f32 / original.1 as f32,
        );
        let scale = sx.min(sy);
        let point = |p: Point| {
            Point::new(
                (p.x as f32 * sx).round() as i32,
                (p.y as f32 * sy).round() as i32,
            )
        };
        match self {
            Self::Arrow {
                from,
                to,
                style,
                color,
            } => target.arrow(point(*from), point(*to), *style, *color, scale),
            Self::Text {
                at, value, color, ..
            } => target.text(
                point(*at),
                value,
                *color,
                (32.0 * scale).round().max(1.0) as i32,
            )?,
            Self::RoundedRect { area, color } => {
                let bounds = Area::between(
                    point(Point::new(area.x, area.y)),
                    point(Point::new(area.x + area.w, area.y + area.h)),
                );
                target.rounded_frame(bounds, area.frame_radius() * scale, *color, scale);
            }
            Self::Blur(r) => {
                let area = Area::between(
                    point(Point::new(r.x, r.y)),
                    point(Point::new(r.x + r.w, r.y + r.h)),
                );
                if area.w > 0 && area.h > 0 {
                    target.blur(area, (12.0 * scale).round().max(1.0) as usize);
                }
            }
        }
        Ok(())
    }
}
