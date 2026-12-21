//! The Silicon rig's parts: the slide switch, the LED windows, the
//! terminal's glass, membrane pads, screws, arrows, corner marks,
//! seven-segment digits, tact keys and the probes, each drawn from the
//! theme's materials with the paint in `paint.rs`. Moved out of
//! `silicon_rig.rs` (split 1e); the look's `impl Look` draws with them.

use super::paint::{dim_face, membrane_radius, mix, solid};
use super::{fx, mat, px, Ctx, KeyCap, KeyState, Mat, BLACK, PUTTY_SHADE, WHITE};
use crate::gpu::{Cap, Quad, Stroke};
use crate::plex::Rect;
use crate::theme::{Palette, Rgb};

/// The slide switch for LINE / LOCAL (the mock-up's `.slide`): a dark
/// well with a lit rim, a key-coloured knob with three grip lines, at `k`
/// (0 left, LINE; 1 right, LOCAL).
pub(super) fn slide(c: &Ctx, r: Rect, k: f32) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let one = px(1.0, s);
    let (x, y, w, h) = c.round(r);
    let mut q = vec![
        Quad::rounded(x - one, y - one, w + 2.0 * one, h + 2.0 * one, 4.0 * s, m.cabhi, 1.0),
        Quad::rounded(x, y, w, h, 3.0 * s, m.well, 1.0),
        // Its inner shadow along the top.
        Quad::solid(x + 2.0 * one, y + one, w - 4.0 * one, one, BLACK, 0.6),
    ];
    let knob = Rect::new(r.x + 2.0 + k.clamp(0.0, 1.0) * (r.w - 24.0), r.y + 2.0, 20.0, r.h - 4.0);
    let (kx, ky, kw, kh) = c.round(knob);
    q.push(Quad::rounded(kx, ky + one, kw, kh, 2.0 * s, m.keyside, 1.0));
    q.push(Quad::rounded(kx, ky, kw, kh, 2.0 * s, m.key, 1.0).linear(180.0, m.key2, 1.0));
    // Edged and gripped in the keys' second ink, so the knob reads on the
    // well in both cabinets (the mock-up's keyside lines are too faint on
    // the putty).
    q.push(Quad::outline(kx, ky, kw, kh, 2.0 * s, one, 0.0, m.keyink2, 1.0));
    for i in 0..3 {
        q.push(Quad::solid(kx + 5.0 * one, ky + (5.0 + 3.0 * i as f32) * one, kw - 10.0 * one, one, m.keyink2, 1.0));
    }
    q
}

/// Dark LED glass in `r`: its ground, a shadow along its top, the faint
/// dot mask, and the cabinet's lit edge under it.
pub(super) fn led_window(c: &Ctx, r: Rect, radius: f32) -> Vec<Quad> {
    let m = mat(&c.t);
    let (x, y, w, h) = c.round(r);
    let one = px(1.0, c.s);
    // Recessed: the cabinet's dark lip above it, its lit edge under it.
    let mut q = vec![Quad::solid(x + one, y - one, (w - 2.0 * one).max(one), one, m.cablo, 1.0), Quad::rounded(x, y, w, h, radius * c.s, m.glass, 1.0)];
    if r.w > 24.0 && r.h > 12.0 {
        q.extend(c.tiled("rig-ledmask", r, 4.0, m.led, 0.035));
    }
    // Its inner shadow (inset 0 2px 4px): dark along the top, fading in.
    if r.h >= 10.0 {
        q.push(Quad::outline(x, y, w, h, radius * c.s, (4.0 * c.s).round(), 0.0, BLACK, 0.9).feather().linear(180.0, BLACK, 0.0).span(0.0, 0.45));
    } else {
        q.push(Quad::solid(x + one, y, (w - 2.0 * one).max(one), 2.0 * one, BLACK, 0.7));
    }
    q.push(Quad::solid(x + one, y + h, (w - 2.0 * one).max(one), one, m.cabhi, 0.8));
    q
}

