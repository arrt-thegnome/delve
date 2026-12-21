//! A chart's line: axes with labelled ticks, the sheet's points drawn left
//! to right by a pen moving at an even pace across x, and one optional
//! bend marked in coral once the pen has passed it.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use super::super::kit::{fin, wrap, Ctx};
use super::super::{cue_name, need};
use super::{Anchor, Label, Plot};
use crate::canvas::{circle, polyline, Pen};
use crate::fonts::{Face, Fonts};
use crate::json::{pair, Obj};
use crate::lengths::Length;
use crate::sheet::{Assets, Cue, CueAt, Shot};

/// How many points a line takes, ticks an axis takes.
pub const POINTS: RangeInclusive<usize> = 2..=2000;
pub const TICKS: RangeInclusive<usize> = 2..=12;
/// A tick's length outside the axis, and the room from it to its label, px.
const TICK: f32 = 12.0;
const TICK_GAP: f32 = 16.0;
/// The bend's mark: a filled dot and a thin ring round it, px; its label's
/// room from the mark; how long both take to fade in, s.
const DOT: f32 = 8.0;
const RING: f32 = 15.0;
const BEND_GAP: f32 = 24.0;
const BEND_FOR: f64 = 0.3;

#[derive(Debug, Clone)]
pub struct Axis {
    min: f64,
    max: f64,
    log: bool,
    ticks: Vec<(f64, String)>,
    title: Option<String>,
}

/// Where the bend's label sits from its mark.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Above,
    Below,
    Left,
    Right,
    AboveLeft,
    AboveRight,
    BelowLeft,
    BelowRight,
}

const SIDES: [(&str, Side); 8] = [
    ("above", Side::Above),
    ("below", Side::Below),
    ("left", Side::Left),
    ("right", Side::Right),
    ("above-left", Side::AboveLeft),
    ("above-right", Side::AboveRight),
    ("below-left", Side::BelowLeft),
    ("below-right", Side::BelowRight),
];

#[derive(Debug, Clone)]
struct Bend {
    x: f64,
    label: String,
    at: CueAt,
    side: Side,
    width: f32,
}

#[derive(Debug, Clone)]
pub struct Line {
    x: Axis,
    y: Axis,
    points: Vec<(f64, f64)>,
    draw: CueAt,
    draw_for: f64,
    /// `draw.for`, when the settings give one; else the draw takes its
    /// cue's `for`, which is the cue's length and not a second one.
    draw_length: Option<Length>,
    bend: Option<Bend>,
}

impl Axis {
    fn parse(o: &Obj, key: &str, can_log: bool) -> Result<Axis, String> {
        let a = o.obj(key, "an axis: { \"min\", \"max\", \"ticks\" }")?;
        a.known(&["min", "max", "log", "ticks", "title"])?;
        let (min, max) = (a.num("min", "the axis' low end")?, a.num("max", "the axis' high end")?);
        if max <= min {
            return Err(format!("{} is {max}, not above {} ({min})", a.here("max"), a.here("min")));
        }
        let log = a.bool_or("log", false, "a log scale")?;
        if log && !can_log {
            return Err(format!("{} is true; only the y axis takes a log scale", a.here("log")));
        }
        if log && min <= 0.0 {
            return Err(format!("{} is {min}; a log scale starts above 0", a.here("min")));
        }
        let items = a.arr("ticks", "ticks, each { \"at\", \"label\" }")?;
        if !TICKS.contains(&items.len()) {
            return Err(format!("{} has {} ticks; an axis has {} to {}", a.here("ticks"), items.len(), TICKS.start(), TICKS.end()));
        }
        let mut ticks = Vec::new();
        for (i, v) in items.iter().enumerate() {
            let t = Obj::new(v, &format!("{}[{i}]", a.here("ticks")))?;
            t.known(&["at", "label"])?;
            let at = t.num("at", "where on the axis")?;
            if at < min || at > max {
                return Err(format!("{} is {at}, outside the axis ({min} to {max})", t.here("at")));
            }
            let label = t.str("label", "the tick's words")?;
            if label.trim().is_empty() {
                return Err(format!("{} is empty; a tick says its value in words", t.here("label")));
            }
            ticks.push((at, label));
        }
        let title = a.opt_str("title", "the axis' title")?.filter(|t| !t.trim().is_empty());
        Ok(Axis { min, max, log, ticks, title })
    }

