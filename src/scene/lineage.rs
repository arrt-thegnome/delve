//! The lineage view (Strands): L swaps the map for the centre's
//! lineage, full width in the map's place, and L again (or Backspace, or
//! Esc) swaps back to the same centre. The data is `delve::lineage`.
//!
//! Each strand is a row read left to right, the oldest page on the left
//! and the page on the right; strands that share their later steps share
//! one tall cell, so no wire crosses another. A line's four words sit in
//! the gap between two cells, on the wire (two lines a step where they
//! fit; a step that needs more wraps, and every row grows to hold it; no
//! word is cut). The wire draws the same words: its weight is how it's
//! known, a zigzag is DISPUTED, a hollow violet route an agent's label, a
//! filled triangle at its start PUSHED and a ring PULLED. A page whose
//! lines are drawn above shows again, dashed and dimmer, and its strand
//! stops there. A root's left end has a ground mark: the line stops there.
//! On a hub the view is the whole cluster, an ACTION heading over each
//! action's strands. Under 800 px wide the view is a list instead: every
//! page oldest first with its lines in.
//!
//! Keys while it's open: ← → choose a page (date order), Enter makes it
//! the centre and swaps back to the map, as a click on a page does; ↑ ↓,
//! Page Up/Down, Home and End scroll, as the wheel does; a click on a
//! line's words reads it whole in Just changed. Opening and closing plays
//! once (`motion::SWAP`, a fade and a short settle); a cut with motion off.

use std::collections::BTreeMap;
use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::cover::Cover;
use super::*;
use crate::gpu::{polyline, Stroke};
use delve::lineage::{self as data, End, Influence, Lineage, Node, Step};

// The view's `impl Scene` methods, by job (split 1d).
mod draw;
mod keys;
mod layout;
mod wires;

/// Under this width the view is the line list.
pub const LIST_BELOW: f32 = 800.0;
/// From this width the cells and gaps are the wide ones.
const WIDE_FROM: f32 = 1900.0;
const PAD: f32 = 12.0;
/// The gap between two columns (the line's words sit in it), wide and not.
const GAP_WIDE: f32 = 280.0;
const GAP: f32 = 200.0;
const GAP_LEAST: f32 = 120.0;
const CELL_LEAST: f32 = 150.0;
const CELL_MOST_WIDE: f32 = 360.0;
const CELL_MOST: f32 = 260.0;
/// Between two rows.
const ROW_GAP: f32 = 10.0;
/// A cell's inner padding.
const CELL_PAD_X: f32 = 9.0;
const CELL_PAD_Y: f32 = 6.0;
/// A plate's inner padding.
pub(super) const PLATE_PAD_X: f32 = 8.0;
pub(super) const PLATE_PAD_Y: f32 = 4.0;
/// An ACTION heading's height, on a hub.
const HEAD_H: f32 = 24.0;
/// The wheel's step and the arrow keys' (logical pixels).
pub const SCROLL_STEP: f32 = 48.0;

const LOOK_TITLE: Look = Look::read(13.0).for_reading();
const LOOK_TITLE_WIDE: Look = Look::read(14.5).for_reading();
pub(super) const LOOK_SMALL: Look = Look::data(12.0);
const LOOK_HEAD: Look = Look::data(12.0).bold();
const LOOK_NOTE: Look = Look::read(13.0);
const LOOK_ITEM: Look = Look::read(13.5).for_reading();

/// The view while it's open.
#[derive(Debug, Clone)]
pub struct View {
    pub data: Lineage,
    /// On a hub: whether its roots are shared, in words.
    pub note: Option<String>,
    /// The page ← → chose (Enter makes it the centre).
    pub chosen: Option<String>,
    /// Logical pixels scrolled down and right, and the most of each.
    pub scroll: f32,
    pub scroll_x: f32,
    pub scroll_max: f32,
    pub scroll_x_max: f32,
    /// The chosen page changed: the next frame scrolls it into view.
    pub follow: bool,
    /// What a click lands on as last drawn (window coordinates, inside
    /// the view): pages and lines' words, for the pointer's hand.
    pub clickable: Vec<Rect>,
}

