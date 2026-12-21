//! The Silicon rig's paint: the helpers every part and panel draws with
//! (a solid box, a glow, the cabinet's shaded face, edges, the membrane's
//! corner) and its colour mixes (`mix`, a dim key's `dim_face`). Moved out
//! of `silicon_rig.rs` (split 1e) with the parts and the contrast checks.

use super::{fx, px, Ctx, Rig};
use crate::gpu::{Quad, Reach};
use crate::plex::Rect;
use crate::theme::Rgb;

// ----- Helpers -----

pub(super) fn solid(c: &Ctx, r: Rect, rgb: Rgb, alpha: f32) -> Quad {
    let (x, y, w, h) = c.round(r);
    Quad::solid(x, y, w.max(1.0), h.max(1.0), rgb, alpha)
}

/// A soft glow filling the ellipse in `r`: `rgb` at `alpha` in the middle,
/// nothing at its edge (the mock-up's LED `text-shadow` and
/// `drop-shadow`, which the renderer can't blur).
pub(super) fn glow(c: &Ctx, r: Rect, rgb: Rgb, alpha: f32) -> Quad {
    let (x, y, w, h) = c.round(r);
    Quad::solid(x, y, w.max(1.0), h.max(1.0), rgb, alpha).radial([0.5, 0.5], rgb, 0.0).reach(Reach::Box(0.5, 0.5))
}

/// The cabinet's face in `r`, shading top to bottom through `stops` (two
/// or three: a place 0 to 1 down the box and its colour; past the last the
/// colour holds, as in CSS).
pub(super) fn cabinet(c: &Ctx, r: Rect, stops: &[(f32, Rgb)]) -> Quad {
    let (x, y, w, h) = c.round(r);
    let (first, last) = (stops[0], stops[stops.len() - 1]);
    let q = Quad::solid(x, y, w.max(1.0), h.max(1.0), first.1, 1.0).linear(180.0, last.1, 1.0);
    match stops {
        [_, (at, mid), _] => q.mid(at / last.0, *mid, 1.0).span(first.0, last.0),
        _ => q.span(first.0, last.0),
    }
}

pub(super) fn edge(c: &Ctx, r: Rect, width: f32, rgb: Rgb, alpha: f32) -> Quad {
    let (x, y, w, h) = c.round(r);
    Quad::outline(x, y, w, h, 0.01, px(width, c.s), 0.0, rgb, alpha)
}

/// A ring on a membrane pad, at the pad's corner.
pub(super) fn edge_rounded(c: &Ctx, r: Rect, width: f32, rgb: Rgb) -> Vec<Quad> {
    let (x, y, w, h) = c.round(r);
    vec![Quad::outline(x, y, w, h, membrane_radius(c, r), px(width, c.s), 0.0, rgb, 1.0)]
}

/// A membrane pad's corner: the theme's `membrane_corner`, at most a
/// third of the pad's height.
pub(super) fn membrane_radius(c: &Ctx, r: Rect) -> f32 {
    fx(&c.t).membrane_corner.min(r.h / 3.0) * c.s
}

pub(super) fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}

/// A dim key's colour: `rgb` faded toward the well (drawn opaque).
pub(super) fn dim_face(rig: &Rig, rgb: Rgb) -> Rgb {
    mix(rig.mat.well, rgb, rig.fx.dim_cap)
}