/// The terminal's glass in `r`, inside its bezel. `top` / `bottom`: that
/// end is the glass's end (rounded, bezelled); otherwise it runs on.
pub(super) fn terminal(c: &Ctx, r: Rect, top: bool, bottom: bool) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let one = px(1.0, s);
    let (x, y, w, h) = c.round(r);
    let f = fx(&c.t);
    let radius = if top || bottom { f.terminal_corner * s } else { 0.01 };
    let mut q = Vec::new();
    // The glass, square at an end that runs on (a second quad covers the
    // rounded corners there).
    q.push(Quad::rounded(x, y, w, h, radius, m.term, 1.0));
    if !top {
        q.push(Quad::solid(x, y, w, (h / 2.0).min(8.0 * s), m.term, 1.0));
    }
    if !bottom {
        q.push(Quad::solid(x, y + h - (h / 2.0).min(8.0 * s), w, (h / 2.0).min(8.0 * s), m.term, 1.0));
    }
    // Its bezel: the cabinet's second shade, then a dark ring, as an inset.
    let lw = f.terminal_bezel * one;
    q.push(Quad::solid(x, y, lw, h, m.cab2, 1.0));
    q.push(Quad::solid(x + w - lw, y, lw, h, m.cab2, 1.0));
    q.push(Quad::solid(x + lw, y, one, h, m.cablo, 1.0));
    q.push(Quad::solid(x + w - lw - one, y, one, h, m.cablo, 1.0));
    // The glass's inner shadow down its sides (faint), as the mock-up's
    // `inset 0 3px 14px`.
    let dark = c.t.palette == Palette::Dark;
    let (shade, shade_a, fall) = if dark { (BLACK, f.term_shade, 14.0) } else { (PUTTY_SHADE, f.term_shade, 8.0) };
    let side = (fall * 0.6 * s).round();
    q.push(Quad::solid(x + lw + one, y, side, h, shade, shade_a * 0.5).linear(90.0, shade, 0.0));
    q.push(Quad::solid(x + w - lw - one - side, y, side, h, shade, 0.0).linear(90.0, shade, shade_a * 0.5));
    if top {
        q.push(Quad::solid(x, y, w, lw, m.cab2, 1.0));
        q.push(Quad::solid(x + lw, y + lw, w - 2.0 * lw, one, m.cablo, 1.0));
        q.push(Quad::solid(x + lw, y + lw + one, w - 2.0 * lw, ((fall + 3.0) * s).round(), shade, shade_a).linear(180.0, shade, 0.0));
    }
    if bottom {
        q.push(Quad::solid(x, y + h - lw, w, lw, m.cab2, 1.0));
        q.push(Quad::solid(x + lw, y + h - lw - one, w - 2.0 * lw, one, m.cablo, 1.0));
    }
    // The outer edge.
    let mut o = Quad::outline(x, y, w, h, radius, one, 0.0, m.termb, 1.0);
    if !(top && bottom) {
        // An end that runs on has no edge across it: drawn as two sides.
        o = Quad::solid(x, y, one, h, m.termb, 1.0);
        q.push(Quad::solid(x + w - one, y, one, h, m.termb, 1.0));
        if top {
            q.push(Quad::solid(x, y, w, one, m.termb, 1.0));
        }
        if bottom {
            q.push(Quad::solid(x, y + h - one, w, one, m.termb, 1.0));
        }
    }
    q.push(o);
    q
}

/// A membrane pad: soft, a lit top edge and a shaded foot; lit, sunk, with
/// an edge in `ink` and a green LED in its top right.
pub(super) fn membrane(c: &Ctx, r: Rect, lit: bool, ink: Rgb) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let (x, y, w, h) = c.round(r);
    let one = px(1.0, s);
    let radius = membrane_radius(c, r);
    let mut q = vec![Quad::rounded(x - one, y - one, w + 2.0 * one, h + 2.0 * one, radius + one, m.cablo, 1.0), Quad::rounded(x, y, w, h, radius, m.membpad, 1.0)];
    if lit {
        q.push(Quad::solid(x + 3.0 * one, y + one, w - 6.0 * one, 2.0 * one, BLACK, 0.3));
        q.push(Quad::outline(x, y, w, h, radius, px(1.5, s), 0.0, ink, 1.0));
        if r.w >= 40.0 && r.h >= 16.0 {
            let (lx, ly) = (r.right() - 5.0, r.y + 5.0);
            q.push(Quad::circle(lx * s, ly * s, (7.0 * s).round(), c.t.lamp_done, 0.3));
            q.push(Quad::circle(lx * s, ly * s, (4.0 * s).round(), c.t.lamp_done, 1.0));
        }
    } else {
        q.push(Quad::solid(x + 3.0 * one, y + one, w - 6.0 * one, one, WHITE, if c.t.palette == Palette::Dark { 0.12 } else { 0.9 }));
        q.push(Quad::solid(x + 3.0 * one, y + h - 2.0 * one, w - 6.0 * one, 2.0 * one, BLACK, 0.2));
    }
    q
}

