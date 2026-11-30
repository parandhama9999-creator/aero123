//! 2D drawing for everything the app paints itself: the intro, part drawings, the gauge simulator, the heading
//! animation, exported images and video frames. A thin layer over tiny-skia with shaped text from swash, so the
//! same picture is shown on screen and written to a file.

use std::cell::RefCell;
use swash::scale::ScaleContext;
use swash::shape::ShapeContext;
use swash::zeno::{Command, PathData};
use swash::FontRef;
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, Transform,
};

/// RGBA colour, components 0 – 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba(0, 0, 0, 0);
    pub const WHITE: Rgba = Rgba(255, 255, 255, 255);
    pub const BLACK: Rgba = Rgba(0, 0, 0, 255);

    /// From 0xAARRGGBB, as Compose writes colours.
    pub const fn argb(v: u32) -> Rgba {
        Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8)
    }
    pub fn alpha(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, (self.3 as f32 * a.clamp(0.0, 1.0)).round() as u8)
    }
    pub fn lerp(self, o: Rgba, f: f32) -> Rgba {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f.clamp(0.0, 1.0)).round() as u8;
        Rgba(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2), m(self.3, o.3))
    }
    fn sk(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.0, self.1, self.2, self.3)
    }
}

/// The fonts the drawings use, built into the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Sans,
    SansBold,
    Mono,
    MonoBold,
    Script,
}

static ROBOTO: &[u8] = include_bytes!("../ui/fonts/roboto.ttf");
static ROBOTO_MONO: &[u8] = include_bytes!("../ui/fonts/roboto_mono.ttf");
static DANCING_SCRIPT: &[u8] = include_bytes!("../ui/fonts/dancing_script.ttf");
/// Fallback for characters the bundled subset fonts lack (→, ≤, ✓ …)
static DEJAVU: &[u8] = include_bytes!("../ui/fonts/dejavu_sans.ttf");

impl Font {
    fn data(self) -> &'static [u8] {
        match self {
            Font::Sans | Font::SansBold => ROBOTO,
            Font::Mono | Font::MonoBold => ROBOTO_MONO,
            Font::Script => DANCING_SCRIPT,
        }
    }
    /// Variable fonts get their weight from the wght axis; the static ones are emboldened by a stroke.
    fn weight(self) -> f32 {
        match self {
            Font::SansBold | Font::MonoBold | Font::Script => 700.0,
            _ => 400.0,
        }
    }
    fn synthetic_bold(self) -> bool {
        matches!(self, Font::SansBold | Font::MonoBold)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

thread_local! {
    static SHAPE: RefCell<ShapeContext> = RefCell::new(ShapeContext::new());
    static SCALE: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
}

/// One shaped glyph run: glyph outlines placed on a baseline starting at x = 0.
pub struct TextRun {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    glyphs: Vec<(Path, f32)>,
    bold: f32,
}

impl TextRun {
    pub fn shape(text: &str, font: Font, size: f32) -> TextRun {
        let primary = FontRef::from_index(font.data(), 0).expect("built-in font");
        let fallback = FontRef::from_index(DEJAVU, 0).expect("built-in font");
        let m = primary.metrics(&[]).scale(size);
        // Split into runs by which font has the character
        let cmap = primary.charmap();
        let mut runs: Vec<(bool, String)> = Vec::new();
        for ch in text.chars() {
            let fb = cmap.map(ch) == 0 && !ch.is_whitespace();
            match runs.last_mut() {
                Some((f, s)) if *f == fb => s.push(ch),
                _ => runs.push((fb, ch.to_string())),
            }
        }
        let mut glyphs = Vec::new();
        let mut pen = 0.0f32;
        for (fb, part) in runs {
            let (f, vars): (FontRef, Vec<(&str, f32)>) = if fb { (fallback, vec![]) } else { (primary, vec![("wght", font.weight())]) };
            let mut placed: Vec<(u16, f32, f32)> = Vec::new();
            SHAPE.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                let mut shaper = ctx.builder(f).size(size).variations(&vars[..]).build();
                shaper.add_str(&part);
                shaper.shape_with(|cluster| {
                    for g in cluster.glyphs {
                        placed.push((g.id, pen + g.x, g.y));
                        pen += g.advance;
                    }
                });
            });
            SCALE.with(|ctx| {
                let mut ctx = ctx.borrow_mut();
                let mut scaler = ctx.builder(f).size(size).hint(false).variations(&vars[..]).build();
                for (id, x, y) in placed {
                    let Some(outline) = scaler.scale_outline(id) else { continue };
                    let mut pb = PathBuilder::new();
                    // Font outlines are y-up; the canvas is y-down
                    for c in outline.path().commands() {
                        match c {
                            Command::MoveTo(p) => pb.move_to(p.x, -p.y),
                            Command::LineTo(p) => pb.line_to(p.x, -p.y),
                            Command::QuadTo(a, p) => pb.quad_to(a.x, -a.y, p.x, -p.y),
                            Command::CurveTo(a, b, p) => pb.cubic_to(a.x, -a.y, b.x, -b.y, p.x, -p.y),
                            Command::Close => pb.close(),
                        }
                    }
                    if let Some(p) = pb.finish().and_then(|p| p.transform(Transform::from_translate(x, -y))) {
                        glyphs.push((p, x));
                    }
                }
            });
        }
        TextRun { width: pen, ascent: m.ascent, descent: m.descent, glyphs, bold: if font.synthetic_bold() { size * 0.045 } else { 0.0 } }
    }

    /// Number of glyphs, for per-letter effects.
    pub fn len(&self) -> usize {
        self.glyphs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

pub struct Canvas {
    pub pixmap: Pixmap,
    clip: Option<Mask>,
    transform: Transform,
}

fn paint_of(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c.sk());
    p.anti_alias = true;
    p
}

