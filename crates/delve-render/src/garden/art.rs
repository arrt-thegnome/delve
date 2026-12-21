//! Early Growth's shapes (a leaf pair, a curled fern, a snowdrop cluster),
//! made of tapered marks, and every mark drawn as quads.
//!
//! Each shape is built from where it joins its trace (`at`), the way it
//! grows (`angle`, radians, 0 right and positive turning down) and its
//! size (1 at the 1440x900 window). Lengths below are at size 1.

use std::f32::consts::PI;

use super::place::{dot, mark};
use super::{Ink, Mark, Plan};
use crate::gpu::{Cap, Quad, Stroke};
use crate::looks::Ctx;
use crate::theme::{Palette, Rgb};

/// The point `u` along `angle` and `v` to its right, from `at`.
pub fn at_way(at: [f32; 2], angle: f32, u: f32, v: f32) -> [f32; 2] {
    let (s, c) = angle.sin_cos();
    [at[0] + u * c - v * s, at[1] + u * s + v * c]
}

/// A tapered leaf from `base` along `angle`: `len` long, `width` at its
/// widest (a third of the way), its tip curving `bend` (fraction of its
/// length, to the right of its way when positive). The blade and its rib.
pub fn leaf(base: [f32; 2], angle: f32, len: f32, width: f32, bend: f32) -> Vec<Mark> {
    blade(base, angle, len, width, bend, 0.4)
}

/// A tapered blade as `leaf`, widest `widest` of the way along (a leaf
/// near its base, a snowdrop's petal near its tip).
pub(super) fn blade(base: [f32; 2], angle: f32, len: f32, width: f32, bend: f32, widest: f32) -> Vec<Mark> {
    const N: usize = 12;
    let power = 0.5f32.ln() / widest.clamp(0.1, 0.9).ln();
    let mut points = Vec::with_capacity(N + 1);
    let mut widths = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let v = bend * len * t * t;
        points.push(at_way(base, angle, len * t, v));
        // Full at `widest`, a fine point at the tip, narrow at the stalk.
        let shape = (PI * t.powf(power)).sin().max(0.0).powf(0.85);
        widths.push((width * shape).max(0.5));
    }
    let rib_end = (N * 4) / 5;
    let rib = mark(&points[..=rib_end], &vec![0.7_f32.min(width * 0.2); rib_end + 1], Ink::Rib);
    vec![mark(&points, &widths, Ink::Leaf), rib]
}

/// A curved stem from `at` along `angle`, turning `turn` radians over its
/// `len`, `w0` wide at its foot and `w1` at its end. Its points, widths,
/// and the way it goes at the end.
pub(super) fn stem(at: [f32; 2], angle: f32, len: f32, turn: f32, w0: f32, w1: f32, steps: usize) -> (Vec<[f32; 2]>, Vec<f32>, f32) {
    let mut points = vec![at];
    let mut widths = vec![w0];
    let mut p = at;
    let mut heading = angle;
    let step = len / steps as f32;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        heading = angle + turn * t;
        p = [p[0] + step * heading.cos(), p[1] + step * heading.sin()];
        points.push(p);
        widths.push(w0 + (w1 - w0) * t);
    }
    (points, widths, heading)
}

/// A junction's copper dot, a short stem and a pair of tapered leaves with
/// a small one between them.
pub fn pair(at: [f32; 2], angle: f32, size: f32) -> Vec<Mark> {
    let k = size;
    let (points, widths, heading) = stem(at, angle, 14.0 * k, 0.12, 1.8 * k, 1.2 * k, 6);
    let tip = *points.last().unwrap_or(&at);
    let mut out = vec![dot(at, 5.0 * k, Ink::Node), mark(&points, &widths, Ink::Stem)];
    out.extend(leaf(tip, heading - 0.8, 19.0 * k, 7.5 * k, -0.12));
    out.extend(leaf(tip, heading + 0.8, 19.0 * k, 7.5 * k, 0.12));
    out.extend(leaf(tip, heading, 12.0 * k, 5.0 * k, 0.05));
    out
}