/// A slotted screw head on the cabinet.
pub(super) fn screw(c: &Ctx, cx: f32, cy: f32, d: f32) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let r = d / 2.0 - 1.5;
    vec![
        Quad::circle(cx * s, (cy + 1.0) * s, (d * s).round(), m.cabhi, 1.0),
        Quad::circle(cx * s, (cy - 0.5) * s, (d * s).round(), m.cablo, 1.0),
        Quad::circle(cx * s, cy * s, (d * s).round(), m.eng2, 1.0),
        Quad::circle((cx - d * 0.15) * s, (cy - d * 0.15) * s, (d * 0.5 * s).round(), m.cabhi, 0.6),
        Quad::segment([(cx - r * 0.87) * s, (cy + r * 0.5) * s], [(cx + r * 0.87) * s, (cy - r * 0.5) * s], Stroke::new(px(1.5, s)), m.cablo, 1.0),
    ]
}

/// A small arrow at `p` pointing along `dir`, `size` long.
pub(super) fn arrow(c: &Ctx, p: [f32; 2], dir: [f32; 2], size: f32, rgb: Rgb) -> Vec<Quad> {
    let s = c.s;
    let side = [-dir[1], dir[0]];
    let tip = [p[0] + dir[0] * size / 2.0, p[1] + dir[1] * size / 2.0];
    let mut q = Vec::new();
    // Filled by lines narrowing to the tip.
    for k in 0..4 {
        let back = size / 2.0 - k as f32 * size / 4.0;
        let half = size * (1.0 - k as f32 / 4.0) * 0.7;
        let b = [p[0] - dir[0] * back, p[1] - dir[1] * back];
        let a = [b[0] + side[0] * half, b[1] + side[1] * half];
        let z = [b[0] - side[0] * half, b[1] - side[1] * half];
        q.push(Quad::segment([a[0] * s, a[1] * s], [z[0] * s, z[1] * s], Stroke::new(px(1.0, s)), rgb, 1.0));
    }
    q.push(Quad::segment([p[0] * s, p[1] * s], [tip[0] * s, tip[1] * s], Stroke::new(px(1.0, s)), rgb, 1.0));
    q
}

/// Viewfinder brackets in the top corners of `r`.
pub(super) fn corners(c: &Ctx, r: Rect, len: f32, width: f32, rgb: Rgb) -> Vec<Quad> {
    vec![
        solid(c, Rect::new(r.x, r.y, len, width), rgb, 1.0),
        solid(c, Rect::new(r.x, r.y, width, len), rgb, 1.0),
        solid(c, Rect::new(r.right() - len, r.y, len, width), rgb, 1.0),
        solid(c, Rect::new(r.right() - width, r.y, width, len), rgb, 1.0),
    ]
}

/// One seven-segment digit in `r`: lit segments in LED red, the unlit ones
/// showing faintly.
pub(super) fn seven_segment(c: &Ctx, r: Rect, digit: u8, m: &Mat) -> Vec<Quad> {
    // a b c d e f g, as on a real display.
    const ON: [u8; 10] = [0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111, 0b1111111, 0b1101111];
    let bits = ON[digit.min(9) as usize];
    let t = (r.w * 0.2).clamp(1.0, 3.0);
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let mid = y + h / 2.0 - t / 2.0;
    let segs = [
        Rect::new(x + t, y, w - 2.0 * t, t),                    // a
        Rect::new(x + w - t, y + t * 0.5, t, h / 2.0 - t),      // b
        Rect::new(x + w - t, mid + t, t, h / 2.0 - t),          // c
        Rect::new(x + t, y + h - t, w - 2.0 * t, t),            // d
        Rect::new(x, mid + t, t, h / 2.0 - t),                  // e
        Rect::new(x, y + t * 0.5, t, h / 2.0 - t),              // f
        Rect::new(x + t, mid, w - 2.0 * t, t),                  // g
    ];
    segs.iter().enumerate().map(|(i, seg)| solid(c, *seg, if bits & (1 << i) != 0 { m.led } else { m.ledoff }, 1.0)).collect()
}

