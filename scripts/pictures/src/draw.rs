//! A sheet of paper to draw plain windows on. Sizes are in points of the pretend screen, `k` turns them into dots.
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::sync::OnceLock;
use tiny_skia::*;

pub type Rgb = (u8, u8, u8);

/// The app writes in Segoe UI, which comes with Windows and isn't in this folder.
fn read(file: &str, else_: &str) -> FontVec {
    let folder = std::env::var("PICTURES_FONTS").unwrap_or("/mnt/c/Windows/Fonts".into());
    let b = std::fs::read(format!("{folder}/{file}")).or_else(|_| std::fs::read(format!("/usr/share/fonts/truetype/dejavu/{else_}")));
    FontVec::try_from_vec(b.expect("no font: set PICTURES_FONTS to the folder with segoeui.ttf")).expect("not a font")
}

pub struct Letters {
    font: &'static FontVec,
    scale: PxScale,
}
/// `size` is the height of the letter M's square, as Windows counts with a minus sign.
pub fn font(size: f32, bold: bool) -> Letters {
    static F: OnceLock<[FontVec; 2]> = OnceLock::new();
    let font = &F.get_or_init(|| [read("segoeui.ttf", "DejaVuSans.ttf"), read("segoeuib.ttf", "DejaVuSans-Bold.ttf")])[bold as usize];
    let scale = PxScale::from(size * font.height_unscaled() / font.units_per_em().unwrap_or(2048.0));
    Letters { font, scale }
}
impl Letters {
    pub fn high(&self) -> f32 {
        self.font.as_scaled(self.scale).height()
    }
    pub fn wide(&self, t: &str) -> f32 {
        let f = self.font.as_scaled(self.scale);
        t.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
    }
    /// Calls `dot` with a place and how much of it is covered, 0 to 1.
    pub fn write(&self, t: &str, x: f32, top: f32, mut dot: impl FnMut(i32, i32, f32)) {
        let f = self.font.as_scaled(self.scale);
        let (mut x, y) = (x, (top + f.ascent()).round());
        for c in t.chars() {
            let id = f.glyph_id(c);
            if let Some(o) = self.font.outline_glyph(id.with_scale_and_position(self.scale, point(x, y))) {
                let b = o.px_bounds();
                o.draw(|gx, gy, a| dot(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, a.min(1.0)));
            }
            x += f.h_advance(id);
        }
    }
}
use ab_glyph::point;

/// Breaks a text into rows between words.
pub fn spread(f: &Letters, t: &str, wide: f32) -> Vec<String> {
    let mut rows = vec![];
    for line in t.split('\n') {
        let mut row = String::new();
        for word in line.split_inclusive(' ') {
            if !row.is_empty() && f.wide(&(row.clone() + word.trim_end())) > wide {
                rows.push(std::mem::take(&mut row));
            }
            row += word;
        }
        rows.push(row);
    }
    rows
}

pub struct Paper {
    p: Pixmap,
    k: f32,
}
impl Paper {
    pub fn new(w: f32, h: f32, k: f32) -> Self {
        // Even numbers, as makers of films want them.
        let even = |x: f32| ((x * k / 2.0).round() * 2.0) as u32;
        Paper { p: Pixmap::new(even(w), even(h)).expect("no room for the picture"), k }
    }
    pub fn bytes(&self) -> &[u8] {
        self.p.data()
    }
    pub fn lay(&mut self, q: &Pixmap, x: i32, y: i32) {
        self.p.draw_pixmap(x, y, q.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    fn paint(c: Rgb, a: f32) -> Paint<'static> {
        let mut x = Paint { anti_alias: true, ..Default::default() };
        x.set_color(Color::from_rgba8(c.0, c.1, c.2, (a * 255.0) as u8));
        x
    }
    fn shape(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
        let r = r.min(w / 2.0).min(h / 2.0);
        let mut b = PathBuilder::new();
        b.move_to(x + r, y);
        for (cx, cy, ex, ey, lx, ly) in [(x + w, y, x + w, y + r, x + w - r, y), (x + w, y + h, x + w - r, y + h, x + w, y + h - r), (x, y + h, x, y + h - r, x + r, y + h), (x, y, x + r, y, x, y + r)]
        {
            b.line_to(lx, ly);
            b.quad_to(cx, cy, ex, ey);
        }
        b.close();
        b.finish()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, a: f32) {
        if let Some(s) = Self::shape(x, y, w, h, r) {
            self.p.fill_path(&s, &Self::paint(c, a), FillRule::Winding, Transform::from_scale(self.k, self.k), None);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn edge(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb, thick: f32) {
        if let Some(s) = Self::shape(x, y, w, h, r) {
            let s2 = Stroke { width: thick, ..Default::default() };
            self.p.stroke_path(&s, &Self::paint(c, 1.0), &s2, Transform::from_scale(self.k, self.k), None);
        }
    }
    pub fn path(&mut self, at: &[(f32, f32)], c: Rgb, thick: f32, filled: bool) {
        let mut b = PathBuilder::new();
        for (i, q) in at.iter().enumerate() {
            if i == 0 {
                b.move_to(q.0, q.1)
            } else {
                b.line_to(q.0, q.1)
            }
        }
        if filled {
            b.close();
        }
        let Some(s) = b.finish() else { return };
        let to = Transform::from_scale(self.k, self.k);
        if filled {
            self.p.fill_path(&s, &Self::paint(c, 1.0), FillRule::Winding, to, None);
        } else {
            let how = Stroke { width: thick, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
            self.p.stroke_path(&s, &Self::paint(c, 1.0), &how, to, None);
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: Rgb, a: f32) {
        if let Some(s) = PathBuilder::from_circle(x, y, r) {
            self.p.fill_path(&s, &Self::paint(c, a), FillRule::Winding, Transform::from_scale(self.k, self.k), None);
        }
    }
    pub fn text(&mut self, t: &str, x: f32, top: f32, size: f32, bold: bool, c: Rgb) {
        let (w, h) = (self.p.width() as i32, self.p.height() as i32);
        let f = font(size * self.k, bold);
        let px = self.p.pixels_mut();
        f.write(t, x * self.k, top * self.k, |x, y, a| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                let q = &mut px[(y * w + x) as usize];
                let over = |new: u8, old: u8| (new as f32 * a + old as f32 * (1.0 - a)) as u8;
                if let Some(n) = PremultipliedColorU8::from_rgba(over(c.0, q.red()), over(c.1, q.green()), over(c.2, q.blue()), 255) {
                    *q = n;
                }
            }
        });
    }
    /// Width and height of one row, in points.
    pub fn size(&self, t: &str, size: f32, bold: bool) -> (f32, f32) {
        let f = font(size * self.k, bold);
        (f.wide(t) / self.k, f.high() / self.k)
    }
    pub fn rows(&self, t: &str, size: f32, wide: f32) -> Vec<String> {
        spread(&font(size * self.k, false), t, wide * self.k)
    }
}
