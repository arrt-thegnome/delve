//! Default look (Deep Obsidian): Delve's clean modern look, dark and light,
//! with rounded cards, subtle drop shadows, dot grid, and curved or orthogonal
//! connectors driven by `[shape]` in the theme file.

pub use super::default_routes::route_points;
use super::default_routes::{point_along, scale_pts, slice_path};
#[cfg(test)]
use super::Connectors;
use super::{default_icons, px, Ctx, KeyCap, KeyState, KeyWords, LabelWords, Look, Mini, Outline, Plate, PlateInks, PlateState, PlateWords, Style, Trace};
use crate::gpu::{self, Cap, Picture, Quad, Stroke};
use crate::plex::Rect;
use crate::theme::{Palette, Rgb, Theme};

#[cfg(test)]
#[path = "default_tests.rs"]
mod tests;

/// Delve's Default look (Deep Obsidian).
pub struct DefaultLook;

/// Bundled Noto Sans faces so Deep Obsidian never falls back to Liberation Sans
/// on machines without Inter or Noto Sans installed.
const BUNDLED: &[&[u8]] = &[
    include_bytes!("../../../../share/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../../../../share/fonts/NotoSans-Bold.ttf"),
];

const SHADOW_DARK: Rgb = [0, 0, 0];
const SHADOW_LIGHT: Rgb = [30, 40, 80];

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}

/// Subtle tactile bottom lip under interactive keys.
fn key_lip(t: &Theme) -> (Rgb, f32) {
    match t.palette {
        Palette::Dark => (SHADOW_DARK, 0.34),
        Palette::Light => (t.kbd_edge, 0.36),
    }
}

/// Shadow colour and opacity: deeper black in dark mode, soft indigo tint in light mode.
fn shadow_rgb(t: &Theme) -> (Rgb, f32) {
    match t.palette {
        Palette::Dark => (SHADOW_DARK, 0.36),
        Palette::Light => (SHADOW_LIGHT, 0.12),
    }
}

/// Clamped physical corner radius for a box `w` × `h` physical px.
fn corner(c: &Ctx, scale: f32, w: f32, h: f32) -> f32 {
    let r = (c.t.shape.corner_radius * scale * c.s).max(0.01);
    r.min(w.min(h) * 0.45).max(0.01)
}