/// What a click on the view lands on.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    Page(String),
    /// A line's words: (earlier, later).
    Line(String, String),
}

/// A piece of words in one colour.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    text: String,
    ink: Ink,
}

/// Plate lines' words, joined as drawn ("a · b"); tests read it.
#[cfg(test)]
pub(super) fn lines_text(lines: &[Vec<Piece>]) -> String {
    lines.iter().map(|l| l.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" · ")).collect::<Vec<_>>().join(" · ")
}

/// A step's words as (text, colour) pieces, in `Step::words`'s order (the
/// side pane's IN and OUT, 6.8b).
pub(super) fn step_inked(t: &Theme, step: &Step) -> Vec<(String, Rgb)> {
    step_pieces(step).into_iter().flatten().map(|p| (p.text, ink(t, p.ink))).collect()
}

/// The line list laid out (`Scene::line_list`).
#[derive(Debug, Clone, Default)]
pub(super) struct LineList(Plan);

impl LineList {
    /// Its height.
    pub(super) fn h(&self) -> f32 {
        self.0.h
    }

    /// A page's item (content coordinates).
    pub(super) fn item(&self, id: &str) -> Option<Rect> {
        self.0.items.iter().find(|i| i.id == id).map(|i| i.rect)
    }

    /// Each page's item: its id and place.
    pub(super) fn items(&self) -> impl Iterator<Item = (&str, Rect)> {
        self.0.items.iter().map(|i| (i.id.as_str(), i.rect))
    }

    /// Each line: (earlier, later, place, its words as drawn); tests read it.
    #[cfg(test)]
    pub(super) fn lines(&self) -> Vec<(String, String, Rect, String)> {
        self.0.items.iter().flat_map(|i| i.lines.iter().map(|l| (l.from.clone(), l.to.clone(), l.rect, lines_text(&l.words)))).collect()
    }
}

/// The theme role a piece is drawn in (resolved at draw time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    Ink2,
    Dim,
    Agent,
    Hot,
    Documented,
    Disputed,
    False,
}

/// A page's cell, laid out (content coordinates).
#[derive(Debug, Clone)]
struct Cell {
    id: String,
    rect: Rect,
    kind: String,
    date: String,
    agent: bool,
    /// The kind on a line of its own, AGENT'S and the date under it (the
    /// three don't fit on one).
    kind_two: bool,
    centre: bool,
    /// Drawn above already: why its strand stops here (dashed, dimmer).
    repeat: Option<End>,
    /// A root's ground mark, at the strand's left end.
    root: bool,
    title: Vec<String>,
    /// The line under the title: where the line stops, or the repeat's words.
    stop: Vec<String>,
}

/// A line's words in the gap, and its wire.
#[derive(Debug, Clone)]
struct Plate {
    from: String,
    to: String,
    rect: Rect,
    lines: Vec<Vec<Piece>>,
    step: Step,
    /// The wire: from the earlier cell's right edge to the later's left.
    wire: (f32, f32, f32),
}

/// The view laid out: everything in content coordinates.
#[derive(Debug, Clone, Default)]
struct Plan {
    w: f32,
    h: f32,
    legend: Vec<(Rect, LegendItem)>,
    legend_box: Rect,
    notes: Vec<(Rect, Vec<String>, String)>,
    heads: Vec<(f32, f32, String, String)>,
    cells: Vec<Cell>,
    plates: Vec<Plate>,
    /// The list (small windows): its items.
    items: Vec<Item>,
}

/// One page in the small window's list (content coordinates).
#[derive(Debug, Clone)]
struct Item {
    id: String,
    rect: Rect,
    kind: String,
    agent: bool,
    title: Vec<String>,
    stop: Vec<String>,
    lines: Vec<ItemLine>,
}

