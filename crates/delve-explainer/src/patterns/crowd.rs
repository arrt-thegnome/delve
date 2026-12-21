//! crowd: a few big cores against a field of small ones. The top group is
//! N large squares (outlined in thin bone) with a short row of sums under
//! them; on its cue a coral mark steps through the sums one at a time, one
//! step per beat, and stops (each sum it leaves can show its answer). The
//! bottom group is a field of M small dots at rest; on one cue every dot
//! lights at once, a single coral flash that settles back to bone. Both
//! groups carry a label ("CPU · 20 cores", "GPU · 6,144 cores").
//!
//! Motion is one-shot: the mark steps once per beat and stops; the field
//! flashes once and holds. Nothing moves between cues.

mod parse;

use std::ops::RangeInclusive;

use tiny_skia::PathBuilder;

use super::kit::{clamp01, ease, fin, Ctx};
use super::loops::{Bbox, SHORTS_RIGHT};
use crate::canvas::{Pen, Rgba};
use crate::fonts::{Face, Fonts};
use crate::lengths::Length;
use crate::sheet::{CueAt, Rgb, Sheet, Shot};

pub use parse::answer;

/// How many cores the top group takes, dots the field takes, sums the row takes.
pub const CORES: RangeInclusive<usize> = 1..=64;
pub const DOTS: RangeInclusive<usize> = 1..=20_000;
pub const SUMS: RangeInclusive<usize> = 1..=8;
/// The labels' and sums' face.
const FACE: Face = Face::MonoMedium;
/// px from a group's label to its squares or dots.
const LABEL_GAP: f32 = 28.0;
/// The mark's box round a sum, px either side, and the room between boxes.
const MARK_PAD: f32 = 12.0;
const SUM_GAP: f32 = 18.0;
/// How long the mark takes to step to the next sum, and an answer to fade
/// in, s (at most half a beat).
const MOVE: f64 = 0.15;
const ANSWER_FOR: f64 = 0.2;
/// How fast the field comes up to coral, s; it then settles over `flash_for`.
const FLASH_UP: f64 = 0.05;
/// The resting dots' alpha (bone over ink, well over 3:1).
const REST: f32 = 0.55;

#[derive(Debug, Clone)]
struct Cpu {
    count: usize,
    cols: usize,
    x: Option<f32>,
    y: f32,
    size: f32,
    gap: f32,
    label: String,
    label_size: f32,
    appear: CueAt,
    appear_for: Length,
}

#[derive(Debug, Clone)]
struct Sum {
    text: String,
    /// "=7", when the sheet asks for answers.
    answer: Option<String>,
}

#[derive(Debug, Clone)]
struct Gpu {
    cols: usize,
    count: usize,
    x: Option<f32>,
    y: f32,
    pitch: f32,
    dot: f32,
    label: String,
    label_size: f32,
    appear: CueAt,
    appear_for: Length,
}

#[derive(Debug, Clone)]
pub struct Crowd {
    cpu: Cpu,
    sums: Vec<Sum>,
    sums_y: Option<f32>,
    sums_size: f32,
    /// The mark leaves after the last sum's beat (else it rests there).
    leave: bool,
    gpu: Gpu,
    step_every: Length,
    flash_for: Length,
}

/// One string laid out: left x, baseline, and the box it inks.
#[derive(Debug, Clone)]
pub struct Placed {
    pub text: String,
    pub face: Face,
    pub size: f32,
    pub x: f32,
    pub y: f32,
    pub bbox: Bbox,
}

/// Where everything goes, in the sheet's px.
#[derive(Debug, Clone)]
pub struct Laid {
    pub cpu_label: Placed,
    /// Each square's top-left corner.
    pub squares: Vec<(f32, f32)>,
    /// Each sum's words (left x) and the mark's box round it.
    pub sums: Vec<(f32, Bbox)>,
    pub sums_y: f32,
    pub gpu_label: Placed,
    /// Each dot's centre.
    pub dots: Vec<(f32, f32)>,
    pub cpu_box: Bbox,
    pub gpu_box: Bbox,
}

