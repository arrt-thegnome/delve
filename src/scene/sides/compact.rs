//! The Sides view by the window's size (step 7.6b-3a): which of the three
//! layouts a layout pass takes, and the compact one (the mock-up's 1700 px
//! rules). Compact keeps the large layout's columns, narrower: a 380 px
//! crux column, 36 px wires, one-line cards stacked down each side, the
//! crux boxes without their `Would settle it:` line (the side pane has
//! it) and the plate without its page labels row. The list is `list.rs`.

use super::layout::{CardAt, CardKind, PLATE_H, PLATE_ROW};
use super::*;

/// The view's layouts, chosen on every layout pass by its room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Size {
    /// The five columns with full cards (7.6b-2).
    Large,
    /// The columns with one-line cards.
    Compact,
    /// No columns: a list of cruxes with their counts.
    List,
}

/// What differs between the large and the compact columns.
pub(super) struct Dims {
    /// The least card a side's column holds (the crux shrinks to keep it).
    pub card_w: f32,
    pub wire: f32,
    pub crux_w: f32,
    /// Between cards, and round a row's contents.
    pub gap: f32,
    pub row_pad: f32,
    /// A crux box's insides: left (past the number box), right, top and
    /// bottom; its least height.
    pub crux_pad_l: f32,
    pub crux_pad: f32,
    pub crux_pad_v: f32,
    pub crux_min_h: f32,
    /// The number box: its side and its place in the crux box.
    pub num: f32,
    pub num_at: (f32, f32),
    pub crux_look: Look,
    /// The empty side's card's width at most.
    pub gap_w: f32,
    pub plate_h: f32,
    /// One-line cards (`sd_line_card`), and no settles line.
    pub one_line: bool,
}

/// The large layout's (7.6b-2's numbers, unchanged).
pub(super) const LARGE: Dims = Dims {
    card_w: CARD_W,
    wire: WIRE_W,
    crux_w: CRUX_W,
    gap: 12.0,
    row_pad: 12.0,
    crux_pad_l: 54.0,
    crux_pad: 14.0,
    crux_pad_v: 10.0,
    crux_min_h: 54.0,
    num: 30.0,
    num_at: (12.0, 12.0),
    crux_look: LOOK_CRUX,
    gap_w: 300.0,
    plate_h: PLATE_H,
    one_line: false,
};

/// The compact layout's (the mock-up's `@media(max-width:1700px)`).
pub(super) const COMPACT: Dims = Dims {
    card_w: 160.0,
    wire: 36.0,
    crux_w: 380.0,
    gap: 4.0,
    row_pad: 8.0,
    crux_pad_l: 46.0,
    crux_pad: 10.0,
    crux_pad_v: 8.0,
    crux_min_h: 46.0,
    num: 28.0,
    num_at: (8.0, 9.0),
    crux_look: Look::read(15.0).bold(),
    gap_w: f32::MAX,
    plate_h: PLATE_H - PLATE_ROW,
    one_line: true,
};

/// The least view the compact columns fit in: one 160 px card a side.
pub(super) const COMPACT_W: f32 = 2.0 * COMPACT.card_w + 2.0 * COMPACT.wire + COMPACT.crux_w + 2.0 * PAD;
/// A one-line card's height, and the No stance strip's cards' width.
const LINE_CARD_H: f32 = 27.0;
const LINE_STRIP_W: f32 = 380.0;
/// The choice strip under the rows (`list.rs` draws it).
pub(super) const STRIP_H: f32 = 28.0;
/// The compact view's least height: the head, the plate, the column heads,
/// a crux row with three one-line cards a side, and the choice strip.
pub(super) const COMPACT_H: f32 = 10.0 + 30.0 + 8.0 + COMPACT.plate_h + 10.0 + 22.0 + 8.0 + 3.0 * LINE_CARD_H + 2.0 * 4.0 + 2.0 * 8.0 + STRIP_H + 10.0;

impl Scene {
    /// The layout this view takes now (None: too short even for the list).
    pub(super) fn sides_size(&self) -> Option<Size> {
        let r = self.sides_rect();
        if r.w >= MIN_W && r.h >= layout::MIN_H {
            Some(Size::Large)
        } else if r.w >= COMPACT_W && r.h >= COMPACT_H {
            Some(Size::Compact)
        } else if r.h >= list::MIN_H {
            Some(Size::List)
        } else {
            None
        }
    }

