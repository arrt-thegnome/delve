//! Where shoots go: anchors on the traces, and what fits round them.
//!
//! Anchors are the traces' ends and corners. Each kind of shoot tries the
//! anchors in a fixed order, a few ways and sizes each, and takes the
//! first that keeps clear of everything (`fits`); what can't fit is left
//! out. Nothing depends on time or on what was drawn before, so the same
//! ground always gives the same plan.

use super::art::{fern, pair, snowdrop};
use super::copper::ginkgo;
use super::{pages, Art, Card, Ground, Ink, Kind, Mark, Plan, Shoot, CLEAR, JOIN};
use crate::plex::Rect;

/// A point on a trace a shoot may grow from, and the trace's way there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub at: [f32; 2],
    pub trace: usize,
    /// The trace's way at the point (a unit vector).
    pub tangent: [f32; 2],
    /// An end or a corner (leaf pairs grow only there); else a point
    /// along a long straight run (the fern and the snowdrops may use it).
    pub junction: bool,
}

/// Along a straight run at least this long, a point every `RUN_STEP`
/// (clear of its ends by half that).
const RUN_LONG: f32 = 90.0;
const RUN_STEP: f32 = 60.0;
/// Leaf pairs keep at least this far apart (times the size).
const PAIR_GAP: f32 = 40.0;

/// Anchors closer than this to one already found are the same junction.
pub(super) const SAME: f32 = 10.0;
/// A corner turns at least this much (radians).
const CORNER: f32 = 0.35;
/// At most this many leaf pairs (a garden, not a hedge).
const MOST_PAIRS: usize = 14;
/// At most this many ginkgo stems in the copper trial.
const MOST_FANS: usize = 6;
/// The longest step between a mark's points (so its circles meet).
pub const STEP: f32 = 2.5;

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn unit(v: [f32; 2]) -> Option<[f32; 2]> {
    let len = v[0].hypot(v[1]);
    (len > 1e-3).then(|| [v[0] / len, v[1] / len])
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Every point a shoot may grow from: each trace's ends and corners, inside
/// the bounds, one per junction, in the traces' order.
pub fn anchors(ground: &Ground) -> Vec<Anchor> {
    let mut out: Vec<Anchor> = Vec::new();
    let b = ground.bounds;
    for (trace, line) in ground.traces.iter().enumerate() {
        let n = line.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            let at = line[i];
            let into = if i > 0 { unit(sub(at, line[i - 1])) } else { None };
            let out_of = if i + 1 < n { unit(sub(line[i + 1], at)) } else { None };
            let tangent = match (into, out_of) {
                (Some(a), Some(c)) => {
                    let turn = (a[0] * c[1] - a[1] * c[0]).atan2(a[0] * c[0] + a[1] * c[1]).abs();
                    if turn < CORNER {
                        continue;
                    }
                    a
                }
                // An end: the way out of the trace there.
                (Some(a), None) => a,
                (None, Some(c)) => [-c[0], -c[1]],
                (None, None) => continue,
            };
            if !b.contains(at[0], at[1]) || out.iter().any(|o| dist(o.at, at) < SAME) {
                continue;
            }
            out.push(Anchor { at, trace, tangent, junction: true });
        }
    }
    // Then points along the long straight runs.
    for (trace, line) in ground.traces.iter().enumerate() {
        for w in line.windows(2) {
            let (a, c) = (w[0], w[1]);
            let len = dist(a, c);
            let Some(tangent) = unit(sub(c, a)) else { continue };
            if len < RUN_LONG {
                continue;
            }
            let mut along = RUN_STEP * 0.5;
            while along <= len - RUN_STEP * 0.5 {
                let at = [a[0] + tangent[0] * along, a[1] + tangent[1] * along];
                if b.contains(at[0], at[1]) && !out.iter().any(|o| dist(o.at, at) < SAME * 2.0) {
                    out.push(Anchor { at, trace, tangent, junction: false });
                }
                along += RUN_STEP;
            }
        }
    }
    out
}

/// Circles (x, y, radius) covering `marks`. Ribs and veins lie inside
/// their blades, so they add nothing.
pub fn reach(marks: &[Mark]) -> Vec<[f32; 3]> {
    marks
        .iter()
        .filter(|m| !matches!(m.ink, Ink::Rib | Ink::CopperVein))
        .flat_map(|m| m.points.iter().zip(&m.widths).map(|(p, w)| [p[0], p[1], (w * 0.5).max(0.6)]))
        .collect()
}

