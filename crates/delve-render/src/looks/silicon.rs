//! Silicon (the base look): the die under a microscope. Its parts, as
//! quads: buses and the traces that say how sure a link is, cell outlines
//! that say what kind of page it is, the miniature in every mark, lamps,
//! the register, the turret, and the grounds and frames of every panel.
//! Everything takes logical pixels and the window's scale `s`, and returns
//! quads in physical pixels. No text here; the scene puts the words beside
//! every mark. Its palettes are `Theme::dark()` and `Theme::light()`
//! (`theme.rs`, with their contrast checks).
//!
//! These are also every look's defaults (`Look`'s methods call them).
//! Silicon was once a style of its own; now it's the base Silicon rig
//! builds on.

use super::{Ctx, Fonts, KeyCap, KeyState, PlateInks, PlateState};
use crate::gpu::{self, Cap, Picture, Quad, Stroke};
use crate::plex::Rect;
use crate::theme::{Rgb, Theme};

/// Silicon's faces: iA Writer Quattro to read, JetBrains Mono for data,
/// the reading face for titles and the data face for the brand.
const READ_FACES: &[&str] = &["iA Writer Quattro S", "iA Writer Quattro V", "Noto Sans"];
const DATA_FACES: &[&str] = &["JetBrainsMono Nerd Font", "JetBrains Mono", "Liberation Mono"];
pub const FONTS: Fonts = Fonts { read: READ_FACES, data: DATA_FACES, display: READ_FACES, brand: DATA_FACES };

/// The top bar's ground.
pub fn top_bar(c: &Ctx, r: Rect) -> Vec<Quad> {
    vec![Quad::solid(0.0, 0.0, (r.w * c.s).round(), (r.h * c.s).round(), c.t.bench, 1.0)]
}

/// A whole-pixel rule under the top bar.
pub fn top_rule(c: &Ctx, top: Rect) -> Vec<Quad> {
    let s = c.s;
    vec![Quad::solid(0.0, (top.bottom() * s).round() - px(1.0, s), (top.w * s).round(), px(1.0, s), c.t.rule, 1.0)]
}

/// A word button: filled and edged in `ink` when lit.
pub fn word_button(c: &Ctx, r: Rect, lit: bool, ink: Rgb) -> Vec<Quad> {
    let t = &c.t;
    let (fill, edge) = if lit { (t.raised, ink) } else { (t.board, t.rule) };
    let (x, y, w, h) = c.round(r);
    vec![Quad::solid(x, y, w, h, fill, 1.0), Quad::outline(x, y, w, h, 0.01, px(1.0, c.s), 0.0, edge, 1.0)]
}

/// The held page's chip: a dashed edge.
pub fn held(c: &Ctx, b: Rect) -> Vec<Quad> {
    let (x, y, w, h) = c.round(b);
    vec![Quad::outline(x, y, w, h, 0.01, px(1.0, c.s), 4.0 * c.s, c.t.focus, 1.0)]
}

/// A small key cap: at rest as it always was; lifted under the pointer (a
/// brighter fill, a lit top edge, a shadow under it); sunk 1 px while
/// pressed. `r` is where it rests.
pub fn key_cap(c: &Ctx, r: Rect, lift: f32, down: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let mut quads = Vec::new();
    let look = super::CapLook::of(t);
    let sunk = if down { 1.0 } else { 0.0 };
    let (px_, py, pw, ph) = ((r.x * s).round(), ((r.y + sunk) * s).round(), (r.w * s).round(), (r.h * s).round());
    let one = px(1.0, s);
    if !down && lift > 0.0 {
        quads.push(Quad::solid(px_, py + ph, pw, one, look.shadow, lift));
    }
    let fill = if down { look.pressed } else { crate::motion::breathe(look.rest, look.lifted, lift) };
    quads.push(Quad::solid(px_, py, pw, ph, fill, 1.0));
    let edge = if down { t.kbd_edge } else { crate::motion::breathe(t.kbd_edge, look.highlight, look.edge_lift * lift) };
    quads.push(Quad::outline(px_, py, pw, ph, 0.01, one, 0.0, edge, 1.0));
    if !down && lift > 0.0 {
        quads.push(Quad::solid(px_ + one, py + one, pw - 2.0 * one, one, look.highlight, lift));
    }
    quads
}

/// The die's ground: its colour, the dummy metal fill (the ripple lifts
/// its dots) and the seal ring just inside its edge.
pub fn die_ground(c: &Ctx, d: Rect, fill: Option<&Picture>) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let mut quads = vec![Quad::solid((d.x * s).round(), (d.y * s).round(), (d.w * s).round(), (d.h * s).round(), t.die, 1.0)];
    let (w, h) = ((d.w * s).round() as u32, (d.h * s).round() as u32);
    if let Some(picture) = fill {
        quads.push(Quad::picture((d.x * s).round(), (d.y * s).round(), w as f32, h as f32, picture, t.die_fill, 1.0).rippled());
    }
    let ring = d.inset(3.0);
    quads.push(Quad::outline((ring.x * s).round(), (ring.y * s).round(), (ring.w * s).round(), (ring.h * s).round(), 0.01, px(1.0, s), 0.0, t.seal_outer, 1.0));
    quads
}

/// One of the trail's frames: the innermost in the seal's colour.
pub fn trail_frame(c: &Ctx, r: Rect, innermost: bool) -> Vec<Quad> {
    let colour = if innermost { c.t.seal } else { c.t.frame };
    edge(c, r, 0.01, 1.0, colour, 1.0)
}

/// An outline round `r`, `width` logical px, on whole pixels.
pub fn edge(c: &Ctx, r: Rect, radius: f32, width: f32, colour: Rgb, alpha: f32) -> Vec<Quad> {
    let (x, y, w, h) = c.round(r);
    vec![Quad::outline(x, y, w, h, radius, px(width, c.s), 0.0, colour, alpha)]
}

