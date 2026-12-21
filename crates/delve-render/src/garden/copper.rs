//! The Copper Herbarium trial: ginkgo fans with fine radiating veins on a
//! copper stem that leaves the trace (shot harness only; see the scene's
//! `copper_trial`).

use std::f32::consts::PI;

use super::art::at_way;
use super::place::{dot, mark};
use super::{Ink, Mark};

/// A copper stem from `at` along `angle`, curving to the right of its way
/// for `side` 1 (the left for -1), with three ginkgo fans along it.
pub fn ginkgo(at: [f32; 2], angle: f32, size: f32, side: f32) -> Vec<Mark> {
    let k = size;
    const N: usize = 30;
    let len = 46.0 * k;
    let step = len / N as f32;
    let mut points = vec![at];
    let mut widths = vec![2.0 * k];
    let mut headings = vec![angle];
    let mut p = at;
    for i in 1..=N {
        let s = i as f32 / N as f32;
        let heading = angle + side * 0.5 * s;
        p = [p[0] + step * heading.cos(), p[1] + step * heading.sin()];
        points.push(p);
        widths.push((2.0 - 0.9 * s) * k);
        headings.push(heading);
    }
    let mut out = vec![dot(at, 5.5 * k, Ink::CopperStem), mark(&points, &widths, Ink::CopperStem)];
    // Three fans: one off each side partway, and the largest at the tip.
    for (s, lean, r) in [(0.45, -1.0, 15.0), (0.72, 1.0, 18.0), (1.0, 0.0, 22.0)] {
        let i = ((s * N as f32) as usize).min(N);
        let heading = headings[i] + side * lean * 0.75;
        let (base, petiole) = (points[i], 6.0 * k);
        let centre = at_way(base, heading, petiole, 0.0);
        out.push(mark(&[base, centre], &[1.1 * k, 0.9 * k], Ink::CopperStem));
        out.extend(fan(centre, heading, r * k, k));
    }
    out
}

/// The fan's edge at `t` across it (0 to 1): notched in the middle, a
/// little wavy, as a ginkgo leaf's.
fn edge(t: f32, radius: f32) -> f32 {
    let notch = 1.0 - 0.2 * (-((t - 0.5) / 0.07).powi(2)).exp();
    let wave = 1.0 + 0.035 * (t * PI * 7.0).sin();
    radius * notch * wave
}

/// One fan from `centre`, opening along `heading`: its ground in radiating
/// strokes, fine veins over it, and its rim.
fn fan(centre: [f32; 2], heading: f32, radius: f32, k: f32) -> Vec<Mark> {
    const SPREAD: f32 = 1.0;
    let mut out = Vec::new();
    let at = |t: f32, r: f32| {
        let a = heading - SPREAD + 2.0 * SPREAD * t;
        [centre[0] + r * a.cos(), centre[1] + r * a.sin()]
    };
    // The ground: strokes from the centre, wide enough to meet at the rim.
    let ground = 16;
    for i in 0..=ground {
        let t = i as f32 / ground as f32;
        let r = edge(t, radius);
        let w = (2.0 * SPREAD * r / ground as f32 * 1.25).max(1.2 * k);
        out.push(mark(&[centre, at(t, r * 0.5), at(t, r - w * 0.5)], &[0.8 * k, w * 0.7, w], Ink::CopperBlade));
    }
    // Fine veins, forking once on the way out.
    let veins = 22;
    for i in 0..veins {
        let t = (i as f32 + 0.5) / veins as f32;
        let r = edge(t, radius) * 0.94;
        let mid = (t - 0.5) * 0.55 + 0.5;
        out.push(mark(&[centre, at(mid, r * 0.35), at(t, r)], &[0.5 * k, 0.45 * k, 0.4 * k], Ink::CopperVein));
    }
    // The rim.
    let rim: Vec<[f32; 2]> = (0..=40).map(|i| i as f32 / 40.0).map(|t| at(t, edge(t, radius))).collect();
    out.push(mark(&rim, &vec![0.9 * k; rim.len()], Ink::CopperVein));
    out
}
