//! Universal vector icons for the Default look (Deep Obsidian):
//! rounded port-badge icons for every page kind, plus the top-bar brand
//! hub mark, funnel lens icon, and stacked-layers depth icon.

use std::f32::consts::PI;

use super::{px, Ctx, Mini, Outline};
use crate::gpu::{self, Cap, Quad, Stroke};
use crate::plex::Rect;
use crate::theme::{Palette, Rgb, Theme};

/// Room reserved at the full-size hub's left for `hub_mark` (36 px badge + 14 px gap).
pub const HUB_MARK_ROOM: f32 = 50.0;

/// The page kinds shown in the `?` key legend, in two columns (6 rows and 5).
pub const KEY_PARTS: &[(&str, Outline, &str)] = &[
    ("CLAIM", Outline::Plain, "claim"),
    ("OPEN QUESTION", Outline::Question { open: true }, "open question"),
    ("ANSWERED", Outline::Question { open: false }, "answered"),
    ("HUNCH", Outline::Hunch, "hunch"),
    ("POSITION", Outline::Position, "position"),
    ("WORK", Outline::Work, "work"),
    ("THING", Outline::Plain, "thing, event"),
    ("GROUP", Outline::Plain, "group"),
    ("PERSON", Outline::Plain, "person"),
    ("LONG NOTE", Outline::Long, "note, long note"),
    ("TOPIC", Outline::Topic, "topic"),
];

/// Universal icon archetype for each Delve page kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindIcon {
    OpenQuestion,
    Answered,
    Claim,
    Position,
    Hunch,
    Work,
    Thing,
    Group,
    Person,
    Note,
    Topic,
    Library,
}

/// Maps a page's kind word (`src/wording.rs`), outline, and root flag to its icon.
pub fn icon_for(kind: &str, outline: Outline, root: bool) -> KindIcon {
    if root || kind == "LIBRARY" {
        return KindIcon::Library;
    }
    match (kind, outline) {
        ("OPEN QUESTION", _) | (_, Outline::Question { open: true }) => KindIcon::OpenQuestion,
        ("ANSWERED", _) | (_, Outline::Question { open: false }) => KindIcon::Answered,
        ("HUNCH", _) | (_, Outline::Hunch) => KindIcon::Hunch,
        ("POSITION", _) | (_, Outline::Position) => KindIcon::Position,
        ("WORK", _) | (_, Outline::Work) => KindIcon::Work,
        ("GROUP", _) => KindIcon::Group,
        ("PERSON", _) => KindIcon::Person,
        ("NOTE" | "LONG NOTE", _) | (_, Outline::Long) => KindIcon::Note,
        ("TOPIC", _) | (_, Outline::Topic) => KindIcon::Topic,
        ("CLAIM", _) => KindIcon::Claim,
        _ => KindIcon::Thing,
    }
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}

/// Semantic ink, badge fill, and border (colour + alpha) for a port badge.
fn badge_palette(t: &Theme, icon: KindIcon, proposed: bool, selected: bool) -> (Rgb, Rgb, Rgb, f32) {
    let dark = t.palette == Palette::Dark;
    if proposed {
        let border = if selected { t.focus } else { t.agent };
        let alpha = if selected { 0.90 } else { 0.56 };
        return (t.agent, t.agent_bg, border, alpha);
    }
    let semantic = match icon {
        KindIcon::OpenQuestion | KindIcon::Group | KindIcon::Library => Some(t.focus),
        KindIcon::Answered => Some(t.label_documented),
        KindIcon::Position | KindIcon::Topic => Some(t.label_disputed),
        KindIcon::Hunch => Some(t.agent),
        KindIcon::Claim | KindIcon::Work | KindIcon::Thing | KindIcon::Person | KindIcon::Note => None,
    };
    let ink = semantic.unwrap_or(t.ink);
    let base = if selected { t.raised } else { t.cell };
    let fill = match semantic {
        Some(tint) => mix(base, tint, if dark { 0.11 } else { 0.08 }),
        None => base,
    };
    let (border, alpha) = if selected {
        (t.focus, 0.90)
    } else if let Some(tint) = semantic {
        (tint, if dark { 0.48 } else { 0.44 })
    } else {
        (t.cell_edge, if dark { 0.55 } else { 0.48 })
    };
    (ink, fill, border, alpha)
}