/// A plate's colours: selected, pointed at, or plain; its edge the focus
/// while the selection's ring is on it, violet for an agent's page.
pub fn plate_inks(t: &Theme, state: PlateState) -> PlateInks {
    let (fill, ink, ink2) = if state.selected {
        (t.selected, t.selected_ink, t.selected_ink2)
    } else if state.hovered {
        (t.raised, t.ink_bright, t.ink2)
    } else {
        (t.cell, t.ink, t.ink2)
    };
    let edge = if state.ringed { t.focus } else if state.proposed { t.agent } else { t.cell_edge };
    PlateInks { fill, ink, ink2, edge, width: if state.ringed { 2.0 } else { 1.0 } }
}

/// The cut edge: bands of die colour over the plate's outer half,
/// stronger toward the edge (`top` or bottom), under the words.
pub fn plate_cut(c: &Ctx, p: Rect, top: bool) -> Vec<Quad> {
    const BANDS: usize = 8;
    let s = c.s;
    let mut quads = Vec::new();
    let half = p.h * 0.5;
    for i in 0..BANDS {
        let h = half / BANDS as f32;
        let k = (i as f32 + 1.0) / BANDS as f32;
        let y = if top { p.y + half - (i as f32 + 1.0) * h } else { p.y + half + i as f32 * h };
        let (x0, y0, y1) = ((p.x * s).round(), (y * s).round(), ((y + h) * s).round());
        quads.push(Quad::solid(x0, y0, (p.w * s).round(), y1 - y0, c.t.die, crate::motion::OVERFLOW_FADE * k * k));
    }
    quads
}

/// The NEW light: its own ground, and an amber lamp when lit.
pub fn new_light(c: &Ctx, r: Rect, lamp: Option<[f32; 2]>, size: f32) -> Vec<Quad> {
    let s = c.s;
    let mut quads = vec![Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, c.t.new_bg, 1.0)];
    if let Some([x, y]) = lamp {
        quads.push(Quad::square(x * s, y * s, (size * s).round(), c.t.lamp_running, 1.0));
    }
    quads
}

/// A bus's name tag: the die's colour under the words, the bus's metal as
/// a swatch before them.
pub fn badge(c: &Ctx, ground: Rect, swatch: Rect, metal: Rgb) -> Vec<Quad> {
    let s = c.s;
    vec![
        Quad::solid(ground.x * s, ground.y * s, ground.w * s, ground.h * s, c.t.die, 0.85),
        Quad::solid(swatch.x * s, swatch.y * s, swatch.w * s, swatch.h * s, metal, 1.0),
    ]
}

/// The hub: a guard ring round it (the focus ring when it's selected), and
/// its plate with its kind's outline.
pub fn hub(c: &Ctx, r: Rect, outline: Outline, selected: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let ring = r.inset(-5.0);
    let mut quads = vec![Quad::outline((ring.x * s).round(), (ring.y * s).round(), (ring.w * s).round(), (ring.h * s).round(), 0.01, px(if selected { 2.0 } else { 1.0 }, s), 0.0, if selected { t.focus } else { t.hub_ring }, 1.0)];
    quads.extend(cell(r, outline, t.hub, t.hub_edge, 2.0, false, s));
    quads
}

/// The key's ground: the die's colour, nearly opaque, framed.
pub fn legend(c: &Ctx, r: Rect) -> Vec<Quad> {
    let (x, y, w, h) = c.round(r);
    vec![Quad::solid(x, y, w, h, c.t.die, 0.92), Quad::outline(x, y, w, h, 0.01, px(1.0, c.s), 0.0, c.t.frame, 1.0)]
}

/// The scale bar's − or +, `size` square from `x`, centred on `cy`: greyed
/// with a dashed edge when there's nowhere to go (so it isn't colour alone).
#[allow(clippy::too_many_arguments)] // Reads like the other parts.
pub fn scale_knob(c: &Ctx, x: f32, cy: f32, size: f32, on: bool, lit: bool, plus: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let r = |x: f32, y: f32, w: f32, h: f32| ((x * s).round(), (y * s).round(), (w * s).round(), (h * s).round());
    let mut quads = Vec::new();
    let ink = if !on { t.frame } else if lit { t.ink_bright } else { t.ink2 };
    let (bx, by, bw, bh) = r(x, cy - size / 2.0, size, size);
    if lit {
        quads.push(Quad::solid(bx, by, bw, bh, t.raised, 1.0));
    }
    quads.push(Quad::outline(bx, by, bw, bh, 3.0 * s, px(1.0, s), if on { 0.0 } else { 3.0 * s }, ink, 1.0));
    let (hx, hy, hw, hh) = r(x + 5.0, cy - 1.0, size - 10.0, 2.0);
    quads.push(Quad::solid(hx, hy, hw, hh, ink, 1.0));
    if plus {
        let (vx, vy, vw, vh) = r(x + size / 2.0 - 1.0, cy - 4.0, 2.0, 8.0);
        quads.push(Quad::solid(vx, vy, vw, vh, ink, 1.0));
    }
    quads
}

/// The scale bar's rail.
pub fn scale_rail(c: &Ctx, x: f32, cy: f32, w: f32) -> Vec<Quad> {
    let s = c.s;
    let (lx, ly, lw, lh) = ((x * s).round(), ((cy - 1.0) * s).round(), (w * s).round(), (2.0 * s).round());
    vec![Quad::solid(lx, ly, lw, lh.max(px(2.0, s)), c.t.ink2, 1.0)]
}

/// A tick on the scale bar: this page's tallest, one pointed at taller.
pub fn scale_tick(c: &Ctx, x: f32, cy: f32, here: bool, lit: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let (tall, wide, ink): (f32, f32, Rgb) = if here { (16.0, 3.0, t.ink_bright) } else if lit { (14.0, 2.0, t.ink_bright) } else { (10.0, 2.0, t.ink2) };
    let (tx, ty, tw, th) = (((x - (wide / 2.0).floor()) * s).round(), ((cy - tall / 2.0) * s).round(), (wide * s).round(), (tall * s).round());
    vec![Quad::solid(tx, ty, tw.max(px(1.0, s)), th, ink, 1.0)]
}

