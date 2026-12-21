//! The kit's 2D drawing: a small Canvas2D-like layer over tiny-skia (a pure
//! Rust, antialiased CPU rasteriser). The web kit's scenes are Canvas2D, so
//! the patterns port line for line: paths with width, caps, joins and dashes,
//! filled and stroked polygons, arcs, gradients, pictures, glyph outlines,
//! clipping, and a global alpha, all under a transform stack.
//!
//! Then the plate look's compositing, as the web engine does it: each shot's
//! layer over the background in linear light, shots cross-faded in linear
//! light, a bloom when the sheet asks (the glow round bright lines), a
//! soft highlight shoulder, a vignette and the fade to black.

use std::rc::Rc;

use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap, Point, Rect, SpreadMode, Stroke, StrokeDash, Transform,
};

use super::fonts::{Face, Fonts};
use super::sheet::{Bloom, Rgb};

/// A colour with straight (not premultiplied) alpha, sRGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

impl Rgba {
    pub fn of(c: Rgb, a: f32) -> Rgba {
        Rgba { r: c.0, g: c.1, b: c.2, a: a.clamp(0.0, 1.0) }
    }
    fn color_f(self, alpha: f32) -> Color {
        let mut c = Color::from_rgba8(self.r, self.g, self.b, 255);
        c.set_alpha((self.a * alpha).clamp(0.0, 1.0));
        c
    }
}

/// How a line is drawn.
#[derive(Debug, Clone)]
pub struct Pen {
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    /// Dash and gap lengths in px, if dashed.
    pub dash: Option<Vec<f32>>,
}

impl Pen {
    pub fn new(width: f32) -> Pen {
        Pen { width, cap: LineCap::Butt, join: LineJoin::Miter, dash: None }
    }
    pub fn round(width: f32) -> Pen {
        Pen { width, cap: LineCap::Round, join: LineJoin::Round, dash: None }
    }
    #[allow(dead_code, reason = "kit: no Consilience shot dashes yet; tested")]
    pub fn dashed(mut self, dash: &[f32]) -> Pen {
        self.dash = Some(dash.to_vec());
        self
    }
}

#[derive(Clone)]
struct State {
    alpha: f32,
    transform: Transform,
    clip: Option<Rc<Mask>>,
}

pub struct Canvas {
    pub pix: Pixmap,
    state: State,
    stack: Vec<State>,
    /// The size patterns draw in (the sheet's), which `pix` may be smaller
    /// or larger than (`scaled`): the player draws at the size it shows.
    logical: (f32, f32),
}

/// A path of straight lines through `points` (none if fewer than two).
pub fn polyline(points: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    if close {
        pb.close();
    }
    pb.finish()
}

pub fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect)
}

pub fn circle(x: f32, y: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(x, y, r)
}

/// An arc of a circle from angle `a0` to `a1` (radians, clockwise on screen
/// as Canvas2D draws them), as a polyline fine enough to look round.
#[allow(dead_code, reason = "kit: for the patterns after Consilience")]
pub fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<Path> {
    let n = ((a1 - a0).abs() * r / 3.0).ceil().clamp(8.0, 720.0) as usize;
    let pts: Vec<(f32, f32)> = (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect();
    polyline(&pts, false)
}

/// A picture as a premultiplied pixmap.
pub fn pixmap_from_rgba(w: u32, h: u32, rgba: &[u8]) -> Option<Pixmap> {
    let mut pix = Pixmap::new(w, h)?;
    for (dst, src) in pix.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
        let a = src[3] as u32;
        dst[0] = ((src[0] as u32 * a + 127) / 255) as u8;
        dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
        dst[2] = ((src[2] as u32 * a + 127) / 255) as u8;
        dst[3] = src[3];
    }
    Some(pix)
}