/// The ways a shoot may grow from `a`: off the trace each side, leaning
/// each way, and on past an end. Up first, then out from the middle.
fn ways(a: &Anchor, middle: [f32; 2]) -> Vec<f32> {
    let [tx, ty] = a.tangent;
    let mut out = Vec::new();
    for n in [[-ty, tx], [ty, -tx]] {
        let base = n[1].atan2(n[0]);
        for lean in [0.0, -0.55, 0.55] {
            out.push(base + lean);
        }
    }
    // On past the end, the trace's own way.
    out.push(ty.atan2(tx));
    let outward = |angle: f32| {
        let [mx, my] = unit(sub(a.at, middle)).unwrap_or([0.0, -1.0]);
        angle.cos() * mx + angle.sin() * my
    };
    // Up (negative y) counts most; outward breaks ties.
    out.sort_by(|x, y| {
        let score = |angle: f32| angle.sin() - 0.35 * outward(angle);
        score(*x).total_cmp(&score(*y))
    });
    out
}

/// What is already placed, and the ground's things near a shoot.
pub(super) struct Room<'a> {
    ground: &'a Ground,
    pub placed: Vec<[f32; 3]>,
}

impl Room<'_> {
    /// Whether `marks` from `anchor` keep clear of everything: inside the
    /// bounds, `CLEAR` from every block and every line (but lines within
    /// `join` of the anchor), and off every shoot already placed. On a
    /// `card`, they may touch that card within `join` too, and keep to the
    /// ground nearer it than any other card.
    pub fn fits(&self, marks: &[Mark], anchor: [f32; 2], join: f32, card: Option<usize>) -> Option<Vec<[f32; 3]>> {
        let reach = reach(marks);
        if reach.is_empty() {
            return None;
        }
        let b = self.ground.bounds;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &[x, y, r] in &reach {
            if x - r < b.x || y - r < b.y || x + r > b.right() || y + r > b.bottom() {
                return None;
            }
            x0 = x0.min(x - r);
            y0 = y0.min(y - r);
            x1 = x1.max(x + r);
            y1 = y1.max(y + r);
        }
        let area = Rect::new(x0 - CLEAR - 1.0, y0 - CLEAR - 1.0, x1 - x0 + 2.0 * CLEAR + 2.0, y1 - y0 + 2.0 * CLEAR + 2.0);
        let own = card.map(|i| self.ground.cards[i]);
        // What's drawn in a card's own boxes, and their shadows, 4 px lower,
        // count as those boxes.
        let mine = |b: &Rect| own.is_some_and(|c| c.boxes().any(|o| b.x >= o.x - 4.5 && b.y >= o.y - 4.5 && b.right() <= o.right() + 4.5 && b.bottom() <= o.bottom() + 4.5));
        let blocks: Vec<Rect> = self.ground.blocks.iter().filter(|r| (r.overlaps(&area) || area.overlaps(r)) && !mine(r)).copied().collect();
        // Only a card this near can be nearer than its own.
        let near = own.map(|c| c.boxes().fold(area, |a, b| a.union(&b)).inset(-(area.w + area.h)));
        let others: Vec<&Card> = self.ground.cards.iter().enumerate().filter(|(i, c)| Some(*i) != card && near.is_some_and(|n| c.boxes().any(|b| b.overlaps(&n)))).map(|(_, c)| c).collect();
        let lines: Vec<&[[f32; 2]; 2]> = self
            .ground
            .lines
            .iter()
            .filter(|[a, c]| {
                let r = Rect::new(a[0].min(c[0]), a[1].min(c[1]), (a[0] - c[0]).abs() + 1.0, (a[1] - c[1]).abs() + 1.0);
                r.overlaps(&area) || area.overlaps(&r)
            })
            .collect();
        let placed: Vec<[f32; 3]> = self.placed.iter().filter(|c| area.inset(-c[2]).contains(c[0], c[1])).copied().collect();
        for &[x, y, r] in &reach {
            let joined = dist([x, y], anchor) <= join;
            if blocks.iter().any(|block| to_rect([x, y], *block) < r + CLEAR) {
                return None;
            }
            if let Some(away) = own.map(|c| c.away([x, y])) {
                if !joined && away < r + CLEAR || others.iter().any(|o| o.away([x, y]) - r < away + r) {
                    return None;
                }
            }
            if !joined && lines.iter().any(|[a, c]| to_segment([x, y], *a, *c) < r + CLEAR) {
                return None;
            }
            if placed.iter().any(|o| dist([x, y], [o[0], o[1]]) < r + o[2]) {
                return None;
            }
        }
        Some(reach)
    }

    /// How open the ground round `reach` is: the mean clearance (capped)
    /// of every few circles from the nearest block, line or edge. Lines
    /// near the junction don't count.
    fn openness(&self, reach: &[[f32; 3]], anchor: [f32; 2], size: f32) -> f32 {
        const CAP: f32 = 120.0;
        let b = self.ground.bounds;
        let join = JOIN * size;
        // Only what lies within CAP of the reach can lower a clearance.
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &[x, y, r] in reach {
            x0 = x0.min(x - r);
            y0 = y0.min(y - r);
            x1 = x1.max(x + r);
            y1 = y1.max(y + r);
        }
        let area = Rect::new(x0 - CAP, y0 - CAP, x1 - x0 + 2.0 * CAP, y1 - y0 + 2.0 * CAP);
        let blocks: Vec<Rect> = self.ground.blocks.iter().filter(|r| r.overlaps(&area) || area.overlaps(r)).copied().collect();
        let lines: Vec<&[[f32; 2]; 2]> = self
            .ground
            .lines
            .iter()
            .filter(|[a, c]| {
                let r = Rect::new(a[0].min(c[0]), a[1].min(c[1]), (a[0] - c[0]).abs() + 1.0, (a[1] - c[1]).abs() + 1.0);
                r.overlaps(&area) || area.overlaps(&r)
            })
            .collect();
        let mut sum = 0.0;
        let mut n = 0.0;
        for &[x, y, r] in reach.iter().step_by(6) {
            let mut near = (x - r - b.x).min(y - r - b.y).min(b.right() - x - r).min(b.bottom() - y - r);
            for block in &blocks {
                near = near.min(to_rect([x, y], *block) - r);
            }
            if dist([x, y], anchor) > join {
                for [a, c] in &lines {
                    near = near.min(to_segment([x, y], *a, *c) - r);
                }
            }
            sum += near.clamp(0.0, CAP);
            n += 1.0;
        }
        if n > 0.0 { sum / n } else { 0.0 }
    }
}