/// Draws a rounded port badge with the universal icon for a card or legend row.
pub fn kind_mark(c: &Ctx, r: Rect, mini: Mini, kind: &str, outline: Outline, proposed: bool, selected: bool) -> Vec<Quad> {
    draw_port_badge(c, r, icon_for(kind, outline, mini.root), proposed, selected)
}

/// Draws the larger universal port badge at the hub's left.
pub fn hub_mark(c: &Ctx, r: Rect, mini: Mini, kind: &str, outline: Outline, proposed: bool) -> Vec<Quad> {
    draw_port_badge(c, r, icon_for(kind, outline, mini.root), proposed, false)
}

/// Rounded port badge container + uniform-stroke vector glyph inside `r`.
fn draw_port_badge(c: &Ctx, r: Rect, icon: KindIcon, proposed: bool, selected: bool) -> Vec<Quad> {
    let s = c.s;
    let (x, y, w, h) = c.round(r);
    let side = r.w.min(r.h);
    let rad = (side * 0.27 * s).clamp(3.0 * s, 9.0 * s);
    let (ink, fill, border, border_a) = badge_palette(&c.t, icon, proposed, selected);

    let mut q = vec![
        Quad::rounded(x, y, w, h, rad, fill, 1.0),
        Quad::outline(x, y, w, h, rad, px(1.0, s), 0.0, border, border_a),
    ];

    // Normalized 26-unit grid centred inside `r`; 1.75 px uniform stroke at 26 px.
    let u = side / 26.0;
    let (cx, cy) = r.mid();
    let sw = px((1.75 * u.clamp(0.75, 1.32)).max(1.25), s);
    let stroke = Stroke::new(sw).cap(Cap::Round);
    let at = |ux: f32, uy: f32| [(cx + ux * u) * s, (cy + uy * u) * s];
    let poly = |q: &mut Vec<Quad>, pts: &[[f32; 2]], st: Stroke, col: Rgb| {
        let mapped: Vec<[f32; 2]> = pts.iter().map(|p| at(p[0], p[1])).collect();
        q.extend(gpu::polyline(&mapped, st, col, 1.0));
    };
    let seg = |q: &mut Vec<Quad>, a: [f32; 2], b: [f32; 2], st: Stroke, col: Rgb| {
        q.push(Quad::segment(at(a[0], a[1]), at(b[0], b[1]), st, col, 1.0));
    };
    let ring = |q: &mut Vec<Quad>, ux: f32, uy: f32, radius: f32, w_px: f32, col: Rgb| {
        let [px_, py] = at(ux, uy);
        q.push(Quad::ring(px_, py, (2.0 * radius * u * s).round().max(4.0), w_px, col, 1.0));
    };
    let dot = |q: &mut Vec<Quad>, ux: f32, uy: f32, diam: f32, col: Rgb| {
        let [px_, py] = at(ux, uy);
        q.push(Quad::circle(px_, py, (diam * u * s).round().max(2.0), col, 1.0));
    };

    match icon {
        KindIcon::OpenQuestion => {
            ring(&mut q, 0.0, 0.0, 7.6, sw, ink);
            // Smooth `?` hook + stem inside circle.
            let mut hook: Vec<[f32; 2]> = (0..=8)
                .map(|i| {
                    let a = PI * (1.12 + 1.18 * i as f32 / 8.0);
                    [2.3 * a.cos(), -2.1 + 2.2 * a.sin()]
                })
                .collect();
            hook.push([0.0, -0.2]);
            hook.push([0.0, 1.2]);
            let inner_sw = px((1.55 * u.clamp(0.75, 1.32)).max(1.15), s);
            poly(&mut q, &hook, Stroke::new(inner_sw).cap(Cap::Round), ink);
            dot(&mut q, 0.0, 3.9, 1.9, ink);
        }
        KindIcon::Answered => {
            ring(&mut q, 0.0, 0.0, 7.6, sw, ink);
            poly(&mut q, &[[-3.3, 0.3], [-0.8, 2.9], [3.7, -2.7]], stroke, ink);
        }
        KindIcon::Claim => {
            // Speech bubble with bottom-left tail and two statement lines.
            let bubble = [
                [-3.8, 3.4],
                [-6.1, 6.2],
                [-1.3, 3.4],
                [5.2, 3.4],
                [6.8, 1.8],
                [6.8, -4.2],
                [5.2, -5.8],
                [-5.2, -5.8],
                [-6.8, -4.2],
                [-6.8, 1.8],
                [-5.2, 3.4],
                [-3.8, 3.4],
            ];
            poly(&mut q, &bubble, stroke, ink);
            let inner = Stroke::new(px((1.5 * u.clamp(0.75, 1.32)).max(1.15), s)).cap(Cap::Round);
            seg(&mut q, [-3.6, -2.4], [3.6, -2.4], inner, ink);
            seg(&mut q, [-3.6, 0.5], [1.6, 0.5], inner, ink);
        }
        KindIcon::Position => {
            // Flagpole + swallowtail pennant.
            seg(&mut q, [-4.8, -6.8], [-4.8, 6.8], stroke, ink);
            poly(&mut q, &[[-4.8, -6.2], [5.8, -6.2], [3.4, -2.4], [5.8, 1.4], [-4.8, 1.4]], stroke, ink);
        }
        KindIcon::Hunch => {
            // Lightbulb dome, pinched neck, and two crisp screw-base bars.
            let mut bulb = Vec::with_capacity(17);
            bulb.push([-2.2, 1.8]);
            for i in 0..=12 {
                let a = PI * (0.80 + 1.40 * i as f32 / 12.0);
                bulb.push([4.3 * a.cos(), -2.3 + 4.3 * a.sin()]);
            }
            bulb.push([2.2, 1.8]);
            bulb.push([-2.2, 1.8]);
            poly(&mut q, &bulb, stroke, ink);
            seg(&mut q, [-2.1, 4.4], [2.1, 4.4], stroke, ink);
            seg(&mut q, [-1.3, 6.7], [1.3, 6.7], stroke, ink);
        }
        KindIcon::Work => {
            // Open book: two angled pages meeting at center spine.
            seg(&mut q, [0.0, -4.2], [0.0, 5.6], stroke, ink);
            poly(&mut q, &[[0.0, -4.2], [-2.2, -5.6], [-7.0, -5.6], [-7.0, 4.4], [-2.2, 4.4], [0.0, 5.6]], stroke, ink);
            poly(&mut q, &[[0.0, -4.2], [2.2, -5.6], [7.0, -5.6], [7.0, 4.4], [2.2, 4.4], [0.0, 5.6]], stroke, ink);
        }
        KindIcon::Thing => {
            // Neutral isometric cube / hexagon node (outer regular hexagon + 3 inner edges).
            let hex = [
                [0.0, -7.2],
                [6.24, -3.6],
                [6.24, 3.6],
                [0.0, 7.2],
                [-6.24, 3.6],
                [-6.24, -3.6],
                [0.0, -7.2],
            ];
            poly(&mut q, &hex, stroke, ink);
            let inner = Stroke::new(px((1.5 * u.clamp(0.75, 1.32)).max(1.15), s)).cap(Cap::Round);
            seg(&mut q, [-6.24, -3.6], [0.0, 0.0], inner, ink);
            seg(&mut q, [6.24, -3.6], [0.0, 0.0], inner, ink);
            seg(&mut q, [0.0, 0.0], [0.0, 7.2], inner, ink);
        }
        KindIcon::Person => {
            // One person: a head over arched shoulders (step 7.5a; the
            // silhouette c5ec2d1 took off the thing icon).
            ring(&mut q, 0.0, -3.3, 2.9, sw, ink);
            let shoulders: Vec<[f32; 2]> = (0..=10)
                .map(|i| {
                    let a = PI * (1.0 + i as f32 / 10.0);
                    [5.8 * a.cos(), 6.2 + 4.4 * a.sin()]
                })
                .collect();
            poly(&mut q, &shoulders, stroke, ink);
        }
        KindIcon::Group => {
            // Two overlapping people silhouettes: front-left person + back-right person.
            ring(&mut q, -2.3, -3.2, 2.5, sw, ink);
            let front: Vec<[f32; 2]> = (0..=10)
                .map(|i| {
                    let a = PI * (1.0 + i as f32 / 10.0);
                    [-2.3 + 4.9 * a.cos(), 6.2 + 4.2 * a.sin()]
                })
                .collect();
            poly(&mut q, &front, stroke, ink);

            // Second head + right shoulder peeking behind.
            let back_head: Vec<[f32; 2]> = (0..=8)
                .map(|i| {
                    let a = PI * (-0.46 + 0.92 * i as f32 / 8.0);
                    [3.1 + 2.2 * a.cos(), -3.0 + 2.2 * a.sin()]
                })
                .collect();
            poly(&mut q, &back_head, stroke, ink);
            let back_shoulder: Vec<[f32; 2]> = (0..=6)
                .map(|i| {
                    let a = PI * (1.52 + 0.48 * i as f32 / 6.0);
                    [2.8 + 4.5 * a.cos(), 6.2 + 4.0 * a.sin()]
                })
                .collect();
            poly(&mut q, &back_shoulder, stroke, ink);
        }
        KindIcon::Note => {
            // Document page with folded top-right corner and two text lines.
            poly(&mut q, &[[-5.2, -6.8], [1.6, -6.8], [5.4, -3.0], [5.4, 6.8], [-5.2, 6.8], [-5.2, -6.8]], stroke, ink);
            poly(&mut q, &[[1.6, -6.8], [1.6, -3.0], [5.4, -3.0]], stroke, ink);
            let inner = Stroke::new(px((1.45 * u.clamp(0.75, 1.32)).max(1.1), s)).cap(Cap::Round);
            seg(&mut q, [-2.6, 0.3], [2.8, 0.3], inner, ink);
            seg(&mut q, [-2.6, 3.2], [1.4, 3.2], inner, ink);
        }
        KindIcon::Topic => {
            // Folder silhouette with top-left tab.
            poly(&mut q, &[[-6.8, -5.6], [-1.4, -5.6], [0.4, -3.4], [6.8, -3.4], [6.8, 5.6], [-6.8, 5.6], [-6.8, -5.6]], stroke, ink);
        }
        KindIcon::Library => {
            // Delve mini-hub node mark: central hub + parent/child buses + jump stub + terminal dots.
            let thin = Stroke::new(px((1.45 * u.clamp(0.75, 1.32)).max(1.1), s)).cap(Cap::Round);
            seg(&mut q, [0.0, -2.4], [0.0, -5.8], thin, ink);
            seg(&mut q, [-4.2, -5.8], [4.2, -5.8], thin, ink);
            seg(&mut q, [0.0, 2.4], [0.0, 5.8], thin, ink);
            seg(&mut q, [-5.2, 5.8], [5.2, 5.8], thin, ink);
            seg(&mut q, [-6.6, 0.0], [-3.4, 0.0], thin, ink);
            let [hx0, hy0] = at(-3.4, -2.4);
            let [hx1, hy1] = at(3.4, 2.4);
            let (hx0, hy0) = (hx0.round(), hy0.round());
            let (hw, hh) = ((hx1.round() - hx0).max(4.0), (hy1.round() - hy0).max(3.0));
            q.push(Quad::rounded(hx0, hy0, hw, hh, (1.4 * u * s).max(1.0), fill, 1.0));
            q.push(Quad::outline(hx0, hy0, hw, hh, (1.4 * u * s).max(1.0), sw, 0.0, ink, 1.0));
            for [dx, dy] in [[-4.2, -5.8], [4.2, -5.8], [-5.2, 5.8], [5.2, 5.8]] {
                dot(&mut q, dx, dy, 2.0, ink);
            }
        }
    }

    q
}