/// A box: `fill`, edged in `edge`, on whole pixels.
pub fn framed(c: &Ctx, r: Rect, fill: Rgb, edge: Rgb) -> Vec<Quad> {
    let (x, y, w, h) = c.round(r);
    vec![Quad::solid(x, y, w, h, fill, 1.0), Quad::outline(x, y, w, h, 0.01, px(1.0, c.s), 0.0, edge, 1.0)]
}

/// The preview's box: the die's ground with a frame, like the key.
pub fn preview(c: &Ctx, r: Rect) -> Vec<Quad> {
    let s = c.s;
    let (x, y, w, h) = c.round(r);
    vec![Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, c.t.die, 1.0), Quad::outline(x, y, w, h, 0.01, px(1.0, s), 0.0, c.t.frame, 1.0)]
}

/// A tooltip's box.
pub fn tooltip(c: &Ctx, r: Rect) -> Vec<Quad> {
    framed(c, r, c.t.board, c.t.rule)
}

/// The side panel's heading: its ground, and the panel's inner divider rule down
/// to `bottom` (the window's foot): left edge when right-docked, right edge when
/// left-docked (`r.x == 0.0`).
pub fn heading(c: &Ctx, r: Rect, bottom: f32) -> Vec<Quad> {
    let s = c.s;
    let divider_x = if r.x == 0.0 {
        (r.right() * s).round() - px(1.0, s)
    } else {
        (r.x * s).round()
    };
    vec![
        Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), c.t.bench, 1.0),
        Quad::solid(divider_x, (r.y * s).round(), px(1.0, s), ((bottom - r.y) * s).round(), c.t.rule, 1.0),
    ]
}

/// The rule under the heading (drawn after its words).
pub fn heading_rule(c: &Ctx, r: Rect) -> Vec<Quad> {
    let s = c.s;
    vec![Quad::solid((r.x * s).round(), (r.bottom() * s).round() - px(1.0, s), (r.w * s).round(), px(1.0, s), c.t.rule, 1.0)]
}

/// A source line lit: an edge round it and a bar before it, in the focus
/// colour (no fill, so the words keep their contrast).
pub fn source_lit(c: &Ctx, row: Rect, a: f32) -> Vec<Quad> {
    let s = c.s;
    let (rx, ry, rw, rh) = c.round(row);
    vec![Quad::outline(rx, ry, rw, rh, 3.0 * s, px(1.0, s), 0.0, c.t.focus, a), Quad::solid(rx, ry, px(3.0, s), rh, c.t.focus, a)]
}

/// A panel's ground in `fill`, with a rule along its top.
pub fn ruled(c: &Ctx, r: Rect, fill: Rgb) -> Vec<Quad> {
    let s = c.s;
    let (x, y, w, h) = c.round(r);
    vec![Quad::solid(x, y, w, h, fill, 1.0), Quad::solid(x, y, w, px(1.0, s), c.t.rule, 1.0)]
}

/// An agent's card: edged in the running lamp's colour while it runs.
pub fn card(c: &Ctx, r: Rect, running: bool) -> Vec<Quad> {
    framed(c, r, c.t.bench2, if running { c.t.lamp_running } else { c.t.rule })
}

/// A register light dark, drawn over a lit one.
pub fn register_off(c: &Ctx, cx: f32, y: f32, light: f32) -> Vec<Quad> {
    let s = c.s;
    vec![Quad::square(cx * s, y * s, (light * s).round(), c.t.bench2, 1.0), Quad::square(cx * s, y * s, (light * s).round(), c.t.lamp_off, 0.7)]
}

/// A box over the map: the window dimmed, the box, its edge.
pub fn modal(c: &Ctx, r: Rect, window: (f32, f32)) -> Vec<Quad> {
    let s = c.s;
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    vec![
        Quad::solid(0.0, 0.0, window.0, window.1, c.t.bench, 0.6),
        Quad::solid(x * s, y * s, w * s, h * s, c.t.board, 1.0),
        Quad::outline((x * s).round(), (y * s).round(), (w * s).round(), (h * s).round(), 0.01, px(1.0, s), 0.0, c.t.focus, 1.0),
    ]
}

/// The chosen row: raised, with a focus bar down its left.
pub fn row_lit(c: &Ctx, r: Rect) -> Vec<Quad> {
    let s = c.s;
    vec![Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, c.t.raised, 1.0), Quad::solid(r.x * s, r.y * s, px(2.0, s), r.h * s, c.t.focus, 1.0)]
}

/// A settings value: filled when it's the one set, else an outline.
pub fn setting_chip(c: &Ctx, r: Rect, on: bool) -> Vec<Quad> {
    let (x, y, w, h) = c.round(r);
    if on {
        vec![Quad::solid(x, y, w, h, c.t.selected, 1.0)]
    } else {
        vec![Quad::outline(x, y, w, h, 0.01, px(1.0, c.s), 0.0, c.t.rule, 1.0)]
    }
}

// The bottom panel's parts (`scene/panel.rs` lays them out and puts the
// words).

/// The panel's ground: the bench, a rule along its top and a softer lip
/// under it.
pub fn panel(c: &Ctx, r: Rect) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let one = px(1.0, s);
    vec![
        Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), t.bench, 1.0),
        Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), one, t.rule, 1.0),
        Quad::solid((r.x * s).round(), (r.y * s).round() + one, (r.w * s).round(), one, t.bench2, 1.0),
    ]
}

/// The Just changed screen's glass, sunk into the panel.
pub fn panel_screen(c: &Ctx, r: Rect, _lines: usize) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    vec![
        Quad::rounded((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 3.0 * s, t.screen, 1.0),
        Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 3.0 * s, px(1.0, s), 0.0, t.kbd_edge, 0.8),
    ]
}