impl Canvas {
    /// A clear (transparent) layer.
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas::scaled(w, h, 1.0)
    }

    /// A clear layer `w` × `h` px that patterns draw on at `scale` px per
    /// unit: a 1080 × 1920 sheet drawn into 540 × 960 px at 0.5, crisp at
    /// the size it's shown (every path, glyph and picture goes through the
    /// transform).
    pub fn scaled(w: u32, h: u32, scale: f32) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let transform = if scale == 1.0 { Transform::identity() } else { Transform::from_scale(scale, scale) };
        Canvas { pix: Pixmap::new(w, h).expect("a frame of at least 1 px"), state: State { alpha: 1.0, transform, clip: None }, stack: Vec::new(), logical: (w as f32 / scale, h as f32 / scale) }
    }

    #[allow(dead_code, reason = "kit: for the patterns after Consilience")]
    pub fn width(&self) -> f32 {
        self.logical.0
    }
    #[allow(dead_code, reason = "kit: for the patterns after Consilience")]
    pub fn height(&self) -> f32 {
        self.logical.1
    }

    pub fn save(&mut self) {
        self.stack.push(self.state.clone());
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.state = s;
        }
    }

    /// Multiplies the alpha everything after is drawn with.
    pub fn alpha(&mut self, a: f32) {
        self.state.alpha *= a.clamp(0.0, 1.0);
    }
    pub fn set_alpha(&mut self, a: f32) {
        self.state.alpha = a.clamp(0.0, 1.0);
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.state.transform = self.state.transform.pre_translate(x, y);
    }
    /// Radians, clockwise on screen (Canvas2D's sense).
    pub fn rotate(&mut self, radians: f32) {
        self.state.transform = self.state.transform.pre_concat(Transform::from_rotate(radians.to_degrees()));
    }
    #[allow(dead_code, reason = "kit: for the patterns after Consilience")]
    pub fn scale(&mut self, sx: f32, sy: f32) {
        self.state.transform = self.state.transform.pre_scale(sx, sy);
    }

    /// Later drawing shows only inside `path` (and any clip already set).
    pub fn clip(&mut self, path: &Path) {
        let (w, h) = (self.pix.width(), self.pix.height());
        let mask = match &self.state.clip {
            Some(old) => {
                let mut m = (**old).clone();
                m.intersect_path(path, FillRule::Winding, true, self.state.transform);
                m
            }
            None => {
                let mut m = Mask::new(w, h).expect("a mask the frame's size");
                m.fill_path(path, FillRule::Winding, true, self.state.transform);
                m
            }
        };
        self.state.clip = Some(Rc::new(mask));
    }

    fn paint(&self, c: Rgba) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(c.color_f(self.state.alpha));
        p.anti_alias = true;
        p
    }

    pub fn fill(&mut self, path: &Path, c: Rgba) {
        if c.a * self.state.alpha <= 0.0 {
            return;
        }
        let paint = self.paint(c);
        let clip = self.state.clip.clone();
        self.pix.fill_path(path, &paint, FillRule::Winding, self.state.transform, clip.as_deref());
    }

    pub fn stroke(&mut self, path: &Path, c: Rgba, pen: &Pen) {
        if c.a * self.state.alpha <= 0.0 || pen.width <= 0.0 {
            return;
        }
        let paint = self.paint(c);
        let stroke = Stroke { width: pen.width, line_cap: pen.cap, line_join: pen.join, dash: pen.dash.as_ref().and_then(|d| StrokeDash::new(d.clone(), 0.0)), ..Stroke::default() };
        let clip = self.state.clip.clone();
        self.pix.stroke_path(path, &paint, &stroke, self.state.transform, clip.as_deref());
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        if let Some(p) = rect_path(x, y, w, h) {
            self.fill(&p, c);
        }
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba, pen: &Pen) {
        if let Some(p) = polyline(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true) {
            self.stroke(&p, c, pen);
        }
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: Rgba, pen: &Pen) {
        if let Some(p) = polyline(&[a, b], false) {
            self.stroke(&p, c, pen);
        }
    }

    pub fn disc(&mut self, x: f32, y: f32, r: f32, c: Rgba) {
        if let Some(p) = circle(x, y, r) {
            self.fill(&p, c);
        }
    }

    /// A rectangle shaded by a straight gradient from `from` to `to`, with
    /// stops at 0..1 along it (shading for type over a picture).
    #[allow(dead_code, reason = "kit: for the patterns after Consilience; tested")]
    pub fn gradient_rect(&mut self, rect: (f32, f32, f32, f32), from: (f32, f32), to: (f32, f32), stops: &[(f32, Rgba)]) {
        let Some(r) = Rect::from_xywh(rect.0, rect.1, rect.2, rect.3) else { return };
        let stops: Vec<GradientStop> = stops.iter().map(|(at, c)| GradientStop::new(*at, c.color_f(self.state.alpha))).collect();
        let Some(shader) = LinearGradient::new(Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1), stops, SpreadMode::Pad, Transform::identity()) else { return };
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        let clip = self.state.clip.clone();
        self.pix.fill_rect(r, &paint, self.state.transform, clip.as_deref());
    }

    /// A picture drawn into the box (x, y, w, h), smoothly scaled.
    pub fn image(&mut self, img: &Pixmap, x: f32, y: f32, w: f32, h: f32) {
        self.image_part(img, (0.0, 0.0, img.width() as f32, img.height() as f32), (x, y, w, h));
    }

    /// The part `src` of a picture (a crop, in its px) drawn into `dst`.
    pub fn image_part(&mut self, img: &Pixmap, src: (f32, f32, f32, f32), dst: (f32, f32, f32, f32)) {
        if self.state.alpha <= 0.0 || src.2 <= 0.0 || src.3 <= 0.0 {
            return;
        }
        let (sx, sy) = (dst.2 / src.2, dst.3 / src.3);
        let t = self.state.transform.pre_translate(dst.0, dst.1).pre_scale(sx, sy).pre_translate(-src.0, -src.1);
        let shader = tiny_skia::Pattern::new(img.as_ref(), SpreadMode::Pad, FilterQuality::Bicubic, self.state.alpha, t);
        let paint = Paint { shader, anti_alias: true, ..Paint::default() };
        let Some(r) = Rect::from_xywh(dst.0, dst.1, dst.2, dst.3) else { return };
        let clip = self.state.clip.clone();
        self.pix.fill_rect(r, &paint, self.state.transform, clip.as_deref());
    }

    /// A picture scaled to cover the frame, pushed in by `zoom` about
    /// (cx, cy) in 0..1 of the frame (the web kit's `cover`).
    #[allow(dead_code, reason = "kit: full-frame pictures, for the patterns after Consilience")]
    pub fn cover(&mut self, img: &Pixmap, zoom: f32, cx: f32, cy: f32) {
        let (w, h) = (self.width(), self.height());
        let s = (w / img.width() as f32).max(h / img.height() as f32) * zoom;
        let (iw, ih) = (img.width() as f32 * s, img.height() as f32 * s);
        self.image(img, w * cx - iw * cx, h * cy - ih * cy, iw, ih);
    }

    /// One line of text with its left end at x and its baseline at y.
    #[allow(clippy::too_many_arguments, reason = "mirrors Canvas2D fillText plus font and colour")]
    pub fn text(&mut self, fonts: &mut Fonts, text: &str, face: Face, size: f32, x: f32, y: f32, c: Rgba) -> f32 {
        let shaped = fonts.shape(text, face, size);
        if c.a * self.state.alpha > 0.0 {
            let paint = self.paint(c);
            let clip = self.state.clip.clone();
            for g in &shaped.glyphs {
                if let Some(path) = fonts.outline(g) {
                    let t = self.state.transform.pre_translate(x + g.x, y + g.y);
                    self.pix.fill_path(&path, &paint, FillRule::Winding, t, clip.as_deref());
                }
            }
        }
        shaped.width
    }

    /// One line centred on x.
    #[allow(clippy::too_many_arguments, reason = "mirrors Canvas2D fillText plus font and colour")]
    pub fn text_centered(&mut self, fonts: &mut Fonts, text: &str, face: Face, size: f32, x: f32, y: f32, c: Rgba) -> f32 {
        let w = fonts.measure(text, face, size);
        self.text(fonts, text, face, size, x - w / 2.0, y, c)
    }
}