fn stops(colors: &[Rgba]) -> Vec<GradientStop> {
    let n = colors.len().max(2) - 1;
    colors.iter().enumerate().map(|(i, c)| GradientStop::new(i as f32 / n as f32, c.sk())).collect()
}

/// A fill: a flat colour or a gradient, in canvas coordinates.
#[derive(Clone, Debug)]
pub enum Fill {
    Solid(Rgba),
    Linear { from: (f32, f32), to: (f32, f32), colors: Vec<Rgba> },
    Radial { center: (f32, f32), radius: f32, colors: Vec<Rgba> },
}

impl From<Rgba> for Fill {
    fn from(c: Rgba) -> Fill {
        Fill::Solid(c)
    }
}

impl Fill {
    pub fn vertical(top: f32, bottom: f32, colors: &[Rgba]) -> Fill {
        Fill::Linear { from: (0.0, top), to: (0.0, bottom), colors: colors.to_vec() }
    }
    pub fn horizontal(left: f32, right: f32, colors: &[Rgba]) -> Fill {
        Fill::Linear { from: (left, 0.0), to: (right, 0.0), colors: colors.to_vec() }
    }
    fn paint(&self) -> Paint<'static> {
        let mut p = Paint::default();
        p.anti_alias = true;
        p.shader = match self {
            Fill::Solid(c) => Shader::SolidColor(c.sk()),
            Fill::Linear { from, to, colors } => {
                LinearGradient::new(Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1), stops(colors), SpreadMode::Pad, Transform::identity())
                    .unwrap_or(Shader::SolidColor(colors.first().copied().unwrap_or(Rgba::TRANSPARENT).sk()))
            }
            Fill::Radial { center, radius, colors } => {
                let c = Point::from_xy(center.0, center.1);
                RadialGradient::new(c, c, radius.max(0.01), stops(colors), SpreadMode::Pad, Transform::identity())
                    .unwrap_or(Shader::SolidColor(colors.first().copied().unwrap_or(Rgba::TRANSPARENT).sk()))
            }
        };
        p
    }
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas { pixmap: Pixmap::new(width.max(1), height.max(1)).expect("canvas size"), clip: None, transform: Transform::identity() }
    }
    pub fn width(&self) -> f32 {
        self.pixmap.width() as f32
    }
    pub fn height(&self) -> f32 {
        self.pixmap.height() as f32
    }
    pub fn clear(&mut self, c: Rgba) {
        self.pixmap.fill(c.sk());
    }
    /// Scale every following call (drawing units → pixels).
    pub fn set_scale(&mut self, s: f32) {
        self.transform = Transform::from_scale(s, s);
    }
    pub fn set_transform(&mut self, t: Transform) {
        self.transform = t;
    }
    pub fn transform(&self) -> Transform {
        self.transform
    }

    pub fn fill_path(&mut self, path: &Path, fill: impl Into<Fill>) {
        let paint = fill.into().paint();
        self.pixmap.fill_path(path, &paint, FillRule::Winding, self.transform, self.clip.as_ref());
    }
    pub fn stroke_path(&mut self, path: &Path, color: Rgba, width: f32) {
        let stroke = Stroke { width, line_cap: tiny_skia::LineCap::Butt, ..Stroke::default() };
        self.pixmap.stroke_path(path, &paint_of(color), &stroke, self.transform, self.clip.as_ref());
    }
    pub fn stroke_path_dashed(&mut self, path: &Path, color: Rgba, width: f32, dash: f32, gap: f32) {
        let stroke = Stroke { width, dash: tiny_skia::StrokeDash::new(vec![dash, gap], 0.0), ..Stroke::default() };
        self.pixmap.stroke_path(path, &paint_of(color), &stroke, self.transform, self.clip.as_ref());
    }
    /// Stroke with any dash pattern (on, off, on, off …).
    pub fn stroke_path_pattern(&mut self, path: &Path, color: Rgba, width: f32, pattern: &[f32]) {
        let stroke = Stroke { width, dash: tiny_skia::StrokeDash::new(pattern.to_vec(), 0.0), ..Stroke::default() };
        self.pixmap.stroke_path(path, &paint_of(color), &stroke, self.transform, self.clip.as_ref());
    }
    /// The clip in force, to put back after a nested clip.
    pub fn save_clip(&self) -> Option<Mask> {
        self.clip.clone()
    }
    pub fn restore_clip(&mut self, m: Option<Mask>) {
        self.clip = m;
    }
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Rgba, width: f32) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(p) = pb.finish() {
            self.stroke_path(&p, color, width);
        }
    }
    pub fn dashed_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, color: Rgba, width: f32, dash: f32, gap: f32) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(p) = pb.finish() {
            self.stroke_path_dashed(&p, color, width, dash, gap);
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: impl Into<Fill>) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
            self.fill_path(&PathBuilder::from_rect(r), fill);
        }
    }
    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba, width: f32) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
            self.stroke_path(&PathBuilder::from_rect(r), color, width);
        }
    }
    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: impl Into<Fill>) {
        if let Some(p) = round_rect_path(x, y, w, h, r) {
            self.fill_path(&p, fill);
        }
    }
    pub fn stroke_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba, width: f32) {
        if let Some(p) = round_rect_path(x, y, w, h, r) {
            self.stroke_path(&p, color, width);
        }
    }
    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: impl Into<Fill>) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r.max(0.01)) {
            self.fill_path(&p, fill);
        }
    }
    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, color: Rgba, width: f32) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r.max(0.01)) {
            self.stroke_path(&p, color, width);
        }
    }
    pub fn polygon(&mut self, pts: &[(f32, f32)], fill: impl Into<Fill>) {
        if let Some(p) = polygon_path(pts) {
            self.fill_path(&p, fill);
        }
    }

    /// Restrict drawing to `path` (in the current transform) until `clear_clip`.
    pub fn clip_path(&mut self, path: &Path) {
        let mut m = Mask::new(self.pixmap.width(), self.pixmap.height()).expect("mask");
        m.fill_path(path, FillRule::Winding, true, self.transform);
        if let Some(old) = &self.clip {
            // Intersect with the clip already in force
            let mut both = m.clone();
            for (o, n) in both.data_mut().iter_mut().zip(old.data()) {
                *o = ((*o as u16 * *n as u16) / 255) as u8;
            }
            m = both;
        }
        self.clip = Some(m);
    }
    pub fn clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if let Some(r) = Rect::from_xywh(x, y, w.max(0.01), h.max(0.01)) {
            self.clip_path(&PathBuilder::from_rect(r));
        }
    }
    pub fn clear_clip(&mut self) {
        self.clip = None;
    }

    /// Draws `run` with its baseline at y; x is the left, centre or right end per `align`.
    pub fn text_run(&mut self, run: &TextRun, x: f32, y: f32, align: Align, fill: impl Into<Fill>) {
        let fill = fill.into();
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - run.width / 2.0,
            Align::Right => x - run.width,
        };
        for (g, _) in &run.glyphs {
            if let Some(p) = g.clone().transform(Transform::from_translate(x0, y)) {
                self.fill_path(&p, fill.clone());
                if run.bold > 0.0 {
                    if let Fill::Solid(c) = fill {
                        self.stroke_path(&p, c, run.bold);
                    }
                }
            }
        }
    }
    /// Draws one glyph of `run` (for per-letter colour and alpha).
    pub fn text_glyph(&mut self, run: &TextRun, index: usize, x: f32, y: f32, align: Align, color: Rgba) {
        let x0 = match align {
            Align::Left => x,
            Align::Center => x - run.width / 2.0,
            Align::Right => x - run.width,
        };
        if let Some((g, _)) = run.glyphs.get(index) {
            if let Some(p) = g.clone().transform(Transform::from_translate(x0, y)) {
                self.fill_path(&p, color);
            }
        }
    }
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, font: Font, align: Align, color: Rgba) -> f32 {
        let run = TextRun::shape(s, font, size);
        self.text_run(&run, x, y, align, color);
        run.width
    }

    /// Composites another canvas on top at (x, y) (in pixels, ignoring the transform).
    pub fn draw_canvas(&mut self, other: &Canvas, x: i32, y: i32, opacity: f32) {
        let paint = tiny_skia::PixmapPaint { opacity, ..Default::default() };
        self.pixmap.draw_pixmap(x, y, other.pixmap.as_ref(), &paint, Transform::identity(), None);
    }

    /// Box blur, three passes ≈ Gaussian with σ ≈ radius / 2 (for glows).
    pub fn blur(&mut self, radius: u32) {
        if radius == 0 {
            return;
        }
        let (w, h) = (self.pixmap.width() as usize, self.pixmap.height() as usize);
        let data = self.pixmap.data_mut();
        let mut tmp = vec![0u8; data.len()];
        for _ in 0..3 {
            box_pass(data, &mut tmp, w, h, radius as usize, true);
            box_pass(&tmp, data, w, h, radius as usize, false);
        }
    }

    /// Premultiplied RGBA → straight RGBA bytes, row-major.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixmap.data().len());
        for px in self.pixmap.pixels() {
            let c = px.demultiply();
            out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
        }
        out
    }

    pub fn to_slint_image(&self) -> slint::Image {
        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&self.to_rgba(), self.pixmap.width(), self.pixmap.height());
        slint::Image::from_rgba8(buf)
    }

    pub fn encode_png(&self) -> Vec<u8> {
        self.pixmap.encode_png().unwrap_or_default()
    }
}