/// A key bank: its well `well`, and its tab in its bus colour, a small
/// square (or in the strip a bar down the well's left edge).
pub fn bank(c: &Ctx, well: Rect, tab: Rect, colour: Rgb, strip: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let one = px(1.0, s);
    let r = well;
    let mut quads = vec![
        Quad::rounded((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 4.0 * s, t.board, 1.0),
        Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 4.0 * s, one, 0.0, t.rule, 1.0),
    ];
    if strip {
        quads.push(Quad::solid((tab.x * s).round(), (tab.y * s).round(), (tab.w * s).round(), (tab.h * s).round(), colour, 1.0));
    } else {
        quads.push(Quad::square((tab.x + tab.w / 2.0) * s, (tab.y + tab.h / 2.0) * s, (tab.w * s).round(), colour, 1.0));
    }
    quads
}

/// A panel key: its base (the side you see under it), its top in its key
/// colour, and its lamp in the top right. Lifted: a lighter top, a lit edge.
/// Pressed: the top sinks onto its base. Dim: no plate, a faint edge, in
/// place.
pub fn panel_key(c: &Ctx, key: KeyCap) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let one = px(1.0, s);
    let radius = 4.0 * s;
    let r = key.rect;
    let look = super::CapLook::of_fill(t, if key.ctrl { t.kbd_ctrl } else { t.kbd });
    let top_h = r.h - key.depth;
    let (sink, lift) = match key.state {
        KeyState::Pressed => (key.depth, 0.0),
        KeyState::Lifted(k) => (0.0, k),
        KeyState::Rest | KeyState::Dim => (0.0, 0.0),
    };
    let top = Rect::new(r.x, r.y + sink, r.w, top_h);
    let p = |v: f32| (v * s).round();
    let mut quads = Vec::new();
    if key.state == KeyState::Dim {
        quads.push(Quad::outline(p(top.x), p(top.y), p(top.w), p(top.h), radius, one, 0.0, t.kbd_edge, 0.5));
    } else {
        if sink == 0.0 {
            quads.push(Quad::rounded(p(r.x), p(r.y + key.depth), p(r.w), p(top_h), radius, look.shadow, 1.0));
        }
        let fill = if key.state == KeyState::Pressed { look.pressed } else { crate::motion::breathe(look.rest, look.lifted, lift) };
        quads.push(Quad::rounded(p(top.x), p(top.y), p(top.w), p(top.h), radius, fill, 1.0));
        let edge = if key.state == KeyState::Pressed { t.kbd_edge } else { crate::motion::breathe(t.kbd_edge, look.highlight, look.edge_lift * lift) };
        quads.push(Quad::outline(p(top.x), p(top.y), p(top.w), p(top.h), radius, one, 0.0, edge, 1.0));
        if lift > 0.0 {
            quads.push(Quad::solid(p(top.x + 3.0), p(top.y) + one, p(top.w - 6.0), one, look.highlight, lift));
        }
    }
    if let Some(colour) = key.lamp {
        quads.extend(lamp(top.right() - 8.0, top.y + 8.0, 6.0, colour, key.state != KeyState::Dim, t, s));
    }
    quads
}

/// A panel key's inks: the word, then the key under it.
pub fn key_inks(t: &Theme, _ctrl: bool, state: KeyState) -> (Rgb, Rgb) {
    match state {
        KeyState::Dim => (t.dim, t.dim),
        KeyState::Lifted(k) => (crate::motion::breathe(t.ink, t.ink_bright, 0.5 * k), t.ink2),
        KeyState::Rest | KeyState::Pressed => (t.ink, t.ink2),
    }
}

/// The CTRL divider in `r`, round its word at `word`: a groove above and
/// below the stacked letters, or in the strip a faint box round the word.
pub fn ctrl_divider(c: &Ctx, r: Rect, word: Rect, strip: bool) -> Vec<Quad> {
    let (t, s) = (&c.t, c.s);
    let one = px(1.0, s);
    let mut quads = Vec::new();
    if strip {
        let b = Rect::new(word.x - 3.0, word.y - 2.0, word.w + 6.0, word.h + 4.0);
        quads.push(Quad::outline((b.x * s).round(), (b.y * s).round(), (b.w * s).round(), (b.h * s).round(), 0.01, one, 0.0, t.kbd_edge, 0.7));
        return quads;
    }
    let cx = r.x + r.w / 2.0;
    let mut groove = |from: f32, to: f32| {
        if to - from > 4.0 {
            quads.push(Quad::solid(((cx - 1.0) * s).round(), (from * s).round(), one * 2.0, ((to - from) * s).round(), t.rule, 1.0));
        }
    };
    groove(r.y, word.y - 3.0);
    groove(word.bottom() + 3.0, r.bottom());
    quads
}

/// How sure a link is, as its trace is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trace {
    /// Solid metal, one via per source (up to 4).
    Documented(usize),
    /// A serpentine resistor.
    Disputed,
    /// A blown fuse.
    False,
    /// No label: a dashed line, not routed.
    None,
    /// An agent's label, not yet confirmed: a hollow violet route.
    Agent,
}

/// What kind of page a cell is, as its outline is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    Plain,
    /// An input pin in the top edge: open (a gap) or answered (closed).
    Question { open: bool },
    /// Dashed: drawn, not yet built.
    Hunch,
    /// A clock input on the left edge (it holds a state).
    Position,
    /// A memory array in the corner.
    Work,
    /// A guard ring around it.
    Long,
    /// A power rail along its top.
    Topic,
}

/// A page's neighbourhood, for its mark: how many of each, up to a few.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mini {
    pub parents: usize,
    pub children: usize,
    pub jumps: usize,
    pub siblings: usize,
    /// The root's mark is a tiny Delve.
    pub root: bool,
}

/// The key's words for each trace build (`Look::key_traces`).
pub const KEY_TRACES: [(Trace, &str); 5] = [
    (Trace::Documented(2), "documented · via = source"),
    (Trace::Disputed, "disputed · a resistor"),
    (Trace::False, "false · a blown fuse"),
    (Trace::None, "no label · dashed"),
    (Trace::Agent, "agent's label · unconfirmed"),
];