    /// Where `v` sits along the axis, 0 at `min` to 1 at `max`.
    fn frac(&self, v: f64) -> f64 {
        if self.log {
            (v.log10() - self.min.log10()) / (self.max.log10() - self.min.log10())
        } else {
            (v - self.min) / (self.max - self.min)
        }
    }

    fn holds(&self, v: f64) -> bool {
        v >= self.min && v <= self.max
    }
}

/// The points, from the sheet or a `.json` asset holding the same list.
fn read_points(o: &Obj, assets: &mut Assets) -> Result<Vec<(f64, f64)>, String> {
    let here = o.here("points");
    let asset;
    let items = match o.req("points", "the line's points, [[x, y], …], or an asset holding them")? {
        serde_json::Value::String(name) => {
            asset = assets.json(name)?;
            asset.as_array().ok_or_else(|| format!("{here}: the asset \"{name}\" should hold a list of [x, y] points"))?
        }
        _ => o.arr("points", "[x, y] points")?,
    };
    if !POINTS.contains(&items.len()) {
        return Err(format!("{here} has {} points; a line has {} to {}", items.len(), POINTS.start(), POINTS.end()));
    }
    items.iter().enumerate().map(|(i, v)| pair(v, &format!("{here}[{i}]"), "x, y")).collect()
}

impl Line {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Line, String> {
        let x = Axis::parse(o, "x", false)?;
        let y = Axis::parse(o, "y", true)?;
        let points = read_points(o, assets)?;
        let here = o.here("points");
        for (i, &(px, py)) in points.iter().enumerate() {
            if i > 0 && px <= points[i - 1].0 {
                return Err(format!("{here}[{i}] has x {px}, not above {here}[{}]'s {}; x rises strictly from point to point", i - 1, points[i - 1].0));
            }
            if y.log && py <= 0.0 {
                return Err(format!("{here}[{i}] has y {py}; on a log scale every value is above 0"));
            }
            if !x.holds(px) || !y.holds(py) {
                return Err(format!("{here}[{i}] is [{px}, {py}], outside the axes (x {} to {}, y {} to {})", x.min, x.max, y.min, y.max));
            }
        }
        let (draw, draw_for, draw_length) = match o.opt_obj("draw")? {
            None => {
                need(cues, "draw", true, "the line drawing itself")?;
                (CueAt { cue: "draw".into(), after: 0.0 }, cues["draw"].dur.unwrap_or(0.0), None)
            }
            Some(d) => {
                d.known(&["cue", "after", "for", "why"])?;
                // No cue: the `draw` cue, as the bend takes `bend`.
                let cue = if d.has("cue") {
                    cue_name(&d, "cue", cues, "the cue the line draws on")?
                } else {
                    need(cues, "draw", false, "the line drawing itself")?;
                    "draw".to_string()
                };
                let after = d.num_or("after", 0.0, "seconds after the cue (a duration)")?;
                let own = Length::on(&d, "how long the draw takes, s")?;
                let dur = match (&own, cues[&cue].dur) {
                    (Some(l), _) => l.secs,
                    (None, Some(f)) => f,
                    (None, None) => return Err(format!("{} needs a \"for\" (how long the draw takes), or its cue one", o.here("draw"))),
                };
                (CueAt { cue, after }, dur, own)
            }
        };
        if draw_for <= 0.0 {
            return Err(format!("{} is 0 s; the line's draw takes a while (above 0)", o.here("draw.for")));
        }
        let mut line = Line { x, y, points, draw, draw_for, draw_length, bend: None };
        if let Some(b) = o.opt_obj("bend")? {
            b.known(&["x", "label", "cue", "after", "side", "width"])?;
            let bx = b.num("x", "where on the line, by its x")?;
            let (first, last) = (line.points[0].0, line.points[line.points.len() - 1].0);
            if bx < first || bx > last {
                return Err(format!("{} is {bx}, off the line (its x runs {first} to {last})", b.here("x")));
            }
            let label = b.str("label", "the bend's words")?;
            if label.trim().is_empty() {
                return Err(format!("{} is empty; the bend says what happened there", b.here("label")));
            }
            let at = if b.has("cue") {
                CueAt { cue: cue_name(&b, "cue", cues, "the cue the bend shows on")?, after: b.num_or("after", 0.0, "seconds after the cue (a duration)")? }
            } else {
                need(cues, "bend", false, "the bend's mark and label")?;
                CueAt { cue: "bend".into(), after: b.num_or("after", 0.0, "seconds after the cue (a duration)")? }
            };
            let side_name = b.opt_str("side", "where its label sits")?.unwrap_or_else(|| "above".into());
            let side = SIDES.iter().find(|(n, _)| *n == side_name).map(|s| s.1).ok_or_else(|| format!("{} is \"{side_name}\"; a side is {}", b.here("side"), SIDES.map(|s| s.0).join(", ")))?;
            // The mark waits for the pen: never before it reaches the bend.
            let shows = cues[&at.cue].at + at.after;
            let reaches = cues[&line.draw.cue].at + line.draw.after + line.draw_for * line.reach(bx);
            if shows < reaches - 1e-6 {
                return Err(format!("{} shows at {shows:.2} s, before the pen reaches x {bx} at {reaches:.2} s; cue it at or after the pen", o.here("bend")));
            }
            line.bend = Some(Bend { x: bx, label, at, side, width: b.plus_or("width", 400.0, "how wide its label wraps, px")?.max(1.0) as f32 });
        }
        Ok(line)
    }