    /// The columns' numbers for this layout (the list has none: large's).
    pub(super) fn sides_dims(&self) -> &'static Dims {
        if self.sides_size() == Some(Size::Compact) { &COMPACT } else { &LARGE }
    }

    /// Whether the choice strip shows under the rows: always in the list,
    /// and in compact where no side pane says what's chosen.
    pub(super) fn sides_strip_shown(&self) -> bool {
        match self.sides_size() {
            Some(Size::List) => true,
            Some(Size::Compact) => self.layout.side.is_none(),
            Some(Size::Large) | None => false,
        }
    }

    /// A one-line card for page `c`, `w` wide (placed later).
    pub(super) fn sd_line_card(&mut self, index: usize, side: Side, c: &Card, w: f32) -> CardAt {
        let kind = c.also.map_or(CardKind::Full, CardKind::Also);
        CardAt { index: Some(index), id: Some(c.id.clone()), side, kind, rect: Rect::new(0.0, 0.0, w, LINE_CARD_H), title: vec![c.title.clone()] }
    }

    /// A no-side card for page `c` (7.6b-3b), `w` wide, at every size: one
    /// line, `no side · TITLE`.
    pub(super) fn sd_no_side_card(&mut self, index: usize, c: &Card, w: f32) -> CardAt {
        CardAt { index: Some(index), id: Some(c.id.clone()), side: Side::Neither, kind: CardKind::NoSide, rect: Rect::new(0.0, 0.0, w, LINE_CARD_H), title: vec![format!("no side · {}", c.title)] }
    }

    /// The No stance strip's card width in compact, at most.
    pub(super) fn sd_line_strip_w(&self) -> f32 {
        LINE_STRIP_W
    }

    /// A one-line card: its title cut to fit, then `read N of M` and the
    /// link's glyph (no link word; the glyph's shape is its label); an
    /// also card its title, dotted; the empty side's words and `?`.
    pub(super) fn sd_line_card_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, view: &View, row: usize, c: &CardAt, lit: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let b = c.rect;
        let (fill, edge, dash) = match c.kind {
            CardKind::Full => (t.cell, t.cell_edge, 0.0),
            CardKind::Also(_) | CardKind::NoSide => (t.die_fill, t.cell_edge, 2.0),
            CardKind::Gap => (t.die, t.dim, 5.0),
        };
        self.solid(quads, b, fill, 1.0);
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.0 * s, dash * s, edge, 1.0));
        if lit {
            quads.push(Quad::outline((b.x - 3.0) * s, (b.y - 3.0) * s, (b.w + 6.0) * s, (b.h + 6.0) * s, 0.0, 2.0 * s, 0.0, t.focus, 1.0));
        }
        let x = b.x + 8.0;
        let inner = b.w - 16.0;
        let cy = b.y + b.h / 2.0;
        let card = c.index.and_then(|i| layout::row_cards(&view.data, row).get(i).map(|(_, c)| (*c).clone()));
        match (c.kind, card) {
            (CardKind::Gap, _) => {
                let lh = self.sd_line_h(LOOK_CARD_ALSO);
                let mut y = b.y + 5.0;
                for line in &c.title {
                    let shown = self.text(gpu, line, LOOK_CARD_ALSO);
                    self.put(quads, &shown, x, y, t.ink2, 1.0);
                    y += lh;
                }
                let (ask, _) = self.fitted(gpu, ASK_SIDE, LOOK_DATA, inner);
                self.put(quads, &ask, x, y + 2.0, t.ink, 1.0);
            }
            (CardKind::Also(_) | CardKind::NoSide, _) => {
                let (title, _) = self.fitted(gpu, &c.title[0], LOOK_CARD_ALSO, inner);
                self.put(quads, &title, x, cy - title.h / 2.0, t.ink, 1.0);
            }
            (CardKind::Full, Some(card)) => {
                // From the right: the glyph, then `read N of M`; the title
                // keeps at least half the card, or the glyph goes first.
                let glyph = c.side != Side::NoStance && c.side != Side::Neither;
                let read = format!("read {} of {}", card.read, card.sources);
                let rw = self.sd_measure(&read, LOOK_DATA);
                let gw = if glyph && inner - rw - 8.0 - 42.0 >= inner * 0.4 { 42.0 } else { 0.0 };
                let room = (inner - rw - 8.0 - gw).max(0.0);
                let (title, _) = self.fitted(gpu, &card.title, LOOK_CARD, room);
                self.put(quads, &title, x, cy - title.h / 2.0, t.ink, 1.0);
                let (r, _) = self.fitted(gpu, &read, LOOK_DATA, (inner - gw).max(0.0));
                let rx = b.right() - 8.0 - gw - r.w;
                self.put(quads, &r, rx, cy - r.h / 2.0, t.dim, 1.0);
                if gw > 0.0 {
                    self.trace_glyph(quads, card.link_label, card.link_by_agent, 1, b.right() - 8.0 - 34.0, cy, t.bus_children);
                }
            }
            (CardKind::Full, None) => {}
        }
    }
}