/// The logo's own colours (`share/delve.svg`), the same in both palettes:
/// the mark brings its dark tile, like the desktop and phone icons.
pub const BRAND_TILE: Rgb = [5, 7, 19];
const BRAND_BRONZE: Rgb = [188, 136, 72];
const BRAND_BRONZE_LIT: Rgb = [254, 233, 178];
const BRAND_BRONZE_EDGE: Rgb = [79, 47, 9];
const BRAND_DRUM: Rgb = [12, 34, 92];
const BRAND_RIM: Rgb = [127, 224, 255];
const BRAND_STAR: Rgb = [240, 250, 255];

/// Top-bar brand icon: the hub mark of `share/delve.svg`, drawn small:
/// bronze parent bar, child bar and jump, a cyan stem up
/// to the star, and the
/// bronze plaque with one tiwaz. The TROVE row and the glows live only in the
/// big icon.
pub fn brand(c: &Ctx, x: f32, y: f32, size: f32) -> Vec<Quad> {
    let s = c.s;
    let t = &c.t;
    let r = Rect::new(x, y, size, size);
    let (rx, ry, rw, rh) = c.round(r);
    let rad = (size * 0.22 * s).max(3.0 * s);
    let mut q = vec![
        Quad::rounded(rx, ry, rw, rh, rad, BRAND_TILE, 1.0),
        Quad::outline(rx, ry, rw, rh, rad, px(1.0, s), 0.0, t.focus, 0.45),
    ];

    // The SVG's own 64-unit box: (gx, gy) are hub-c-small.svg's coordinates.
    let u = size / 64.0;
    let at = |gx: f32, gy: f32| [(x + gx * u) * s, (y + gy * u) * s];
    let line = |q: &mut Vec<Quad>, a: [f32; 2], b: [f32; 2], w: f32, rgb: Rgb, alpha: f32| {
        let stroke = Stroke::new((w * u * s).max(1.0)).cap(Cap::Round);
        q.push(Quad::segment(at(a[0], a[1]), at(b[0], b[1]), stroke, rgb, alpha));
    };
    // A bronze rod: dark edge, bronze core, a lit line along its top.
    let rod = |q: &mut Vec<Quad>, a: [f32; 2], b: [f32; 2]| {
        line(q, a, b, 6.0, BRAND_BRONZE_EDGE, 1.0);
        line(q, a, b, 4.6, BRAND_BRONZE, 1.0);
        line(q, [a[0] - 0.35, a[1] - 0.55], [b[0] - 0.35, b[1] - 0.55], 1.5, BRAND_BRONZE_LIT, 0.6);
    };
    let block = |q: &mut Vec<Quad>, gx: f32, gy: f32, gw: f32, gh: f32, gr: f32, rgb: Rgb| {
        let [bx, by] = at(gx, gy);
        q.push(Quad::rounded(bx, by, gw * u * s, gh * u * s, gr * u * s, rgb, 1.0));
    };

    // The stem up to the star glows cyan; the rest of the frame is bronze:
    // parent bar above, child bar below, the jump to the left.
    line(&mut q, [32.0, 11.0], [32.0, 21.0], 4.0, BRAND_RIM, 1.0);
    rod(&mut q, [15.0, 11.0], [49.0, 11.0]);
    rod(&mut q, [32.0, 43.0], [32.0, 51.0]);
    rod(&mut q, [10.0, 52.0], [54.0, 52.0]);
    rod(&mut q, [6.0, 32.0], [13.0, 32.0]);

    // The plaque: dark-edged bronze round a navy well.
    block(&mut q, 12.1, 19.1, 39.8, 25.8, 6.9, BRAND_BRONZE_EDGE);
    block(&mut q, 13.0, 20.0, 38.0, 24.0, 6.0, BRAND_BRONZE);
    line(&mut q, [17.5, 21.6], [46.5, 21.6], 1.2, BRAND_BRONZE_LIT, 0.7);
    block(&mut q, 18.5, 25.0, 27.0, 14.0, 3.0, BRAND_DRUM);

    // Tiwaz, arms steeper than the big icon's so it doesn't read as a plus.
    line(&mut q, [32.0, 37.6], [32.0, 26.6], 3.2, BRAND_STAR, 1.0);
    line(&mut q, [27.4, 32.2], [32.0, 26.6], 3.2, BRAND_STAR, 1.0);
    line(&mut q, [36.6, 32.2], [32.0, 26.6], 3.2, BRAND_STAR, 1.0);

    // The star on the parent bar: a long ray up, a short one across.
    line(&mut q, [32.0, 3.3], [32.0, 17.8], 2.2, BRAND_STAR, 1.0);
    line(&mut q, [25.8, 11.0], [38.2, 11.0], 2.2, BRAND_STAR, 1.0);
    let [sx, sy] = at(32.0, 11.0);
    q.push(Quad::circle(sx, sy, 5.0 * u * s, BRAND_STAR, 1.0));

    q
}

