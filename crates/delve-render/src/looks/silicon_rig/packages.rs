//! The kinds' chip packages for the Silicon rig look: which part a page's
//! kind is (`package`), the kinds key (`KEY_PARTS`) and the drawing of
//! each part (`pkg`). Moved out of `silicon_rig.rs` (step 7.5a) so it
//! has room; `silicon_rig.rs` brings them in with private `use` lines.

use super::{px, Ctx};
use crate::gpu::{Quad, Stroke};
use crate::plex::Rect;
use crate::theme::Rgb;

/// The part a page's mark is, for its kind (the mock-up's `pkg()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    /// A claim: a DIP chip, notch on top, four legs a side.
    Dip,
    /// A question: a round metal can with its tab and a "?"; a bar across
    /// its foot once answered.
    Can { answered: bool },
    /// A hunch: a chip with a glass window, its body dashed.
    Window,
    /// A position: a power transistor, its tab with a hole on top, three legs.
    Power,
    /// A work: a memory stick, three chips, gold fingers.
    Stick,
    /// A long note (or a note): a square chip with pins all round.
    Square,
    /// A topic: an edge connector.
    Edge,
    /// The Library: a whole board.
    Board,
    /// A thing, group or event: a solid block with an inner diamond node.
    Figure,
    /// A person (step 7.5a): a solid block with a head and shoulders cut
    /// out of it in the cell's colour.
    Person,
}

/// The package for a page's kind word (as the plate says it: CLAIM, OPEN
/// QUESTION, LIBRARY…) and its outline; `root`: it's the Library.
pub fn package(kind: &str, outline: super::super::silicon::Outline, root: bool) -> Package {
    use super::super::silicon::Outline;
    if root || kind == "LIBRARY" {
        return Package::Board;
    }
    match (kind, outline) {
        (_, Outline::Question { open }) => Package::Can { answered: !open },
        (_, Outline::Hunch) => Package::Window,
        (_, Outline::Position) => Package::Power,
        (_, Outline::Work) => Package::Stick,
        (_, Outline::Long) | ("NOTE", _) => Package::Square,
        (_, Outline::Topic) => Package::Edge,
        ("CLAIM", _) => Package::Dip,
        ("PERSON", _) => Package::Person,
        _ => Package::Figure,
    }
}

/// The kinds in the key, as parts: (the plate's kind word, its outline,
/// the key's words), in the mock-up's order.
pub(super) const KEY_PARTS: &[(&str, super::super::silicon::Outline, &str)] = {
    use super::super::silicon::Outline;
    &[
        ("CLAIM", Outline::Plain, "claim"),
        ("OPEN QUESTION", Outline::Question { open: true }, "question"),
        ("HUNCH", Outline::Hunch, "hunch"),
        ("POSITION", Outline::Position, "position"),
        ("WORK", Outline::Work, "work"),
        ("THING", Outline::Plain, "thing, event"),
        ("PERSON", Outline::Plain, "person"),
        ("LONG NOTE", Outline::Long, "long note"),
        ("TOPIC", Outline::Topic, "topic"),
    ]
};