/// The key's words for each kind's outline (`Look::key_kinds`).
pub const KEY_KINDS: [(Outline, &str); 6] = [
    (Outline::Question { open: true }, "question · a pin (open)"),
    (Outline::Hunch, "hunch · dashed"),
    (Outline::Position, "position · a clock notch"),
    (Outline::Work, "work · a memory grid"),
    (Outline::Long, "long note · a guard ring"),
    (Outline::Topic, "topic · a power rail"),
];

/// Whole physical pixels for a line `width` logical pixels wide.
pub fn px(width: f32, s: f32) -> f32 {
    (width * s).round().max(1.0)
}

fn at(p: [f32; 2], s: f32) -> [f32; 2] {
    [p[0] * s, p[1] * s]
}

/// A crisp axis-aligned run: snaps the shared coordinate of a horizontal
/// or vertical piece so a 1-px line lands on whole pixels.
fn snapped(points: &[[f32; 2]], width: f32, s: f32) -> Vec<[f32; 2]> {
    let mut out: Vec<[f32; 2]> = points.iter().map(|p| at(*p, s)).collect();
    for i in 0..out.len().saturating_sub(1) {
        let (a, b) = (out[i], out[i + 1]);
        if (a[1] - b[1]).abs() < 0.01 {
            let y = gpu::snap_line(a[1], width);
            out[i][1] = y;
            out[i + 1][1] = y;
        } else if (a[0] - b[0]).abs() < 0.01 {
            let x = gpu::snap_line(a[0], width);
            out[i][0] = x;
            out[i + 1][0] = x;
        }
    }
    out
}

/// A bus: metal `width` wide through `points`, square-ended.
pub fn bus(points: &[[f32; 2]], width: f32, colour: Rgb, s: f32) -> Vec<Quad> {
    let w = px(width, s);
    gpu::polyline(&snapped(points, w, s), Stroke::new(w).cap(Cap::Square), colour, 1.0)
}

/// A pulse moving along a bus from its first point to its last (only while
/// an agent works there), its dashes `phase` logical pixels in.
pub fn pulse(points: &[[f32; 2]], phase: f32, colour: Rgb, s: f32) -> Vec<Quad> {
    let w = px(3.0, s);
    let stroke = Stroke::new(w).dashed(8.0 * s, 52.0 * s).phase(phase * s).moving(120.0 * s);
    gpu::polyline(&snapped(points, w, s), stroke, colour, 0.9)
}

/// The breath's glow round a bus: two soft, wider strokes in its colour
/// under it, `strength` 0 (none) to 1 (the top of a breath).
pub fn halo(points: &[[f32; 2]], width: f32, colour: Rgb, strength: f32, s: f32) -> Vec<Quad> {
    let mut out = Vec::new();
    if strength <= 0.0 {
        return out;
    }
    let pts: Vec<[f32; 2]> = points.iter().map(|p| at(*p, s)).collect();
    for (extra, alpha) in [(crate::motion::IDLE_GLOW_WIDTH, 0.5), (crate::motion::IDLE_GLOW_WIDTH / 2.0, 1.0)] {
        let w = px(width + extra, s);
        out.extend(gpu::polyline(&pts, Stroke::new(w).cap(Cap::Round), colour, crate::motion::IDLE_GLOW * alpha * strength));
    }
    out
}

/// The short trace from a bus (`from`) to a cell's mark (`to`), built to
/// say how sure the link is. `metal` is the bus's colour.
pub fn trace(from: [f32; 2], to: [f32; 2], kind: Trace, metal: Rgb, t: &Theme, s: f32) -> Vec<Quad> {
    let mut out = Vec::new();
    match kind {
        Trace::Documented(sources) => {
            let w = px(5.0, s);
            out.extend(gpu::polyline(&snapped(&[from, to], w, s), Stroke::new(w), metal, 1.0));
            // Vias after their trace, one per source, evenly along it.
            let n = sources.min(4);
            for i in 0..n {
                let p = gpu::along(from, to, (i as f32 + 1.0) / (n as f32 + 1.0), 0.0);
                out.push(Quad::square(p[0] * s, p[1] * s, px(3.0, s), t.via, 1.0));
            }
        }
        Trace::Disputed => {
            let w = px(1.5, s);
            let points: Vec<[f32; 2]> = gpu::meander(from, to, 3.5, 3).into_iter().map(|p| at(p, s)).collect();
            out.extend(gpu::polyline(&points, Stroke::new(w), metal, 1.0));
        }
        Trace::False => {
            let w = px(2.0, s);
            for (a, b) in gpu::broken(from, to, 7.0) {
                out.extend(gpu::polyline(&snapped(&[a, b], w, s), Stroke::new(w), t.trace_false, 1.0));
            }
            // The burst: two short slashes across the gap.
            let mid = gpu::along(from, to, 0.5, 0.0);
            for side in [-1.0f32, 1.0] {
                let a = gpu::along(from, to, 0.5, 4.0 * side);
                let b = [mid[0] + (a[0] - mid[0]) * 0.3 + 2.0 * side, mid[1] + (a[1] - mid[1]) * 0.3 - 2.0 * side];
                out.push(Quad::segment(at(a, s), at(b, s), Stroke::new(px(1.0, s)).cap(Cap::Round), t.trace_false, 1.0));
            }
        }
        Trace::None => {
            let w = px(1.0, s);
            out.extend(gpu::polyline(&snapped(&[from, to], w, s), Stroke::new(w).dashed(4.0 * s, 3.0 * s), t.trace_none, 1.0));
        }
        Trace::Agent => {
            let w = px(6.0, s);
            out.extend(gpu::polyline(&snapped(&[from, to], w, s), Stroke::new(w).hollow(px(1.0, s)).cap(Cap::Square), t.agent, 1.0));
        }
    }
    out
}