    /// Its moves' lengths, for the check.
    pub fn lengths(&self) -> Vec<&Length> {
        self.draw_length.iter().collect()
    }

    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// How far across the line's x span `x` is, 0..1 (the pen's pace is even in x).
    fn reach(&self, x: f64) -> f64 {
        let (first, last) = (self.points[0].0, self.points[self.points.len() - 1].0);
        ((x - first) / (last - first)).clamp(0.0, 1.0)
    }

    /// A data point on screen: linear x; log or linear y.
    pub fn map(&self, plot: Plot, x: f64, y: f64) -> (f32, f32) {
        (plot.0 + self.x.frac(x) as f32 * plot.2, plot.1 + plot.3 - self.y.frac(y) as f32 * plot.3)
    }

    /// How far the pen has gone at `t`, 0..1 (0 before the draw).
    pub fn pen(&self, shot: &Shot, t: f64) -> f64 {
        ((t - shot.time(&self.draw)) / self.draw_for).clamp(0.0, 1.0)
    }

    /// The line drawn at `t`: every point the pen has passed, mapped, and
    /// the pen's own place on the segment it's on. Once done, exactly the
    /// points.
    pub fn vertices(&self, plot: Plot, shot: &Shot, t: f64) -> Vec<(f32, f32)> {
        let screen: Vec<(f32, f32)> = self.points.iter().map(|&(x, y)| self.map(plot, x, y)).collect();
        let p = self.pen(shot, t);
        if p >= 1.0 {
            return screen;
        }
        if p <= 0.0 {
            return Vec::new();
        }
        let (x0, x1) = (screen[0].0, screen[screen.len() - 1].0);
        let pen = x0 + p as f32 * (x1 - x0);
        let mut out = Vec::new();
        for (i, &s) in screen.iter().enumerate() {
            if s.0 <= pen {
                out.push(s);
                continue;
            }
            if i > 0 {
                let a = screen[i - 1];
                let k = (pen - a.0) / (s.0 - a.0);
                if k > 0.0 {
                    out.push((pen, a.1 + (s.1 - a.1) * k));
                }
            }
            break;
        }
        out
    }

    /// The bend's mark on screen: on the line at its x (the line's own y
    /// there, between two points if it falls between).
    pub fn bend_mark(&self, plot: Plot) -> Option<(f32, f32)> {
        let b = self.bend.as_ref()?;
        let i = self.points.iter().rposition(|p| p.0 <= b.x)?;
        let a = self.map(plot, self.points[i].0, self.points[i].1);
        let Some(&(nx, ny)) = self.points.get(i + 1) else { return Some(a) };
        let n = self.map(plot, nx, ny);
        let k = ((b.x - self.points[i].0) / (nx - self.points[i].0)) as f32;
        Some((a.0 + (n.0 - a.0) * k, a.1 + (n.1 - a.1) * k))
    }

    /// When the bend shows.
    pub fn bend_time(&self, shot: &Shot) -> Option<f64> {
        self.bend.as_ref().map(|b| shot.time(&b.at))
    }

    pub fn strings(&self) -> Vec<String> {
        let mut out: Vec<String> = self.x.ticks.iter().chain(&self.y.ticks).map(|t| t.1.clone()).collect();
        out.extend(self.x.title.iter().chain(&self.y.title).cloned());
        out.extend(self.bend.iter().map(|b| b.label.clone()));
        out
    }