fn to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let k = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - k * dx).hypot(p[1] - a[1] - k * dy)
}

pub(super) fn to_rect(p: [f32; 2], r: Rect) -> f32 {
    let dx = (r.x - p[0]).max(p[0] - r.right()).max(0.0);
    let dy = (r.y - p[1]).max(p[1] - r.bottom()).max(0.0);
    dx.hypot(dy)
}

/// How large the art is on this ground: 1 at the 1440x900 window's die,
/// larger on larger dies.
pub fn scale_of(bounds: Rect) -> f32 {
    (bounds.w / 980.0).min(bounds.h / 740.0).clamp(0.7, 1.7)
}

/// The plan: what fits, in a fixed order.
pub fn plan(ground: &Ground, art: Art) -> Plan {
    let all = anchors(ground);
    let mut room = Room { ground, placed: Vec::new() };
    // The pages' own plants first (the copper trial draws none).
    let plants = if art == Art::Early { pages::plants(ground, &mut room) } else { Vec::new() };
    let mut shoots = Vec::new();
    if all.is_empty() {
        return Plan { art, plants, shoots };
    }
    let k = scale_of(ground.bounds);
    let (mx, my) = ground.bounds.mid();
    let middle = [mx, my];
    // Try `make` at each anchor (in `order`), way and size; place the first
    // that fits. True when one was placed.
    let grow = |room: &mut Room, shoots: &mut Vec<Shoot>, order: &[usize], sizes: &[f32], kind: Kind, make: Make| -> Option<usize> {
        for &f in sizes {
            let size = k * f;
            for &i in order {
                let a = &all[i];
                for angle in ways(a, middle) {
                    for marks in make(a, angle, size) {
                        if let Some(reach) = room.fits(&marks, a.at, JOIN * size, None) {
                            room.placed.extend(reach);
                            shoots.push(Shoot { kind, anchor: a.at, trace: a.trace, angle, size, marks });
                            return Some(i);
                        }
                    }
                }
            }
        }
        None
    };
    let by_y: Vec<usize> = {
        let mut v: Vec<usize> = (0..all.len()).collect();
        v.sort_by(|a, b| all[*a].at[1].total_cmp(&all[*b].at[1]).then(all[*a].at[0].total_cmp(&all[*b].at[0])));
        v
    };
    match art {
        Art::Early => {
            let mut used = Vec::new();
            // The fern and the snowdrops go where the ground is most open
            // (the fern leaning up), at the largest size that fits.
            if let Some(i) = grow_open(&mut room, &mut shoots, &all, &by_y, middle, k, &[1.0, 0.85, 0.7], Kind::Fern, &|a, angle, size| {
                if angle.sin() > 0.35 {
                    return Vec::new();
                }
                vec![fern(a.at, angle, size, 1.0), fern(a.at, angle, size, -1.0)]
            }) {
                used.push(i);
            }
            if let Some(i) = grow_open(&mut room, &mut shoots, &all, &by_y, middle, k, &[1.0, 0.85, 0.7], Kind::Snowdrop, &|a, angle, size| {
                if angle.cos().abs() < 0.3 || used.iter().any(|u| dist(all[*u].at, a.at) < 60.0 * k) {
                    return Vec::new();
                }
                vec![snowdrop(a.at, angle, size, 0.85), snowdrop(a.at, angle, size, 0.3)]
            }) {
                used.push(i);
            }
            let mut pairs = 0;
            // (A card's own junctions are its page's: no sprout there.)
            for &i in by_y.iter().filter(|i| all[**i].junction && !ground.cards.iter().any(|c| c.owns(all[**i].at))) {
                if pairs >= MOST_PAIRS {
                    break;
                }
                if used.iter().any(|u| dist(all[*u].at, all[i].at) < PAIR_GAP * k) {
                    continue;
                }
                // Each junction's sprout leans and sizes a little its own
                // way, so a row of them isn't a hedge.
                let lean = 0.5 * wobble(all[i].at);
                let sizes = if wobble([all[i].at[1], all[i].at[0]]) > 0.0 { [1.0, 0.8] } else { [0.85, 0.7] };
                if grow(&mut room, &mut shoots, &[i], &sizes, Kind::Pair, &|a, angle, size| vec![pair(a.at, angle + lean, size), pair(a.at, angle, size)]).is_some() {
                    pairs += 1;
                    used.push(i);
                }
            }
        }
        Art::Copper => {
            // Larger fans first: the trial's bounds are wider than Early
            // Growth's, on the same anchors and exclusions.
            let mut fans = 0;
            for &i in &by_y {
                if fans >= MOST_FANS {
                    break;
                }
                if grow(&mut room, &mut shoots, &[i], &[2.4, 2.0, 1.6, 1.25], Kind::Ginkgo, &|a, angle, size| vec![ginkgo(a.at, angle, size, 1.0), ginkgo(a.at, angle, size, -1.0)]).is_some() {
                    fans += 1;
                }
            }
        }
    }
    Plan { art, plants, shoots }
}

