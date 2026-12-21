//! Living Garden's Early Growth (10.12a): botanical art drawn behind the
//! real map, grown from the map's own traces.
//!
//! The scene says what is on the die (`Ground`: where art may go, the
//! traces shoots may join, every line drawn and every box it must keep
//! clear of, and each card with what its page has grown); `plan` places the
//! pages' plants at their cards (`pages.rs`), then the scenery's shoots
//! (`place.rs`); `Plan::quads` draws them in the theme's palette. Nothing
//! here is a hit region or moves: the same ground always gives the same
//! plan.
//!
//! `Art::Copper` is the Copper Herbarium screenshot trial: the same
//! anchors and exclusions, larger ginkgo fans on copper stems.

mod art;
mod copper;
mod page_art;
mod pages;
mod place;

#[cfg(test)]
mod tests;

use crate::gpu::Quad;
use crate::looks::Ctx;
use crate::plex::Rect;

pub use place::anchors;

/// How far art keeps from anything it must not cover (logical px).
pub const CLEAR: f32 = 6.0;

/// How far from its anchor (times the shoot's size, logical px) a shoot
/// may touch lines: its junction, where it leaves its own trace.
pub const JOIN: f32 = 9.0;

/// Which art grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Art {
    /// Early Growth: leaf pairs at copper junctions, a curled fern and a
    /// drooping snowdrop cluster where there's room.
    #[default]
    Early,
    /// The Copper Herbarium trial: ginkgo fans on copper stems.
    Copper,
}

/// What is on the die, in logical px.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ground {
    /// Where art may go (the die inside its frames).
    pub bounds: Rect,
    /// The map's traces: shoots grow from points on these.
    pub traces: Vec<Vec<[f32; 2]>>,
    /// Every line drawn on the die (traces, wires, rails): art keeps clear,
    /// but where a shoot joins its own trace.
    pub lines: Vec<[[f32; 2]; 2]>,
    /// Every box art keeps clear of: cards, badges, text, tabs, controls.
    pub blocks: Vec<Rect>,
    /// Every card, the page you're on first, with what its page has grown.
    pub cards: Vec<Card>,
}

/// A card on the die and the stages its page has (10.12b-1): plain flags,
/// read from the page by the scene.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Card {
    pub plate: Rect,
    /// Its icon's box, and its own short trace from the icon (`pin`) to
    /// the bus (`port`). None for the page you're on.
    pub wired: Option<Wired>,
    /// None of these on a card that is no page (the "+14 FROM AGENTS" fold).
    pub seedling: bool,
    pub roots: bool,
    pub leaves: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wired {
    pub mark: Rect,
    pub pin: [f32; 2],
    pub port: [f32; 2],
}

/// What a shoot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A short stem with a pair of tapered leaves.
    Pair,
    /// A fern frond ending in a curl.
    Fern,
    /// A small drooping cluster of snowdrops.
    Snowdrop,
    /// Copper trial: ginkgo fans on a copper stem.
    Ginkgo,
    /// A page exists: a short stem with two small seed leaves.
    Seedling,
    /// It has the reader's text: a taller shoot, two tiers of leaves.
    Leaves,
    /// It has a source: copper roots spreading from its card's bottom edge.
    Roots,
    /// The same, where there's no room beneath: root hairs at the foot of
    /// its seedling or leaves.
    Hairs,
}

/// One part of a drawing: a tapered line (each point its own width and
/// ink) or, with one point, a dot.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub points: Vec<[f32; 2]>,
    pub widths: Vec<f32>,
    pub ink: Ink,
}

/// A mark's colour, chosen from the palette when drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// Leaf blade, base to tip.
    Leaf,
    /// A page's own leaves: as `Leaf`, 3:1 on the die to the tip.
    PageLeaf,
    /// The light rib down a leaf.
    Rib,
    Stem,
    /// The copper dot where a shoot joins its trace.
    Node,
    Petal,
    /// A petal's edge (keeps white petals visible on the light die).
    PetalEdge,
    /// The green spot on a snowdrop and its bud.
    Bud,
    /// Copper trial: a fan's ground, its veins and its stem (a page's
    /// roots use the stem's copper too).
    CopperBlade,
    CopperVein,
    CopperStem,
}

/// A placed shoot.
#[derive(Debug, Clone, PartialEq)]
pub struct Shoot {
    pub kind: Kind,
    /// Where it joins its trace.
    pub anchor: [f32; 2],
    /// Which of `Ground::traces` it joins.
    pub trace: usize,
    /// The way it grows, radians (0 is right, positive turns down).
    pub angle: f32,
    /// Its size against the art at 1440x900.
    pub size: f32,
    pub marks: Vec<Mark>,
}

impl Shoot {
    /// Circles (x, y, radius) covering every mark: what it covers.
    pub fn reach(&self) -> Vec<[f32; 3]> {
        place::reach(&self.marks)
    }
}

/// One stage of a page's growth, placed at its card.
#[derive(Debug, Clone, PartialEq)]
pub struct Plant {
    /// `Seedling`, `Leaves`, `Roots` or `Hairs`.
    pub kind: Kind,
    /// Which of `Ground::cards` it grows on.
    pub card: usize,
    /// Where it joins the card: its pin, its port or a point on its edge.
    pub anchor: [f32; 2],
    pub size: f32,
    pub marks: Vec<Mark>,
}

impl Plant {
    /// Circles (x, y, radius) covering every mark: what it covers.
    pub fn reach(&self) -> Vec<[f32; 3]> {
        place::reach(&self.marks)
    }
}

/// What grows on one ground: the pages' own plants, then the scenery at
/// the map's other junctions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    pub art: Art,
    pub plants: Vec<Plant>,
    pub shoots: Vec<Shoot>,
}

/// The shoots that fit on `ground`.
pub fn plan(ground: &Ground, art: Art) -> Plan {
    place::plan(ground, art)
}

impl Plan {
    /// Its quads, in physical px, in the palette of `c`.
    pub fn quads(&self, c: &Ctx) -> Vec<Quad> {
        art::quads(self, c)
    }
}
