//! Lines and their helpers: joined polylines, zigzags, meanders, broken
//! lines, points along a trace, crisp placement, and putting quads on a
//! camera.

use super::{Dash, End, Quad, Segment, Stroke};

/// Puts every quad in `quads` on camera `slot` (0 takes them off).
pub fn on_camera(quads: &mut [Quad], slot: u8) {
    for quad in quads {
        quad.camera = slot;
    }
}

/// Where to put a straight line `width` wide that should be crisp: the
/// nearest pixel centre for an odd width, the nearest pixel edge for an
/// even one. Use it for x of a vertical line, y of a horizontal one.
pub fn snap_line(at: f32, width: f32) -> f32 {
    if (width.round() as i64) % 2 == 1 {
        (at - 0.5).round() + 0.5
    } else {
        at.round()
    }
}

/// A point `t` of the way from `from` to `to` (0 to 1), moved `side` pixels
/// to its left (negative: right), seen walking from `from`. For vias on a
/// trace and the parts of a fuse.
pub fn along(from: [f32; 2], to: [f32; 2], t: f32, side: f32) -> [f32; 2] {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let len = (dx * dx + dy * dy).sqrt();
    let (nx, ny) = if len > 0.0 { (dy / len, -dx / len) } else { (0.0, 0.0) };
    [from[0] + dx * t + nx * side, from[1] + dy * t + ny * side]
}

/// Sharper turns than this (cosine of the turn, -0.5 = 120°) get round
/// joins instead of mitred ones; a mitre there would reach too far.
const MITRE_LIMIT: f32 = -0.5;

/// Segments through `points`, joined: mitred at turns up to 120° (45° and
/// 90° routes meet exactly, nothing drawn twice, so a see-through colour
/// stays even), round at sharper ones. The dash pattern carries on from
/// one segment to the next. Repeated points are dropped; fewer than two
/// points draw nothing.
pub fn polyline(points: &[[f32; 2]], stroke: Stroke, rgb: [u8; 3], alpha: f32) -> Vec<Quad> {
    let mut pts: Vec<[f32; 2]> = Vec::with_capacity(points.len());
    for &p in points {
        if pts.last().is_none_or(|q: &[f32; 2]| (p[0] - q[0]).abs() > 1e-4 || (p[1] - q[1]).abs() > 1e-4) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Vec::new();
    }
    let dir = |a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        ([dx / len, dy / len], len)
    };
    // The join at each inner point: Some(normal) for a mitre, None for round.
    let joins: Vec<Option<[f32; 2]>> = (1..pts.len() - 1)
        .map(|i| {
            let (a, _) = dir(pts[i - 1], pts[i]);
            let (b, _) = dir(pts[i], pts[i + 1]);
            if a[0] * b[0] + a[1] * b[1] < MITRE_LIMIT {
                return None;
            }
            let (sx, sy) = (a[0] + b[0], a[1] + b[1]);
            let len = (sx * sx + sy * sy).sqrt();
            Some([sx / len, sy / len])
        })
        .collect();
    let end = |join: Option<[f32; 2]>| join.map(End::Join).unwrap_or(End::Round);
    let mut phase = stroke.dash.map(|d| d.phase).unwrap_or(0.0);
    let mut quads = Vec::with_capacity(pts.len() - 1);
    for i in 0..pts.len() - 1 {
        let start = if i == 0 { End::Cap } else { end(joins[i - 1]) };
        let finish = if i == pts.len() - 2 { End::Cap } else { end(joins[i]) };
        let stroke = Stroke { dash: stroke.dash.map(|d| Dash { phase, ..d }), ..stroke };
        quads.push(Quad::from_segment(Segment { from: pts[i], to: pts[i + 1], stroke, ends: [start, finish] }, rgb, alpha));
        phase += dir(pts[i], pts[i + 1]).1;
    }
    quads
}

/// The points of a resistor's zigzag from `from` to `to`, at 45°: straight
/// leads, then `teeth` teeth `amplitude` pixels each side of the line, in
/// the middle. Each tooth takes 4 × amplitude along the line; if they don't
/// fit, the amplitude shrinks. Draw it with `polyline`.
pub fn zigzag(from: [f32; 2], to: [f32; 2], amplitude: f32, teeth: usize) -> Vec<[f32; 2]> {
    let len = distance(from, to);
    if len <= 0.0 || teeth == 0 {
        return vec![from, to];
    }
    let amplitude = amplitude.min(len * 0.8 / (4.0 * teeth as f32));
    let zig = 4.0 * amplitude * teeth as f32;
    let start = (len - zig) * 0.5;
    let mut points = vec![from, along(from, to, start / len, 0.0)];
    for k in 0..teeth {
        let at = start + 4.0 * amplitude * k as f32;
        points.push(along(from, to, (at + amplitude) / len, amplitude));
        points.push(along(from, to, (at + 3.0 * amplitude) / len, -amplitude));
    }
    points.push(along(from, to, (start + zig) / len, 0.0));
    points.push(to);
    points
}

/// The points of a serpentine resistor, as the Silicon mockup draws it:
/// a lead for the first and last tenth, between them `turns` flat runs
/// `amplitude` pixels to alternate sides, joined by straight jumps (90°
/// turns). Draw it with `polyline`.
pub fn meander(from: [f32; 2], to: [f32; 2], amplitude: f32, turns: usize) -> Vec<[f32; 2]> {
    if turns == 0 {
        return vec![from, to];
    }
    let step = 0.8 / turns as f32;
    let mut points = vec![from, along(from, to, 0.1, 0.0)];
    let mut side = amplitude;
    for k in 0..turns {
        points.push(along(from, to, 0.1 + step * k as f32, side));
        points.push(along(from, to, 0.1 + step * (k + 1) as f32, side));
        side = -side;
    }
    points.push(along(from, to, 0.9, 0.0));
    points.push(to);
    points
}

/// A blown fuse's two halves: the line from `from` to `to` with `gap`
/// pixels taken out of its middle, as two (from, to) pairs. The scene adds
/// the thin necks and the burst marks with `segment`.
pub fn broken(from: [f32; 2], to: [f32; 2], gap: f32) -> [([f32; 2], [f32; 2]); 2] {
    let len = distance(from, to).max(1e-6);
    let half = (gap * 0.5 / len).min(0.5);
    [(from, along(from, to, 0.5 - half, 0.0)), (along(from, to, 0.5 + half, 0.0), to)]
}

pub(super) fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}
