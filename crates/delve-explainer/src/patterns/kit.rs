//! What every pattern shares (the web kit's `_hk.ts`): easing, one-shot
//! fades on a cue, captions that rise and fade in once, the source line on
//! its dark strip, a picture's own label strip, the top shade, and the
//! seeded random the web kit uses (`mulberry32`), so seeded shapes match.

use crate::canvas::{Canvas, Rgba};
use crate::fonts::{Face, Fonts};
use crate::sheet::{Align, Note, Place, Sheet, Shot, TextItem};

pub fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

pub mod ease {
    pub fn out_quad(t: f64) -> f64 {
        1.0 - (1.0 - t) * (1.0 - t)
    }
    pub fn in_out_quad(t: f64) -> f64 {
        if t < 0.5 {
            2.0 * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
        }
    }
    pub fn out_cubic(t: f64) -> f64 {
        1.0 - (1.0 - t).powi(3)
    }
    pub fn in_out_cubic(t: f64) -> f64 {
        if t < 0.5 {
            4.0 * t * t * t
        } else {
            1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
        }
    }
}

/// 0..1, eased in from `t0` over `d` seconds; once, never again.
pub fn fin(t: f64, t0: f64, d: f64) -> f64 {
    fin_with(t, t0, d, ease::out_cubic)
}

pub fn fin_with(t: f64, t0: f64, d: f64, f: fn(f64) -> f64) -> f64 {
    if d <= 0.0 {
        return if t >= t0 { 1.0 } else { 0.0 };
    }
    f(clamp01((t - t0) / d))
}

/// The web kit's seeded random (mulberry32): the same numbers, the same shapes.
pub struct Mulberry(u32);

impl Mulberry {
    pub fn new(seed: u32) -> Mulberry {
        Mulberry(seed)
    }
    // The web kit's name; it never ends, so it isn't an `Iterator`. (A
    // lint for public items since the kit became a crate, refactor 2a.)
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

/// What a pattern draws with: the layer, the fonts, the sheet, its shot,
/// and the time.
pub struct Ctx<'a> {
    pub c: &'a mut Canvas,
    pub fonts: &'a mut Fonts,
    pub sheet: &'a Sheet,
    pub shot: &'a Shot,
    pub t: f64,
}

impl Ctx<'_> {
    pub fn col(&self, name: &str, a: f32) -> Rgba {
        Rgba::of(self.sheet.colour(name), a)
    }
    pub fn at(&self, cue: &str) -> f64 {
        self.shot.at(cue)
    }
    pub fn dur(&self, cue: &str) -> f64 {
        self.shot.dur(cue)
    }
    pub fn w(&self) -> f32 {
        self.sheet.width as f32
    }
}