/// Soft drop shadow under a card or floating box (`x, y, w, h` physical px).
fn drop_shadow(c: &Ctx, x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Quad> {
    let s = c.s;
    let (rgb, a) = shadow_rgb(&c.t);
    vec![
        Quad::rounded(x, y + 4.0 * s, w, h, r, rgb, a * 0.55),
        Quad::outline(x - 6.0 * s, y - 2.0 * s, w + 12.0 * s, h + 14.0 * s, r + 6.0 * s, 8.0 * s, 0.0, rgb, a).feather(),
    ]
}

/// Bus width scaled from `c.t.shape.connector_width` and the requested `width`.
fn bus_width(c: &Ctx, width: f32) -> f32 {
    let base = c.t.shape.connector_width.max(0.75);
    let scale = (width / 3.0).clamp(0.75, 2.2);
    px((base * scale).max(1.0), c.s)
}

/// Key traces legend wording for Default look.
const KEY_TRACES: [(Trace, &str); 5] = [
    (Trace::Documented(2), "documented · dot = source"),
    (Trace::Disputed, "disputed · dashed + diamond"),
    (Trace::False, "false · broken"),
    (Trace::None, "no label · dotted"),
    (Trace::Agent, "agent's label · unconfirmed"),
];

impl Look for DefaultLook {
    fn style(&self) -> Style {
        Style::Default
    }

    fn palette(&self, palette: Palette) -> Option<Theme> {
        Some(crate::themes::built_in_obsidian(palette))
    }

    fn bundled_fonts(&self) -> &'static [&'static [u8]] {
        BUNDLED
    }

    fn label_words(&self) -> LabelWords {
        LabelWords { sentence: true, italic: false, ink: None, screen_mark: None }
    }

    fn label_words_read(&self) -> bool {
        true
    }

    fn key_words(&self) -> KeyWords {
        KeyWords { centred: true, bold: false }
    }

    fn key_words_read(&self) -> bool {
        true
    }

    fn plate_words(&self) -> PlateWords {
        PlateWords { centred: false, bold: false, kind_under: false }
    }

    fn key_traces(&self) -> [(Trace, &'static str); 5] {
        KEY_TRACES
    }

    fn key_parts(&self) -> &'static [(&'static str, Outline, &'static str)] {
        default_icons::KEY_PARTS
    }

    // ----- Top bar -----

    fn top_bar(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        vec![Quad::solid(x, y, w, h, c.t.bench, 1.0)]
    }

    fn top_rule(&self, c: &Ctx, top: Rect) -> Vec<Quad> {
        let s = c.s;
        vec![Quad::solid(0.0, (top.bottom() * s).round() - px(1.0, s), (top.w * s).round(), px(1.0, s), c.t.rule, 1.0)]
    }

    fn brand(&self, c: &Ctx, x: f32, y: f32, size: f32) -> Vec<Quad> {
        default_icons::brand(c, x, y, size)
    }

    fn lens_knob(&self, c: &Ctx, cx: f32, cy: f32, size: f32, turn: usize) -> Vec<Quad> {
        default_icons::lens_knob(c, cx, cy, size, turn)
    }

    fn depth(&self, c: &Ctx, x: f32, y: f32, size: f32, levels: usize) -> Vec<Quad> {
        default_icons::depth(c, x, y, size, levels)
    }

    fn word_button(&self, c: &Ctx, r: Rect, lit: bool, ink: Rgb) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.6, w, h);
        let dark = c.t.palette == Palette::Dark;
        if lit {
            let fill = mix(c.t.raised, ink, if dark { 0.14 } else { 0.10 });
            vec![Quad::rounded(x, y, w, h, rad, fill, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, ink, 0.50)]
        } else {
            let alpha = if dark { 0.65 } else { 0.62 };
            vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, alpha)]
        }
    }

    fn held(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.6, w, h);
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 4.0 * c.s, c.t.focus, 1.0)]
    }

    fn key_cap(&self, c: &Ctx, r: Rect, lift: f32, down: bool) -> Vec<Quad> {
        let (t, s) = (&c.t, c.s);
        let sunk = if down { 1.0 } else { 0.0 };
        let (x, y, w, h) = c.round(Rect::new(r.x, r.y + sunk, r.w, r.h));
        let rad = corner(c, 0.55, w, h);
        let fill = if down { t.bench } else { crate::motion::breathe(t.kbd, t.raised, lift) };
        let (edge, edge_a) = if lift > 0.0 && !down { (t.hub_ring, 0.78) } else { (t.rule, 0.64) };
        let mut out = Vec::with_capacity(3);
        if !down {
            let (lip_rgb, lip_a) = key_lip(t);
            let lip = (1.5 * s).round().max(1.0);
            out.push(Quad::rounded(x, y + lip, w, h, rad, lip_rgb, lip_a));
        }
        out.push(Quad::rounded(x, y, w, h, rad, fill, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(1.0, s), 0.0, edge, edge_a));
        out
    }

    fn line_switch(&self, c: &Ctx, r: Rect, k: f32) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        let rad = (h * 0.5).max(2.0);
        let knob_d = (r.h - 6.0).max(8.0);
        let kx = r.x + 3.0 + k * (r.w - knob_d - 6.0);
        let ky = r.y + r.h * 0.5;
        let dot_colour = if k < 0.5 { c.t.label_documented } else { c.t.ink2 };
        vec![
            Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0),
            Quad::outline(x, y, w, h, rad, px(1.0, s), 0.0, c.t.rule, 0.62),
            Quad::circle((kx + knob_d * 0.5) * s, ky * s, (knob_d * s).round(), dot_colour, 1.0),
        ]
    }

    // ----- The map (die) -----

    fn die_fill(&self, w: u32, h: u32, s: f32) -> Option<crate::text::Bitmap> {
        // Subtle 2×2 dots on the 14 px ripple grid (aligned with silicon::fill_grid).
        let mut bitmap = crate::text::Bitmap::filled(w.max(1), h.max(1), [0, 0, 0, 0]);
        let (step, off, side) = super::silicon::fill_grid(s);
        let dot = (2.0 * s).round().max(1.0) as u32;
        let pad = side.saturating_sub(dot) / 2;
        let start = off + pad;
        for y in 0..h {
            if (y % step) < start || (y % step) >= start + dot {
                continue;
            }
            for x in 0..w {
                if (x % step) >= start && (x % step) < start + dot {
                    let at = ((y * w + x) * 4) as usize;
                    bitmap.data[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        Some(bitmap)
    }

    fn die_ground(&self, c: &Ctx, die: Rect, fill: Option<&Picture>) -> Vec<Quad> {
        let (x, y, w, h) = c.round(die);
        let mut quads = vec![Quad::solid(x, y, w, h, c.t.die, 1.0)];
        if c.t.shape.dot_grid {
            if let Some(picture) = fill {
                quads.push(Quad::picture(x, y, w, h, picture, c.t.die_fill, 1.0).rippled());
            }
        }
        quads
    }

    fn trail_frame(&self, c: &Ctx, r: Rect, innermost: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let colour = if innermost { c.t.seal } else { c.t.frame };
        vec![Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, colour, 0.7)]
    }

    fn bus(&self, c: &Ctx, points: &[[f32; 2]], width: f32, colour: Rgb) -> Vec<Quad> {
        let routed = route_points(points, c.t.shape.connectors);
        let w = bus_width(c, width);
        gpu::polyline(&scale_pts(&routed, c.s), Stroke::new(w).cap(Cap::Round), colour, 1.0)
    }

    fn halo(&self, c: &Ctx, points: &[[f32; 2]], width: f32, colour: Rgb, strength: f32) -> Vec<Quad> {
        if strength <= 0.0 {
            return Vec::new();
        }
        let routed = scale_pts(&route_points(points, c.t.shape.connectors), c.s);
        let base = bus_width(c, width) / c.s;
        let mut out = Vec::new();
        for (extra, alpha) in [(crate::motion::IDLE_GLOW_WIDTH, 0.45), (crate::motion::IDLE_GLOW_WIDTH * 0.5, 0.9)] {
            let w = px(base + extra, c.s);
            out.extend(gpu::polyline(&routed, Stroke::new(w).cap(Cap::Round), colour, crate::motion::IDLE_GLOW * alpha * strength));
        }
        out
    }

    fn pulse(&self, c: &Ctx, points: &[[f32; 2]], phase: f32, colour: Rgb) -> Vec<Quad> {
        let s = c.s;
        let routed = scale_pts(&route_points(points, c.t.shape.connectors), s);
        let w = px((c.t.shape.connector_width * 1.6).max(2.0), s);
        let stroke = Stroke::new(w).cap(Cap::Round).dashed(8.0 * s, 52.0 * s).phase(phase * s).moving(120.0 * s);
        gpu::polyline(&routed, stroke, colour, 0.9)
    }

    fn trace(&self, c: &Ctx, from: [f32; 2], to: [f32; 2], kind: Trace, metal: Rgb) -> Vec<Quad> {
        let s = c.s;
        let routed = route_points(&[from, to], c.t.shape.connectors);
        let phys = scale_pts(&routed, s);
        let base = c.t.shape.connector_width.max(1.0);
        let mut out = Vec::new();
        match kind {
            Trace::Documented(sources) => {
                let w = px((base * 1.4).max(1.5), s);
                out.extend(gpu::polyline(&phys, Stroke::new(w).cap(Cap::Round), metal, 1.0));
                let n = sources.min(4);
                for i in 0..n {
                    let (p, _) = point_along(&routed, (i as f32 + 1.0) / (n as f32 + 1.0));
                    out.push(Quad::circle(p[0] * s, p[1] * s, (6.0 * s).round().max(4.0), metal, 1.0));
                    out.push(Quad::circle(p[0] * s, p[1] * s, (2.5 * s).round().max(2.0), c.t.via, 1.0));
                }
            }
            Trace::Disputed => {
                let w = px((base * 1.2).max(1.5), s);
                out.extend(gpu::polyline(&phys, Stroke::new(w).cap(Cap::Round).dashed(4.0 * s, 3.0 * s), metal, 1.0));
                let (mid, dir) = point_along(&routed, 0.5);
                let perp = [-dir[1], dir[0]];
                let d = 3.5;
                let diamond = [
                    [mid[0] - dir[0] * d, mid[1] - dir[1] * d],
                    [mid[0] + perp[0] * d, mid[1] + perp[1] * d],
                    [mid[0] + dir[0] * d, mid[1] + dir[1] * d],
                    [mid[0] - perp[0] * d, mid[1] - perp[1] * d],
                    [mid[0] - dir[0] * d, mid[1] - dir[1] * d],
                ];
                out.extend(gpu::polyline(&scale_pts(&diamond, s), Stroke::new(px(1.25, s)).cap(Cap::Round), metal, 1.0));
            }
            Trace::False => {
                let w = px((base * 1.2).max(1.5), s);
                for (a, b) in [(0.0, 0.36), (0.64, 1.0)] {
                    let half = scale_pts(&slice_path(&routed, a, b), s);
                    out.extend(gpu::polyline(&half, Stroke::new(w).cap(Cap::Round), c.t.trace_false, 1.0));
                }
                let (mid, dir) = point_along(&routed, 0.5);
                let perp = [-dir[1], dir[0]];
                for side in [-1.0f32, 1.0] {
                    let p0 = [mid[0] + (-dir[0] * 2.5 + perp[0] * 3.5 * side), mid[1] + (-dir[1] * 2.5 + perp[1] * 3.5 * side)];
                    let p1 = [mid[0] + (dir[0] * 2.5 - perp[0] * 3.5 * side), mid[1] + (dir[1] * 2.5 - perp[1] * 3.5 * side)];
                    out.push(Quad::segment([p0[0] * s, p0[1] * s], [p1[0] * s, p1[1] * s], Stroke::new(px(1.25, s)).cap(Cap::Round), c.t.trace_false, 1.0));
                }
            }
            Trace::None => {
                let w = px((base * 0.85).max(1.0), s);
                out.extend(gpu::polyline(&phys, Stroke::new(w).cap(Cap::Round).dashed(2.0 * s, 4.0 * s), c.t.trace_none, 1.0));
            }
            Trace::Agent => {
                let w = px((base * 1.25).max(1.5), s);
                out.extend(gpu::polyline(&phys, Stroke::new(w).cap(Cap::Round).dashed(6.0 * s, 3.0 * s), c.t.agent, 1.0));
                let (mid, _) = point_along(&routed, 0.5);
                out.push(Quad::circle(mid[0] * s, mid[1] * s, (6.0 * s).round().max(4.0), c.t.die, 1.0));
                out.push(Quad::ring(mid[0] * s, mid[1] * s, (6.0 * s).round().max(4.0), px(1.5, s), c.t.agent, 1.0));
            }
        }
        out
    }

    fn sibling_wire(&self, c: &Ctx, from: [f32; 2], to: [f32; 2], colour: Rgb) -> Vec<Quad> {
        let routed = scale_pts(&route_points(&[from, to], c.t.shape.connectors), c.s);
        let w = px((c.t.shape.connector_width * 0.85).max(1.0), c.s);
        gpu::polyline(&routed, Stroke::new(w).cap(Cap::Round), colour, 1.0)
    }

    fn trace_glow(&self, c: &Ctx, from: [f32; 2], to: [f32; 2]) -> Vec<Quad> {
        let routed = scale_pts(&route_points(&[from, to], c.t.shape.connectors), c.s);
        gpu::polyline(&routed, Stroke::new(px(8.0, c.s)).cap(Cap::Round), c.t.focus, 1.0)
    }

    fn debrief_pointer(&self, c: &Ctx, points: &[[f32; 2]], colour: Rgb) -> Vec<Quad> {
        let s = c.s;
        let mut out = self.bus(c, points, 2.0, colour);
        if let Some(p) = points.last() {
            out.push(Quad::circle(p[0] * s, p[1] * s, (10.0 * s).round(), c.t.die, 1.0));
            out.push(Quad::ring(p[0] * s, p[1] * s, (10.0 * s).round(), px(2.0, s), colour, 1.0));
        }
        out
    }

    // ----- Cards / plates & hub -----

    fn plate_inks(&self, t: &Theme, state: PlateState) -> PlateInks {
        let (fill, ink, ink2) = if state.selected {
            (if state.proposed { t.agent_bg } else { t.raised }, t.ink, t.ink2)
        } else if state.hovered {
            (t.raised, t.ink_bright, t.ink2)
        } else if state.proposed {
            (t.agent_bg, t.ink, t.ink2)
        } else {
            (t.cell, t.ink, t.ink2)
        };
        let edge = if state.ringed || state.selected {
            t.focus
        } else if state.proposed {
            t.agent
        } else if state.hovered {
            t.hub_ring
        } else {
            t.cell_edge
        };
        let width = if state.ringed || state.selected { 1.5 } else { 1.0 };
        PlateInks { fill, ink, ink2, edge, width }
    }

    fn plate(&self, c: &Ctx, p: Plate) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(p.rect);
        let rad = corner(c, 1.0, w, h);
        let dash = if p.dashed || p.outline == Outline::Hunch { (4.0 * s).round() } else { 0.0 };
        let mut out = Vec::new();
        if p.width >= 1.4 && p.edge == c.t.focus {
            let pad = (2.0 * s).round();
            out.push(Quad::outline(x - pad, y - pad, w + pad * 2.0, h + pad * 2.0, rad + pad, px(2.0, s), 0.0, c.t.focus, 0.24));
        }
        out.push(Quad::rounded(x, y, w, h, rad, p.fill, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(p.width, s), dash, p.edge, 1.0));
        out
    }

    fn mark(&self, c: &Ctx, r: Rect, mini: Mini, selected: bool) -> Vec<Quad> {
        default_icons::kind_mark(c, r, mini, "THING", Outline::Plain, false, selected)
    }

    fn kind_mark(&self, c: &Ctx, r: Rect, mini: Mini, kind: &str, outline: Outline, proposed: bool, selected: bool) -> Vec<Quad> {
        default_icons::kind_mark(c, r, mini, kind, outline, proposed, selected)
    }

    fn hub_mark_room(&self) -> f32 {
        default_icons::HUB_MARK_ROOM
    }

    fn menu_icon(&self, c: &Ctx, r: Rect, icon: super::ActionIcon, ink: Rgb) -> Vec<Quad> {
        super::default_action_icons::action_icon(c, r, icon, ink)
    }

    fn menu_icon_room(&self) -> f32 {
        super::default_action_icons::ICON_ROOM
    }

    fn hub_mark(&self, c: &Ctx, r: Rect, mini: Mini, kind: &str, outline: Outline, proposed: bool) -> Vec<Quad> {
        default_icons::hub_mark(c, r, mini, kind, outline, proposed)
    }

    fn badge(&self, c: &Ctx, ground: Rect, swatch: Rect, metal: Rgb) -> Vec<Quad> {
        let (x, y, w, h) = c.round(ground);
        let rad = corner(c, 0.5, w, h);
        let (sx, sy) = (swatch.x + swatch.w * 0.5, swatch.y + swatch.h * 0.5);
        let d = (swatch.w.min(swatch.h) * c.s).round().max(4.0);
        vec![
            Quad::rounded(x, y, w, h, rad, c.t.die, 0.88),
            Quad::circle(sx * c.s, sy * c.s, d, metal, 1.0),
        ]
    }

    fn hub(&self, c: &Ctx, r: Rect, _outline: Outline, selected: bool) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let mut out = drop_shadow(c, x, y, w, h, rad);
        if selected {
            let pad = (3.0 * s).round();
            out.push(Quad::outline(x - pad, y - pad, w + pad * 2.0, h + pad * 2.0, rad + pad, px(2.0, s), 0.0, c.t.focus, 0.28));
        }
        out.push(Quad::rounded(x, y, w, h, rad, c.t.hub, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(if selected { 2.0 } else { 1.5 }, s), 0.0, c.t.hub_edge, 1.0));
        out
    }

    fn home_hub(&self, c: &Ctx, r: Rect, _outline: Outline, selected: bool) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let mut out = drop_shadow(c, x, y, w, h, rad);
        // Stepped outer halo: 2 px `t.die` moat + 1.5 px `t.focus` ring.
        let gap = (2.0 * s).round().max(2.0);
        let ring_w = px(1.5, s);
        let outer = gap + ring_w;
        out.push(Quad::rounded(x - gap, y - gap, w + gap * 2.0, h + gap * 2.0, rad + gap, c.t.die, 1.0));
        out.push(Quad::outline(
            x - outer,
            y - outer,
            w + outer * 2.0,
            h + outer * 2.0,
            rad + outer,
            ring_w,
            0.0,
            c.t.focus,
            if selected { 0.28 } else { 0.18 },
        ));
        let bw = px(if selected { 2.0 } else { 1.5 }, s);
        out.push(Quad::rounded(x, y, w, h, rad, c.t.hub, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, bw, 0.0, c.t.hub_edge, 1.0));
        // 3 px top crest bar clipped cleanly inside the inner rounded border (zero corner bleed).
        let ix = x + bw;
        let iy = y + bw;
        let iw = (w - bw * 2.0).max(0.0);
        let ih = (h - bw * 2.0).max(0.0);
        let irad = (rad - bw).max(0.0);
        let crest_h = (3.0 * s).round().max(3.0).min(ih);
        let split = (iw * 0.36).round();
        if iw > 0.0 && crest_h > 0.0 {
            out.push(Quad::rounded(ix, iy, iw, ih, irad, c.t.bus_parents, 1.0).clipped(ix, iy, split, crest_h));
            out.push(Quad::rounded(ix, iy, iw, ih, irad, c.t.hub_edge, 1.0).clipped(ix + split, iy, (iw - split).max(0.0), crest_h));
        }
        out
    }

    fn home_plate_crest(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let bw = px(1.0, s);
        let ix = x + bw;
        let iy = y + bw;
        let iw = (w - bw * 2.0).max(0.0);
        let ih = (h - bw * 2.0).max(0.0);
        let irad = (rad - bw).max(0.0);
        let crest_h = (2.0 * s).round().max(2.0).min(ih);
        if iw <= 0.0 || crest_h <= 0.0 {
            return Vec::new();
        }
        vec![Quad::rounded(ix, iy, iw, ih, irad, c.t.bus_parents, 1.0).clipped(ix, iy, iw, crest_h)]
    }

    fn hub_lit(&self, c: &Ctx, r: Rect, colour: Rgb, k: f32) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        vec![Quad::outline(x, y, w, h, rad, px(2.5, c.s), 0.0, colour, k)]
    }

    fn selection_frame(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        vec![Quad::outline(x, y, w, h, rad, px(1.5, c.s), 0.0, c.t.focus, 1.0)]
    }

    fn new_light(&self, c: &Ctx, r: Rect, lamp: Option<[f32; 2]>, size: f32) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.5, w, h);
        let mut out = vec![Quad::rounded(x, y, w, h, rad, c.t.new_bg, 1.0)];
        if let Some([lx, ly]) = lamp {
            out.push(Quad::circle(lx * c.s, ly * c.s, (size * c.s).round().max(4.0), c.t.lamp_running, 1.0));
        }
        out
    }

    // ----- Key, preview, tooltip -----

    fn legend(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let mut out = drop_shadow(c, x, y, w, h, rad);
        out.push(Quad::rounded(x, y, w, h, rad, c.t.bench, 0.96));
        out.push(Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, 1.0));
        out
    }

    fn preview(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, 1.0)]
    }

    fn tooltip(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.75, w, h);
        let mut out = drop_shadow(c, x, y, w, h, rad);
        out.push(Quad::rounded(x, y, w, h, rad, c.t.bench, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.hub_ring, 1.0));
        out
    }

    // ----- Side panel -----

    fn desk(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        super::silicon::ruled(c, r, c.t.bench)
    }

    fn board(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        super::silicon::ruled(c, r, c.t.bench)
    }

    fn card(&self, c: &Ctx, r: Rect, running: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let edge = if running { c.t.agent } else { c.t.rule };
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, edge, 1.0)]
    }

    fn lamp(&self, c: &Ctx, cx: f32, cy: f32, size: f32, colour: Rgb, lit: bool) -> Vec<Quad> {
        let s = c.s;
        let d = (size * s).round().max(4.0);
        if lit {
            vec![Quad::circle(cx * s, cy * s, d, colour, 1.0)]
        } else {
            vec![Quad::ring(cx * s, cy * s, d, px(1.5, s), c.t.lamp_off, 1.0)]
        }
    }

    fn register(&self, c: &Ctx, x: f32, y: f32, light: f32, gap: f32, lit: usize, total: usize, on: Rgb) -> Vec<Quad> {
        let s = c.s;
        let mut out = Vec::with_capacity(total);
        let lh = (light * 0.65 * s).round().max(3.0);
        let lw = (light * s).round().max(2.0);
        let rad = (lh * 0.5).max(1.0);
        for i in 0..total {
            let rx = ((x + i as f32 * (light + gap)) * s).round();
            let ry = (y * s - lh * 0.5).round();
            let (colour, alpha) = if i < lit { (on, 1.0) } else { (c.t.rule, 1.0) };
            out.push(Quad::rounded(rx, ry, lw, lh, rad, colour, alpha));
        }
        out
    }

    fn register_off(&self, c: &Ctx, cx: f32, y: f32, light: f32) -> Vec<Quad> {
        let s = c.s;
        let lh = (light * 0.65 * s).round().max(3.0);
        let lw = (light * s).round().max(2.0);
        vec![Quad::rounded((cx * s - lw * 0.5).round(), (y * s - lh * 0.5).round(), lw, lh, (lh * 0.5).max(1.0), c.t.rule, 1.0)]
    }

    // ----- Boxes, menus, lists -----

    fn modal(&self, c: &Ctx, r: Rect, veil: (f32, f32)) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.2, w, h);
        let mut out = vec![Quad::solid(0.0, 0.0, veil.0, veil.1, c.t.die, 0.65)];
        out.extend(drop_shadow(c, x, y, w, h, rad));
        out.push(Quad::rounded(x, y, w, h, rad, c.t.bench, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.hub_ring, 1.0));
        out
    }

    fn menu(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 1.0, w, h);
        let mut out = drop_shadow(c, x, y, w, h, rad);
        out.push(Quad::rounded(x, y, w, h, rad, c.t.bench, 1.0));
        out.push(Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.hub_ring, 1.0));
        out
    }

    fn pick_list(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        self.menu(c, r)
    }

    fn debrief_card(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        self.menu(c, r)
    }

    fn row_lit(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.5, w, h);
        vec![Quad::rounded(x, y, w, h, rad, c.t.raised, 1.0), Quad::rounded(x, y, px(2.5, c.s), h, px(1.25, c.s), c.t.focus, 1.0)]
    }

    fn input(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.75, w, h);
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.focus, 1.0)]
    }

    fn model_chip(&self, c: &Ctx, r: Rect, paid: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.6, w, h);
        let edge = if paid { c.t.guard } else { c.t.agent };
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, edge, 1.0)]
    }

    fn review_switch(&self, c: &Ctx, x: f32, cy: f32, on: bool) -> Vec<Quad> {
        let s = c.s;
        let (tx, ty, tw, th) = c.round(Rect::new(x, cy - 7.0, 30.0, 14.0));
        let rad = (th * 0.5).max(2.0);
        let fill = if on { c.t.label_documented } else { c.t.cell };
        let edge = if on { c.t.label_documented } else { c.t.hub_ring };
        let knob_x = if on { x + 23.0 } else { x + 7.0 };
        let knob_col = if on { c.t.die } else { c.t.ink2 };
        vec![
            Quad::rounded(tx, ty, tw, th, rad, fill, 1.0),
            Quad::outline(tx, ty, tw, th, rad, px(1.0, s), 0.0, edge, 1.0),
            Quad::circle(knob_x * s, cy * s, (10.0 * s).round(), knob_col, 1.0),
        ]
    }

    fn setting_chip(&self, c: &Ctx, r: Rect, on: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.6, w, h);
        if on {
            vec![Quad::rounded(x, y, w, h, rad, c.t.selected, 1.0)]
        } else {
            vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, 0.62)]
        }
    }

    // ----- Bottom key bar (clean, flat, no mechanical cabinet) -----

    fn panel(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        vec![Quad::solid(x, y, w, h, c.t.bench, 1.0), Quad::solid(x, y, w, px(1.0, c.s), c.t.rule, 1.0)]
    }

    fn panel_screen(&self, c: &Ctx, r: Rect, _lines: usize) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let rad = corner(c, 0.75, w, h);
        vec![Quad::rounded(x, y, w, h, rad, c.t.cell, 1.0), Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, 0.60)]
    }

    fn bank(&self, c: &Ctx, well: Rect, tab: Rect, colour: Rgb, strip: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(well);
        let rad = corner(c, 0.75, w, h);
        let mut out = vec![
            Quad::rounded(x, y, w, h, rad, c.t.cell, 0.45),
            Quad::outline(x, y, w, h, rad, px(1.0, c.s), 0.0, c.t.rule, 0.40),
        ];
        if strip {
            let (tx, ty, tw, th) = c.round(tab);
            out.push(Quad::rounded(tx, ty, tw, th, (tw * 0.5).max(1.0), colour, 1.0));
        } else {
            let d = (tab.w.min(tab.h) * c.s).round().max(4.0);
            out.push(Quad::circle((tab.x + tab.w * 0.5) * c.s, (tab.y + tab.h * 0.5) * c.s, d, colour, 1.0));
        }
        out
    }

    fn panel_key(&self, c: &Ctx, key: KeyCap) -> Vec<Quad> {
        let (t, s) = (&c.t, c.s);
        let r = key.rect;
        let top_h = (r.h - key.depth).max(12.0);
        let (sink, lift) = match key.state {
            KeyState::Pressed => (1.0, 0.0),
            KeyState::Lifted(k) => (0.0, k),
            KeyState::Rest | KeyState::Dim => (0.0, 0.0),
        };
        let top = Rect::new(r.x, r.y + sink, r.w, top_h);
        let (x, y, w, h) = c.round(top);
        let rad = corner(c, 0.65, w, h);
        let mut out = Vec::new();
        if key.state == KeyState::Dim {
            out.push(Quad::outline(x, y, w, h, rad, px(1.0, s), 0.0, c.t.rule, 0.45));
        } else {
            let base = if key.ctrl { t.kbd_ctrl } else { t.kbd };
            let fill = if key.state == KeyState::Pressed { t.bench } else { crate::motion::breathe(base, t.raised, lift) };
            let (edge, edge_a) = if lift > 0.0 { (t.hub_ring, 0.78) } else { (t.rule, 0.62) };
            if key.state != KeyState::Pressed {
                let (lip_rgb, lip_a) = key_lip(t);
                let lip = (1.75 * s).round().max(1.0);
                out.push(Quad::rounded(x, y + lip, w, h, rad, lip_rgb, lip_a));
            }
            out.push(Quad::rounded(x, y, w, h, rad, fill, 1.0));
            out.push(Quad::outline(x, y, w, h, rad, px(1.0, s), 0.0, edge, edge_a));
        }
        if let Some(colour) = key.lamp {
            out.extend(self.lamp(c, top.right() - 8.0, top.y + 8.0, 6.0, colour, key.state != KeyState::Dim));
        }
        out
    }

    fn ctrl_divider(&self, c: &Ctx, r: Rect, word: Rect, strip: bool) -> Vec<Quad> {
        let s = c.s;
        let one = px(1.0, s);
        if strip {
            let (x, y, w, h) = c.round(Rect::new(word.x - 3.0, word.y - 2.0, word.w + 6.0, word.h + 4.0));
            return vec![Quad::outline(x, y, w, h, corner(c, 0.4, w, h), one, 0.0, c.t.rule, 0.55)];
        }
        let cx = r.x + r.w * 0.5;
        let mut out = Vec::new();
        for (from, to) in [(r.y, word.y - 3.0), (word.bottom() + 3.0, r.bottom())] {
            if to - from > 4.0 {
                out.push(Quad::solid((cx * s).round(), (from * s).round(), one, ((to - from) * s).round(), c.t.rule, 0.55));
            }
        }
        out
    }
}