/// A square tact key: its side under it (a press sinks the face onto
/// it), the face shading from light to its lower tone, a lit top edge, a
/// hairline round it, and a red LED when it has a lamp. Lifted: a lighter
/// face. Dim: the same, faded, in place.
pub(super) fn tact_key(c: &Ctx, key: KeyCap) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let r = key.rect;
    let (face, low, side) = if key.ctrl { (m.ckey, m.ckey2, m.ckeyside) } else { (m.key, m.key2, m.keyside) };
    // A dim key is drawn opaque in its colours faded toward the well (not
    // with alpha: the GPU blends in linear light, which would come out
    // lighter than `dim_face` says, and its words are checked on that).
    let dim = key.state == KeyState::Dim;
    let rig = &c.t.rig;
    let (face, low, side) = if dim { (dim_face(rig, face), dim_face(rig, low), dim_face(rig, side)) } else { (face, low, side) };
    let (sink, lift, alpha) = match key.state {
        KeyState::Pressed => (key.depth, 0.0, 1.0),
        KeyState::Lifted(k) => (0.0, k, 1.0),
        KeyState::Rest => (0.0, 0.0, 1.0),
        // (Only the shadow and the highlights fade.)
        KeyState::Dim => (0.0, 0.0, rig.fx.dim_cap),
    };
    let top_h = (r.h - key.depth).max(4.0);
    let top = Rect::new(r.x, r.y + sink, r.w, top_h);
    let p = |v: f32| (v * s).round();
    let one = px(1.0, s);
    let radius = rig.fx.key_corner * s;
    let mut q = Vec::new();
    if sink == 0.0 {
        // Its soft shadow on the well (0 4px 4px), then its side.
        q.push(Quad::rounded(p(r.x - 1.0), p(r.y + key.depth + 1.0), p(r.w + 2.0), p(top_h + 3.0), radius * 1.5, BLACK, 0.55 * alpha).linear(180.0, BLACK, 0.0).span(0.6, 1.0));
        q.push(Quad::rounded(p(r.x), p(r.y + key.depth + 1.0), p(r.w), p(top_h), radius, BLACK, 0.5 * alpha));
        q.push(Quad::rounded(p(r.x), p(r.y + key.depth), p(r.w), p(top_h), radius, side, 1.0));
    }
    let pressed = key.state == KeyState::Pressed;
    // Lifted, a plain key's face brightens; a Ctrl key's would lose its
    // words' contrast, so its edge lights instead (below).
    let up = if key.ctrl { 0.0 } else { 0.3 };
    let press = rig.fx.press;
    let (f, l) = if pressed { (mix(face, side, press), mix(low, side, press)) } else { (mix(face, WHITE, up * lift), mix(low, WHITE, up * lift)) };
    // The face shading down from its light to its lower tone (the
    // mock-up's `linear-gradient(180deg, key, key2)`).
    q.push(Quad::rounded(p(top.x), p(top.y), p(top.w), p(top.h), radius, f, 1.0).linear(180.0, l, 1.0));
    if pressed {
        // Pressed, its own shadow inside along the top (inset 0 1px 2px).
        q.push(Quad::outline(p(top.x), p(top.y), p(top.w), p(top.h), radius, (3.0 * s).round(), 0.0, BLACK, 0.3).feather().linear(180.0, BLACK, 0.0).span(0.0, 0.3));
    }
    q.push(Quad::solid(p(top.x + 2.0), p(top.y) + one, p(top.w - 4.0), one, WHITE, if key.ctrl { 0.22 } else { 0.55 } * alpha));
    q.push(Quad::outline(p(top.x), p(top.y), p(top.w), p(top.h), radius, one, 0.0, BLACK, 0.12 * alpha));
    q.push(Quad::solid(p(top.x + 4.0), p(top.y + 4.0), p(top.w - 8.0), one, BLACK, 0.08 * alpha));
    if key.ctrl && lift > 0.0 {
        q.push(Quad::outline(p(top.x), p(top.y), p(top.w), p(top.h), radius, px(1.5, s), 0.0, m.ckeyink2, 0.7 * lift));
    }
    if key.lamp.is_some() {
        // A red LED in a socket: dark on a plain key, a pale bezel on a Ctrl
        // key (the socket carries it on either).
        let (lx, ly) = (top.right() - 8.0, top.y + 8.0);
        let socket = if key.ctrl { m.ckeyink2 } else { m.ledoff };
        q.push(Quad::circle(lx * s, ly * s, (10.0 * s).round(), if dim { dim_face(rig, socket) } else { socket }, 1.0));
        if dim {
            q.push(Quad::circle(lx * s, ly * s, (7.0 * s).round(), m.ledoff, 1.0));
        } else {
            q.push(Quad::circle(lx * s, ly * s, (7.0 * s).round(), m.led, 1.0));
        }
    }
    q
}