/// Top-bar lens control: universal funnel/filter vector icon.
pub fn lens_knob(c: &Ctx, cx: f32, cy: f32, size: f32, turn: usize) -> Vec<Quad> {
    let s = c.s;
    let active = turn > 0;
    let col = if active { c.t.focus } else { c.t.ink2 };
    let u = size / 20.0;
    let sw = px((1.65 * u).clamp(1.2, 2.2), s);
    let mut q = funnel(c, cx, cy, u, sw, col);
    if active {
        let [dx, dy] = [(cx + 7.6 * u) * s, (cy - 6.4 * u) * s];
        q.push(Quad::circle(dx, dy, (3.2 * u * s).round().max(3.0), c.t.focus, 1.0));
    }
    q
}

/// The lens funnel, `u` px a unit (13.6 units wide), centred on (cx, cy),
/// `sw` physical px wide: the top bar's lens and the palette's lens row.
pub(super) fn funnel(c: &Ctx, cx: f32, cy: f32, u: f32, sw: f32, col: Rgb) -> Vec<Quad> {
    let s = c.s;
    let at = |ux: f32, uy: f32| [(cx + ux * u) * s, (cy + uy * u) * s];
    let pts = [[-6.8, -5.4], [6.8, -5.4], [1.7, 0.5], [1.7, 5.8], [-1.7, 4.1], [-1.7, 0.5], [-6.8, -5.4]];
    let mapped: Vec<[f32; 2]> = pts.iter().map(|p| at(p[0], p[1])).collect();
    gpu::polyline(&mapped, Stroke::new(sw).cap(Cap::Round), col, 1.0)
}