/// A page's part `p` in the square `r` (the mock-up's 26-unit `pkg()`
/// drawing, scaled): its lines and pins in `col` (the ink, or violet for
/// an agent's page) over the cell's colour.
pub(super) fn pkg(c: &Ctx, r: Rect, p: Package, col: Rgb) -> Vec<Quad> {
    let s = c.s;
    let t = &c.t;
    let body = t.cell;
    let u = r.w.min(r.h) / 26.0;
    let (cx, cy) = r.mid();
    // The mock-up's units to the window's pixels.
    let at = |x: f32, y: f32| [(cx + x * u) * s, (cy + y * u) * s];
    let wd = |w: f32| px(w * u, s);
    let mut q = Vec::new();
    let fill = |q: &mut Vec<Quad>, x: f32, y: f32, w: f32, h: f32, rgb: Rgb| {
        let [x0, y0] = at(x, y);
        let [x1, y1] = at(x + w, y + h);
        let (x0, y0) = (x0.round(), y0.round());
        q.push(Quad::solid(x0, y0, (x1.round() - x0).max(1.0), (y1.round() - y0).max(1.0), rgb, 1.0));
    };
    // A box filled with `inside`, its edge `w` wide in `col`, `dash` long dashes.
    let boxed = |q: &mut Vec<Quad>, x: f32, y: f32, w: f32, h: f32, line: f32, inside: Rgb, dash: f32| {
        let [x0, y0] = at(x, y);
        let [x1, y1] = at(x + w, y + h);
        let (x0, y0) = (x0.round(), y0.round());
        let (ww, hh) = ((x1.round() - x0).max(1.0), (y1.round() - y0).max(1.0));
        q.push(Quad::solid(x0, y0, ww, hh, inside, 1.0));
        q.push(Quad::outline(x0, y0, ww, hh, 0.01, wd(line), (dash * u * s).round(), col, 1.0));
    };
    let line = |q: &mut Vec<Quad>, a: [f32; 2], b: [f32; 2], w: f32, rgb: Rgb| {
        q.push(Quad::segment(at(a[0], a[1]), at(b[0], b[1]), Stroke::new(wd(w)), rgb, 1.0));
    };
    let disc = |q: &mut Vec<Quad>, x: f32, y: f32, radius: f32, rgb: Rgb| {
        let [px_, py] = at(x, y);
        q.push(Quad::circle(px_, py, 2.0 * radius * u * s, rgb, 1.0));
    };
    let ring = |q: &mut Vec<Quad>, x: f32, y: f32, radius: f32, w: f32, rgb: Rgb| {
        let [px_, py] = at(x, y);
        q.push(Quad::ring(px_, py, (2.0 * radius * u * s).round(), wd(w), rgb, 1.0));
    };
    // Pins along a side of an 18-unit body (the mock-up's `pins()`).
    let pins = |q: &mut Vec<Quad>, side: char, n: usize, len: f32, w: f32| {
        for i in 0..n {
            let k = -8.0 + 16.0 / (n - 1) as f32 * i as f32;
            match side {
                'l' => fill(q, -9.0 - len, k - w / 2.0, len, w, col),
                'r' => fill(q, 9.0, k - w / 2.0, len, w, col),
                't' => fill(q, k - w / 2.0, -9.0 - len, w, len, col),
                _ => fill(q, k - w / 2.0, 9.0, w, len, col),
            }
        }
    };
    match p {
        Package::Dip => {
            // Four legs a side, the body, the notch at its top.
            for i in 0..4 {
                let y = -8.0 + i as f32 * 5.2;
                fill(&mut q, -11.0, y, 4.0, 1.8, col);
                fill(&mut q, 7.0, y, 4.0, 1.8, col);
            }
            boxed(&mut q, -7.0, -11.0, 14.0, 22.0, 1.8, body, 0.0);
            let notch: Vec<[f32; 2]> = (0..=8).map(|i| {
                let a = std::f32::consts::PI * i as f32 / 8.0;
                at(-2.6 * a.cos(), -11.0 + 2.6 * a.sin())
            }).collect();
            q.extend(crate::gpu::polyline(&notch, Stroke::new(wd(1.5)), col, 1.0));
        }
        Package::Can { answered } => {
            // The tab, the can and its rim, a "?" (a hook, its stem and a
            // dot), and a bar across the foot once answered.
            line(&mut q, [-8.5, 7.0], [-11.5, 10.0], 2.4, col);
            disc(&mut q, 0.0, 0.0, 10.0, col);
            disc(&mut q, 0.0, 0.0, 10.0 - 1.8, body);
            ring(&mut q, 0.0, 0.0, 7.0, 0.9, col);
            let hook: Vec<[f32; 2]> = (0..=10).map(|i| {
                // From the left, over the top, round to the right and down.
                let a = std::f32::consts::PI * (1.0 + 1.25 * i as f32 / 10.0);
                at(2.7 * a.cos(), -2.6 + 2.7 * a.sin())
            }).collect();
            let mut path = hook;
            path.push(at(0.0, 0.4));
            path.push(at(0.0, 1.6));
            q.extend(crate::gpu::polyline(&path, Stroke::new(wd(2.0)), col, 1.0));
            fill(&mut q, -1.1, 3.0, 2.2, 2.2, col);
            if answered {
                line(&mut q, [-6.0, 8.5], [6.0, 8.5], 2.4, col);
            }
        }
        Package::Window => {
            // Three pins a side, the dashed body, its glass window.
            pins(&mut q, 'l', 3, 3.0, 1.6);
            pins(&mut q, 'r', 3, 3.0, 1.6);
            boxed(&mut q, -9.0, -9.0, 18.0, 18.0, 1.8, body, 3.0);
            disc(&mut q, 0.0, 0.0, 4.6, col);
            disc(&mut q, 0.0, 0.0, 4.6 - 1.4, t.hub);
            line(&mut q, [-2.0, -2.0], [1.0, -3.4], 1.0, col);
        }
        Package::Power => {
            // The tab with its hole on top, the body, three legs.
            fill(&mut q, -8.0, -11.0, 16.0, 7.0, col);
            disc(&mut q, 0.0, -7.5, 2.0, body);
            boxed(&mut q, -8.0, -4.0, 16.0, 11.0, 1.8, body, 0.0);
            for x in [-5.0, 0.0, 5.0] {
                fill(&mut q, x - 0.9, 7.0, 1.8, 5.0, col);
            }
        }
        Package::Stick => {
            // The board, three chips on it, its gold fingers.
            boxed(&mut q, -12.0, -7.0, 24.0, 13.0, 1.6, body, 0.0);
            for x in [-9.0, -3.0, 3.0] {
                fill(&mut q, x, -4.5, 5.0, 5.0, col);
            }
            for i in 0..7 {
                fill(&mut q, -10.0 + i as f32 * 3.3, 7.0, 2.0, 3.5, col);
            }
        }
        Package::Square => {
            // Pins all round, the body, its pin-1 dot.
            for side in ['l', 'r', 't', 'b'] {
                pins(&mut q, side, 4, 3.0, 1.6);
            }
            boxed(&mut q, -8.0, -8.0, 16.0, 16.0, 1.8, body, 0.0);
            disc(&mut q, -4.5, -4.5, 1.3, col);
        }
        Package::Edge => {
            // A long body with its row of contacts.
            boxed(&mut q, -12.0, -5.0, 24.0, 10.0, 1.8, body, 0.0);
            for i in 0..8 {
                fill(&mut q, -10.0 + i as f32 * 2.85, -2.5, 1.4, 5.0, col);
            }
        }
        Package::Board => {
            // A whole board: a chip, a part outlined, two traces.
            boxed(&mut q, -12.0, -10.0, 24.0, 20.0, 1.8, body, 0.0);
            fill(&mut q, -8.0, -6.0, 7.0, 7.0, col);
            let [x0, y0] = at(2.0, -6.0);
            let [x1, y1] = at(8.0, -2.0);
            q.push(Quad::outline(x0.round(), y0.round(), (x1 - x0).round(), (y1 - y0).round(), 0.01, wd(1.2), 0.0, col, 1.0));
            line(&mut q, [-9.0, 5.0], [9.0, 5.0], 1.2, col);
            line(&mut q, [2.0, 1.0], [9.0, 1.0], 1.2, col);
        }
        Package::Figure => {
            // Solid block with an inner diamond cavity and centre node dot.
            fill(&mut q, -10.0, -10.0, 20.0, 20.0, col);
            for (a, b) in [([0.0, -6.5], [6.5, 0.0]), ([6.5, 0.0], [0.0, 6.5]), ([0.0, 6.5], [-6.5, 0.0]), ([-6.5, 0.0], [0.0, -6.5])] {
                line(&mut q, a, b, 2.0, body);
            }
            disc(&mut q, 0.0, 0.0, 2.2, body);
        }
        Package::Person => {
            // Solid, with a head and shoulders cut out in the cell's colour
            // (the figure c5ec2d1 took off the thing's part).
            fill(&mut q, -10.0, -10.0, 20.0, 20.0, col);
            disc(&mut q, 0.0, -2.5, 3.4, body);
            let [x0, y0] = at(-6.0, 3.6);
            let [x1, y1] = at(6.0, 8.0);
            q.push(Quad::rounded(x0.round(), y0.round(), (x1 - x0).round(), (y1 - y0).round(), (3.5 * u * s).round(), body, 1.0));
            fill(&mut q, -6.0, 6.0, 12.0, 2.0, body);
        }
    }
    q
}