fn box_pass(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, horizontal: bool) {
    let (outer, inner) = if horizontal { (h, w) } else { (w, h) };
    let idx = |o: usize, i: usize| if horizontal { (o * w + i) * 4 } else { (i * w + o) * 4 };
    let div = (2 * r + 1) as u32;
    for o in 0..outer {
        let mut acc = [0u32; 4];
        for k in 0..=r.min(inner - 1) {
            let p = idx(o, k);
            for c in 0..4 {
                acc[c] += src[p + c] as u32;
            }
        }
        for i in 0..inner {
            let p = idx(o, i);
            for c in 0..4 {
                dst[p + c] = (acc[c] / div) as u8;
            }
            let add = i + r + 1;
            if add < inner {
                let q = idx(o, add);
                for c in 0..4 {
                    acc[c] += src[q + c] as u32;
                }
            }
            if i >= r {
                let q = idx(o, i - r);
                for c in 0..4 {
                    acc[c] -= src[q + c] as u32;
                }
            }
        }
    }
}

pub fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub fn polygon_path(pts: &[(f32, f32)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (first, rest) = pts.split_first()?;
    pb.move_to(first.0, first.1);
    for p in rest {
        pb.line_to(p.0, p.1);
    }
    pb.close();
    pb.finish()
}

/// Linear interpolation clamped to [0, 1] of t between a and b.
pub fn seg(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Cubic ease-out.
pub fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_width_and_glyphs() {
        let run = TextRun::shape("M10 × 1.5", Font::Mono, 20.0);
        assert!(run.width > 50.0, "{}", run.width);
        assert!(run.len() >= 7);
        let script = TextRun::shape("by Parandama Pathipati", Font::Script, 24.0);
        assert!(script.width > 100.0);
    }

    #[test]
    fn drawing_marks_pixels() {
        let mut c = Canvas::new(64, 32);
        c.clear(Rgba::BLACK);
        c.text("Hi", 4.0, 24.0, 20.0, Font::SansBold, Align::Left, Rgba::WHITE);
        assert!(c.pixmap.pixels().iter().any(|p| p.red() > 200));
        c.blur(2);
        assert_eq!(c.to_rgba().len(), 64 * 32 * 4);
    }
}