/// A fixed number from -0.5 to 0.5 for the point `p`: the same point
/// always gives the same number (no time, no randomness).
pub(super) fn wobble(p: [f32; 2]) -> f32 {
    ((p[0] * 12.9898 + p[1] * 78.233).sin() * 43758.547).fract().abs() - 0.5
}

/// Draws a shoot's candidate shapes at an anchor, angle and size: one or
/// more variants, each its marks.
type Make<'a> = &'a dyn Fn(&Anchor, f32, f32) -> Vec<Vec<Mark>>;

/// The best spot found so far: its score, anchor index, angle, marks and
/// reach.
type Best = (f32, usize, f32, Vec<Mark>, Vec<[f32; 3]>);

/// Places one `kind` where it fits at the largest of `sizes`, choosing the
/// most open ground (and, for the fern, leaning up) among every anchor
/// and way; ties keep the first in `order`. The anchor's index.
#[allow(clippy::too_many_arguments)]
fn grow_open(room: &mut Room, shoots: &mut Vec<Shoot>, all: &[Anchor], order: &[usize], middle: [f32; 2], k: f32, sizes: &[f32], kind: Kind, make: Make) -> Option<usize> {
    for &f in sizes {
        let size = k * f;
        let mut best: Option<Best> = None;
        for &i in order {
            let a = &all[i];
            for angle in ways(a, middle) {
                for marks in make(a, angle, size) {
                    let Some(reach) = room.fits(&marks, a.at, JOIN * size, None) else { continue };
                    let up = if kind == Kind::Fern { -angle.sin() * 10.0 } else { 0.0 };
                    let score = room.openness(&reach, a.at, size) + up;
                    if best.as_ref().is_none_or(|b| score > b.0 + 0.01) {
                        best = Some((score, i, angle, marks, reach));
                    }
                }
            }
        }
        if let Some((_, i, angle, marks, reach)) = best {
            room.placed.extend(reach);
            shoots.push(Shoot { kind, anchor: all[i].at, trace: all[i].trace, angle, size, marks });
            return Some(i);
        }
    }
    None
}

/// A tapered line through `points` (each its own width), resampled so no
/// two points are more than `STEP` apart.
pub fn mark(points: &[[f32; 2]], widths: &[f32], ink: Ink) -> Mark {
    let mut p = Vec::with_capacity(points.len() * 2);
    let mut w = Vec::with_capacity(points.len() * 2);
    for i in 0..points.len() {
        if i > 0 {
            let (a, b) = (points[i - 1], points[i]);
            let steps = (dist(a, b) / STEP).ceil() as usize;
            for s in 1..steps {
                let t = s as f32 / steps as f32;
                p.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
                w.push(widths[i - 1] + (widths[i] - widths[i - 1]) * t);
            }
        }
        p.push(points[i]);
        w.push(widths[i]);
    }
    Mark { points: p, widths: w, ink }
}

/// A dot `width` across at `at`.
pub fn dot(at: [f32; 2], width: f32, ink: Ink) -> Mark {
    Mark { points: vec![at], widths: vec![width], ink }
}
