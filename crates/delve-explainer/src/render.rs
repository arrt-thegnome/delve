//! One frame of a sheet at a time: the shots on screen at `t` (two during a
//! cross-fade), each drawn on its own clear layer by its pattern and the
//! kit, laid over the background in linear light, mixed, then finished
//! (shoulder, vignette, fade). A pure function of (sheet, t): the same
//! frame every time, on any machine.

use super::canvas::{Canvas, Linear};
use super::fonts::Fonts;
use super::patterns::kit::{self, Ctx};
use super::sheet::Sheet;

/// An 8-bit RGB frame, rows top to bottom.
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

impl Frame {
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        let img = image::RgbImage::from_raw(self.w, self.h, self.rgb.clone()).ok_or("a frame of the wrong size")?;
        img.save_with_format(path, image::ImageFormat::Png).map_err(|e| format!("can't write {}: {e}", path.display()))
    }
}

/// Draws frames; holds the fonts and their caches between frames.
pub struct Renderer {
    pub fonts: Fonts,
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer::new()
    }
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer { fonts: Fonts::new() }
    }

    /// The shots showing at `t`, each with how far it has faded in (0..1).
    pub fn showing(sheet: &Sheet, t: f64) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        for (i, shot) in sheet.shots.iter().enumerate() {
            let start = shot.start();
            let until = match sheet.shots.get(i + 1) {
                Some(next) => next.start() + sheet.crossfade,
                None => f64::INFINITY,
            };
            if t < start && i > 0 {
                continue;
            }
            if t >= until {
                continue;
            }
            let k = if i == 0 || sheet.crossfade <= 0.0 { 1.0 } else { ((t - start) / sheet.crossfade).clamp(0.0, 1.0) as f32 };
            out.push((i, k));
        }
        out
    }

    fn layer(&mut self, sheet: &Sheet, i: usize, t: f64, size: (u32, u32)) -> (Canvas, f32) {
        let shot = &sheet.shots[i];
        let mut c = Canvas::scaled(size.0, size.1, size.0 as f32 / sheet.width.max(1) as f32);
        let mut cx = Ctx { c: &mut c, fonts: &mut self.fonts, sheet, shot, t };
        let fade = shot.pattern.draw(&mut cx);
        kit::texts(&mut cx);
        if let Some(n) = &shot.strip {
            kit::strip(&mut cx, n);
        }
        if let Some(n) = &shot.source {
            kit::source(&mut cx, n);
        }
        (c, fade)
    }

    pub fn frame(&mut self, sheet: &Sheet, t: f64) -> Frame {
        self.frame_sized(sheet, t, sheet.width)
    }

    /// The frame at `t`, drawn `w` px wide (the sheet's shape kept): the
    /// player draws at the size it shows, so it's crisp and quicker.
    pub fn frame_sized(&mut self, sheet: &Sheet, t: f64, w: u32) -> Frame {
        let w = w.max(1);
        let h = ((w as f64 * sheet.height as f64 / sheet.width.max(1) as f64).round() as u32).max(1);
        let mut lin: Option<Linear> = None;
        let mut fade = 0.0f32;
        for (i, k) in Renderer::showing(sheet, t) {
            let (layer, f) = self.layer(sheet, i, t, (w, h));
            fade = fade.max(f);
            let l = Linear::over(&layer.pix, sheet.background);
            match lin.as_mut() {
                None => lin = Some(l),
                Some(under) => under.mix(&l, k),
            }
        }
        let mut lin = lin.unwrap_or_else(|| Linear::over(&Canvas::new(w, h).pix, sheet.background));
        lin.bloom(&sheet.post.bloom, sheet.width);
        Frame { w, h, rgb: lin.finish(sheet.post.shoulder, sheet.post.vignette, fade) }
    }
}