// ---------------------------------------------------------------- linear light

/// A frame in linear light, RGB, rows top to bottom.
pub struct Linear {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[f32; 3]>,
}

fn decode_lut() -> &'static [f32; 256] {
    static LUT: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0.0; 256];
        for (i, v) in lut.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        }
        lut
    })
}


const ENC: usize = 4096;
fn encode_lut() -> &'static [u8; ENC + 1] {
    static LUT: std::sync::OnceLock<[u8; ENC + 1]> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let mut lut = [0u8; ENC + 1];
        for (i, v) in lut.iter_mut().enumerate() {
            let c = i as f32 / ENC as f32;
            let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
            *v = (s.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        lut
    })
}

fn encode(c: f32) -> u8 {
    let lut = encode_lut();
    // Linear interpolation between the table's entries keeps the dark end smooth.
    let x = c.clamp(0.0, 1.0) * ENC as f32;
    let i = x.floor() as usize;
    if i >= ENC {
        return lut[ENC];
    }
    let f = x - i as f32;
    (lut[i] as f32 * (1.0 - f) + lut[i + 1] as f32 * f).round() as u8
}

impl Linear {
    /// A shot's layer laid over the background, the way the web engine does:
    /// the layer's colours decoded to linear light, then blended by alpha.
    pub fn over(layer: &Pixmap, bg: Rgb) -> Linear {
        let lut = decode_lut();
        let b = [lut[bg.0 as usize], lut[bg.1 as usize], lut[bg.2 as usize]];
        let px = layer
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let a = p[3] as f32 / 255.0;
                if p[3] == 0 {
                    return b;
                }
                // Back to straight alpha, then decode.
                let un = |c: u8| lut[((c as f32 * 255.0 / p[3] as f32).round().min(255.0)) as usize];
                let c = [un(p[0]), un(p[1]), un(p[2])];
                [c[0] * a + b[0] * (1.0 - a), c[1] * a + b[1] * (1.0 - a), c[2] * a + b[2] * (1.0 - a)]
            })
            .collect();
        Linear { w: layer.width(), h: layer.height(), px }
    }

    /// Cross-fades `other` in by `k` (0 shows this, 1 shows `other`).
    pub fn mix(&mut self, other: &Linear, k: f32) {
        let k = k.clamp(0.0, 1.0);
        for (a, b) in self.px.iter_mut().zip(&other.px) {
            for i in 0..3 {
                a[i] += (b[i] - a[i]) * k;
            }
        }
    }

    /// The glow round bright lines, added in linear light before the
    /// shoulder, after the web engine's: a pyramid of seven ever-halved
    /// levels (the first half the sheet's size, `logical_w` wide), a
    /// soft-knee threshold on each texel's brightest channel, summed back
    /// up with a tent filter, and the sum added at `strength / 3`.
    ///
    /// One change from the web: the first level takes
    /// the brightest pixel of its 4 × 4 sheet-px box, not their mean, so a
    /// 2 px line keeps its brightness into the glow instead of being
    /// averaged under the threshold. The pyramid is sized from the sheet,
    /// not the frame, so its radii are the same share of the frame at any
    /// size: a 390 px preview glows as the 1080 px export does. A strength
    /// of 0 touches nothing. The threshold scales a pixel's three channels
    /// by one weight, so the glow keeps the line's own hue (coral glows
    /// coral). Its big passes run on four threads, a band of rows each.
    pub fn bloom(&mut self, b: &Bloom, logical_w: u32) {
        self.bloom_threads(b, logical_w, 4);
    }

    /// `bloom` with its rows split across `threads`. Every row is worked
    /// out from the inputs alone, so any split gives the same bytes.
    pub fn bloom_threads(&mut self, b: &Bloom, logical_w: u32, threads: usize) {
        if b.strength <= 0.0 || self.px.is_empty() {
            return;
        }
        let (w, h) = (self.w as usize, self.h as usize);
        let lw = (logical_w as usize / 2).max(2);
        let lh = ((lw as f64 * h as f64 / w as f64).round() as usize).max(2);
        // Level 0: each texel the brightest pixel of a box two of its
        // texels wide (4 × 4 sheet px, the web prefilter's box), then the threshold.
        let mut mips = vec![Level { w: lw, h: lh, px: brightest_resample(&self.px, w, h, lw, lh, threads) }];
        let (t, k) = (b.threshold, b.knee);
        for c in &mut mips[0].px {
            let c3 = [c[0].min(40.0), c[1].min(40.0), c[2].min(40.0)];
            let l = c3[0].max(c3[1]).max(c3[2]);
            let rq = (l - t + k).clamp(0.0, 2.0 * k);
            let rq = rq * rq / (4.0 * k + 1e-5);
            let wgt = rq.max(l - t) / l.max(1e-5);
            *c = [c3[0] * wgt, c3[1] * wgt, c3[2] * wgt];
        }
        if mips[0].px.iter().all(|c| c[0] <= 0.0 && c[1] <= 0.0 && c[2] <= 0.0) {
            return; // Nothing above the threshold: no glow to add.
        }
        let (mut lw, mut lh) = (lw, lh);
        for _ in 1..MIPS {
            lw = (lw / 2).max(2);
            lh = (lh / 2).max(2);
            let down = mips.last().unwrap().down13(lw, lh, threads);
            mips.push(down);
        }
        // Up again: each level plus the tent-filtered level below it.
        let r = 0.5 + b.radius;
        let mut up = mips.pop().unwrap();
        while let Some(m) = mips.pop() {
            up = m.plus_tent(&up, r, threads);
        }
        let s = b.strength / 3.0; // the pyramid sums about seven levels
        up.add_to(&mut self.px, w, h, s, threads);
    }

    /// The plate look's finish and back to 8-bit sRGB: the highlight
    /// shoulder, the vignette, the fade to black. Bloom (`bloom`) runs
    /// before it when a sheet asks; the web engine's halation, chromatic
    /// aberration and grain are still left out (grain would move on its own
    /// every frame).
    pub fn finish(&self, shoulder: bool, vignette: f32, fade: f32) -> Vec<u8> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut out = vec![0u8; w * h * 3];
        let keep = 1.0 - fade.clamp(0.0, 1.0);
        // The vignette factor depends on x and y only through a length: per px.
        for y in 0..h {
            let dy = ((y as f32 + 0.5) / h as f32 - 0.5) * 0.8;
            for x in 0..w {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let v = if vignette > 0.0 {
                    let l = (dx * dx + dy * dy).sqrt();
                    let t = ((l - 0.95) / (0.25 - 0.95)).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    1.0 + (s - 1.0) * vignette
                } else {
                    1.0
                };
                let p = self.px[y * w + x];
                let at = (y * w + x) * 3;
                for i in 0..3 {
                    let mut c = p[i];
                    if shoulder {
                        c = shoulder_curve(c);
                    }
                    out[at + i] = encode(c * v * keep);
                }
            }
        }
        out
    }
}

