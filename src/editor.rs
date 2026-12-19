//! The editor: pen, highlighter, rectangle, arrow, blur, eraser and crop on top of a screenshot.
//! Marks stay separate from the picture until it is copied or saved, so every step can be undone.

use crate::capture::PRect;
use image::RgbaImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
    Rect,
    Arrow,
    Blur,
    Eraser,
    Crop,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Pen(Vec<(f32, f32)>),
    Highlight(Vec<(f32, f32)>),
    Rect((f32, f32), (f32, f32)),
    Arrow((f32, f32), (f32, f32)),
    Blur((f32, f32), (f32, f32)),
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub kind: Kind,
    pub color: [u8; 4],
    pub width: f32,
}

#[derive(Clone, Debug, Default)]
struct State {
    marks: Vec<Mark>,
    crop: Option<PRect>,
}

pub struct Doc {
    pub base: RgbaImage,
    pub marks: Vec<Mark>,
    /// part of the picture that is kept (picture pixels); None = all
    pub crop: Option<PRect>,
    undo: Vec<State>,
    redo: Vec<State>,
    /// bumps on every change, so views know to redraw
    pub rev: u64,
}

pub fn norm(a: (f32, f32), b: (f32, f32)) -> (f32, f32, f32, f32) {
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

impl Doc {
    pub fn new(base: RgbaImage) -> Doc {
        Doc { base, marks: Vec::new(), crop: None, undo: Vec::new(), redo: Vec::new(), rev: 0 }
    }
    fn snapshot(&self) -> State {
        State { marks: self.marks.clone(), crop: self.crop }
    }
    pub fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.rev += 1;
    }
    pub fn push(&mut self, m: Mark) {
        self.checkpoint();
        self.marks.push(m);
    }
    pub fn set_crop(&mut self, c: Option<PRect>) {
        self.checkpoint();
        self.crop = c;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.marks = s.marks;
            self.crop = s.crop;
            self.rev += 1;
        }
    }
    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.marks = s.marks;
            self.crop = s.crop;
            self.rev += 1;
        }
    }
    /// Removes the top-most mark near a point (eraser). Returns whether one was removed.
    pub fn erase_at(&mut self, p: (f32, f32), radius: f32) -> bool {
        let hit = |m: &Mark| -> bool {
            let r = radius + m.width;
            let near_seg = |a: (f32, f32), b: (f32, f32)| dist_seg(p, a, b) <= r;
            match &m.kind {
                Kind::Pen(pts) | Kind::Highlight(pts) => {
                    pts.windows(2).any(|w| near_seg(w[0], w[1])) || pts.first().map(|&a| near_seg(a, a)).unwrap_or(false)
                }
                Kind::Arrow(a, b) => near_seg(*a, *b),
                Kind::Rect(a, b) => {
                    let (x0, y0, x1, y1) = norm(*a, *b);
                    near_seg((x0, y0), (x1, y0)) || near_seg((x1, y0), (x1, y1)) || near_seg((x1, y1), (x0, y1)) || near_seg((x0, y1), (x0, y0))
                }
                Kind::Blur(a, b) => {
                    let (x0, y0, x1, y1) = norm(*a, *b);
                    p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1
                }
            }
        };
        if let Some(i) = self.marks.iter().rposition(hit) {
            self.checkpoint();
            self.marks.remove(i);
            true
        } else {
            false
        }
    }

    /// The picture with the blur areas applied (what the editor shows under the other marks).
    pub fn blurred_base(&self) -> RgbaImage {
        let mut img = self.base.clone();
        for m in &self.marks {
            if let Kind::Blur(a, b) = m.kind {
                pixelate(&mut img, norm(a, b));
            }
        }
        img
    }

    /// The finished picture: blur, then every mark, then the crop.
    pub fn flatten(&self) -> RgbaImage {
        let img = self.blurred_base();
        let (w, h) = img.dimensions();
        let Some(mut pm) = tiny_skia::Pixmap::new(w, h) else { return img };
        // tiny-skia wants premultiplied pixels; the screenshot is opaque, so they are the same
        pm.data_mut().copy_from_slice(img.as_raw());
        for m in &self.marks {
            draw_mark(&mut pm, m);
        }
        let mut out = RgbaImage::from_raw(w, h, pm.data().to_vec()).unwrap_or(img);
        // back from premultiplied to straight alpha (all pixels are opaque, nothing changes)
        for p in out.pixels_mut() {
            p.0[3] = 255;
        }
        match self.crop.and_then(|c| crate::capture::crop(&out, c)) {
            Some(c) => c,
            None => out,
        }
    }
}

