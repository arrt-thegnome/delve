//! The three stages of a page's growth, as marks: a seedling, a leafy
//! shoot, and roots (or root hairs where there's no room for roots).
//!
//! Each grows from a point on its card (`at`), whose edge faces `out`
//! (radians, 0 right and positive turning down). Lengths are at size 1,
//! the same in every window: the cards they stand on don't grow either.

use std::f32::consts::{FRAC_PI_2, PI};

use super::art::{at_way, blade, stem};
use super::place::{dot, mark};
use super::{Ink, Mark};

const UP: f32 = -FRAC_PI_2;
/// How far root hairs lift the foot of what grows on them.
const LIFT: f32 = 6.0;

/// The turn from `from` to `to`, the short way round.
fn turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(2.0 * PI) - PI
}

/// A stem off the edge at `at`, leaning `lean`. Off an upright edge or bus
/// it runs out `run` first, then turns up, so its leaves clear what it
/// left. On `hairs` it starts above the edge, at a copper node (copper only
/// on roots: a page with no source shows none). Its marks, the points of
/// its upright part and its last heading.
fn stalk(at: [f32; 2], out: f32, (lean, run): (f32, f32), len: f32, k: f32, hairs: bool) -> (Vec<Mark>, Vec<[f32; 2]>, f32) {
    let foot = if hairs { at_way(at, out, LIFT * k, 0.0) } else { at };
    let node = if hairs { dot(foot, 3.4 * k, Ink::Node) } else { dot(foot, 2.8 * k, Ink::Stem) };
    let mut marks = vec![node];
    let (mut from, mut start) = (foot, out + lean);
    if out.cos().abs() > 0.5 {
        let (points, widths, heading) = stem(foot, out, (run + 6.0) * k, turn(out, UP) * 0.8, 2.0 * k, 1.9 * k, 10);
        from = points[points.len() - 1];
        start = heading;
        marks.push(mark(&points, &widths, Ink::Stem));
    }
    let (points, widths, heading) = stem(from, start, len * k, turn(start, UP + lean * 0.4), 1.9 * k, 1.3 * k, 10);
    marks.push(mark(&points, &widths, Ink::Stem));
    (marks, points, heading)
}

fn page_leaf(base: [f32; 2], angle: f32, len: f32, width: f32, bend: f32, widest: f32) -> Vec<Mark> {
    let mut marks = blade(base, angle, len, width, bend, widest);
    marks[0].ink = Ink::PageLeaf;
    marks
}

/// A short stem with two small rounded seed leaves.
pub fn seedling(at: [f32; 2], out: f32, lean: (f32, f32), k: f32, hairs: bool) -> Vec<Mark> {
    let (mut marks, points, heading) = stalk(at, out, lean, 8.0, k, hairs);
    let tip = points[points.len() - 1];
    for side in [-1.0, 1.0] {
        marks.extend(page_leaf(tip, heading + side * 0.95, 8.0 * k, 4.8 * k, side * 0.1, 0.58));
    }
    marks
}

/// A taller shoot with two tiers of tapered leaves and a bud at its tip.
pub fn leaves(at: [f32; 2], out: f32, lean: (f32, f32), k: f32, hairs: bool) -> Vec<Mark> {
    let (mut marks, points, heading) = stalk(at, out, lean, 21.0, k, hairs);
    let tip = points[points.len() - 1];
    let low = points[(points.len() - 1) / 2];
    for side in [-1.0, 1.0] {
        marks.extend(page_leaf(low, heading + side * 1.0, 16.0 * k, 6.4 * k, side * -0.16, 0.42));
        marks.extend(page_leaf(tip, heading + side * 0.62, 12.5 * k, 5.4 * k, side * 0.1, 0.42));
    }
    marks
}

/// Four root hairs gripping the edge at `at`, under a lifted foot. Their
/// ends stay within `JOIN` of `at`, so under a larger plant they lift with
/// it but spread no wider: wider ones never fit, and took its size away.
pub fn hairs(at: [f32; 2], out: f32, k: f32) -> Vec<Mark> {
    let foot = at_way(at, out, LIFT * k, 0.0);
    let spread = k.min(1.0);
    [-8.4, -3.2, 3.6, 8.2]
        .into_iter()
        .map(|v: f32| {
            let knee = at_way(at, out, LIFT * 0.72 * k, v * 0.62 * spread);
            mark(&[foot, knee, at_way(at, out, 0.6, v * spread)], &[1.7 * k, 1.5 * k, 1.0], Ink::CopperStem)
        })
        .collect()
}

/// Branching roots down from the bottom edge at `at`: five main roots that
/// clear the edge, then spread, each with finer ones off it. `side` -1
/// mirrors them, so a row of cards isn't a row of copies.
pub fn roots(at: [f32; 2], k: f32, side: f32) -> Vec<Mark> {
    let mut out = vec![dot(at, 4.6, Ink::Node)];
    for (i, (angle, len)) in [(-1.22, 66.0), (-0.78, 56.0), (-0.16, 44.0), (0.5, 50.0), (1.08, 64.0)].into_iter().enumerate() {
        let path = root(at, 0.0, angle, len * k, i as f32 * 2.1);
        // Finer roots, one side then the other, shorter toward the tip.
        for (n, t) in [0.34, 0.5, 0.66, 0.82].into_iter().enumerate() {
            let (p, heading) = path[(t * (path.len() - 1) as f32) as usize];
            let off = if (n + i) % 2 == 0 { 0.7 } else { -0.7 };
            let fine = root(p, 1.0, (heading + off).clamp(-1.4, 1.4), len * k * (0.42 - 0.25 * t), n as f32);
            out.push(taper(&fine, 1.1, 0.8));
        }
        out.push(taper(&path, 2.0, 0.9));
    }
    for m in &mut out {
        for p in &mut m.points {
            p[0] = at[0] + (p[0] - at[0]) * side;
        }
    }
    out
}

/// One root from `at`: `angle` off straight down (positive is right),
/// reached over its first stretch unless `set` is 1, wandering a little.
/// Each point with its heading.
fn root(at: [f32; 2], set: f32, angle: f32, len: f32, phase: f32) -> Vec<([f32; 2], f32)> {
    const STEP: f32 = 2.0;
    let mut p = at;
    let mut out = vec![(p, angle * set)];
    for i in 1..=(len / STEP).ceil() as usize {
        let along = i as f32 * STEP;
        // The first few px go nearly straight down, off the card's edge.
        let bent = set.max(((along - 7.0) / 9.0).clamp(0.12, 1.0));
        let heading = angle * bent + 0.2 * bent * (along * 0.23 + phase).sin();
        p = [p[0] + STEP * heading.sin(), p[1] + STEP * heading.cos().max(0.05)];
        out.push((p, heading));
    }
    out
}

fn taper(path: &[([f32; 2], f32)], from: f32, to: f32) -> Mark {
    let points: Vec<_> = path.iter().map(|(p, _)| *p).collect();
    let last = (points.len() - 1).max(1) as f32;
    let widths: Vec<f32> = (0..points.len()).map(|i| from + (to - from) * i as f32 / last).collect();
    mark(&points, &widths, Ink::CopperStem)
}