fn union(a: Bbox, b: Bbox) -> Bbox {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

impl Crowd {
    /// The sizes its settings set, as (setting, px), checked against the
    /// smallest type at load.
    pub fn type_sizes(&self) -> Vec<(&'static str, f32)> {
        vec![("cpu.label_size", self.cpu.label_size), ("sums.size", self.sums_size), ("gpu.label_size", self.gpu.label_size)]
    }

    /// Its moves' lengths, for the check.
    pub fn lengths(&self) -> Vec<&Length> {
        vec![&self.cpu.appear_for, &self.gpu.appear_for, &self.step_every, &self.flash_for]
    }

    pub fn cores(&self) -> usize {
        self.cpu.count
    }

    pub fn dots(&self) -> usize {
        self.gpu.count
    }

    /// Every string it draws, with its face.
    pub fn strings(&self) -> Vec<(String, Face)> {
        let mut out = vec![(self.cpu.label.clone(), FACE), (self.gpu.label.clone(), FACE)];
        for s in &self.sums {
            out.push((s.text.clone(), FACE));
            if let Some(a) = &s.answer {
                out.push((format!("{}{a}", s.text), FACE));
            }
        }
        out
    }

    fn place(fonts: &mut Fonts, text: &str, size: f32, centre: f32, top: f32) -> Placed {
        let w = fonts.measure(text, FACE, size);
        let (x, y) = (centre - w / 2.0, top + 0.8 * size);
        Placed { text: text.into(), face: FACE, size, x, y, bbox: (x, top, x + w, y + 0.25 * size) }
    }

    /// Where everything goes on `sheet`'s frame.
    pub fn lay(&self, fonts: &mut Fonts, sheet: &Sheet) -> Laid {
        let mid = (sheet.layout.margin + sheet.width as f32 - SHORTS_RIGHT) / 2.0;
        let c = &self.cpu;
        let cx = c.x.unwrap_or(mid);
        let cpu_label = Crowd::place(fonts, &c.label, c.label_size, cx, c.y);
        let top = c.y + c.label_size + LABEL_GAP;
        let rows = c.count.div_ceil(c.cols);
        let mut squares = Vec::new();
        for r in 0..rows {
            let in_row = (c.count - r * c.cols).min(c.cols);
            let w = in_row as f32 * c.size + (in_row as f32 - 1.0) * c.gap;
            for k in 0..in_row {
                squares.push((cx - w / 2.0 + k as f32 * (c.size + c.gap), top + r as f32 * (c.size + c.gap)));
            }
        }
        let bottom = top + rows as f32 * c.size + (rows as f32 - 1.0) * c.gap;
        let size = self.sums_size;
        let sums_y = self.sums_y.unwrap_or(bottom + MARK_PAD + 24.0 + 0.8 * size);
        let slot = self.sums.iter().map(|s| fonts.measure(&format!("{}{}", s.text, s.answer.as_deref().unwrap_or("")), FACE, size)).fold(0.0, f32::max);
        let boxw = slot + 2.0 * MARK_PAD;
        let roww = self.sums.len() as f32 * boxw + (self.sums.len() as f32 - 1.0) * SUM_GAP;
        let sums: Vec<(f32, Bbox)> = (0..self.sums.len())
            .map(|k| {
                let left = cx - roww / 2.0 + k as f32 * (boxw + SUM_GAP);
                let full = fonts.measure(&format!("{}{}", self.sums[k].text, self.sums[k].answer.as_deref().unwrap_or("")), FACE, size);
                (left + MARK_PAD + (slot - full) / 2.0, (left, sums_y - 0.8 * size - MARK_PAD, left + boxw, sums_y + 0.25 * size + MARK_PAD))
            })
            .collect();
        let mut cpu_box = cpu_label.bbox;
        for &(x, y) in &squares {
            cpu_box = union(cpu_box, (x, y, x + c.size, y + c.size));
        }
        for &(_, b) in &sums {
            cpu_box = union(cpu_box, b);
        }

        let g = &self.gpu;
        let gx = g.x.unwrap_or(mid);
        let gpu_label = Crowd::place(fonts, &g.label, g.label_size, gx, g.y);
        let (fw, ftop) = (g.cols as f32 * g.pitch, g.y + g.label_size + LABEL_GAP);
        let dots: Vec<(f32, f32)> = (0..g.count).map(|i| (gx - fw / 2.0 + ((i % g.cols) as f32 + 0.5) * g.pitch, ftop + ((i / g.cols) as f32 + 0.5) * g.pitch)).collect();
        let fh = g.count.div_ceil(g.cols) as f32 * g.pitch;
        let gpu_box = union(gpu_label.bbox, (gx - fw / 2.0, ftop, gx + fw / 2.0, ftop + fh));
        Laid { cpu_label, squares, sums, sums_y, gpu_label, dots, cpu_box, gpu_box }
    }

    /// What `delve explainer check` names: a label or group off the frame,
    /// past Shorts' right edge or in the frame's bottom quarter (Shorts'
    /// captions), and the two groups overlapping. Each in words.
    pub fn layout_problems(&self, fonts: &mut Fonts, sheet: &Sheet) -> Vec<String> {
        let (w, h) = (sheet.width as f32, sheet.height as f32);
        let l = self.lay(fonts, sheet);
        let parts = [
            (format!("the CPU label \"{}\"", self.cpu.label), l.cpu_label.bbox),
            ("the CPU group (squares and sums)".to_string(), l.cpu_box),
            (format!("the GPU label \"{}\"", self.gpu.label), l.gpu_label.bbox),
            ("the GPU field".to_string(), l.gpu_box),
        ];
        let mut out = Vec::new();
        for (name, b) in &parts {
            if b.0 < 0.0 || b.1 < 0.0 || b.2 > w || b.3 > h {
                out.push(format!("{name} runs off the frame; move it or make it smaller"));
            }
            if b.2 > w - SHORTS_RIGHT + 0.5 {
                out.push(format!("{name} runs past Shorts' right edge ({SHORTS_RIGHT} px); move it left or make it smaller"));
            }
            if b.3 > h * 0.75 {
                out.push(format!("{name} is in the frame's bottom quarter, under Shorts' captions; move it up"));
            }
        }
        let (a, b) = (l.cpu_box, l.gpu_box);
        if a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3 {
            out.push("the CPU and GPU groups overlap; move one (cpu.y, gpu.y)".into());
        }
        out
    }

    /// Where the mark is at `t`: (sum, in sum units while it steps; alpha).
    fn mark(&self, shot: &Shot, t: f64) -> Option<(f32, f32)> {
        let dt = t - shot.at("steps");
        if dt < 0.0 {
            return None;
        }
        let n = self.sums.len();
        let mv = MOVE.min(self.step_every.secs / 2.0);
        let k = ((dt / self.step_every.secs).floor() as usize).min(n);
        if k == n {
            // Past the last sum's beat: it rests there, or leaves.
            let gone = if self.leave { fin(t, shot.at("steps") + n as f64 * self.step_every.secs, mv) as f32 } else { 0.0 };
            return (gone < 1.0).then_some(((n - 1) as f32, 1.0 - gone));
        }
        let into = clamp01((dt - k as f64 * self.step_every.secs) / mv);
        if k == 0 {
            return Some((0.0, ease::out_cubic(into) as f32));
        }
        Some(((k - 1) as f32 + ease::in_out_cubic(into) as f32, 1.0))
    }

    /// The sum the mark sits on at `t`, once it has arrived (None before the
    /// steps, while it moves, and after it leaves).
    pub fn marked(&self, shot: &Shot, t: f64) -> Option<usize> {
        self.mark(shot, t).filter(|&(p, a)| a >= 1.0 && p.fract() == 0.0).map(|(p, _)| p as usize)
    }

    /// How far sum `k`'s answer has faded in: once the mark has left it.
    fn answered(&self, shot: &Shot, t: f64, k: usize) -> f32 {
        let last = k + 1 == self.sums.len();
        if last && !self.leave {
            return 0.0;
        }
        let left = shot.at("steps") + (k + 1) as f64 * self.step_every.secs;
        fin(t, left, ANSWER_FOR.min(self.step_every.secs / 2.0)) as f32
    }

    /// How lit the field is, 0..1: up to coral on the flash, then back.
    pub fn flash(&self, shot: &Shot, t: f64) -> f32 {
        let dt = t - shot.at("flash");
        if dt < 0.0 {
            return 0.0;
        }
        let up = FLASH_UP.min(self.flash_for.secs / 2.0);
        let k = if dt < up { dt / up } else { 1.0 - ease::out_quad(clamp01((dt - up) / (self.flash_for.secs - up))) };
        k as f32
    }

    /// Every dot's colour at `t` (one for the whole field: they light together).
    pub fn dot_colour(&self, sheet: &Sheet, shot: &Shot, t: f64) -> Rgba {
        let k = self.flash(shot, t);
        Rgba::of(mix(sheet.colour("bone"), sheet.colour("coral"), k), REST + (1.0 - REST) * k)
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let l = self.lay(cx.fonts, cx.sheet);
        let bone = |cx: &Ctx, a: f32| cx.col("bone", a);

        let a = fin(t, cx.shot.time(&self.cpu.appear), self.cpu.appear_for.secs) as f32;
        if a > 0.0 {
            cx.c.save();
            cx.c.alpha(a);
            let p = &l.cpu_label;
            let col = bone(cx, 0.9);
            cx.c.text(cx.fonts, &p.text, p.face, p.size, p.x, p.y, col);
            let (line, s) = (bone(cx, 0.75), self.cpu.size);
            for &(x, y) in &l.squares {
                cx.c.stroke_rect(x, y, s, s, line, &Pen::new(2.0));
            }
            for (k, (x, _)) in l.sums.iter().enumerate() {
                let sum = &self.sums[k];
                let col = bone(cx, 0.9);
                let w = cx.c.text(cx.fonts, &sum.text, FACE, self.sums_size, *x, l.sums_y, col);
                let f = self.answered(cx.shot, t, k);
                if let (Some(ans), true) = (&sum.answer, f > 0.0) {
                    let col = bone(cx, 0.9 * f);
                    cx.c.text(cx.fonts, ans, FACE, self.sums_size, x + w, l.sums_y, col);
                }
            }
            if let Some((pos, ma)) = self.mark(cx.shot, t) {
                let (k, f) = (pos.floor() as usize, pos.fract());
                let b0 = l.sums[k].1;
                let b1 = l.sums[(k + 1).min(l.sums.len() - 1)].1;
                let x = b0.0 + (b1.0 - b0.0) * f;
                let coral = cx.col("coral", ma);
                cx.c.stroke_rect(x, b0.1, b0.2 - b0.0, b0.3 - b0.1, coral, &Pen::new(3.0));
            }
            cx.c.restore();
        }

        let a = fin(t, cx.shot.time(&self.gpu.appear), self.gpu.appear_for.secs) as f32;
        if a > 0.0 {
            cx.c.save();
            cx.c.alpha(a);
            let p = &l.gpu_label;
            let col = bone(cx, 0.9);
            cx.c.text(cx.fonts, &p.text, p.face, p.size, p.x, p.y, col);
            // Every dot in one path, filled once: they share one colour.
            let r = self.gpu.dot / 2.0;
            let mut pb = PathBuilder::new();
            for &(x, y) in &l.dots {
                pb.push_circle(x, y, r);
            }
            if let Some(path) = pb.finish() {
                let col = self.dot_colour(cx.sheet, cx.shot, t);
                cx.c.fill(&path, col);
            }
            cx.c.restore();
        }
    }
}
