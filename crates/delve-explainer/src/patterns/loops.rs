//! loop: a feedback loop as a diagram. Three to five labelled nodes sit on
//! a thin bone ring (a circle or an ellipse), joined by arcs with small
//! arrowheads for the direction of travel; each label sits outside the ring
//! so it never crosses a line. A coral dot travels round the ring once per
//! pass cue (node to node, or a full lap) and stops, lighting each node it
//! reaches (bone to coral and back). Optional: a small error bar inside the
//! ring by one node that shrinks a set amount each time the dot reaches
//! that node; an overshoot, where a pass swings past its node and settles
//! back once; the labels changed on a cue (the words cross-fade, nothing
//! else moves); one node or arc in coral.
//!
//! Motion is one-shot: every move happens once, on its cue, and holds. The
//! dot never moves between passes.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use super::kit::{clamp01, ease, fin, wrap, Ctx};
use super::{cue_name, cue_ref};
use crate::canvas::{polyline, Pen, Rgba};
use crate::fonts::{Face, Fonts};
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Cue, CueAt, Rgb, Sheet};

/// How many nodes a ring takes.
pub const NODES: std::ops::RangeInclusive<usize> = 3..=5;
/// The right edge Shorts covers with its buttons, px at 1080 wide: labels
/// are kept left of it.
pub const SHORTS_RIGHT: f32 = 140.0;
/// The node mark's radius and the gap from it to its label, px.
const MARK: f32 = 11.0;
const LABEL_GAP: f32 = 22.0;
/// How long a node stays lit after the dot reaches it is `light_for`; it
/// comes up this fast.
const LIGHT_UP: f64 = 0.1;
/// The rounded loop's superellipse power (2 would be an ellipse).
const ROUNDED: f32 = 5.0;
/// How long the error bar takes to shrink one step, s.
const SHRINK_FOR: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}