/// A review row's route, `w` long from `x` at height `cy`: the agent's
/// hollow violet route while its label waits (`filled` None); once
/// confirmed, the route in the done colour, filled solid from the left
/// `filled` of the way (0 to 1; it fills in over a moment).
pub fn route(x: f32, cy: f32, w: f32, filled: Option<f32>, t: &Theme, s: f32) -> Vec<Quad> {
    let (from, to) = ([x, cy], [x + w, cy]);
    match filled {
        None => trace(from, to, Trace::Agent, t.agent, t, s),
        Some(f) => {
            let width = px(6.0, s);
            let mut out = gpu::polyline(&snapped(&[from, to], width, s), Stroke::new(width).hollow(px(1.0, s)).cap(Cap::Square), t.lamp_done, 1.0);
            let f = f.clamp(0.0, 1.0);
            if f > 0.0 {
                // The fill, inside the edge: a square-capped stroke reaches
                // half its width past each end, as the outline does.
                out.extend(gpu::polyline(&snapped(&[from, [x + w * f, cy]], width, s), Stroke::new(width).cap(Cap::Square), t.lamp_done, 1.0));
            }
            out
        }
    }
}

/// A review row's switch, 30 wide from `x`, centred on `cy`: off under a
/// closed guard (still the agent's), or flipped on with the guard lifted
/// (confirmed, yours now). The row's words say the same.
pub fn review_switch(x: f32, cy: f32, on: bool, t: &Theme, s: f32) -> Vec<Quad> {
    let px = |w: f32| px(w, s);
    let r = |x: f32, y: f32, w: f32, h: f32| ((x * s).round(), (y * s).round(), (w * s).round(), (h * s).round());
    let mut out = Vec::new();
    let (tx, ty, tw, th) = r(x, cy - 6.0, 30.0, 12.0);
    out.push(Quad::outline(tx, ty, tw, th, 0.01, px(1.0), 0.0, t.ink2, 1.0));
    let lever = if on { x + 30.0 - 11.0 } else { x + 1.0 };
    let (lx, ly, lw, lh) = r(lever, cy - 5.0, 10.0, 10.0);
    out.push(Quad::solid(lx, ly, lw, lh, if on { t.new_ink } else { t.lamp_off }, 1.0));
    if on {
        // The guard, lifted: its lid stands up above the switch.
        let (gx, gy, gw, gh) = r(x - 3.0, cy - 15.0, 36.0, 3.0);
        out.push(Quad::solid(gx, gy, gw, gh, t.guard, 1.0));
    } else {
        let (gx, gy, gw, gh) = r(x - 3.0, cy - 9.0, 36.0, 18.0);
        out.push(Quad::outline(gx, gy, gw, gh, 0.01, px(2.0), 0.0, t.guard, 1.0));
    }
    out
}

/// A cell: its plate filled, its outline built for its kind. `edge` is the
/// outline's colour; `dashed` draws it dashed (a hunch, or outside the lens).
pub fn cell(r: Rect, outline: Outline, fill: Rgb, edge: Rgb, width: f32, dashed: bool, s: f32) -> Vec<Quad> {
    let w = px(width, s);
    let (x, y, cw, ch) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
    let mut out = vec![Quad::solid(x, y, cw, ch, fill, 1.0)];
    let dash = if dashed || outline == Outline::Hunch { (4.0 * s).round() } else { 0.0 };
    out.push(Quad::outline(x, y, cw, ch, 0.01, w, dash, edge, 1.0));
    out.extend(kind_marks(r, outline, fill, edge, s));
    out
}

/// What sets one kind's outline apart from a plain cell's.
pub fn kind_marks(r: Rect, outline: Outline, fill: Rgb, edge: Rgb, s: f32) -> Vec<Quad> {
    let mut out = Vec::new();
    let w = px(1.0, s);
    match outline {
        Outline::Plain | Outline::Hunch => {}
        Outline::Question { open } => {
            // A pin up out of the top edge, 30% along: through a gap (open)
            // or sitting on the closed edge (answered).
            let x = r.x + r.w * 0.3;
            if open {
                out.push(Quad::solid(((x - 5.0) * s).round(), (r.y * s).round() - w, (10.0 * s).round(), w * 3.0, fill, 1.0));
            }
            out.push(Quad::segment(at([x, r.y + if open { 3.0 } else { 0.0 }], s), at([x, r.y - 7.0], s), Stroke::new(px(2.0, s)), edge, 1.0));
            if open {
                out.push(Quad::ring(x * s, (r.y - 8.0) * s, (5.0 * s).round(), w, edge, 1.0));
            } else {
                out.push(Quad::square(x * s, (r.y - 8.0) * s, (5.0 * s).round(), edge, 1.0));
            }
        }
        Outline::Position => {
            // The flip-flop's clock: a small wedge in from the left edge.
            let (cy, d) = (r.y + r.h / 2.0, 6.0);
            let points = [[r.x, cy - d], [r.x + d, cy], [r.x, cy + d]];
            out.extend(gpu::polyline(&points.map(|p| at(p, s)), Stroke::new(px(1.5, s)), edge, 1.0));
        }
        Outline::Work => {
            // A memory array: a 4 × 2 grid of cells in the bottom-right corner.
            let (cell, gap) = (3.0, 2.0);
            for row in 0..2 {
                for col in 0..4 {
                    let cx = r.right() - 6.0 - (3 - col) as f32 * (cell + gap) - cell / 2.0;
                    let cy = r.bottom() - 6.0 - (1 - row) as f32 * (cell + gap) - cell / 2.0;
                    out.push(Quad::square_outline(cx * s, cy * s, (cell * s).round().max(2.0), w, edge, 1.0));
                }
            }
        }
        Outline::Long => {
            let g = r.inset(-4.0);
            out.push(Quad::outline((g.x * s).round(), (g.y * s).round(), (g.w * s).round(), (g.h * s).round(), 0.01, w, 0.0, edge, 0.8));
        }
        Outline::Topic => {
            out.push(Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), px(4.0, s), edge, 1.0));
        }
    }
    out
}