fn dist_seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// Strong pixelation: hides text for good (a soft blur can sometimes be read back).
pub fn pixelate(img: &mut RgbaImage, (x0, y0, x1, y1): (f32, f32, f32, f32)) {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let (x0, y0) = ((x0 as i32).clamp(0, w), (y0 as i32).clamp(0, h));
    let (x1, y1) = ((x1.ceil() as i32).clamp(0, w), (y1.ceil() as i32).clamp(0, h));
    let block = 14;
    let mut by = y0;
    while by < y1 {
        let mut bx = x0;
        while bx < x1 {
            let (ex, ey) = ((bx + block).min(x1), (by + block).min(y1));
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            for y in by..ey {
                for x in bx..ex {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    sum[0] += p[0] as u64;
                    sum[1] += p[1] as u64;
                    sum[2] += p[2] as u64;
                    n += 1;
                }
            }
            if n > 0 {
                let c = image::Rgba([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
                for y in by..ey {
                    for x in bx..ex {
                        img.put_pixel(x as u32, y as u32, c);
                    }
                }
            }
            bx += block;
        }
        by += block;
    }
}

fn draw_mark(pm: &mut tiny_skia::Pixmap, m: &Mark) {
    use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Stroke, Transform};
    let mut paint = Paint::default();
    let [r, g, b, a] = m.color;
    paint.anti_alias = true;
    let mut stroke = Stroke { width: m.width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    let poly = |pts: &[(f32, f32)]| -> Option<tiny_skia::Path> {
        let mut pb = PathBuilder::new();
        let first = pts.first()?;
        pb.move_to(first.0, first.1);
        if pts.len() == 1 {
            pb.line_to(first.0 + 0.01, first.1);
        }
        for p in &pts[1..] {
            pb.line_to(p.0, p.1);
        }
        pb.finish()
    };
    match &m.kind {
        Kind::Pen(pts) => {
            paint.set_color_rgba8(r, g, b, a);
            if let Some(p) = poly(pts) {
                pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
        Kind::Highlight(pts) => {
            paint.set_color_rgba8(r, g, b, 110);
            stroke.line_cap = LineCap::Square;
            if let Some(p) = poly(pts) {
                pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
        Kind::Rect(a0, b0) => {
            paint.set_color_rgba8(r, g, b, a);
            let (x0, y0, x1, y1) = norm(*a0, *b0);
            if let Some(rect) = tiny_skia::Rect::from_ltrb(x0, y0, x1.max(x0 + 1.0), y1.max(y0 + 1.0)) {
                let p = PathBuilder::from_rect(rect);
                stroke.line_join = LineJoin::Miter;
                pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
            }
        }
        Kind::Arrow(a0, b0) => {
            paint.set_color_rgba8(r, g, b, a);
            for seg in arrow_lines(*a0, *b0, m.width) {
                if let Some(p) = poly(&seg) {
                    pm.stroke_path(&p, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
        Kind::Blur(..) => {}
    }
}

/// The shaft and the two head lines of an arrow from a to b.
pub fn arrow_lines(a: (f32, f32), b: (f32, f32), width: f32) -> Vec<Vec<(f32, f32)>> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let head = (width * 4.0 + 10.0).min(len * 0.6);
    let side = |ang: f32| {
        let (c, s) = (ang.cos(), ang.sin());
        let (rx, ry) = (ux * c - uy * s, ux * s + uy * c);
        vec![(b.0 - rx * head, b.1 - ry * head), b]
    };
    vec![vec![a, b], side(0.5), side(-0.5)]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn undo_redo_and_flatten() {
        let mut d = Doc::new(RgbaImage::from_pixel(60, 40, image::Rgba([255, 255, 255, 255])));
        d.push(Mark { kind: Kind::Rect((10.0, 10.0), (30.0, 30.0)), color: [255, 0, 0, 255], width: 4.0 });
        d.push(Mark { kind: Kind::Blur((0.0, 0.0), (5.0, 5.0)), color: [0; 4], width: 0.0 });
        assert_eq!(d.marks.len(), 2);
        let mut noisy = RgbaImage::new(40, 40);
        for (x, y, p) in noisy.enumerate_pixels_mut() {
            *p = image::Rgba([((x * 37 + y * 11) % 256) as u8, 0, 0, 255]);
        }
        let mut b = Doc::new(noisy);
        b.push(Mark { kind: Kind::Blur((0.0, 0.0), (28.0, 28.0)), color: [0; 4], width: 0.0 });
        let bb = b.blurred_base();
        assert_eq!(bb.get_pixel(0, 0), bb.get_pixel(13, 13)); // one block, one colour
        d.undo();
        assert_eq!(d.marks.len(), 1);
        d.redo();
        assert_eq!(d.marks.len(), 2);
        let out = d.flatten();
        assert_eq!(out.get_pixel(10, 20).0, [255, 0, 0, 255]); // on the red frame
        assert_eq!(out.get_pixel(20, 20).0, [255, 255, 255, 255]); // inside stays white
        d.set_crop(Some(PRect { x: 5, y: 5, w: 20, h: 10 }));
        assert_eq!(d.flatten().dimensions(), (20, 10));
        assert!(d.erase_at((10.0, 20.0), 3.0));
        assert_eq!(d.marks.len(), 1);
    }
}