/// Identity below 0.72, a smooth exponential roll-off above (the web
/// engine's `shoulder`). Bloom can push a bright pixel past 1; the
/// shoulder rolls it toward 1 rather than clipping it.
pub fn shoulder_curve(x: f32) -> f32 {
    const K: f32 = 0.72;
    if x < K {
        x
    } else {
        K + (1.0 - K) * (1.0 - (-(x - K) / (1.0 - K)).exp())
    }
}

// ------------------------------------------------------------------ bloom

/// The bloom pyramid's depth, as the web engine's: its smallest level is
/// 1/128 of the sheet, so the widest glow spans about a tenth of the frame.
const MIPS: usize = 7;

/// One level of the bloom pyramid: linear RGB, rows top to bottom, read
/// like a GPU texture (bilinear, its edges clamped).
struct Level {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

impl Level {
    /// The colour at (u, v), each 0 to 1 across the level.
    fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let (x0, x1, fx) = taps(u * self.w as f32 - 0.5, self.w);
        let (y0, y1, fy) = taps(v * self.h as f32 - 0.5, self.h);
        let (a, b) = (&self.px[y0 * self.w..], &self.px[y1 * self.w..]);
        let mut out = [0.0; 3];
        for (i, o) in out.iter_mut().enumerate() {
            let top = a[x0][i] + (a[x1][i] - a[x0][i]) * fx;
            let bot = b[x0][i] + (b[x1][i] - b[x0][i]) * fx;
            *o = top + (bot - top) * fy;
        }
        out
    }

    /// Halved: the web's 13-tap downsample (Jimenez 2014), which keeps a
    /// thin bright line from flickering as it moves across texels.
    fn down13(&self, w: usize, h: usize, threads: usize) -> Level {
        let (tx, ty) = (1.0 / self.w as f32, 1.0 / self.h as f32);
        let mut px = vec![[0.0f32; 3]; w * h];
        rows(&mut px, w, threads, |y, row| {
            let v = (y as f32 + 0.5) / h as f32;
            for (x, o) in row.iter_mut().enumerate() {
                let u = (x as f32 + 0.5) / w as f32;
                let s = |dx: f32, dy: f32| self.sample(u + tx * dx, v + ty * dy);
                let (a, b, c) = (s(-2.0, -2.0), s(0.0, -2.0), s(2.0, -2.0));
                let (d, e) = (s(-1.0, -1.0), s(1.0, -1.0));
                let (f, g, hh) = (s(-2.0, 0.0), s(0.0, 0.0), s(2.0, 0.0));
                let (i, j) = (s(-1.0, 1.0), s(1.0, 1.0));
                let (k, l, m) = (s(-2.0, 2.0), s(0.0, 2.0), s(2.0, 2.0));
                for n in 0..3 {
                    o[n] = (d[n] + e[n] + i[n] + j[n]) * 0.125
                        + (a[n] + b[n] + g[n] + f[n]) * 0.031_25
                        + (b[n] + c[n] + hh[n] + g[n]) * 0.031_25
                        + (f[n] + g[n] + l[n] + k[n]) * 0.031_25
                        + (g[n] + hh[n] + m[n] + l[n]) * 0.031_25;
                }
            }
        });
        Level { w, h, px }
    }