/// The probes on the selected cell (or the hub) `r`: two gold pads in its
/// top corners, a tungsten needle on each, its arm rising out of focus,
/// and their shadow on the die. `lift` (0 to 1) raises them while the
/// selection glides (the shadow falls further off).
pub(super) fn probes(c: &Ctx, r: Rect, lift: f32) -> Vec<Quad> {
    let m = mat(&c.t);
    let s = c.s;
    let mut q = Vec::new();
    let small = r.h < 40.0 || r.w < 90.0;
    let pad = if small { Rect::new(0.0, 0.0, 6.0, 5.0) } else { Rect::new(0.0, 0.0, 8.0, 6.0) };
    let pads = [Rect::new(r.x + 2.0, r.y + 2.0, pad.w, pad.h), Rect::new(r.right() - 2.0 - pad.w, r.y + 2.0, pad.w, pad.h)];
    for p in pads {
        q.push(solid(c, p.inset(-1.0), m.pade, 1.0));
        q.push(solid(c, p, m.padc, 1.0));
    }
    let len = if small { 34.0 } else { 54.0 };
    let rise = 6.0 * lift;
    for (i, p) in pads.iter().enumerate() {
        let out = if i == 0 { -1.0 } else { 1.0 };
        let tip = [p.x + p.w / 2.0 - out * rise * 0.4, p.y + p.h / 2.0 - rise];
        // Up and out at about 60°.
        let dir = [out * 0.5, -0.866];
        let at = |k: f32| [tip[0] + dir[0] * len * k, tip[1] + dir[1] * len * k];
        let sh = [5.0 + 10.0 * lift, 7.0 + 10.0 * lift];
        let shade = |p: [f32; 2]| [(p[0] + sh[0]) * s, (p[1] + sh[1]) * s];
        // The shadow, then the arm (thicker, fading out of focus), then the
        // needle down to the pad.
        q.push(Quad::segment(shade(tip), shade(at(0.45)), Stroke::new(px(2.0, s)).cap(Cap::Round), m.shadow, fx(&c.t).probe_shadow));
        q.push(Quad::segment(shade(at(0.45)), shade(at(1.0)), Stroke::new(px(5.0, s)).cap(Cap::Round), m.shadow, fx(&c.t).probe_shadow * 0.6));
        for k in 0..4 {
            let (a, b) = (0.4 + 0.15 * k as f32, 0.4 + 0.15 * (k + 1) as f32);
            q.push(Quad::segment([at(a)[0] * s, at(a)[1] * s], [at(b)[0] * s, at(b)[1] * s], Stroke::new(px(5.0, s)).cap(Cap::Round), m.arm, 1.0 - 0.22 * k as f32));
        }
        q.push(Quad::segment([tip[0] * s, tip[1] * s], [at(0.45)[0] * s, at(0.45)[1] * s], Stroke::new(px(2.0, s)).cap(Cap::Round), m.needle, 1.0));
    }
    q
}