impl Side {
    fn parse(s: &str) -> Option<Side> {
        Some(match s {
            "above" => Side::Above,
            "below" => Side::Below,
            "left" => Side::Left,
            "right" => Side::Right,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
struct Node {
    cue: String,
    label: String,
    side: Option<Side>,
}

/// New words for every node, cross-faded in on a cue.
#[derive(Debug, Clone)]
struct Relabel {
    cue: String,
    labels: Vec<String>,
}

/// One trip of the dot: on its cue, from where it rests to `to` (node
/// units, counted on from `from`, so a lap is `from + n`), maybe swinging
/// past by `overshoot` (node units) and back.
#[derive(Debug, Clone)]
pub struct Pass {
    pub cue: String,
    from: f64,
    to: f64,
    overshoot: f64,
    dur: f64,
    light: bool,
    /// Each node the dot reaches, in order, with how long after the cue.
    pub reaches: Vec<(usize, f64)>,
}

#[derive(Debug, Clone)]
struct ErrorBar {
    node: usize,
    label: Option<String>,
    from: f32,
    by: f32,
    width: f32,
    at: Option<(f32, f32)>,
}

#[derive(Debug, Clone)]
struct Highlight {
    node: Option<usize>,
    arc: Option<usize>,
    at: Option<CueAt>,
}

#[derive(Debug, Clone)]
pub struct Loop {
    centre: (f32, f32),
    radii: (f32, f32),
    /// 2 for an ellipse; `ROUNDED` for the rounded loop.
    power: f32,
    start_angle: f32,
    dir: f32,
    nodes: Vec<Node>,
    size: f32,
    face: Face,
    label_width: f32,
    appear: CueAt,
    appear_for: Length,
    dot: CueAt,
    dot_node: usize,
    pub passes: Vec<Pass>,
    relabels: Vec<Relabel>,
    relabel_for: Length,
    light_for: Length,
    error: Option<ErrorBar>,
    highlight: Option<Highlight>,
}

/// A box, (left, top, right, bottom) in px.
pub type Bbox = (f32, f32, f32, f32);

/// One label laid out: its rows (left x, baseline) and the box it inks.
#[derive(Debug, Clone)]
pub struct Laid {
    pub rows: Vec<(String, f32, f32)>,
    pub bbox: Bbox,
}

/// The dot's place along a pass, 0..1 of its time: a glide (eased in and
/// out, steady between) or, with an overshoot, out past the node, back a
/// little short of it, and onto it, once.
fn travel(p: &Pass, k: f64) -> f64 {
    let k = clamp01(k);
    if p.overshoot <= 0.0 {
        return p.from + (p.to - p.from) * glide(k, 0.2);
    }
    let (o, under) = (p.overshoot, p.overshoot * 0.35);
    if k < 0.55 {
        p.from + (p.to + o - p.from) * glide(k / 0.55, 0.3)
    } else if k < 0.8 {
        let u = ease::in_out_quad((k - 0.55) / 0.25);
        p.to + o - (o + under) * u
    } else {
        let u = ease::in_out_quad((k - 0.8) / 0.2);
        p.to - under + under * u
    }
}

/// 0..1 with steady speed in the middle and an even ramp up and down over
/// `a` of the time at each end.
fn glide(k: f64, a: f64) -> f64 {
    let v = 1.0 / (1.0 - a);
    if k < a {
        0.5 * v / a * k * k
    } else if k < 1.0 - a {
        v * a / 2.0 + v * (k - a)
    } else {
        1.0 - 0.5 * v / a * (1.0 - k) * (1.0 - k)
    }
}

/// Each node a pass reaches (the first time its place passes the node),
/// with how long after the cue; not the node it starts from.
fn reaches(p: &Pass, n: usize) -> Vec<(usize, f64)> {
    const SAMPLES: usize = 2000;
    let mut out = Vec::new();
    let first = p.from.floor() as i64 + 1;
    let last = (p.to + p.overshoot).floor() as i64;
    for m in first..=last {
        let m = m as f64;
        if let Some(i) = (1..=SAMPLES).find(|i| travel(p, *i as f64 / SAMPLES as f64) >= m - 1e-9) {
            out.push((m.rem_euclid(n as f64) as usize, i as f64 / SAMPLES as f64 * p.dur));
        }
    }
    out
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k.clamp(0.0, 1.0)).round() as u8;
    Rgb(l(a.0, b.0), l(a.1, b.1), l(a.2, b.2))
}

fn index(o: &Obj, key: &str, n: usize, what: &str) -> Result<usize, String> {
    let v = o.num(key, what)?;
    if v < 0.0 || v.fract() != 0.0 || v as usize >= n {
        return Err(format!("{} is {v}; it's a node's number, 0 to {} (counted from 0, in the order of nodes)", o.here(key), n - 1));
    }
    Ok(v as usize)
}

impl Loop {
    /// The labels' size, px (checked against the smallest type at load).
    pub fn type_size(&self) -> f32 {
        self.size
    }

    /// Its moves' lengths, for the check (a pass's is its cue's).
    pub fn lengths(&self) -> Vec<&Length> {
        vec![&self.appear_for, &self.relabel_for, &self.light_for]
    }

    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Loop, String> {
        o.known(&["ring", "start_angle", "direction", "nodes", "size", "face", "label_width", "appear", "appear_for", "dot", "passes", "relabel", "relabel_for", "light_for", "error", "highlight"])?;
        let (mut centre, mut radii, mut power) = ((520.0, 790.0), (300.0, 230.0), 2.0);
        if let Some(r) = o.opt_obj("ring")? {
            r.known(&["cx", "cy", "rx", "ry", "shape"])?;
            power = match r.opt_str("shape", "ellipse or rounded")?.as_deref() {
                None | Some("ellipse") => 2.0,
                Some("rounded") => ROUNDED,
                Some(other) => return Err(format!("{} is \"{other}\"; it's ellipse (a circle when rx is ry) or rounded (a loop with rounded corners)", r.here("shape"))),
            };
            centre = (r.num_or("cx", 520.0, "the ring's centre, px from the left")? as f32, r.num_or("cy", 790.0, "the ring's centre, px from the top")? as f32);
            let rx = r.plus_or("rx", 300.0, "the ring's radius across, px")? as f32;
            radii = (rx, r.plus_or("ry", rx as f64, "the ring's radius up and down, px")? as f32);
            if radii.0 < 60.0 || radii.1 < 60.0 {
                return Err(format!("{} is {} × {} px; a ring is at least 60 px each way", o.here("ring"), radii.0, radii.1));
            }
        }

        let list = o.arr("nodes", "the nodes, each { \"cue\", \"label\" } (3 to 5)")?;
        if !NODES.contains(&list.len()) {
            return Err(format!("{} has {} nodes; a loop has {} to {}", o.here("nodes"), list.len(), NODES.start(), NODES.end()));
        }
        let n = list.len();
        let mut nodes = Vec::new();
        for (i, v) in list.iter().enumerate() {
            let p = Obj::new(v, &format!("{}[{i}]", o.here("nodes")))?;
            p.known(&["cue", "label", "side"])?;
            let label = p.str("label", "the node's words")?;
            if label.trim().is_empty() {
                return Err(format!("{} is empty; every node has words", p.here("label")));
            }
            let side = match p.opt_str("side", "above, below, left or right")? {
                None => None,
                Some(s) => Some(Side::parse(&s).ok_or_else(|| format!("{} is \"{s}\"; it's above, below, left or right (or left out: outward from the ring)", p.here("side")))?),
            };
            nodes.push(Node { cue: cue_name(&p, "cue", cues, "the cue its label lands on")?, label, side });
        }

        let start_angle = match o.has("start_angle") {
            true => o.num("start_angle", "where the first node sits, degrees (0 right, 90 down)")? as f32,
            false => -90.0 - 180.0 / n as f32,
        }
        .to_radians();
        let dir = match o.opt_str("direction", "clockwise or anticlockwise")?.as_deref() {
            None | Some("clockwise") => 1.0,
            Some("anticlockwise") => -1.0,
            Some(other) => return Err(format!("{} is \"{other}\"; it's clockwise or anticlockwise", o.here("direction"))),
        };
        let face_name = o.opt_str("face", "the labels' face")?.unwrap_or_else(|| "serif".into());
        let face = Face::parse(&face_name).ok_or_else(|| format!("{} is \"{face_name}\"; the faces are {}", o.here("face"), Face::ALL.map(Face::name).join(", ")))?;

        let appear = if o.has("appear") { cue_ref(o, "appear", cues, "when the ring draws on")? } else { CueAt { cue: "start".into(), after: 0.0 } };
        let appear_for = Length::setting_or(o, "appear_for", 0.8, "how long the ring takes to draw on (0: there at once)")?;

        // The dot: where it rests first, and when it shows.
        let (mut dot, mut dot_node) = (CueAt { cue: appear.cue.clone(), after: appear.after + appear_for.secs }, 0);
        if let Some(d) = o.opt_obj("dot")? {
            d.known(&["node", "cue", "after"])?;
            if d.has("node") {
                dot_node = index(&d, "node", n, "the node the dot rests on first")?;
            }
            if d.has("cue") {
                dot = CueAt { cue: cue_name(&d, "cue", cues, "the cue the dot shows on")?, after: d.num_or("after", 0.0, "seconds after the cue (a duration)")? };
            } else if d.has("after") {
                return Err(format!("{} has an \"after\" but no \"cue\"", o.here("dot")));
            }
        }

        let mut passes: Vec<Pass> = Vec::new();
        let mut rest = dot_node as f64;
        let mut last_end: Option<(String, f64)> = None;
        if let Some(list) = o.opt_arr("passes", "the dot's trips, each { \"cue\", \"to\" }")? {
            for (i, v) in list.iter().enumerate() {
                let p = Obj::new(v, &format!("{}[{i}]", o.here("passes")))?;
                p.known(&["cue", "to", "overshoot", "light"])?;
                let cue = cue_name(&p, "cue", cues, "the cue the dot sets off on")?;
                let c = &cues[&cue];
                let dur = c.dur.ok_or_else(|| format!("{} is \"{cue}\", which needs a \"for\" (how long the trip takes)", p.here("cue")))?;
                if dur <= 0.0 {
                    return Err(format!("cue \"{cue}\" takes 0 s; a trip round the ring takes a while"));
                }
                if let Some((prev, end)) = &last_end {
                    if c.at < end - 1e-9 {
                        return Err(format!("{} starts at {} s, before the trip on \"{prev}\" has ended ({end} s): trips run one after another", p.here("cue"), c.at));
                    }
                }
                let from_node = rest.rem_euclid(n as f64).round() as usize % n;
                let to_node = if p.has("to") { index(&p, "to", n, "the node the dot stops at")? } else { from_node };
                let mut steps = (to_node + n - from_node) % n;
                if steps == 0 {
                    steps = n; // back where it started: a full lap
                }
                let overshoot = (p.plus_or("overshoot", 0.0, "degrees the dot swings past its node before it settles")? as f32 / (360.0 / n as f32)) as f64;
                if overshoot >= 0.5 {
                    return Err(format!("{} is more than half the way to the next node; an overshoot swings a little past", p.here("overshoot")));
                }
                let mut pass = Pass { cue: cue.clone(), from: rest, to: rest + steps as f64, overshoot, dur, light: p.bool_or("light", true, "whether nodes light as the dot reaches them")?, reaches: Vec::new() };
                pass.reaches = reaches(&pass, n);
                rest = pass.to;
                last_end = Some((cue, c.at + dur));
                passes.push(pass);
            }
        }

        let relabel_for = Length::setting_or(o, "relabel_for", 0.5, "how long new words take to cross-fade in")?;
        let mut relabels: Vec<Relabel> = Vec::new();
        if let Some(list) = o.opt_arr("relabel", "new words for the nodes, each { \"cue\", \"labels\": [one per node] }")? {
            for (i, v) in list.iter().enumerate() {
                let r = Obj::new(v, &format!("{}[{i}]", o.here("relabel")))?;
                r.known(&["cue", "labels"])?;
                let cue = cue_name(&r, "cue", cues, "the cue the new words fade in on")?;
                let words = r.arr("labels", "the new words, one per node")?;
                if words.len() != n {
                    return Err(format!("{} has {} labels for {n} nodes; give one per node", r.here("labels"), words.len()));
                }
                let mut labels = Vec::new();
                for (j, w) in words.iter().enumerate() {
                    match w.as_str() {
                        Some(s) if !s.trim().is_empty() => labels.push(s.to_string()),
                        _ => return Err(format!("{}[{j}] should be the node's words (text, not empty)", r.here("labels"))),
                    }
                }
                if let Some(prev) = relabels.last() {
                    let end = cues[&prev.cue].at + relabel_for.secs;
                    if cues[&cue].at < end - 1e-9 {
                        return Err(format!("{} is \"{cue}\" ({} s), before the relabel on \"{}\" has faded in ({end} s): relabels run one after another", r.here("cue"), cues[&cue].at, prev.cue));
                    }
                }
                relabels.push(Relabel { cue, labels });
            }
        }

        let error = match o.opt_obj("error")? {
            Some(e) => {
                e.known(&["node", "label", "from", "by", "width", "at"])?;
                let from = e.plus_or("from", 1.0, "how full the bar starts, 0 to 1")?;
                if from > 1.0 {
                    return Err(format!("{} is {from}; the bar starts 0 to 1 full", e.here("from")));
                }
                let at = match e.opt_arr("at", "the bar's centre, [x, y] px")? {
                    Some(_) => Some(crate::json::pair(e.req("at", "")?, &e.here("at"), "the bar's centre, [x, y] px").map(|(x, y)| (x as f32, y as f32))?),
                    None => None,
                };
                let label = e.opt_str("label", "the bar's word")?;
                if label.as_deref().is_some_and(|l| l.trim().is_empty()) {
                    return Err(format!("{} is empty; leave it out for no word", e.here("label")));
                }
                Some(ErrorBar {
                    node: index(&e, "node", n, "the node the bar sits by")?,
                    label,
                    from: from as f32,
                    by: e.plus_or("by", 0.25, "how much it shrinks each time the dot reaches its node, 0 to 1 of full")?.min(1.0) as f32,
                    width: e.plus_or("width", 180.0, "the bar's full width, px")? as f32,
                    at,
                })
            }
            None => None,
        };

        let highlight = match o.opt_obj("highlight")? {
            Some(h) => {
                h.known(&["node", "arc", "cue", "after"])?;
                let node = if h.has("node") { Some(index(&h, "node", n, "the node in coral")?) } else { None };
                let arc = if h.has("arc") { Some(index(&h, "arc", n, "the arc in coral: from this node to the next")?) } else { None };
                if node.is_none() == arc.is_none() {
                    return Err(format!("{} needs one of \"node\" or \"arc\"", o.here("highlight")));
                }
                let at = if h.has("cue") {
                    Some(CueAt { cue: cue_name(&h, "cue", cues, "the cue it turns coral on")?, after: h.num_or("after", 0.0, "seconds after the cue (a duration)")? })
                } else if h.has("after") {
                    return Err(format!("{} has an \"after\" but no \"cue\"", o.here("highlight")));
                } else {
                    None
                };
                Some(Highlight { node, arc, at })
            }
            None => None,
        };

        Ok(Loop {
            centre,
            radii,
            power,
            start_angle,
            dir,
            nodes,
            size: o.plus_or("size", 40.0, "the labels' size, px")? as f32,
            face,
            label_width: o.plus_or("label_width", 400.0,"how wide a label wraps, px")? as f32,
            appear,
            appear_for,
            dot,
            dot_node,
            passes,
            relabels,
            relabel_for,
            light_for: Length::setting_or(o, "light_for", 0.6, "how long a node stays lit after the dot reaches it")?,
            error,
            highlight,
        })
    }

    /// Every string it draws, with its face.
    pub fn strings(&self) -> Vec<(String, Face)> {
        let mut out: Vec<(String, Face)> = self.nodes.iter().map(|nd| (nd.label.clone(), self.face)).collect();
        for r in &self.relabels {
            out.extend(r.labels.iter().map(|l| (l.clone(), self.face)));
        }
        if let Some(l) = self.error.as_ref().and_then(|e| e.label.clone()) {
            out.push((l, Face::Mono));
        }
        out
    }

    /// The pass on a cue (for the `pluck-nodes` sound).
    pub fn pass_on(&self, cue: &str) -> Option<&Pass> {
        self.passes.iter().find(|p| p.cue == cue)
    }

    fn n(&self) -> usize {
        self.nodes.len()
    }

    /// The angle at a place along the ring, in node units.
    fn angle(&self, s: f64) -> f32 {
        self.start_angle + self.dir * s as f32 * TAU / self.n() as f32
    }

    /// The ring's point at angle `a`: an ellipse, or a rounded loop (a
    /// superellipse, squarer the higher `power`).
    fn point(&self, a: f32) -> (f32, f32) {
        let e = 2.0 / self.power;
        let f = |v: f32| v.signum() * v.abs().powf(e);
        (self.centre.0 + self.radii.0 * f(a.cos()), self.centre.1 + self.radii.1 * f(a.sin()))
    }

    /// `n` points round the whole ring.
    fn outline(&self, n: usize) -> Vec<(f32, f32)> {
        (0..n).map(|i| self.point(i as f32 / n as f32 * TAU)).collect()
    }

    /// The unit tangent along the direction of travel.
    fn tangent(&self, a: f32) -> (f32, f32) {
        let h = 1e-3 * self.dir;
        let (p, q) = (self.point(a - h), self.point(a + h));
        let (x, y) = (q.0 - p.0, q.1 - p.1);
        let l = (x * x + y * y).sqrt().max(1e-9);
        (x / l, y / l)
    }

    fn side(&self, k: usize) -> Side {
        if let Some(s) = self.nodes[k].side {
            return s;
        }
        let a = self.angle(k as f64);
        // The ring's outward normal there.
        let (tx, ty) = self.tangent(a);
        let p = self.point(a);
        let (mut nx, mut ny) = (ty, -tx);
        if nx * (p.0 - self.centre.0) + ny * (p.1 - self.centre.1) < 0.0 {
            (nx, ny) = (-nx, -ny);
        }
        if ny < -0.45 {
            Side::Above
        } else if ny > 0.45 {
            Side::Below
        } else if nx > 0.0 {
            Side::Right
        } else {
            Side::Left
        }
    }

    /// Node `k`'s label `text`, laid out outside the ring on its side,
    /// kept between the margin and Shorts' right edge.
    pub fn lay(&self, fonts: &mut Fonts, text: &str, k: usize, width: f32, margin: f32) -> Laid {
        let size = self.size;
        // Wrapped, then evened out: the narrowest width that still takes as
        // few rows, so a label never leaves one word on its own row.
        let mut rows = wrap(fonts, text, self.face, size, self.label_width);
        if rows.len() > 1 {
            let (mut lo_w, mut hi_w) = (self.label_width / rows.len() as f32, self.label_width);
            for _ in 0..12 {
                let mid = (lo_w + hi_w) / 2.0;
                if wrap(fonts, text, self.face, size, mid).len() <= rows.len() {
                    hi_w = mid;
                } else {
                    lo_w = mid;
                }
            }
            rows = wrap(fonts, text, self.face, size, hi_w);
        }
        let widths: Vec<f32> = rows.iter().map(|r| fonts.measure(r, self.face, size)).collect();
        let w = widths.iter().copied().fold(0.0, f32::max);
        let lh = size * 1.2;
        let m = rows.len().max(1) as f32;
        let p = self.point(self.angle(k as f64));
        let (lo, hi) = (margin, width - SHORTS_RIGHT);
        let gap = MARK + LABEL_GAP;
        let (first, centre_x, left, right) = match self.side(k) {
            Side::Above => (p.1 - gap - 0.25 * size - (m - 1.0) * lh, Some(p.0), None, None),
            Side::Below => (p.1 + gap + 0.8 * size, Some(p.0), None, None),
            Side::Right => (p.1 - (m - 1.0) * lh / 2.0 + 0.32 * size, None, Some(p.0 + gap), None),
            Side::Left => (p.1 - (m - 1.0) * lh / 2.0 + 0.32 * size, None, None, Some(p.0 - gap)),
        };
        let centre_x = centre_x.map(|c| if hi - lo > w { c.clamp(lo + w / 2.0, hi - w / 2.0) } else { c });
        // Clear of the ring over the label's whole width (or height), not
        // only at its node: above the ring's highest point under it, and so on.
        let block = m * lh;
        let ring = self.outline(360);
        let pad = 16.0;
        let first = match (self.side(k), centre_x) {
            (Side::Above, Some(c)) => {
                let top = ring.iter().filter(|q| (q.0 - c).abs() <= w / 2.0 + pad && q.1 < self.centre.1).map(|q| q.1).fold(f32::INFINITY, f32::min);
                first.min(top - pad - 0.25 * size - (m - 1.0) * lh)
            }
            (Side::Below, Some(c)) => {
                let bottom = ring.iter().filter(|q| (q.0 - c).abs() <= w / 2.0 + pad && q.1 > self.centre.1).map(|q| q.1).fold(f32::NEG_INFINITY, f32::max);
                first.max(bottom + pad + 0.8 * size)
            }
            _ => first,
        };
        let (left, right) = {
            let (y0, y1) = (first - 0.8 * size, first - 0.8 * size + block);
            let span = ring.iter().filter(|q| q.1 >= y0 - pad && q.1 <= y1 + pad);
            match (left, right) {
                (Some(l), _) => (Some(l.max(span.filter(|q| q.0 > self.centre.0).map(|q| q.0).fold(f32::NEG_INFINITY, f32::max) + pad)), None),
                (_, Some(r)) => (None, Some(r.min(span.filter(|q| q.0 < self.centre.0).map(|q| q.0).fold(f32::INFINITY, f32::min) - pad))),
                _ => (None, None),
            }
        };
        let mut out = Vec::new();
        let (mut x0, mut x1) = (f32::INFINITY, f32::NEG_INFINITY);
        for (i, (row, rw)) in rows.into_iter().zip(widths).enumerate() {
            let x = match (centre_x, left, right) {
                (Some(c), _, _) => c - rw / 2.0,
                (_, Some(l), _) => l,
                (_, _, Some(r)) => r - rw,
                _ => p.0,
            };
            x0 = x0.min(x);
            x1 = x1.max(x + rw);
            out.push((row, x, first + i as f32 * lh));
        }
        let last = first + (m - 1.0) * lh;
        Laid { rows: out, bbox: (x0, first - 0.8 * size, x1, last + 0.25 * size) }
    }

    /// The error bar's centre.
    fn bar_centre(&self) -> Option<(f32, f32)> {
        let e = self.error.as_ref()?;
        Some(e.at.unwrap_or_else(|| {
            let p = self.point(self.angle(e.node as f64));
            (p.0 + (self.centre.0 - p.0) * 0.4, p.1 + (self.centre.1 - p.1) * 0.4)
        }))
    }

    /// The box the error bar and its word take (the word is drawn from the
    /// bar's left end, in mono at `small`).
    fn bar_box(&self, fonts: &mut Fonts, small: f32) -> Option<Bbox> {
        let (e, c) = (self.error.as_ref()?, self.bar_centre()?);
        let x0 = c.0 - e.width / 2.0;
        let (top, right) = match &e.label {
            Some(l) => (c.1 - 18.0 - 0.8 * small, (x0 + fonts.measure(l, Face::Mono, small)).max(c.0 + e.width / 2.0)),
            None => (c.1 - 8.0, c.0 + e.width / 2.0),
        };
        Some((x0, top, right, c.1 + 8.0))
    }

    /// What the check finds wrong with where things land: a label off the
    /// frame, past Shorts' right edge or in the frame's bottom quarter
    /// (Shorts' captions), two labels overlapping, a label or the error
    /// bar crossing the ring. Each in words.
    pub fn layout_problems(&self, fonts: &mut Fonts, sheet: &Sheet) -> Vec<String> {
        let (w, h, margin) = (sheet.width as f32, sheet.height as f32, sheet.layout.margin);
        let mut out = Vec::new();
        let ring: Vec<(f32, f32)> = (0..720).map(|i| self.point(i as f32 / 720.0 * TAU)).collect();
        let hits_ring = |b: Bbox| ring.iter().any(|&(x, y)| x > b.0 - 6.0 && x < b.2 + 6.0 && y > b.1 - 6.0 && y < b.3 + 6.0);
        let overlap = |a: Bbox, b: Bbox| a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3;
        let mut sets: Vec<Vec<String>> = vec![self.nodes.iter().map(|nd| nd.label.clone()).collect()];
        sets.extend(self.relabels.iter().map(|r| r.labels.clone()));
        let bar = self.bar_box(fonts, sheet.layout.small);
        if bar.is_some_and(hits_ring) {
            out.push("the error bar crosses the ring (move it with error.at)".into());
        }
        for labels in &sets {
            let boxes: Vec<Laid> = labels.iter().enumerate().map(|(k, l)| self.lay(fonts, l, k, w, margin)).collect();
            for (k, laid) in boxes.iter().enumerate() {
                let b = laid.bbox;
                let name = &labels[k];
                if b.0 < margin - 0.5 || b.2 > w - SHORTS_RIGHT + 0.5 || b.1 < 0.0 {
                    out.push(format!("node {k}'s label \"{name}\" runs off the frame or past Shorts' right edge ({} px); shorten it, narrow label_width or move the ring", SHORTS_RIGHT));
                }
                if b.3 > h * 0.75 {
                    out.push(format!("node {k}'s label \"{name}\" is in the frame's bottom quarter, under Shorts' captions; move the ring up"));
                }
                if hits_ring(b) {
                    out.push(format!("node {k}'s label \"{name}\" crosses the ring; give it a side or move the ring"));
                }
                if bar.is_some_and(|bb| overlap(b, bb)) {
                    out.push(format!("node {k}'s label \"{name}\" overlaps the error bar"));
                }
                for (j, other) in boxes.iter().enumerate().skip(k + 1) {
                    if overlap(b, other.bbox) {
                        out.push(format!("node {k}'s label \"{name}\" overlaps node {j}'s \"{}\"", labels[j]));
                    }
                }
            }
        }
        out
    }

    /// Where the dot is at `t`, in node units.
    fn dot_at(&self, cx: &Ctx) -> f64 {
        let mut s = self.dot_node as f64;
        for p in &self.passes {
            let at = cx.at(&p.cue);
            if cx.t < at {
                break;
            }
            s = travel(p, (cx.t - at) / p.dur);
        }
        s
    }

    /// How lit node `k` is at `t`, 0..1: up as the dot reaches it, then back.
    fn lit(&self, cx: &Ctx, k: usize) -> f32 {
        let mut l = 0.0f64;
        for p in self.passes.iter().filter(|p| p.light) {
            let at = cx.at(&p.cue);
            for (node, off) in &p.reaches {
                if *node != k {
                    continue;
                }
                let dt = cx.t - (at + off);
                if dt < 0.0 {
                    continue;
                }
                let v = if dt < LIGHT_UP { dt / LIGHT_UP } else { 1.0 - ease::out_quad(clamp01((dt - LIGHT_UP) / self.light_for.secs.max(1e-6))) };
                l = l.max(v);
            }
        }
        l as f32
    }

    /// The error bar's fill, 0..1 of full.
    fn bar_fill(&self, cx: &Ctx, e: &ErrorBar) -> f32 {
        let mut shrunk = 0.0f32;
        for p in &self.passes {
            if let Some((_, off)) = p.reaches.iter().find(|(node, _)| *node == e.node) {
                shrunk += e.by * fin(cx.t, cx.at(&p.cue) + off, SHRINK_FOR) as f32;
            }
        }
        (e.from - shrunk).max(0.0)
    }

    /// The words node `k` shows at `t`: (old, new, how far new has faded in).
    fn words(&self, cx: &Ctx, k: usize) -> (&str, Option<(&str, f32)>) {
        let mut cur = self.nodes[k].label.as_str();
        for r in &self.relabels {
            let f = fin(cx.t, cx.at(&r.cue), self.relabel_for.secs) as f32;
            if f <= 0.0 {
                break;
            }
            if f < 1.0 {
                return (cur, Some((r.labels[k].as_str(), f)));
            }
            cur = r.labels[k].as_str();
        }
        (cur, None)
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let n = self.n();
        let (w, margin) = (cx.w(), cx.sheet.layout.margin);
        let bone_rgb = cx.sheet.colour("bone");
        let coral_rgb = cx.sheet.colour("coral");
        let coral_on = match &self.highlight {
            Some(h) => match &h.at {
                Some(at) => fin(t, cx.shot.time(at), 0.5) as f32,
                None => 1.0,
            },
            None => 0.0,
        };

        // The ring, drawn on round from the first node.
        let q = if self.appear_for.secs <= 0.0 {
            if t >= cx.shot.time(&self.appear) { 1.0 } else { 0.0 }
        } else {
            ease::in_out_quad(clamp01((t - cx.shot.time(&self.appear)) / self.appear_for.secs))
        };
        let drawn = q * n as f64;
        let line = Pen::round(3.0);
        for k in 0..n {
            if drawn <= k as f64 {
                break;
            }
            let (a0, a1) = (self.angle(k as f64), self.angle(k as f64 + 1.0));
            // Leave a gap round each node's mark.
            let r0 = self.local_r(a0);
            let r1 = self.local_r(a1);
            let g0 = self.dir * (MARK + 12.0) / r0;
            let g1 = self.dir * (MARK + 12.0) / r1;
            let (b0, b1) = (a0 + g0, a1 - g1);
            let upto = (drawn - k as f64).min(1.0) as f32;
            let end = a0 + (a1 - a0) * upto;
            let stop = if self.dir > 0.0 { end.min(b1) } else { end.max(b1) };
            if (stop - b0) * self.dir <= 0.0 {
                continue;
            }
            let hot = self.highlight.as_ref().is_some_and(|h| h.arc == Some(k));
            let col = Rgba::of(mix(bone_rgb, coral_rgb, if hot { coral_on } else { 0.0 }), if hot { 0.55 + 0.4 * coral_on } else { 0.55 });
            let steps = ((stop - b0).abs() * self.radii.0.max(self.radii.1) / 4.0).ceil().max(4.0) as usize;
            let pts: Vec<(f32, f32)> = (0..=steps).map(|i| self.point(b0 + (stop - b0) * i as f32 / steps as f32)).collect();
            if let Some(path) = polyline(&pts, false) {
                cx.c.stroke(&path, col, &line);
            }
            // The arrowhead at the arc's middle, once the pen has passed it.
            if upto >= 0.5 {
                let am = self.angle(k as f64 + 0.5);
                let (px, py) = self.point(am);
                let (tx, ty) = self.tangent(am);
                let (nx, ny) = (-ty, tx);
                let tip = (px + tx * 7.0, py + ty * 7.0);
                let back = (tip.0 - tx * 15.0, tip.1 - ty * 15.0);
                if let Some(path) = polyline(&[(back.0 + nx * 9.0, back.1 + ny * 9.0), tip, (back.0 - nx * 9.0, back.1 - ny * 9.0)], false) {
                    cx.c.stroke(&path, col, &line);
                }
            }
        }

        // The error bar, inside the ring by its node; it shows with that node's label.
        if let (Some(e), Some(c)) = (&self.error, self.bar_centre()) {
            let k = fin(t, cx.at(&self.nodes[e.node].cue), 0.45) as f32;
            if k > 0.0 {
                cx.c.save();
                cx.c.alpha(k);
                let x0 = c.0 - e.width / 2.0;
                let track = cx.col("bone", 0.35);
                cx.c.stroke_rect(x0, c.1 - 6.0, e.width, 12.0, track, &Pen::new(1.5));
                let fill = self.bar_fill(cx, e);
                if fill > 0.0 {
                    let col = cx.col("bone", 0.85);
                    cx.c.fill_rect(x0, c.1 - 6.0, e.width * fill, 12.0, col);
                }
                if let Some(l) = &e.label {
                    let small = cx.sheet.layout.small;
                    let ash = cx.col("ash", 1.0);
                    cx.c.text(cx.fonts, l, Face::Mono, small, x0, c.1 - 18.0, ash);
                }
                cx.c.restore();
            }
        }

        // The nodes: a mark (with the ring) and its label (on its cue).
        for k in 0..n {
            let hot = self.highlight.as_ref().is_some_and(|h| h.node == Some(k)) as u8 as f32 * coral_on;
            let lit = self.lit(cx, k).max(hot);
            let mark_a = if q <= 0.0 { 0.0 } else { clamp01((drawn - k as f64 + 0.3) / 0.3) as f32 };
            let p = self.point(self.angle(k as f64));
            if mark_a > 0.0 {
                cx.c.save();
                cx.c.alpha(mark_a);
                let ink = cx.col("ink", 1.0);
                let fill = if lit > 0.0 { Rgba::of(coral_rgb, lit) } else { ink };
                cx.c.disc(p.0, p.1, MARK, ink);
                cx.c.disc(p.0, p.1, MARK, fill);
                if let Some(path) = crate::canvas::circle(p.0, p.1, MARK) {
                    cx.c.stroke(&path, Rgba::of(mix(bone_rgb, coral_rgb, lit), 0.9), &Pen::new(2.5));
                }
                cx.c.restore();
            }
            let la = fin(t, cx.at(&self.nodes[k].cue), 0.45) as f32;
            if la <= 0.0 {
                continue;
            }
            let rise = (1.0 - la) * 12.0;
            let col = mix(bone_rgb, coral_rgb, lit);
            let (old, new) = self.words(cx, k);
            let draw_words =|cx: &mut Ctx, text: &str, a: f32| {
                let laid = self.lay(cx.fonts, text, k, w, margin);
                cx.c.save();
                cx.c.alpha(la * a);
                for (row, x, y) in &laid.rows {
                    cx.c.text(cx.fonts, row, self.face, self.size, *x, y + rise, Rgba::of(col, 1.0));
                }
                cx.c.restore();
            };
            match new {
                None => draw_words(cx, old, 1.0),
                Some((nw, f)) => {
                    draw_words(cx, old, 1.0 - f);
                    draw_words(cx, nw, f);
                }
            }
        }

        // The dot: coral, at rest unless a pass is under way.
        let da = fin(t, cx.shot.time(&self.dot), 0.4) as f32;
        if da > 0.0 {
            let (x, y) = self.point(self.angle(self.dot_at(cx)));
            cx.c.save();
            cx.c.alpha(da);
            let halo = cx.col("coral", 0.18);
            cx.c.disc(x, y, 26.0, halo);
            let coral = cx.col("coral", 1.0);
            cx.c.disc(x, y, 15.0, coral);
            cx.c.restore();
        }
    }

    /// px along the ring per radian of angle, at `a`.
    fn local_r(&self, a: f32) -> f32 {
        let h = 1e-3;
        let (p, q) = (self.point(a - h), self.point(a + h));
        (((q.0 - p.0).powi(2) + (q.1 - p.1).powi(2)).sqrt() / (2.0 * h)).max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(from: f64, to: f64, overshoot: f64) -> Pass {
        let mut p = Pass { cue: "go".into(), from, to, overshoot, dur: 2.0, light: true, reaches: Vec::new() };
        p.reaches = reaches(&p, 4);
        p
    }

    #[test]
    fn a_pass_starts_and_stops_where_it_says_and_holds() {
        let p = pass(0.0, 4.0, 0.0);
        assert_eq!(travel(&p, 0.0), 0.0);
        assert!((travel(&p, 1.0) - 4.0).abs() < 1e-9);
        assert!((travel(&p, 7.0) - 4.0).abs() < 1e-9, "after the cue it holds");
        // Steady in the middle: forward all the way.
        let mut last = -1.0;
        for i in 0..=100 {
            let s = travel(&p, i as f64 / 100.0);
            assert!(s >= last - 1e-12);
            last = s;
        }
        // A lap reaches every node once, the start node last.
        let nodes: Vec<usize> = p.reaches.iter().map(|r| r.0).collect();
        assert_eq!(nodes, [1, 2, 3, 0]);
        assert!(p.reaches.windows(2).all(|w| w[0].1 < w[1].1));
    }

    #[test]
    fn an_overshoot_swings_past_once_and_settles() {
        let p = pass(0.0, 1.0, 0.25);
        let path: Vec<f64> = (0..=200).map(|i| travel(&p, i as f64 / 200.0)).collect();
        let peak = path.iter().copied().fold(f64::MIN, f64::max);
        assert!((peak - 1.25).abs() < 0.01, "past by the overshoot: {peak}");
        let low_after = path[120..].iter().copied().fold(f64::MAX, f64::min);
        assert!(low_after < 1.0 && low_after > 0.85, "back a little short, once: {low_after}");
        assert!((path[200] - 1.0).abs() < 1e-9, "settles on the node");
        // Direction changes exactly twice (out, back, on): one damped swing.
        let mut turns = 0;
        let mut sign = 0.0f64;
        for w in path.windows(2) {
            let d = w[1] - w[0];
            if d.abs() > 1e-9 {
                if sign != 0.0 && d.signum() != sign {
                    turns += 1;
                }
                sign = d.signum();
            }
        }
        assert_eq!(turns, 2);
        assert_eq!(p.reaches.iter().map(|r| r.0).collect::<Vec<_>>(), [1], "the node lights once");
    }
}
