use crate::geometry::{Area, Point};
use crate::{platform::wide, AppResult};
use std::{
    io::{self, Read, Write},
    mem::{size_of, zeroed},
    ptr::{null_mut, NonNull},
    slice,
};
use tiny_skia::{FillRule, LineCap, Paint, PathBuilder, PixmapMut, Stroke, Transform};
use winapi::{
    shared::windef::{HBITMAP, HDC, HGDIOBJ},
    um::{wingdi::*, winuser::*},
};

pub fn header(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { zeroed() }
    }
}

// The selected DIB is the only full-resolution working copy. GDI and Rust access it on the UI thread.
pub struct Bitmap {
    pub w: i32,
    pub h: i32,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: NonNull<u8>,
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap as _);
            DeleteDC(self.dc);
        }
    }
}

impl Bitmap {
    pub fn new(w: i32, h: i32) -> AppResult<Self> {
        if w <= 0 || h <= 0 || (w as i64 * h as i64) > i32::MAX as i64 / 4 {
            return Err("Недопустимый размер изображения".into());
        }
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err("Не удалось создать контекст рисования Windows".into());
            }
            let info = BITMAPINFO {
                bmiHeader: header(w, -h),
                ..zeroed()
            };
            let mut raw = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return Err("Недостаточно памяти для снимка".into());
            }
            let previous = SelectObject(dc, bitmap as _);
            if previous.is_null() {
                DeleteObject(bitmap as _);
                DeleteDC(dc);
                return Err("Не удалось подготовить изображение".into());
            }
            Ok(Self {
                w,
                h,
                dc,
                bitmap,
                previous,
                bits: NonNull::new(raw.cast()).unwrap(),
            })
        }
    }

    pub fn capture() -> AppResult<(Self, Area)> {
        unsafe {
            let area = Area::new(
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            );
            let mut image = Self::new(area.w, area.h)?;
            let desktop = GetDC(null_mut());
            if desktop.is_null() {
                return Err("Рабочий стол недоступен".into());
            }
            let ok = BitBlt(
                image.dc,
                0,
                0,
                area.w,
                area.h,
                desktop,
                area.x,
                area.y,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(null_mut(), desktop);
            if ok == 0 {
                return Err("Windows не удалось получить изображение рабочего стола".into());
            }
            for p in image.bytes_mut().as_chunks_mut::<4>().0 {
                p[3] = 255
            }
            Ok((image, area))
        }
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe {
            GdiFlush();
            slice::from_raw_parts(self.bits.as_ptr(), self.w as usize * self.h as usize * 4)
        }
    }
    pub fn capture_packet(&self) -> Vec<u8> {
        let pixels = self.bytes();
        let mut packet = Vec::with_capacity(8 + pixels.len());
        packet.extend_from_slice(&self.w.to_le_bytes());
        packet.extend_from_slice(&self.h.to_le_bytes());
        packet.extend_from_slice(pixels);
        packet
    }
    pub fn read_capture(mut input: impl Read) -> AppResult<Self> {
        let mut dimensions = [0; 8];
        input
            .read_exact(&mut dimensions)
            .map_err(|e| e.to_string())?;
        let w = i32::from_le_bytes(dimensions[..4].try_into().unwrap());
        let h = i32::from_le_bytes(dimensions[4..].try_into().unwrap());
        let mut image = Self::new(w, h)?;
        input
            .read_exact(image.bytes_mut())
            .map_err(|e| e.to_string())?;
        Ok(image)
    }
    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            slice::from_raw_parts_mut(self.bits.as_ptr(), self.w as usize * self.h as usize * 4)
        }
    }
    pub fn crop(&self, area: Area) -> AppResult<Self> {
        let out = Self::new(area.w, area.h)?;
        if unsafe {
            BitBlt(
                out.dc, 0, 0, area.w, area.h, self.dc, area.x, area.y, SRCCOPY,
            )
        } == 0
        {
            return Err("Не удалось скопировать область".into());
        }
        Ok(out)
    }
    pub fn restore(&mut self, patch: &Bitmap, at: Point) {
        patch.paint(self.dc, Area::new(at.x, at.y, patch.w, patch.h));
    }
    pub fn thumbnail(&self, w: i32, h: i32) -> AppResult<Self> {
        let mut out = Self::new(w, h)?;
        self.paint(out.dc, Area::new(0, 0, w, h));
        if (w, h) != (self.w, self.h) {
            for pixel in out.bytes_mut().as_chunks_mut::<4>().0 {
                pixel[3] = 255;
            }
        }
        Ok(out)
    }
    pub fn paint(&self, target: HDC, area: Area) {
        unsafe {
            if area.w == self.w && area.h == self.h {
                BitBlt(
                    target, area.x, area.y, area.w, area.h, self.dc, 0, 0, SRCCOPY,
                );
            } else {
                SetStretchBltMode(target, HALFTONE);
                SetBrushOrgEx(target, 0, 0, null_mut());
                StretchBlt(
                    target, area.x, area.y, area.w, area.h, self.dc, 0, 0, self.w, self.h, SRCCOPY,
                );
            }
        }
    }
    // A top-down 32-bit BMP shares the DIB's byte layout, so preview frames need no compression or color conversion.
    pub fn bmp(&self) -> Vec<u8> {
        let pixels = self.bytes();
        let mut bytes = Vec::with_capacity(54 + pixels.len());
        bytes.extend_from_slice(b"BM");
        bytes.extend_from_slice(&((54 + pixels.len()) as u32).to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(&54u32.to_le_bytes());
        bytes.extend_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&self.w.to_le_bytes());
        bytes.extend_from_slice(&(-self.h).to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(&[0; 24]);
        bytes.extend_from_slice(pixels);
        bytes
    }
    pub fn png(&self, output: impl Write) -> AppResult<()> {
        let mut enc = png::Encoder::new(output, self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut png = enc.write_header().map_err(|e| e.to_string())?;
        let mut stream = png
            .stream_writer_with_size(64 * 1024)
            .map_err(|e| e.to_string())?;
        let mut rgb = vec![0; self.w as usize * 3];
        for row in self.bytes().chunks_exact(self.w as usize * 4) {
            for (dst, src) in rgb
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(row.as_chunks::<4>().0)
            {
                dst.copy_from_slice(&[src[2], src[1], src[0]]);
            }
            stream.write_all(&rgb).map_err(|e| e.to_string())?;
        }
        stream.finish().map_err(|e| e.to_string())?;
        png.finish().map_err(|e| e.to_string())
    }

    pub fn blur(&mut self, area: Area, radius: usize) {
        let stride = self.w as usize;
        let pixels = self.bytes_mut();
        let mut line = vec![[0u8; 3]; area.w.max(area.h) as usize];
        // Two separable box passes, each clipped to the selected rectangle.
        for _ in 0..2 {
            for y in area.y..area.y + area.h {
                blur_line(
                    pixels,
                    (y as usize * stride + area.x as usize) * 4,
                    4,
                    &mut line[..area.w as usize],
                    radius,
                );
            }
            for x in area.x..area.x + area.w {
                blur_line(
                    pixels,
                    (area.y as usize * stride + x as usize) * 4,
                    stride * 4,
                    &mut line[..area.h as usize],
                    radius,
                );
            }
        }
    }

    fn with_text_font<T>(&self, height: i32, f: impl FnOnce(HDC) -> T) -> AppResult<T> {
        unsafe {
            let font = CreateFontW(
                -height,
                0,
                0,
                0,
                FW_SEMIBOLD,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                0,
                0,
                ANTIALIASED_QUALITY,
                0,
                wide("Segoe UI").as_ptr(),
            );
            if font.is_null() {
                return Err("Не удалось открыть шрифт".into());
            }
            let old = SelectObject(self.dc, font as _);
            let result = f(self.dc);
            SelectObject(self.dc, old);
            DeleteObject(font as _);
            Ok(result)
        }
    }
    pub fn text_size(&self, text: &str) -> AppResult<Point> {
        let content: Vec<_> = text.encode_utf16().collect();
        self.with_text_font(32, |dc| unsafe {
            let mut size = zeroed();
            if GetTextExtentPoint32W(dc, content.as_ptr(), content.len() as i32, &mut size) == 0 {
                Err("Не удалось измерить подпись".into())
            } else {
                Ok(Point::new(size.cx, size.cy))
            }
        })?
    }
    pub fn text(&mut self, at: Point, text: &str, color: [u8; 3], height: i32) -> AppResult<()> {
        let content: Vec<u16> = text.encode_utf16().collect();
        let (measured, extent, ok) = self.with_text_font(height, |_| unsafe {
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, RGB(color[0], color[1], color[2]));
            let mut extent = zeroed();
            let measured =
                GetTextExtentPoint32W(self.dc, content.as_ptr(), content.len() as i32, &mut extent);
            let ok = TextOutW(self.dc, at.x, at.y, content.as_ptr(), content.len() as i32);
            (measured, extent, ok)
        })?;
        {
            if ok == 0 {
                return Err(io::Error::last_os_error().to_string());
            }
            // GDI may clear the reserved byte beneath glyphs. tiny-skia later
            // blends arrows into this same opaque, premultiplied surface.
            let stride = self.w as usize * 4;
            let x = (at.x - 4).max(0) as usize * 4;
            let right = if measured != 0 {
                (at.x + extent.cx + 8).min(self.w)
            } else {
                self.w
            } as usize
                * 4;
            let bottom = if measured != 0 {
                (at.y + extent.cy + 4).min(self.h)
            } else {
                self.h
            };
            let bytes = self.bytes_mut();
            for y in at.y..bottom {
                let offset = y as usize * stride;
                for pixel in bytes[offset + x..offset + right].as_chunks_mut::<4>().0 {
                    pixel[3] = 255;
                }
            }
        }
        Ok(())
    }

    pub fn rounded_frame(&mut self, area: Area, radius: f32, color: [u8; 3], scale: f32) {
        let short = area.w.min(area.h) as f32;
        if short <= 0.0 {
            return;
        }
        let width = (crate::geometry::FRAME_WIDTH * scale)
            .max(0.5)
            .min(short * 0.8);
        let inset = width * 0.5;
        let x = area.x as f32 + inset;
        let y = area.y as f32 + inset;
        let right = (area.x + area.w) as f32 - inset;
        let bottom = (area.y + area.h) as f32 - inset;
        let r = (radius.min(short * 0.5) - inset).max(0.0);
        // Cubic control-point offset for a quarter circle.
        let k = 0.552_284_8 * r;
        let mut path = PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(right - r, y);
        path.cubic_to(right - r + k, y, right, y + r - k, right, y + r);
        path.line_to(right, bottom - r);
        path.cubic_to(
            right,
            bottom - r + k,
            right - r + k,
            bottom,
            right - r,
            bottom,
        );
        path.line_to(x + r, bottom);
        path.cubic_to(x + r - k, bottom, x, bottom - r + k, x, bottom - r);
        path.line_to(x, y + r);
        path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        path.close();
        if let Some(path) = path.finish() {
            let (w, h) = (self.w as u32, self.h as u32);
            let mut surface = PixmapMut::from_bytes(self.bytes_mut(), w, h).unwrap();
            let mut ink = Paint::default();
            ink.set_color_rgba8(color[2], color[1], color[0], 255);
            let stroke = Stroke {
                width,
                ..Stroke::default()
            };
            surface.stroke_path(&path, &ink, &stroke, Transform::identity(), None);
        }
    }

    pub fn arrow(&mut self, a: Point, b: Point, style: usize, color: [u8; 3], scale: f32) {
        let (w, h) = (self.w as u32, self.h as u32);
        let mut surface = PixmapMut::from_bytes(self.bytes_mut(), w, h).unwrap();
        let (x, y) = (a.x as f32, a.y as f32);
        let (u, v) = (b.x as f32, b.y as f32);
        let (dx, dy) = (u - x, v - y);
        let length = dx.hypot(dy);
        if length < 0.1 {
            return;
        }
        let bend = if style == 1 { 0.25 } else { 0.0 };
        let (cx, cy) = ((x + u) * 0.5 - dy * bend, (y + v) * 0.5 + dx * bend);
        let mut ink = Paint::default();
        ink.set_color_rgba8(color[2], color[1], color[0], 255); // DIB channel order is BGRA.
        let mut path = PathBuilder::new();
        path.move_to(x, y);
        path.quad_to(cx, cy, u, v);
        let stroke = Stroke {
            width: (3.5 * scale).max(0.5),
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        if let Some(path) = path.finish() {
            surface.stroke_path(&path, &ink, &stroke, Transform::identity(), None);
        }
        let mut head = |tx: f32, ty: f32, ox: f32, oy: f32| {
            let angle = (ty - oy).atan2(tx - ox);
            let size = (length * 0.36).clamp(2.0 * scale, 19.0 * scale);
            let (ux, uy) = (angle.cos() * size, angle.sin() * size);
            let mut p = PathBuilder::new();
            p.move_to(tx, ty);
            p.line_to(tx - ux - uy * 0.47, ty - uy + ux * 0.47);
            p.line_to(tx - ux + uy * 0.47, ty - uy - ux * 0.47);
            p.close();
            if let Some(p) = p.finish() {
                surface.fill_path(&p, &ink, FillRule::Winding, Transform::identity(), None);
            }
        };
        head(u, v, cx, cy);
        if style == 2 {
            head(x, y, cx, cy)
        }
    }
}

fn blur_line(pixels: &mut [u8], start: usize, step: usize, line: &mut [[u8; 3]], radius: usize) {
    let n = line.len();
    if n <= 1 {
        return;
    }
    for (i, p) in line.iter_mut().enumerate() {
        p.copy_from_slice(&pixels[start + i * step..start + i * step + 3]);
    }
    let mut sum = [0i32; 3];
    for p in &line[..(radius + 1).min(n)] {
        for c in 0..3 {
            sum[c] += p[c] as i32
        }
    }
    for i in 0..n {
        let count = ((i + radius + 1).min(n) - i.saturating_sub(radius)) as i32;
        for c in 0..3 {
            pixels[start + i * step + c] = (sum[c] / count) as u8;
            if i >= radius {
                sum[c] -= line[i - radius][c] as i32
            }
            if i + radius + 1 < n {
                sum[c] += line[i + radius + 1][c] as i32
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn white(w: i32, h: i32) -> Bitmap {
        let mut b = Bitmap::new(w, h).unwrap();
        b.bytes_mut().fill(255);
        b
    }
    #[test]
    fn png_crop_preserves_row_order_and_swaps_bgr_channels() {
        let mut img = white(3, 2);
        img.bytes_mut()[4..12].copy_from_slice(&[0, 0, 255, 255, 0, 255, 0, 255]);
        img.bytes_mut()[16..24].copy_from_slice(&[255, 0, 0, 255, 12, 34, 56, 255]);
        let crop = img.crop(Area::new(1, 0, 2, 2)).unwrap();
        let mut data = Vec::new();
        crop.png(&mut data).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(data)).read_info().unwrap();
        let mut decoded = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut decoded).unwrap();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(decoded, [255, 0, 0, 0, 255, 0, 0, 0, 255, 56, 34, 12]);
    }
    #[test]
    fn arrows_have_distinct_shapes_and_use_selected_color() {
        let draw = |style| {
            let mut img = white(128, 80);
            img.arrow(
                Point::new(10, 30),
                Point::new(112, 30),
                style,
                [217, 18, 40],
                1.0,
            );
            let ink = [40, 18, 217, 255];
            assert!(img.bytes().as_chunks::<4>().0.contains(&ink));
            img.bytes().to_vec()
        };
        let straight = draw(0);
        let curved = draw(1);
        let double = draw(2);
        assert_ne!(straight, curved);
        assert_ne!(straight, double);
        assert_ne!(curved, double);
    }
    #[test]
    fn cyrillic_text_uses_opaque_selected_color() {
        let mut img = white(180, 50);
        img.text(Point::new(3, 2), "Привет", [20, 85, 180], 32)
            .unwrap();
        let pixels = img.bytes().as_chunks::<4>().0;
        assert!(pixels.contains(&[180, 85, 20, 255]));
        assert!(pixels.iter().all(|p| p[3] == 255));
    }
    #[test]
    fn blur_is_local_and_undo_restores_the_original() {
        let mut img = white(42, 40);
        let r = Area::new(3, 5, 32, 28);
        for y in 0..img.h {
            for x in 0..img.w {
                if (x + y) % 2 == 0 {
                    let pos = ((y * img.w + x) * 4) as usize;
                    img.bytes_mut()[pos..pos + 3].fill(0);
                }
            }
        }
        let original = img.bytes().to_vec();
        let restore = img.crop(r).unwrap();
        img.blur(r, 12);
        for (i, p) in img.bytes().as_chunks::<4>().0.iter().enumerate() {
            let at = Point::new(i as i32 % img.w, i as i32 / img.w);
            if r.contains(at) {
                assert!((120..=135).contains(&p[0]));
            } else {
                assert_eq!(p, &original[i * 4..i * 4 + 4]);
            }
        }
        img.restore(&restore, Point::new(r.x, r.y));
        assert_eq!(img.bytes(), original);
    }
}