#[derive(Debug, Clone)]
struct ItemLine {
    rect: Rect,
    from: String,
    to: String,
    head: String,
    words: Vec<Vec<Piece>>,
    step: Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LegendItem {
    Key,
    Known(usize),
    Disputed,
    Agent,
    Pushed,
    Pulled,
    Stops,
    /// How it's known unsaid: thin and dashed (the timeline's layer only,
    /// step 6.8a).
    Unsaid,
}

impl LegendItem {
    fn words(self) -> &'static str {
        match self {
            LegendItem::Key => "KEY",
            LegendItem::Known(0) => "own-words",
            LegendItem::Known(1) => "exposure",
            LegendItem::Known(_) => "inference",
            LegendItem::Disputed => "DISPUTED (plain: DOCUMENTED)",
            LegendItem::Agent => "AGENT SAYS",
            LegendItem::Pushed => "PUSHED (paid or campaigned)",
            LegendItem::Pulled => "PULLED (taken up unasked)",
            LegendItem::Stops => "LINE STOPS: no earlier influence link",
            LegendItem::Unsaid => "how known unsaid",
        }
    }

    /// The mark's width before its words.
    fn mark_w(self) -> f32 {
        match self {
            LegendItem::Key => 0.0,
            LegendItem::Stops => 18.0,
            _ => 58.0,
        }
    }
}

/// A wire's weight: how it's known (own-words thickest).
fn weight(step: &Step) -> f32 {
    match step.known {
        Some(delve::graph::Known::OwnWords) => 3.0,
        Some(delve::graph::Known::Exposure) => 2.0,
        _ => 1.4,
    }
}

/// A step's words as plate lines: how it's known and its carriers, then
/// pushed or pulled and its label; each line wrapped at its " · " (and at
/// spaces only where one piece is too wide) so no word is ever cut.
fn step_pieces(step: &Step) -> [Vec<Piece>; 2] {
    let [known, via, push, label] = step.words();
    let p = |text: String, ink: Ink| Piece { text, ink };
    let known_ink = if step.known.is_some() { Ink::Ink2 } else { Ink::Dim };
    let mut first = vec![p(known, known_ink)];
    if step.via.is_empty() {
        first.push(p(via, Ink::Dim));
    } else {
        first.extend(step.via.iter().map(|v| p(format!("via {v}"), Ink::Ink2)));
    }
    let push_ink = match step.push {
        Some(delve::graph::Push::Pushed) => Ink::Hot,
        Some(delve::graph::Push::Pulled) => Ink::Ink2,
        None => Ink::Dim,
    };
    let push = if step.push.is_some() { push.to_uppercase() } else { push };
    let label_ink = match step.label {
        _ if step.by_agent && step.label != Label::None => Ink::Agent,
        Label::Documented => Ink::Documented,
        Label::Disputed => Ink::Disputed,
        Label::False => Ink::False,
        Label::None => Ink::Dim,
    };
    [first, vec![p(push, push_ink), p(label, label_ink)]]
}

/// The theme colour of an ink.
fn ink(t: &Theme, ink: Ink) -> Rgb {
    match ink {
        Ink::Ink2 => t.ink2,
        Ink::Dim => t.dim,
        Ink::Agent => t.agent,
        Ink::Hot => t.hot,
        Ink::Documented => t.label_documented,
        Ink::Disputed => t.label_disputed,
        Ink::False => t.label_false,
    }
}

/// A straight stroke from `a` to `b` (physical pixels).
fn segment_quad(a: [f32; 2], b: [f32; 2], width: f32, colour: Rgb) -> Quad {
    Quad::segment(a, b, Stroke::new(width), colour, 1.0)
}

/// The steps in a tree, each once.
fn count_links(node: &Node) -> usize {
    node.kids.iter().map(|k| 1 + count_links(k)).sum()
}

/// What a line's drawing says, one property per meaning (step 6.8a, for
/// the timeline's layer; the lineage view's `wire` draws the same): its
/// weight is how it's known, a zigzag DISPUTED, a hollow violet route an
/// agent's label, its start PUSHED (a filled triangle) or PULLED (a ring),
/// and, where asked, dashed when how it's known is unsaid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WireStyle {
    pub weight: f32,
    pub zigzag: bool,
    pub agent: bool,
    pub start: Start,
    pub unsaid: bool,
}

