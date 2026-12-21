//! Connector curve and orthogonal-elbow routing for the Default look.

use super::Connectors;

fn lerp2(a: [f32; 2], b: [f32; 2], t: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Samples a cubic Bézier curve into `steps + 1` points.
fn sample_cubic(p0: [f32; 2], c1: [f32; 2], c2: [f32; 2], p3: [f32; 2], steps: usize) -> Vec<[f32; 2]> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * u * p0[0] + 3.0 * u * u * t * c1[0] + 3.0 * u * t * t * c2[0] + t * t * t * p3[0];
        let y = u * u * u * p0[1] + 3.0 * u * u * t * c1[1] + 3.0 * u * t * t * c2[1] + t * t * t * p3[1];
        out.push([x, y]);
    }
    out
}

/// Samples a quadratic Bézier corner from `a` through `b` to `c`.
fn push_quad_corner(out: &mut Vec<[f32; 2]>, a: [f32; 2], b: [f32; 2], c: [f32; 2], steps: usize) {
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        out.push([u * u * a[0] + 2.0 * u * t * b[0] + t * t * c[0], u * u * a[1] + 2.0 * u * t * b[1] + t * t * c[1]]);
    }
}

/// Rounds every interior vertex of `pts` with quadratic Bézier fillets up to `max_r` logical px.
fn round_corners(pts: &[[f32; 2]], max_r: f32, steps: usize) -> Vec<[f32; 2]> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * (steps + 1));
    out.push(pts[0]);
    for i in 1..pts.len() - 1 {
        let (prev, cur, next) = (pts[i - 1], pts[i], pts[i + 1]);
        let (d1, d2) = (dist2(prev, cur), dist2(cur, next));
        let r = max_r.min(d1 * 0.5).min(d2 * 0.5);
        if r < 0.5 {
            out.push(cur);
            continue;
        }
        let a = [cur[0] - (cur[0] - prev[0]) / d1 * r, cur[1] - (cur[1] - prev[1]) / d1 * r];
        let b = [cur[0] + (next[0] - cur[0]) / d2 * r, cur[1] + (next[1] - cur[1]) / d2 * r];
        out.push(a);
        push_quad_corner(&mut out, a, cur, b, steps);
    }
    out.push(*pts.last().unwrap());
    out
}

/// Routes a logical polyline according to `connectors` (`Curved` = smooth cubic
/// Bézier; `Orthogonal` = 90° routed segments with small rounded elbows).
pub fn route_points(points: &[[f32; 2]], connectors: Connectors) -> Vec<[f32; 2]> {
    if points.len() < 2 {
        return points.to_vec();
    }
    match connectors {
        Connectors::Curved => match points.len() {
            2 => {
                let (a, b) = (points[0], points[1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                if dx.abs() < 0.5 || dy.abs() < 0.5 {
                    return vec![a, b];
                }
                if dy.abs() > dx.abs() * 0.35 {
                    let m = dy * 0.5;
                    sample_cubic(a, [a[0], a[1] + m], [b[0], b[1] - m], b, 16)
                } else {
                    let m = dx * 0.5;
                    sample_cubic(a, [a[0] + m, a[1]], [b[0] - m, b[1]], b, 16)
                }
            }
            3 => {
                let (a, b, c) = (points[0], points[1], points[2]);
                let cross = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
                if cross < 0.5 {
                    return vec![a, c];
                }
                round_corners(points, 20.0, 10)
            }
            4 => {
                let (d0, d2) = ([points[1][0] - points[0][0], points[1][1] - points[0][1]], [points[3][0] - points[2][0], points[3][1] - points[2][1]]);
                let parallel = (d0[0] * d2[1] - d0[1] * d2[0]).abs() < 0.5;
                if parallel {
                    sample_cubic(points[0], points[1], points[2], points[3], 18)
                } else {
                    round_corners(points, 20.0, 10)
                }
            }
            _ => round_corners(points, 24.0, 8),
        },
        Connectors::Orthogonal => {
            if points.len() == 2 {
                let (a, b) = (points[0], points[1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                if dx.abs() < 0.5 || dy.abs() < 0.5 {
                    return vec![a, b];
                }
                let ortho = if dy.abs() > dx.abs() * 0.35 {
                    let my = (a[1] + b[1]) * 0.5;
                    [a, [a[0], my], [b[0], my], b]
                } else {
                    let mx = (a[0] + b[0]) * 0.5;
                    [a, [mx, a[1]], [mx, b[1]], b]
                };
                return round_corners(&ortho, 8.0, 5);
            }
            round_corners(points, 8.0, 5)
        }
    }
}

/// Scales logical points to physical pixels.
pub fn scale_pts(pts: &[[f32; 2]], s: f32) -> Vec<[f32; 2]> {
    pts.iter().map(|p| [p[0] * s, p[1] * s]).collect()
}

/// Point and unit tangent at arc-length fraction `frac` (0..=1) along `pts`.
pub fn point_along(pts: &[[f32; 2]], frac: f32) -> ([f32; 2], [f32; 2]) {
    if pts.len() < 2 {
        return (pts.first().copied().unwrap_or([0.0, 0.0]), [1.0, 0.0]);
    }
    let total: f32 = pts.windows(2).map(|w| dist2(w[0], w[1])).sum();
    if total < 1e-4 {
        return (pts[0], [1.0, 0.0]);
    }
    let target = total * frac.clamp(0.0, 1.0);
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let len = dist2(w[0], w[1]);
        if acc + len >= target || len < 1e-5 {
            let t = if len > 1e-5 { ((target - acc) / len).clamp(0.0, 1.0) } else { 0.0 };
            let p = lerp2(w[0], w[1], t);
            let dir = if len > 1e-5 { [(w[1][0] - w[0][0]) / len, (w[1][1] - w[0][1]) / len] } else { [1.0, 0.0] };
            return (p, dir);
        }
        acc += len;
    }
    let last = pts[pts.len() - 1];
    let prev = pts[pts.len() - 2];
    let len = dist2(prev, last).max(1e-5);
    (last, [(last[0] - prev[0]) / len, (last[1] - prev[1]) / len])
}

/// Sub-polyline between arc-length fractions `from_f` and `to_f` (0..=1).
pub fn slice_path(pts: &[[f32; 2]], from_f: f32, to_f: f32) -> Vec<[f32; 2]> {
    if pts.len() < 2 || to_f <= from_f {
        return Vec::new();
    }
    let total: f32 = pts.windows(2).map(|w| dist2(w[0], w[1])).sum();
    if total < 1e-4 {
        return Vec::new();
    }
    let (start, end) = (total * from_f.clamp(0.0, 1.0), total * to_f.clamp(0.0, 1.0));
    let mut out = Vec::new();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let len = dist2(w[0], w[1]);
        let next_acc = acc + len;
        if next_acc >= start && acc <= end && len > 1e-5 {
            let t0 = ((start - acc) / len).clamp(0.0, 1.0);
            let t1 = ((end - acc) / len).clamp(0.0, 1.0);
            if out.is_empty() {
                out.push(lerp2(w[0], w[1], t0));
            }
            out.push(lerp2(w[0], w[1], t1));
        }
        acc = next_acc;
    }
    out
}