/// A fern frond from `at`: a stalk that rises along `angle` and ends in a
/// curl (turning to the right of its way for `side` 1, the left for -1),
/// with leaflets either side that shrink toward the curl.
pub fn fern(at: [f32; 2], angle: f32, size: f32, side: f32) -> Vec<Mark> {
    let k = size;
    // The stalk sweeps gently for its first `SWEEP` of `N` steps, then
    // winds into the fiddlehead: a spiral narrowing from `R0` to `R1`.
    const N: usize = 170;
    const SWEEP: usize = 110;
    let (r0, r1) = (15.0 * k, 3.0 * k);
    let step = 1.0 * k;
    let mut points = vec![at];
    let mut widths = vec![2.6 * k];
    let mut headings = vec![angle];
    let mut p = at;
    let mut heading = angle;
    for i in 1..=N {
        let s = i as f32 / N as f32;
        if i <= SWEEP {
            heading += side * 0.8 / SWEEP as f32;
        } else {
            let c = (i - SWEEP) as f32 / (N - SWEEP) as f32;
            heading += side * step / (r0 + (r1 - r0) * c);
        }
        p = [p[0] + step * heading.cos(), p[1] + step * heading.sin()];
        points.push(p);
        widths.push((2.6 - 1.9 * s) * k);
        headings.push(heading);
    }
    let mut out = vec![dot(at, 5.0 * k, Ink::Node), mark(&points, &widths, Ink::Stem)];
    // Leaflets in pairs, forward and out, largest a third of the way up
    // and smaller toward the curl; the inside of the curl keeps clear.
    let mut s = 0.08;
    while s < 0.8 {
        let i = (s * N as f32) as usize;
        let (base, heading) = (points[i], headings[i]);
        let grow = (1.0 - ((s - 0.3) / 0.55).powi(2)).max(0.0);
        let len = (4.0 + 17.0 * grow) * k;
        let width = (2.0 + 4.4 * grow) * k;
        for (lean, bend) in [(-1.0, -0.14), (1.0, 0.14)] {
            // Into the curl only the outer side has room.
            if s > 0.6 && lean * side > 0.0 {
                continue;
            }
            out.extend(leaf(base, heading + lean * 0.95, len, width, bend));
        }
        s += 0.052;
    }
    out
}

/// A small drooping cluster of snowdrops from `at`: a stem that rises
/// `rise` radians toward `angle`'s side and arches over, two hanging
/// flowers and a bud, and two narrow leaves.
pub fn snowdrop(at: [f32; 2], angle: f32, size: f32, rise: f32) -> Vec<Mark> {
    let k = size;
    // Toward `angle`'s side (left or right), rising first, then over till
    // it hangs.
    let right = angle.cos() >= 0.0;
    let turn = rise + 1.45;
    let (start, turn) = if right { (-rise, turn) } else { (PI + rise, -turn) };
    let (points, widths, heading) = stem(at, start, 62.0 * k, turn, 1.8 * k, 1.0 * k, 22);
    let mut out = vec![dot(at, 5.0 * k, Ink::Node)];
    // Two narrow leaves either side of the stem's foot.
    let lean = if right { 1.0 } else { -1.0 };
    out.extend(leaf(at, start - lean * 0.35, 40.0 * k, 4.4 * k, -lean * 0.18));
    out.extend(leaf(at, start + lean * 0.6, 30.0 * k, 3.8 * k, lean * 0.14));
    out.push(mark(&points, &widths, Ink::Stem));
    let tip = *points.last().unwrap_or(&at);
    out.extend(flower(tip, heading, 1.2 * k));
    // A second flower off the arch, hanging lower.
    let at2 = points[15];
    let (p2, w2, h2) = stem(at2, heading - lean * 0.2, 20.0 * k, lean * 0.9, 1.0 * k, 0.8 * k, 8);
    out.push(mark(&p2, &w2, Ink::Stem));
    out.extend(flower(*p2.last().unwrap_or(&at2), h2, k));
    // A bud nearer the foot.
    let at3 = points[10];
    let (p3, w3, _) = stem(at3, heading - lean * 0.6, 11.0 * k, lean * 0.7, 0.9 * k, 0.7 * k, 5);
    out.push(mark(&p3, &w3, Ink::Stem));
    out.push(dot(*p3.last().unwrap_or(&at3), 4.2 * k, Ink::Bud));
    out
}