    /// The ticks' labels, the titles and the bend's label, laid out.
    pub fn labels(&self, fonts: &mut Fonts, plot: Plot, size: f32, face: Face) -> Vec<Label> {
        let (x, y, w, h) = plot;
        let bottom = y + h;
        let mut out = Vec::new();
        let x_top = bottom + TICK + TICK_GAP;
        for (at, words) in &self.x.ticks {
            let sx = x + self.x.frac(*at) as f32 * w;
            out.push(Label::one(fonts, format!("the x tick label \"{words}\""), words, face, size, sx, x_top, Anchor::Centre));
        }
        for (at, words) in &self.y.ticks {
            let sy = bottom - self.y.frac(*at) as f32 * h;
            out.push(Label::one(fonts, format!("the y tick label \"{words}\""), words, face, size, x - TICK - TICK_GAP, sy - super::ROW * size / 2.0, Anchor::Right));
        }
        if let Some(t) = &self.y.title {
            out.push(Label::one(fonts, format!("the y title \"{t}\""), t, face, size, x - TICK, y - TICK_GAP - 8.0 - super::ROW * size, Anchor::Left));
        }
        if let Some(t) = &self.x.title {
            out.push(Label::one(fonts, format!("the x title \"{t}\""), t, face, size, x + w / 2.0, x_top + super::ROW * size + TICK_GAP, Anchor::Centre));
        }
        if let (Some(b), Some((mx, my))) = (&self.bend, self.bend_mark(plot)) {
            let rows: Vec<(String, f32)> = wrap(fonts, &b.label, face, size, b.width).into_iter().map(|r| (r.clone(), fonts.measure(&r, face, size))).collect();
            let (bw, bh) = Label::block_size(&rows, size);
            let g = BEND_GAP;
            let (left, top) = match b.side {
                Side::Above => (mx - bw / 2.0, my - g - bh),
                Side::Below => (mx - bw / 2.0, my + g),
                Side::Left => (mx - g - bw, my - bh / 2.0),
                Side::Right => (mx + g, my - bh / 2.0),
                Side::AboveLeft => (mx - g - bw, my - g - bh),
                Side::AboveRight => (mx + g, my - g - bh),
                Side::BelowLeft => (mx - g - bw, my + g),
                Side::BelowRight => (mx + g, my + g),
            };
            out.push(Label::block(format!("the bend label \"{}\"", b.label), &b.label, size, rows, left, top));
        }
        out
    }

    pub fn draw(&self, cx: &mut Ctx, plot: Plot, a: f32, size: f32, face: Face) {
        let (x, y, w, h) = plot;
        let bottom = y + h;
        let labels = self.labels(cx.fonts, plot, size, face);
        let (bend_label, axis_labels) = match self.bend {
            Some(_) => labels.split_last().map(|(b, rest)| (Some(b), rest)).unwrap_or((None, &[][..])),
            None => (None, &labels[..]),
        };
        if a > 0.0 {
            let (ash, pen) = (cx.col("ash", a), Pen::new(2.0));
            cx.c.line((x, y), (x, bottom), ash, &pen);
            cx.c.line((x, bottom), (x + w, bottom), ash, &pen);
            for (at, _) in &self.x.ticks {
                let sx = x + self.x.frac(*at) as f32 * w;
                cx.c.line((sx, bottom), (sx, bottom + TICK), ash, &pen);
            }
            for (at, _) in &self.y.ticks {
                let sy = bottom - self.y.frac(*at) as f32 * h;
                cx.c.line((x - TICK, sy), (x, sy), ash, &pen);
            }
            let titles = self.x.title.iter().count() + self.y.title.iter().count();
            let (ticks, titles) = axis_labels.split_at(axis_labels.len() - titles);
            for l in ticks {
                l.draw(cx, face, "ash", a);
            }
            for l in titles {
                l.draw(cx, face, "bone", 0.85 * a);
            }
        }
        let v = self.vertices(plot, cx.shot, cx.t);
        if let Some(path) = polyline(&v, false).filter(|_| v.len() >= 2) {
            let bone = cx.col("bone", 0.95);
            cx.c.stroke(&path, bone, &Pen::round(3.0));
        }
        let (Some(label), Some(at), Some((mx, my))) = (bend_label, self.bend_time(cx.shot), self.bend_mark(plot)) else { return };
        let k = fin(cx.t, at, BEND_FOR) as f32;
        if k <= 0.0 {
            return;
        }
        let coral = cx.col("coral", k);
        cx.c.disc(mx, my, DOT, coral);
        if let Some(ring) = circle(mx, my, RING) {
            cx.c.stroke(&ring, coral, &Pen::new(2.0));
        }
        label.draw(cx, face, "coral", k);
    }
}