/// Top-bar and trail depth indicator: stacked isometric layers icon.
pub fn depth(c: &Ctx, x: f32, y: f32, size: f32, levels: usize) -> Vec<Quad> {
    let s = c.s;
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let u = size / 16.0;
    let sw = px((1.5 * u).clamp(1.05, 2.0), s);
    let stroke = Stroke::new(sw).cap(Cap::Round);
    let at = |ux: f32, uy: f32| [(cx + ux * u) * s, (cy + uy * u) * s];
    let n = levels.clamp(1, 3);
    let top_y = match n {
        1 => -1.5,
        2 => -2.2,
        _ => -3.3,
    };

    // Top isometric diamond.
    let top = [[0.0, top_y - 3.6], [6.6, top_y], [0.0, top_y + 3.6], [-6.6, top_y], [0.0, top_y - 3.6]];
    let top_pts: Vec<[f32; 2]> = top.iter().map(|p| at(p[0], p[1])).collect();
    let mut q = gpu::polyline(&top_pts, stroke, c.t.ink, 1.0);

    // Lower stacked layer chevrons (always at least one subtle base layer so it reads as layers).
    let layers: &[(f32, f32)] = match n {
        1 => &[(top_y + 3.4, 0.48)],
        2 => &[(top_y + 3.4, 0.88)],
        _ => &[(top_y + 3.2, 0.90), (top_y + 6.4, 0.72)],
    };
    for &(ly, alpha) in layers {
        let chev = [at(-6.6, ly), at(0.0, ly + 3.4), at(6.6, ly)];
        q.extend(gpu::polyline(&chev, stroke, c.t.ink2, alpha));
    }
    q
}