/// A page's mark: its own neighbourhood in miniature, inside `r`.
pub fn mark(r: Rect, mini: Mini, t: &Theme, frame: Rgb, s: f32) -> Vec<Quad> {
    let mut out = vec![Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), t.die, 1.0)];
    out.push(Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 0.01, px(1.0, s), 0.0, frame, 1.0));
    let u = r.w / 26.0;
    let line = px(1.0, s);
    if mini.root {
        // A tiny Delve: the top bar, the die with its hub, the side panel.
        let inner = r.inset(3.0 * u);
        out.push(Quad::solid((inner.x * s).round(), (inner.y * s).round(), (inner.w * s).round(), px(2.0 * u, s), t.ink2, 1.0));
        let side = Rect::new(inner.right() - inner.w * 0.3, inner.y + 4.0 * u, inner.w * 0.3, inner.h - 4.0 * u);
        out.push(Quad::outline((side.x * s).round(), (side.y * s).round(), (side.w * s).round(), (side.h * s).round(), 0.01, line, 0.0, t.ink2, 1.0));
        let hub = Rect::new(inner.x + inner.w * 0.2, inner.y + inner.h * 0.45, inner.w * 0.3, 4.0 * u);
        out.push(Quad::solid((hub.x * s).round(), (hub.y * s).round(), (hub.w * s).round(), (hub.h * s).round(), t.hub_edge, 1.0));
        out.push(Quad::solid(((hub.x + hub.w / 2.0) * s).round(), ((inner.y + 4.0 * u) * s).round(), line, ((hub.y - inner.y - 4.0 * u) * s).round().max(1.0), t.bus_parents, 1.0));
        return out;
    }
    let (cx, cy) = r.mid();
    let hub = (7.0 * u, 5.0 * u);
    // Lines from the hub to each dot, then the dots, then the hub.
    let dots = |n: usize, most: usize| n.min(most);
    let mut lines = Vec::new();
    let mut points = Vec::new();
    let row = |n: usize, y: f32, colour: Rgb, lines: &mut Vec<([f32; 2], [f32; 2], Rgb)>, points: &mut Vec<([f32; 2], Rgb)>| {
        for i in 0..n {
            let x = cx + (i as f32 - (n - 1) as f32 / 2.0) * 5.0 * u;
            lines.push(([cx, cy], [x, y], colour));
            points.push(([x, y], colour));
        }
    };
    row(dots(mini.parents, 3), r.y + 5.0 * u, t.bus_parents, &mut lines, &mut points);
    row(dots(mini.children, 4), r.bottom() - 5.0 * u, t.bus_children, &mut lines, &mut points);
    for (n, x, colour) in [(dots(mini.jumps, 3), r.x + 5.0 * u, t.bus_jumps), (dots(mini.siblings, 3), r.right() - 5.0 * u, t.bus_beside)] {
        for i in 0..n {
            let y = cy + (i as f32 - (n - 1) as f32 / 2.0) * 5.0 * u;
            lines.push(([cx, cy], [x, y], colour));
            points.push(([x, y], colour));
        }
    }
    for (a, b, colour) in lines {
        // Straight down (or across) then to the dot, like a bus.
        let bend = if (b[1] - a[1]).abs() > (b[0] - a[0]).abs() { [a[0], (a[1] + b[1]) / 2.0] } else { [(a[0] + b[0]) / 2.0, a[1]] };
        let path = if (b[1] - a[1]).abs() > (b[0] - a[0]).abs() { vec![a, bend, [b[0], bend[1]], b] } else { vec![a, bend, [bend[0], b[1]], b] };
        out.extend(gpu::polyline(&snapped(&path, line, s), Stroke::new(line), colour, 0.85));
    }
    for (p, colour) in points {
        out.push(Quad::square(p[0] * s, p[1] * s, (3.0 * u * s).round().max(2.0), colour, 1.0));
    }
    out.push(Quad::solid(((cx - hub.0 / 2.0) * s).round(), ((cy - hub.1 / 2.0) * s).round(), (hub.0 * s).round(), (hub.1 * s).round(), t.hub_edge, 1.0));
    out
}

/// A lamp: a small square light, lit or dark (`lit` false draws it hollow).
pub fn lamp(cx: f32, cy: f32, size: f32, colour: Rgb, lit: bool, t: &Theme, s: f32) -> Vec<Quad> {
    if lit {
        vec![Quad::square(cx * s, cy * s, (size * s).round(), colour, 1.0)]
    } else {
        vec![Quad::square(cx * s, cy * s, (size * s).round(), t.lamp_off, 1.0), Quad::square(cx * s, cy * s, ((size - 3.0) * s).round(), t.board, 1.0)]
    }
}

/// The register: `total` lights in a row from `x`, the first `lit` on.
#[allow(clippy::too_many_arguments)] // Reads like the other parts.
pub fn register(x: f32, y: f32, light: f32, gap: f32, lit: usize, total: usize, on: Rgb, t: &Theme, s: f32) -> Vec<Quad> {
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let cx = x + i as f32 * (light + gap) + light / 2.0;
        let colour = if i < lit { on } else { t.lamp_off };
        out.push(Quad::square(cx * s, y * s, (light * s).round(), colour, if i < lit { 1.0 } else { 0.7 }));
    }
    out
}

/// The microscope's objective turret: a disc with four lenses round it,
/// turned so the one in use (`turn`, 0 to 3) is on top and lit.
pub fn turret(cx: f32, cy: f32, size: f32, turn: usize, t: &Theme, s: f32) -> Vec<Quad> {
    let mut out = vec![Quad::ring(cx * s, cy * s, (size * s).round(), px(1.5, s), t.ink2, 1.0)];
    for i in 0..4 {
        let angle = std::f32::consts::FRAC_PI_2 * ((i + 4 - turn % 4) % 4) as f32 - std::f32::consts::FRAC_PI_2;
        let (x, y) = (cx + angle.cos() * size * 0.28, cy + angle.sin() * size * 0.28);
        let lit = i == turn % 4;
        out.push(Quad::circle(x * s, y * s, (size * if lit { 0.3 } else { 0.22 } * s).round(), if lit { t.focus } else { t.ink2 }, 1.0));
    }
    out.push(Quad::circle(cx * s, cy * s, (size * 0.14 * s).round().max(2.0), t.ink2, 1.0));
    out
}