/// A line's start: PUSHED, PULLED, or unsaid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Triangle,
    Ring,
    Plain,
}

/// A route's points with a DISPUTED step's zigzag in them: 40 px of teeth
/// at the middle of its longest run, where that's over 60 px (the lineage
/// view's straight wire, and the timeline layer's elbows).
pub fn zigged(points: &[[f32; 2]], step: &Step) -> Vec<[f32; 2]> {
    let longest = points.windows(2).enumerate().map(|(i, p)| (i, (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))).max_by(|a, b| a.1.total_cmp(&b.1));
    match longest {
        Some((i, len)) if step.label == Label::Disputed && len > 60.0 => {
            let (a, b) = (points[i], points[i + 1]);
            let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let teeth = crate::gpu::zigzag([mid[0] - u[0] * 20.0, mid[1] - u[1] * 20.0], [mid[0] + u[0] * 20.0, mid[1] + u[1] * 20.0], 6.0, 3);
            let mut out = points[..=i].to_vec();
            out.extend(teeth);
            out.extend_from_slice(&points[i + 1..]);
            out
        }
        _ => points.to_vec(),
    }
}

/// A step's drawing.
pub fn wire_style(step: &Step) -> WireStyle {
    WireStyle {
        weight: weight(step),
        zigzag: step.label == Label::Disputed,
        agent: step.by_agent && step.label != Label::None,
        start: match step.push {
            Some(delve::graph::Push::Pushed) => Start::Triangle,
            Some(delve::graph::Push::Pulled) => Start::Ring,
            None => Start::Plain,
        },
        unsaid: step.known.is_none(),
    }
}

/// The text and mark contrasts the view draws, in `t`: (what, ratio,
/// needed). Words 4.5:1, marks 3:1. (Held by a test.)
#[cfg(test)]
pub fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = Vec::new();
    let mut words = |what: &str, fg: Rgb, bg: Rgb| out.push((format!("words: {what}"), contrast(fg, bg), 4.5));
    for (ground, name) in [(t.cell, "cell"), (t.cell_out, "repeat"), (t.hub, "centre")] {
        words(&format!("title on {name}"), t.ink, ground);
        words(&format!("kind on {name}"), t.ink2, ground);
        words(&format!("stop on {name}"), t.dim, ground);
        words(&format!("agent's on {name}"), t.agent, ground);
    }
    words("chosen title", t.selected_ink, t.selected);
    words("chosen kind", t.selected_ink2, t.selected);
    words("chosen agent's", t.selected_agent, t.selected);
    for (ground, name) in [(t.die, "die"), (t.die_fill, "grid")] {
        for (fg, what) in [(t.ink, "ink"), (t.ink2, "ink2"), (t.dim, "unsaid"), (t.hot, "PUSHED"), (t.label_documented, "DOCUMENTED"), (t.label_disputed, "DISPUTED"), (t.label_false, "FALSE"), (t.agent, "AGENT SAYS")] {
            words(&format!("{what} on {name}"), fg, ground);
        }
    }
    words("agent's plate", t.agent, t.agent_bg);
    words("agent's plate ink2", t.ink2, t.agent_bg);
    words("agent's plate unsaid", t.dim, t.agent_bg);
    words("agent's plate PUSHED", t.hot, t.agent_bg);
    let mut marks = |what: &str, fg: Rgb, bg: Rgb| out.push((format!("mark: {what}"), contrast(fg, bg), 3.0));
    marks("wire", t.trace_documented, t.die);
    marks("pushed", t.hot, t.die);
    marks("pulled ring", t.ink2, t.die);
    marks("agent's route", t.agent, t.die);
    marks("ground", t.dim, t.die);
    marks("cell edge", t.cell_edge, t.die);
    marks("centre edge", t.hub_edge, t.die);
    marks("chosen", t.selected, t.die);
    out
}

#[cfg(test)]
mod tests;