/// Crisp vector house glyph (roof chevron + walls, plus door at larger sizes)
/// inside `r` in `colour`. Used for the Home port badge, `HOME` chip, mini
/// Home card badge, and Home breadcrumb crumb.
pub fn home_icon(c: &Ctx, r: Rect, colour: Rgb) -> Vec<Quad> {
    let u = r.w.min(r.h) / 24.0;
    house(c, r, colour, px((2.0 * u).clamp(1.15, 2.4), c.s), px((1.65 * u).clamp(1.1, 2.0), c.s))
}

/// The house of `home_icon`, its walls `sw` and its door `door_sw`
/// physical px wide (the palette's home row draws it at its icons' stroke).
pub(super) fn house(c: &Ctx, r: Rect, colour: Rgb, sw: f32, door_sw: f32) -> Vec<Quad> {
    let s = c.s;
    let side = r.w.min(r.h);
    if side < 4.0 {
        return Vec::new();
    }
    let u = side / 24.0;
    let x0 = r.x + (r.w - side) * 0.5;
    let y0 = r.y + (r.h - side) * 0.5;
    let stroke = Stroke::new(sw).cap(Cap::Round);
    let at = |ux: f32, uy: f32| [(x0 + ux * u) * s, (y0 + uy * u) * s];
    let roof = [at(3.0, 10.5), at(12.0, 3.0), at(21.0, 10.5)];
    let walls = [at(5.5, 9.5), at(5.5, 20.0), at(18.5, 20.0), at(18.5, 9.5)];
    let mut q = gpu::polyline(&roof, stroke, colour, 1.0);
    q.extend(gpu::polyline(&walls, stroke, colour, 1.0));
    if side >= 16.0 {
        let door = [at(10.0, 20.0), at(10.0, 14.5), at(14.0, 14.5), at(14.0, 20.0)];
        q.extend(gpu::polyline(&door, Stroke::new(door_sw).cap(Cap::Round), colour, 1.0));
    }
    q
}