/// The chip icon by the name: a die with pins on all four sides.
pub fn chip(x: f32, y: f32, size: f32, t: &Theme, s: f32) -> Vec<Quad> {
    let body = Rect::new(x + size * 0.2, y + size * 0.2, size * 0.6, size * 0.6);
    let mut out = vec![Quad::outline((body.x * s).round(), (body.y * s).round(), (body.w * s).round(), (body.h * s).round(), 0.01, px(1.5, s), 0.0, t.bus_parents, 1.0)];
    out.push(Quad::square((body.x + body.w / 2.0) * s, (body.y + body.h / 2.0) * s, (size * 0.22 * s).round(), t.bus_parents, 1.0));
    for i in 0..3 {
        let o = body.x + body.w * (0.2 + 0.3 * i as f32);
        let p = body.y + body.h * (0.2 + 0.3 * i as f32);
        out.push(Quad::solid((o * s).round(), (y * s).round(), px(1.5, s), (size * 0.2 * s).round(), t.bus_parents, 1.0));
        out.push(Quad::solid((o * s).round(), (body.bottom() * s).round(), px(1.5, s), (size * 0.2 * s).round(), t.bus_parents, 1.0));
        out.push(Quad::solid((x * s).round(), (p * s).round(), (size * 0.2 * s).round(), px(1.5, s), t.bus_parents, 1.0));
        out.push(Quad::solid((body.right() * s).round(), (p * s).round(), (size * 0.2 * s).round(), px(1.5, s), t.bus_parents, 1.0));
    }
    out
}

/// Squares within squares, `levels` deep: how far in you are.
pub fn nested(x: f32, y: f32, size: f32, levels: usize, t: &Theme, s: f32) -> Vec<Quad> {
    let mut out = Vec::new();
    let n = levels.clamp(1, 4);
    for i in 0..n {
        let r = Rect::new(x, y, size, size).inset(i as f32 * size / (2.0 * n as f32 + 1.0));
        out.push(Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 0.01, px(1.0, s), 0.0, if i + 1 == n { t.ink } else { t.ink2 }, 1.0));
    }
    out
}

/// The fill's grid at scale `s`, in physical pixels: the step between
/// dots, the offset to a dot in its cell, and a dot's side. The ripple's
/// shader finds each dot from these.
pub fn fill_grid(s: f32) -> (u32, u32, u32) {
    ((14.0 * s).round().max(4.0) as u32, (5.0 * s).round() as u32, (4.0 * s).round().max(1.0) as u32)
}

/// The dummy metal fill on the die: a mask of small squares every 14 px,
/// white on nothing, the size of the die in physical pixels.
pub fn fill_mask(w: u32, h: u32, s: f32) -> crate::text::Bitmap {
    let mut bitmap = crate::text::Bitmap::filled(w.max(1), h.max(1), [0, 0, 0, 0]);
    let (step, off, side) = fill_grid(s);
    for y in 0..h {
        if (y % step) < off || (y % step) >= off + side {
            continue;
        }
        for x in 0..w {
            if (x % step) >= off && (x % step) < off + side {
                let at = ((y * w + x) * 4) as usize;
                bitmap.data[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    bitmap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Palette;

    #[test]
    fn every_trace_draws_something_and_documented_has_its_vias() {
        let t = Palette::Dark.theme();
        for kind in [Trace::Documented(0), Trace::Documented(3), Trace::Disputed, Trace::False, Trace::None, Trace::Agent] {
            assert!(!trace([10.0, 10.0], [10.0, 40.0], kind, t.bus_children, &t, 1.0).is_empty(), "{kind:?}");
        }
        let vias = |n| trace([10.0, 10.0], [10.0, 40.0], Trace::Documented(n), t.bus_children, &t, 1.0).iter().filter(|q| q.segment.is_none()).count();
        assert_eq!(vias(0), 0);
        assert_eq!(vias(3), 3);
        assert_eq!(vias(9), 4, "up to four");
    }

    #[test]
    fn the_breaths_glow_is_there_only_while_breathing() {
        let line = [[0.0, 0.0], [100.0, 0.0]];
        assert!(halo(&line, 4.0, [200, 100, 180], 0.0, 1.0).is_empty(), "at rest: none");
        let glow = halo(&line, 4.0, [200, 100, 180], 1.0, 1.0);
        assert!(!glow.is_empty(), "at the top: a glow");
    }

    #[test]
    fn the_mark_grows_with_the_neighbourhood() {
        let t = Palette::Light.theme();
        let r = Rect::new(0.0, 0.0, 26.0, 26.0);
        let few = mark(r, Mini { parents: 1, ..Mini::default() }, &t, t.cell_edge, 1.0).len();
        let many = mark(r, Mini { parents: 2, children: 4, jumps: 1, siblings: 2, root: false }, &t, t.cell_edge, 1.0).len();
        assert!(many > few);
        let root = mark(r, Mini { root: true, ..Mini::default() }, &t, t.cell_edge, 1.0);
        assert!(root.len() >= 4);
    }

    #[test]
    fn the_fill_mask_has_squares() {
        let m = fill_mask(28, 28, 1.0);
        let lit = m.data.chunks(4).filter(|p| p[3] > 0).count();
        assert_eq!(lit, 4 * 16, "four 4×4 squares in 28×28");
    }

    #[test]
    fn heading_divider_flips_to_right_edge_when_left_docked() {
        let c = Ctx::new(Palette::Dark.theme(), 1.0);
        let right_docked = heading(&c, Rect::new(1040.0, 40.0, 400.0, 56.0), 800.0);
        assert_eq!(right_docked[1].rect[0], 1040.0, "right-docked divider sits on the left edge");
        let left_docked = heading(&c, Rect::new(0.0, 40.0, 400.0, 56.0), 800.0);
        assert_eq!(left_docked[1].rect[0], 399.0, "left-docked divider sits on side.right() - 1.0");
    }
}