    /// This level plus `small` drawn up to its size through the web's
    /// 9-tap tent (weights 1 2 1 by 1 2 1, of 16), its taps `r` of small's
    /// texels apart. The tent of bilinear taps is the same across and then
    /// down, so it runs as two passes of three: a sixth of the reads.
    fn plus_tent(mut self, small: &Level, r: f32, threads: usize) -> Level {
        const TENT: [(f32, f32); 3] = [(-1.0, 1.0), (0.0, 2.0), (1.0, 1.0)];
        let (w, h) = (self.w, self.h);
        // Where each of this level's columns (rows) reads small, per tap.
        let at = |i: usize, n: usize, of: usize, d: f32| taps(((i as f32 + 0.5) / n as f32 + d * r / of as f32) * of as f32 - 0.5, of);
        let cols: Vec<[(usize, usize, f32); 3]> = (0..w).map(|x| TENT.map(|(d, _)| at(x, w, small.w, d))).collect();
        // Across: small's rows, this level's width.
        let mut across = vec![[0.0f32; 3]; w * small.h];
        rows(&mut across, w, threads, |yi, out| {
            let src = &small.px[yi * small.w..(yi + 1) * small.w];
            for (o, taps3) in out.iter_mut().zip(&cols) {
                for (&(x0, x1, fx), &(_, wt)) in taps3.iter().zip(&TENT) {
                    for n in 0..3 {
                        o[n] += (src[x0][n] + (src[x1][n] - src[x0][n]) * fx) * wt;
                    }
                }
            }
        });
        // Down, added to this level.
        rows(&mut self.px, w, threads, |y, row| {
            let taps3 = TENT.map(|(d, _)| at(y, h, small.h, d));
            for (x, p) in row.iter_mut().enumerate() {
                let mut acc = [0.0f32; 3];
                for (&(y0, y1, fy), &(_, wt)) in taps3.iter().zip(&TENT) {
                    let (a, b) = (across[y0 * w + x], across[y1 * w + x]);
                    for n in 0..3 {
                        acc[n] += (a[n] + (b[n] - a[n]) * fy) * wt;
                    }
                }
                for n in 0..3 {
                    p[n] += acc[n] / 16.0;
                }
            }
        });
        self
    }

    /// Adds this level, drawn up to the frame's size, times `s`.
    fn add_to(&self, px: &mut [[f32; 3]], w: usize, h: usize, s: f32, threads: usize) {
        let cols: Vec<(usize, usize, f32)> = (0..w).map(|x| taps((x as f32 + 0.5) / w as f32 * self.w as f32 - 0.5, self.w)).collect();
        rows(px, w, threads, |y, row| {
            let (y0, y1, fy) = taps((y as f32 + 0.5) / h as f32 * self.h as f32 - 0.5, self.h);
            let (a, b) = (&self.px[y0 * self.w..(y0 + 1) * self.w], &self.px[y1 * self.w..(y1 + 1) * self.w]);
            for (p, &(x0, x1, fx)) in row.iter_mut().zip(&cols) {
                for n in 0..3 {
                    let top = a[x0][n] + (a[x1][n] - a[x0][n]) * fx;
                    let bot = b[x0][n] + (b[x1][n] - b[x0][n]) * fx;
                    p[n] += (top + (bot - top) * fy) * s;
                }
            }
        });
    }
}

/// Works out `out` (rows `w` long) a row at a time with `row(y, its
/// pixels)`, the rows split into `threads` bands, one thread each. A row
/// reads only the inputs, never another row of `out`, so every split
/// gives the same bytes. Small levels stay on this thread: starting
/// threads would cost more than they save.
fn rows<T: Send>(out: &mut [T], w: usize, threads: usize, row: impl Fn(usize, &mut [T]) + Sync) {
    let h = out.len() / w.max(1);
    let threads = if out.len() < 40_000 { 1 } else { threads.clamp(1, h.max(1)) };
    if threads == 1 {
        for (y, r) in out.chunks_mut(w).enumerate() {
            row(y, r);
        }
        return;
    }
    let band = h.div_ceil(threads);
    std::thread::scope(|s| {
        for (i, chunk) in out.chunks_mut(band * w).enumerate() {
            let row = &row;
            s.spawn(move || {
                for (j, r) in chunk.chunks_mut(w).enumerate() {
                    row(i * band + j, r);
                }
            });
        }
    });
}

/// The two texels either side of a position in texels, and how far along
/// it is, the edges clamped.
fn taps(x: f32, n: usize) -> (usize, usize, f32) {
    let last = n as f32 - 1.0;
    let x = x.clamp(0.0, last);
    let x0 = x.floor();
    let i = x0 as usize;
    (i, (i + 1).min(n - 1), x - x0)
}

/// The brightest of a run of pixels, by its brightest channel (the first
/// of equals): a whole pixel, so its hue is kept.
fn brightest(ps: impl Iterator<Item = [f32; 3]>) -> [f32; 3] {
    let lum = |p: &[f32; 3]| p[0].max(p[1]).max(p[2]);
    ps.fold(None, |best: Option<[f32; 3]>, p| match best {
        Some(b) if lum(&b) >= lum(&p) => Some(b),
        _ => Some(p),
    })
    .unwrap_or([0.0; 3])
}

