//! Where a page's own plants go: at its card's pin, its port on the bus,
//! or along its card's edges, and its roots from the card's bottom edge.
//!
//! Every plant keeps to the ground nearer its own card than any other
//! (`Room::fits`), so a card's growth never depends on what the pages
//! beside it have grown. A stage that can't fit is left out, never drawn
//! as a lesser one.

use std::f32::consts::{FRAC_PI_2, PI};

use super::page_art::{hairs, leaves, roots, seedling};
use super::place::{dot, to_rect, wobble, Room, SAME};
use super::{Card, Ground, Ink, Kind, Mark, Plant, JOIN};
use crate::plex::Rect;

/// A place on a card a plant may stand: the point, and the way out there.
type Stand = ([f32; 2], f32);

const UP: f32 = -FRAC_PI_2;
/// The ways a stem may lean, and how far it runs out first from an upright
/// edge or bus: the longer runs reach the middle of the gap by an icon.
const WAYS: [(f32, f32); 8] = [(0.0, 13.0), (0.3, 13.0), (-0.3, 13.0), (0.65, 13.0), (-0.65, 13.0), (0.0, 20.0), (0.3, 20.0), (-0.3, 20.0)];

impl Card {
    /// Its plate, and its icon's box.
    pub(super) fn boxes(&self) -> impl Iterator<Item = Rect> {
        [Some(self.plate), self.wired.map(|w| w.mark)].into_iter().flatten()
    }

    /// How far `p` is from it.
    pub(super) fn away(&self, p: [f32; 2]) -> f32 {
        self.boxes().map(|r| to_rect(p, r)).fold(f32::MAX, f32::min)
    }

    /// Whether the junction at `p` is this card's: on its edge, or an end
    /// of its own trace. The scenery's sprouts leave those alone.
    pub(super) fn owns(&self, p: [f32; 2]) -> bool {
        self.away(p) < SAME || self.wired.is_some_and(|w| (p[0] - w.port[0]).hypot(p[1] - w.port[1]) < SAME)
    }

    /// Where its seedling or leaves may stand, best first: its pin, then
    /// (an icon beside the plate) its port, where the bus leaves open
    /// ground, or (an icon above or below) its edges beside the icon.
    fn stands(&self) -> Vec<Stand> {
        let p = self.plate;
        let mut edges: Vec<Stand> = [0.17, 0.83, 0.08, 0.92, 0.28, 0.72].iter().map(|f| ([p.x + p.w * f, p.y], UP)).collect();
        for f in [0.85, 0.94, 0.7, 0.5] {
            edges.push(([p.right(), p.y + p.h * f], 0.0));
            edges.push(([p.x, p.y + p.h * f], PI));
        }
        let Some(w) = self.wired else { return edges };
        let way = (w.port[1] - w.pin[1]).atan2(w.port[0] - w.pin[0]);
        let beside = way.sin().abs() < 0.5;
        let mut out = vec![(w.pin, way)];
        let ports = [(w.port, if beside { way } else { UP })];
        out.extend(if beside { [&ports[..], &edges[..]].concat() } else { [&edges[..], &ports[..]].concat() });
        // Nothing hangs from an edge that faces down.
        out.retain(|(_, way)| way.sin() < 0.5);
        out
    }
}

/// Every page's plants, card by card.
pub(super) fn plants(ground: &Ground, room: &mut Room) -> Vec<Plant> {
    let mut out = Vec::new();
    for (card, c) in ground.cards.iter().enumerate() {
        let rooted = c.roots && grow_roots(room, &mut out, card, c);
        if c.seedling || c.leaves {
            // No room beneath the card: hairs at the plant's foot, or
            // (nowhere for them either) the plant alone.
            let _ = c.roots && !rooted && grow(room, &mut out, card, c, true) || grow(room, &mut out, card, c, false);
        }
    }
    out
}

/// Roots from the bottom edge of `card`, as wide as there's room for.
fn grow_roots(room: &mut Room, out: &mut Vec<Plant>, card: usize, c: &Card) -> bool {
    let p = c.plate;
    let side = if wobble([p.x, p.y]) > 0.0 { 1.0 } else { -1.0 };
    for size in [1.2, 1.0, 0.8, 0.62] {
        for f in [0.5, 0.3, 0.7, 0.16, 0.84] {
            let at = [p.x + p.w * f, p.bottom()];
            // Every root starts straight down: no room there, none at all.
            if room.fits(&[dot([at[0], at[1] + 10.0], 1.0, Ink::CopperStem)], at, JOIN, Some(card)).is_none() {
                continue;
            }
            for side in [side, -side] {
                let marks = roots(at, size, side);
                if room.take(&marks, at, card) {
                    out.push(Plant { kind: Kind::Roots, card, anchor: at, size, marks });
                    return true;
                }
            }
        }
    }
    false
}

/// The seedling or leaves of `card`, on root hairs or not.
fn grow(room: &mut Room, out: &mut Vec<Plant>, card: usize, c: &Card, on_hairs: bool) -> bool {
    type Shape = fn([f32; 2], f32, (f32, f32), f32, bool) -> Vec<Mark>;
    let (kind, shape, sizes): (Kind, Shape, &[f32]) = if c.leaves { (Kind::Leaves, leaves, &[1.0, 0.85, 0.7, 0.58]) } else { (Kind::Seedling, seedling, &[1.0, 0.8]) };
    let stands = c.stands();
    // The page you're on is a larger card: a larger plant, with room.
    let more: &[f32] = if c.wired.is_none() { &[1.35, 1.15] } else { &[] };
    for &size in more.iter().chain(sizes) {
        for &(at, way) in &stands {
            let upright = way.cos().abs() < 0.5;
            let under = if on_hairs { hairs(at, way, size) } else { Vec::new() };
            if on_hairs && room.fits(&under, at, JOIN, Some(card)).is_none() {
                continue;
            }
            for lean in WAYS.into_iter().take(if upright { 5 } else { 8 }) {
                let mut marks = under.clone();
                let foot = marks.len();
                marks.extend(shape(at, way, lean, size, on_hairs));
                if room.take(&marks, at, card) {
                    let plant = marks.split_off(foot);
                    if on_hairs {
                        out.push(Plant { kind: Kind::Hairs, card, anchor: at, size, marks });
                    }
                    out.push(Plant { kind, card, anchor: at, size, marks: plant });
                    return true;
                }
            }
        }
    }
    false
}

impl Room<'_> {
    /// Places `marks` at `at` on `card` if they fit. True when they do.
    fn take(&mut self, marks: &[Mark], at: [f32; 2], card: usize) -> bool {
        let Some(reach) = self.fits(marks, at, JOIN, Some(card)) else { return false };
        self.placed.extend(reach);
        true
    }
}