/// One hanging snowdrop: its green cap where the stalk ends, and three
/// white petals hanging down (each with a thin edge so it shows on the
/// pale die).
fn flower(at: [f32; 2], heading: f32, k: f32) -> Vec<Mark> {
    let down = PI / 2.0;
    // The stalk's last bit bends down to the cap.
    let cap = at_way(at, (heading + down) / 2.0, 3.0 * k, 0.0);
    let mut out = vec![mark(&[at, cap], &[0.8 * k, 0.8 * k], Ink::Stem), dot(cap, 3.6 * k, Ink::Bud)];
    for (spread, len) in [(-0.36, 13.0), (0.36, 13.0), (0.0, 14.5)] {
        let petal = blade(cap, down + spread, len * k, 7.0 * k, 0.0, 0.62);
        if let Some(b) = petal.first() {
            let edge = Mark { widths: b.widths.iter().map(|w| w + 1.1 * k).collect(), ink: Ink::PetalEdge, ..b.clone() };
            out.push(edge);
            out.push(Mark { ink: Ink::Petal, ..b.clone() });
        }
    }
    // The green mark at the petals' mouth.
    out.push(dot(at_way(cap, down, 10.0 * k, 0.0), 2.4 * k, Ink::Bud));
    out
}

/// An ink's colours in the palette: where its marks start and end.
pub(super) fn ink(ink: Ink, palette: Palette) -> (Rgb, Rgb) {
    let dark = palette == Palette::Dark;
    match (ink, dark) {
        (Ink::Leaf, true) => ([52, 112, 40], [150, 208, 78]),
        (Ink::Leaf, false) => ([42, 100, 38], [96, 158, 56]),
        (Ink::PageLeaf, true) => ([66, 136, 48], [162, 220, 86]),
        (Ink::PageLeaf, false) => ([42, 100, 38], [82, 144, 46]),
        (Ink::Rib, true) => ([188, 230, 124], [188, 230, 124]),
        (Ink::Rib, false) => ([156, 204, 110], [156, 204, 110]),
        (Ink::Stem, true) => ([86, 132, 52], [118, 170, 66]),
        (Ink::Stem, false) => ([58, 104, 44], [86, 138, 56]),
        (Ink::Node, true) => ([214, 140, 72], [214, 140, 72]),
        (Ink::Node, false) => ([176, 104, 48], [176, 104, 48]),
        (Ink::Petal, _) => ([244, 246, 240], [255, 255, 252]),
        (Ink::PetalEdge, true) => ([132, 150, 132], [132, 150, 132]),
        (Ink::PetalEdge, false) => ([112, 132, 112], [112, 132, 112]),
        (Ink::Bud, true) => ([108, 176, 72], [108, 176, 72]),
        (Ink::Bud, false) => ([78, 142, 58], [78, 142, 58]),
        (Ink::CopperBlade, true) => ([116, 58, 24], [176, 98, 42]),
        (Ink::CopperBlade, false) => ([208, 146, 92], [190, 118, 62]),
        (Ink::CopperVein, true) => ([244, 176, 96], [232, 160, 84]),
        (Ink::CopperVein, false) => ([126, 64, 24], [140, 74, 30]),
        (Ink::CopperStem, true) => ([196, 112, 50], [230, 154, 80]),
        (Ink::CopperStem, false) => ([146, 80, 34], [164, 94, 42]),
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// The plan's quads, in physical px: each mark a run of round-capped
/// segments (or a dot), coloured from its start to its end.
pub fn quads(plan: &Plan, c: &Ctx) -> Vec<Quad> {
    let s = c.s;
    let mut out = Vec::new();
    for m in plan.plants.iter().flat_map(|p| &p.marks).chain(plan.shoots.iter().flat_map(|s| &s.marks)) {
        let (from, to) = ink(m.ink, c.t.palette);
        let n = m.points.len();
        if n == 1 {
            let p = m.points[0];
            out.push(Quad::circle(p[0] * s, p[1] * s, m.widths[0] * s, from, 1.0));
            continue;
        }
        for i in 0..n - 1 {
            let t = i as f32 / (n - 1).max(1) as f32;
            let (a, b) = (m.points[i], m.points[i + 1]);
            let w = ((m.widths[i] + m.widths[i + 1]) * 0.5 * s).max(0.5);
            out.push(Quad::segment([a[0] * s, a[1] * s], [b[0] * s, b[1] * s], Stroke::new(w).cap(Cap::Round), mix(from, to, t), 1.0));
        }
    }
    out
}