/// Words wrapped to rows no wider than `max_w`.
pub fn wrap(fonts: &mut Fonts, text: &str, face: Face, size: f32, max_w: f32) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let next = if row.is_empty() { word.to_string() } else { format!("{row} {word}") };
        if !row.is_empty() && fonts.measure(&next, face, size) > max_w {
            rows.push(std::mem::replace(&mut row, word.to_string()));
        } else {
            row = next;
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// A caption: rises `rise` px and fades in once over `fade` from `t0`.
/// Returns the y below its last row (whether shown yet or not, so the next
/// item's place never moves).
#[allow(clippy::too_many_arguments)]
pub fn caption(cx: &mut Ctx, t0: f64, item: &TextItem, y: f32) -> f32 {
    let rows = if item.wrap { wrap(cx.fonts, &item.text, item.face, item.size, cx.sheet.layout.text_width) } else { vec![item.text.clone()] };
    let bottom = y + rows.len() as f32 * item.size * item.line_height;
    let k = fin(cx.t, t0, item.fade) as f32;
    if k <= 0.0 {
        return bottom;
    }
    let c = Rgba::of(item.color, item.alpha);
    cx.c.save();
    cx.c.alpha(k);
    for (i, row) in rows.iter().enumerate() {
        let ry = y + (1.0 - k) * item.rise + i as f32 * item.size * item.line_height;
        match item.align {
            Align::Center => {
                let x = cx.w() / 2.0;
                cx.c.text_centered(cx.fonts, row, item.face, item.size, x, ry, c);
            }
            Align::Left => {
                let x = cx.sheet.layout.margin;
                cx.c.text(cx.fonts, row, item.face, item.size, x, ry, c);
            }
        }
    }
    cx.c.restore();
    bottom
}

/// The shot's captions and labels, each placed by its y or below the one before.
pub fn texts(cx: &mut Ctx) {
    let mut y = 0.0;
    for item in &cx.shot.text {
        let base = match item.place {
            Place::Y(v) => v,
            Place::Gap(g) => y + g,
        };
        let t0 = cx.shot.time(&item.at);
        y = caption(cx, t0, item, base);
    }
}

/// The small source line under a shot, on a dark strip so it reads over a picture.
pub fn source(cx: &mut Ctx, note: &Note) {
    let k = fin(cx.t, cx.shot.time(&note.at), 0.5) as f32;
    if k <= 0.0 {
        return;
    }
    let (small, foot) = (cx.sheet.layout.small, cx.sheet.layout.foot_y);
    let rows = wrap(cx.fonts, &note.text, Face::Mono, small, cx.sheet.layout.text_width);
    let w = cx.w();
    cx.c.save();
    cx.c.set_alpha(k * 0.7);
    let ink = cx.col("ink", 1.0);
    cx.c.fill_rect(0.0, foot - small - 14.0, w, rows.len() as f32 * 44.0 + 30.0, ink);
    cx.c.set_alpha(k * 0.75);
    let ash = cx.col("ash", 1.0);
    for (i, row) in rows.iter().enumerate() {
        cx.c.text_centered(cx.fonts, row, Face::Mono, small, w / 2.0, foot + i as f32 * 44.0, ash);
    }
    cx.c.restore();
}

/// A picture's own label ("diagram, not a survey") on a strip above the source line.
pub fn strip(cx: &mut Ctx, note: &Note) {
    let k = fin(cx.t, cx.shot.time(&note.at), 0.5) as f32;
    if k <= 0.0 {
        return;
    }
    let (small, foot, w) = (cx.sheet.layout.small, cx.sheet.layout.foot_y, cx.w());
    cx.c.save();
    cx.c.set_alpha(k * 0.7);
    let ink = cx.col("ink", 1.0);
    cx.c.fill_rect(0.0, foot - 98.0, w, 50.0, ink);
    cx.c.set_alpha(k);
    let bone = cx.col("bone", 0.8);
    cx.c.text_centered(cx.fonts, &note.text, Face::Mono, small, w / 2.0, foot - 62.0, bone);
    cx.c.restore();
}

/// A darkening band at the top of a picture so a caption reads over it.
#[allow(dead_code, reason = "kit: for picture shots after Consilience")]
pub fn top_shade(cx: &mut Ctx, h: f32, a: f32) {
    let w = cx.w();
    let stops = [(0.0, cx.col("ink", a)), (0.6, cx.col("ink", a * 0.6)), (1.0, cx.col("ink", 0.0))];
    cx.c.gradient_rect((0.0, 0.0, w, h), (0.0, 0.0), (0.0, h), &stops);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same numbers as the web kit's mulberry32(1912) (from node:
    /// `mulberry32(1912)()` three times).
    #[test]
    fn mulberry_matches_the_web_kit() {
        let mut r = Mulberry::new(1912);
        let got: Vec<f64> = (0..3).map(|_| r.next()).collect();
        let want = [0.618_133_346_782_997_3, 0.001_317_144_837_230_444, 0.472_938_130_376_860_5];
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 1e-12, "{got:?}");
        }
    }

    #[test]
    fn fades_happen_once_on_their_cue() {
        assert_eq!(fin(0.9, 1.0, 0.4), 0.0);
        assert_eq!(fin(1.4, 1.0, 0.4), 1.0);
        assert_eq!(fin(99.0, 1.0, 0.4), 1.0, "holds, never loops back");
        assert!(fin(1.2, 1.0, 0.4) > 0.5);
        assert_eq!(fin(1.0, 1.0, 0.0), 1.0, "a cut");
    }
}