/// `src` (sw × sh) resampled to dw × dh, each output texel the brightest
/// pixel in a box two output texels wide round its centre (every pixel it
/// covers, the frame's edges clamped): the web prefilter's 4 × 4 sheet-px
/// box at any frame size, but its brightest pixel, not its mean, so a thin
/// line isn't averaged away. Across, then down: the brightest of a
/// rectangle is the brightest of its rows' brightest.
fn brightest_resample(src: &[[f32; 3]], sw: usize, sh: usize, dw: usize, dh: usize, threads: usize) -> Vec<[f32; 3]> {
    fn spans(sn: usize, dn: usize) -> Vec<(usize, usize)> {
        let step = sn as f64 / dn as f64;
        (0..dn)
            .map(|i| {
                let c = (i as f64 + 0.5) * step;
                let (a, b) = ((c - step).max(0.0), (c + step).min(sn as f64));
                let j0 = (a.floor() as usize).min(sn - 1);
                (j0, (b.ceil() as usize).clamp(j0 + 1, sn))
            })
            .collect()
    }
    let (sx, sy) = (spans(sw, dw), spans(sh, dh));
    let mut across = vec![[0.0f32; 3]; dw * sh];
    rows(&mut across, dw, threads, |y, out| {
        let row = &src[y * sw..(y + 1) * sw];
        for (o, &(j0, j1)) in out.iter_mut().zip(&sx) {
            *o = brightest(row[j0..j1].iter().copied());
        }
    });
    let mut out = vec![[0.0f32; 3]; dw * dh];
    rows(&mut out, dw, threads, |y, row| {
        let (j0, j1) = sy[y];
        for (x, o) in row.iter_mut().enumerate() {
            *o = brightest((j0..j1).map(|j| across[j * dw + x]));
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Rgb = Rgb(8, 9, 15);
    const BONE: Rgb = Rgb(0xee, 0xe9, 0xdf);

    fn at(c: &Canvas, x: u32, y: u32) -> [u8; 4] {
        let p = c.pix.pixel(x, y).unwrap();
        [p.red(), p.green(), p.blue(), p.alpha()]
    }

    #[test]
    fn shapes_lines_and_caps_draw_antialiased() {
        let mut c = Canvas::new(200, 100);
        c.fill_rect(10.0, 10.0, 20.0, 20.0, Rgba::of(BONE, 1.0));
        assert_eq!(at(&c, 20, 20), [0xee, 0xe9, 0xdf, 255]);
        // A round-capped line reaches past its end; a butt one doesn't.
        c.line((50.0, 50.0), (100.0, 50.0), Rgba::of(BONE, 1.0), &Pen::round(10.0));
        assert!(at(&c, 103, 50)[3] > 200, "round cap");
        let mut d = Canvas::new(200, 100);
        d.line((50.0, 50.0), (100.0, 50.0), Rgba::of(BONE, 1.0), &Pen::new(10.0));
        assert_eq!(at(&d, 103, 50)[3], 0, "butt cap");
        // Antialiased: a circle's edge has partial coverage.
        let mut e = Canvas::new(100, 100);
        e.disc(50.0, 50.0, 20.3, Rgba::of(BONE, 1.0));
        let edge: Vec<u8> = (25..35).map(|x| at(&e, x, 50)[3]).collect();
        assert!(edge.iter().any(|a| *a > 0 && *a < 255), "{edge:?}");
    }

    #[test]
    fn dashes_leave_gaps_and_alpha_fades() {
        let mut c = Canvas::new(200, 20);
        c.line((0.0, 10.0), (200.0, 10.0), Rgba::of(BONE, 1.0), &Pen::new(4.0).dashed(&[10.0, 10.0]));
        assert!(at(&c, 5, 10)[3] > 200);
        assert_eq!(at(&c, 15, 10)[3], 0);
        let mut f = Canvas::new(20, 20);
        f.save();
        f.alpha(0.5);
        f.fill_rect(0.0, 0.0, 20.0, 20.0, Rgba::of(BONE, 0.5));
        f.restore();
        assert!((at(&f, 5, 5)[3] as i32 - 64).abs() <= 1, "0.5 × 0.5");
    }

    #[test]
    fn clips_transforms_gradients_and_pictures() {
        let mut c = Canvas::new(100, 100);
        c.save();
        c.clip(&rect_path(0.0, 0.0, 50.0, 100.0).unwrap());
        c.fill_rect(0.0, 0.0, 100.0, 100.0, Rgba::of(BONE, 1.0));
        c.restore();
        assert_eq!(at(&c, 25, 50)[3], 255);
        assert_eq!(at(&c, 75, 50)[3], 0, "clipped");
        // Rotation by a quarter turn about the centre moves a mark from right to below.
        let mut r = Canvas::new(100, 100);
        r.translate(50.0, 50.0);
        r.rotate(std::f32::consts::FRAC_PI_2);
        r.fill_rect(30.0, -2.0, 10.0, 4.0, Rgba::of(BONE, 1.0));
        assert!(at(&r, 50, 85)[3] > 200, "clockwise, as Canvas2D");
        // A gradient from opaque to clear, top to bottom.
        let mut g = Canvas::new(10, 100);
        g.gradient_rect((0.0, 0.0, 10.0, 100.0), (0.0, 0.0), (0.0, 100.0), &[(0.0, Rgba::of(INK, 1.0)), (1.0, Rgba::of(INK, 0.0))]);
        assert!(at(&g, 5, 2)[3] > 240 && at(&g, 5, 97)[3] < 15);
        // A picture, cropped and scaled: its right half fills the box.
        let mut src = vec![0u8; 4 * 4 * 4];
        for (i, p) in src.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let right = i % 4 >= 2;
            p.copy_from_slice(&if right { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        }
        let img = pixmap_from_rgba(4, 4, &src).unwrap();
        let mut p = Canvas::new(40, 40);
        p.image_part(&img, (2.0, 0.0, 2.0, 4.0), (0.0, 0.0, 40.0, 40.0));
        let mid = at(&p, 20, 20);
        assert!(mid[0] > 200 && mid[2] < 40, "{mid:?}");
    }

    /// Type sits where the layout puts it, to the sub-pixel, antialiased:
    /// moving it half a pixel changes its edges, not just its place.
    #[test]
    fn glyphs_are_antialiased_at_sub_pixel_positions() {
        let mut fonts = Fonts::new();
        let draw = |fonts: &mut Fonts, x: f32| {
            let mut c = Canvas::new(80, 80);
            c.text(fonts, "l", Face::Serif, 60.0, x, 60.0, Rgba::of(BONE, 1.0));
            (0..80).map(|px| at(&c, px, 40)[3]).collect::<Vec<u8>>()
        };
        let whole = draw(&mut fonts, 20.0);
        let half = draw(&mut fonts, 20.5);
        assert_ne!(whole, half);
        assert!(half.iter().any(|a| *a > 20 && *a < 235), "partial coverage at an edge: {half:?}");
        let ink: u32 = whole.iter().map(|a| *a as u32).sum();
        let ink_half: u32 = half.iter().map(|a| *a as u32).sum();
        assert!((ink as i64 - ink_half as i64).abs() < 300, "the same amount of ink: {ink} vs {ink_half}");
    }

    #[test]
    fn layers_composite_in_linear_light_and_the_post_is_the_webs() {
        // Half-alpha bone over ink comes out brighter than an sRGB blend, as on the web.
        let mut c = Canvas::new(4, 4);
        c.fill_rect(0.0, 0.0, 4.0, 4.0, Rgba::of(BONE, 0.5));
        let lin = Linear::over(&c.pix, INK);
        let out = lin.finish(false, 0.0, 0.0);
        let srgb_blend = (0xee as f32 * 0.5 + 8.0 * 0.5) as u8;
        assert!(out[0] > srgb_blend + 30, "{} vs {srgb_blend}", out[0]);
        // Opaque ink stays ink; full fade is black; the shoulder dims bone a little.
        let bare = Linear::over(&Canvas::new(4, 4).pix, INK);
        assert_eq!(&bare.finish(false, 0.0, 0.0)[..3], &[8, 9, 15]);
        assert_eq!(&bare.finish(false, 0.0, 1.0)[..3], &[0, 0, 0]);
        let mut b = Canvas::new(4, 4);
        b.fill_rect(0.0, 0.0, 4.0, 4.0, Rgba::of(BONE, 1.0));
        let bone = Linear::over(&b.pix, INK).finish(true, 0.0, 0.0);
        assert!(bone[0] < 0xee && bone[0] > 0xe0, "{}", bone[0]);
        // The vignette darkens corners, not the centre.
        let mut big = Canvas::new(100, 160);
        big.fill_rect(0.0, 0.0, 100.0, 160.0, Rgba::of(BONE, 1.0));
        let v = Linear::over(&big.pix, INK).finish(false, 0.3, 0.0);
        let px = |x: usize, y: usize| v[(y * 100 + x) * 3];
        assert_eq!(px(50, 80), 0xee);
        // Corner: length(0.5, 0.4) = 0.64, smoothstep(0.95, 0.25, 0.64) = 0.415,
        // mix(1, 0.415, 0.3) = 0.824 in linear light; 0xee (0.855) × 0.824 → 219.
        assert!((218..=220).contains(&px(0, 0)), "corner {}", px(0, 0));
    }

    const ASH: Rgb = Rgb(0x9c, 0x97, 0x8f);
    const CORAL: Rgb = Rgb(0xf8, 0x77, 0x65);

    fn glow(strength: f32) -> Bloom {
        Bloom { strength, ..Bloom::default() }
    }

    /// A 1080 × 1920 frame (or the same frame drawn at `scale`) on ink with
    /// one short bright line, 3 px wide, standing at the centre.
    fn line_on_ink(c: Rgb, scale: f32) -> Linear {
        let (w, h) = ((1080.0 * scale) as u32, (1920.0 * scale) as u32);
        let mut cv = Canvas::scaled(w, h, scale);
        cv.fill_rect(539.0, 930.0, 3.0, 60.0, Rgba::of(c, 1.0));
        Linear::over(&cv.pix, INK)
    }

    fn rgb_at(out: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 3) as usize;
        [out[i], out[i + 1], out[i + 2]]
    }

    #[test]
    fn bloom_lights_the_pixels_near_a_bright_line_and_leaves_far_ones_at_ink() {
        let plain = line_on_ink(BONE, 1.0).finish(true, 0.0, 0.0);
        let mut lit = line_on_ink(BONE, 1.0);
        lit.bloom(&glow(1.0), 1080);
        let out = lit.finish(true, 0.0, 0.0);
        // Next to the line, brighter than ink; without bloom, ink.
        let near = rgb_at(&out, 1080, 548, 960);
        assert_eq!(rgb_at(&plain, 1080, 548, 960), [8, 9, 15]);
        assert!(near[0] > 8 + 3 && near[1] > 9 + 3 && near[2] > 15 + 3, "near {near:?}");
        // Brighter the closer it is.
        let nearer = rgb_at(&out, 1080, 543, 960);
        assert!(nearer[0] > near[0], "{nearer:?} vs {near:?}");
        // Far away, still ink.
        assert_eq!(rgb_at(&out, 1080, 0, 0), [8, 9, 15]);
        assert_eq!(rgb_at(&out, 1080, 540, 200), [8, 9, 15]);
    }

    #[test]
    fn bloom_with_nothing_above_its_threshold_changes_nothing() {
        let mut cv = Canvas::new(1080, 1920);
        cv.fill_rect(100.0, 100.0, 400.0, 300.0, Rgba::of(ASH, 1.0));
        cv.line((100.0, 900.0), (900.0, 1200.0), Rgba::of(ASH, 1.0), &Pen::round(3.0));
        let plain = Linear::over(&cv.pix, INK).finish(true, 0.3, 0.0);
        let mut lit = Linear::over(&cv.pix, INK);
        lit.bloom(&glow(2.0), 1080);
        assert!(lit.finish(true, 0.3, 0.0) == plain, "ash (0.33 linear) is under where the knee starts (0.35): no glow");
    }

    #[test]
    fn bloom_round_coral_stays_coral() {
        let mut lit = line_on_ink(CORAL, 1.0);
        lit.bloom(&glow(1.0), 1080);
        let out = lit.finish(true, 0.0, 0.0);
        let [r, g, b] = rgb_at(&out, 1080, 548, 960);
        let (r, g, b) = (r as i32 - 8, g as i32 - 9, b as i32 - 15);
        assert!(r > 6, "the glow is there: {r}");
        // Coral is red over little green and blue, in linear light about
        // 5 : 1 : 0.8; the glow keeps that, not a white or orange haze.
        assert!(g * 3 < r && b * 3 < r, "glow {r} {g} {b}");
    }

    /// The glow's size is a share of the frame: a preview drawn at half
    /// size glows as far, in the sheet's px, as the full frame.
    #[test]
    fn bloom_spreads_the_same_share_of_the_frame_at_any_size() {
        let mut full = line_on_ink(BONE, 1.0);
        full.bloom(&glow(1.0), 1080);
        let full = full.finish(true, 0.0, 0.0);
        let mut half = line_on_ink(BONE, 0.5);
        half.bloom(&glow(1.0), 1080);
        let half = half.finish(true, 0.0, 0.0);
        for dx in [8u32, 16, 30] {
            let f = rgb_at(&full, 1080, 541 + dx, 960)[0] as i32;
            let h = rgb_at(&half, 540, (541 + dx) / 2, 480)[0] as i32;
            assert!((f - h).abs() <= 3, "{dx} px out: full {f}, half {h}");
        }
    }

    /// A thin line glows too: the prefilter takes the
    /// brightest pixel of its box, so a 2 px bone line on ink, at the web's
    /// defaults (0.55, threshold 0.85), lights its neighbours visibly. The
    /// mean prefilter averaged it under the knee: +0, 4 px out.
    #[test]
    fn bloom_lights_a_thin_bone_line_at_the_web_defaults() {
        let mut cv = Canvas::new(1080, 1920);
        cv.fill_rect(540.0, 700.0, 2.0, 500.0, Rgba::of(BONE, 1.0));
        let mut lit = Linear::over(&cv.pix, INK);
        lit.bloom(&glow(0.55), 1080);
        let out = lit.finish(true, 0.3, 0.0);
        let plain = Linear::over(&cv.pix, INK).finish(true, 0.3, 0.0);
        let lift = |x: u32| rgb_at(&out, 1080, x, 950)[0] as i32 - rgb_at(&plain, 1080, x, 950)[0] as i32;
        assert!(lift(546) >= 6, "4 px out: +{}", lift(546));
        assert!(lift(552) >= 3, "10 px out: +{}", lift(552));
        // The ink field far off stays ink.
        assert_eq!(rgb_at(&out, 1080, 100, 300), rgb_at(&plain, 1080, 100, 300));
    }

    /// Split across threads by rows, bloom gives the one-thread bytes, every time.
    #[test]
    fn bloom_on_four_threads_is_the_one_thread_result() {
        let mut cv = Canvas::new(1080, 1920);
        cv.fill_rect(100.0, 200.0, 700.0, 40.0, Rgba::of(BONE, 1.0));
        cv.line((80.0, 1500.0), (1000.0, 300.0), Rgba::of(CORAL, 1.0), &Pen::round(3.0));
        cv.line((80.0, 400.0), (1000.0, 1700.0), Rgba::of(BONE, 1.0), &Pen::round(2.0));
        let base = Linear::over(&cv.pix, INK);
        let run = |threads: usize| {
            let mut l = Linear { w: base.w, h: base.h, px: base.px.clone() };
            l.bloom_threads(&glow(0.55), 1080, threads);
            l.px
        };
        let one = run(1);
        assert!(one != base.px, "bloom did something");
        assert!(run(4) == one, "four threads differ from one");
        assert!(run(4) == run(4), "four threads differ run to run");
        assert!(run(3) == one, "three threads (rows not divisible evenly) differ");
    }

    #[test]
    fn bloom_off_leaves_the_frame_alone() {
        let plain = line_on_ink(BONE, 1.0);
        let mut off = line_on_ink(BONE, 1.0);
        off.bloom(&glow(0.0), 1080);
        assert!(off.px == plain.px);
    }
}
