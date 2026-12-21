//! The Sides view's layout: the head, the same-standard plate, the column
//! heads, and the rows (each crux, On no crux, the No stance strip) with
//! their cards and wires, scrolled into the rows' area.

use super::compact::{Dims, Size};
pub(super) use super::list::{crux_tag, side_counts, strip_head};
use super::*;

/// What a card is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardKind {
    /// The page in full: its kind and reads, title, link word and label.
    Full,
    /// A page already drawn in full on an earlier crux: dotted, "also on
    /// crux N" and its title.
    Also(usize),
    /// An empty side: dashed, and `? ask for this side`.
    Gap,
    /// A page under the crux on no side of the question (7.6b-3b): one
    /// line, dotted, under the crux's box, `no side · TITLE`.
    NoSide,
}

/// A card laid out (window coordinates, logical pixels, scrolled).
#[derive(Debug, Clone)]
pub(super) struct CardAt {
    /// Its place in the row's cards, in ← → order (None: the empty side's).
    pub index: Option<usize>,
    /// Its page (None: the empty side's); the tests' `sides_cards` read it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: Option<String>,
    pub side: Side,
    pub kind: CardKind,
    pub rect: Rect,
    /// Its title (or the empty side's words), wrapped to fit.
    pub title: Vec<String>,
}

/// A wire: a run of points, drawn as the map's bus; `dotted` to an also
/// card, `empty` dashed to an empty side; `end` a square where it meets
/// the crux.
#[derive(Debug, Clone)]
pub(super) struct WireAt {
    pub points: Vec<[f32; 2]>,
    pub dotted: bool,
    pub empty: bool,
    pub end: Option<[f32; 2]>,
}

/// A row laid out: a crux, On no crux, or the No stance strip.
#[derive(Debug, Clone)]
pub(super) struct RowAt {
    pub row: usize,
    pub rect: Rect,
    /// Its middle box (the crux's, On no crux's) or the strip's words.
    pub centre: Rect,
    /// A crux's (or On no crux's) title, its tag line, and its settles
    /// words, wrapped.
    pub title: Vec<String>,
    pub tag: String,
    pub settles: Vec<String>,
    pub cards: Vec<CardAt>,
    pub wires: Vec<WireAt>,
    /// Whether it's drawn: rows wholly out of the area aren't.
    pub shown: bool,
}

/// The view laid out.
#[derive(Debug, Clone, Default)]
pub(super) struct Plan {
    /// The question's box on the head line.
    pub head: Rect,
    pub plate: Rect,
    pub cols_y: f32,
    /// The rows' area (they're clipped to it and scroll in it).
    pub area: Rect,
    pub left: f32,
    pub right: f32,
    pub crux_x: f32,
    pub crux_w: f32,
    pub rows: Vec<RowAt>,
    pub content_h: f32,
    pub scroll: f32,
}

/// The head line's height, the plate's, a plate row's and the column
/// heads' (the mock-up's `.head`, `.ledger`, `.lr`, `.cols`).
const HEAD_H: f32 = 30.0;
pub(super) const PLATE_ROW: f32 = 24.0;
pub(super) const PLATE_H: f32 = 10.0 + 22.0 + 5.0 * PLATE_ROW + 8.0 + 22.0 + 8.0;
const COLS_H: f32 = 22.0;
/// Room round the No stance strip's contents (`.row`'s 12 px), and
/// between its cards (the rows' are `Dims`').
pub(super) const ROW_PAD: f32 = 12.0;
pub(super) const CARD_GAP: f32 = 12.0;
/// The least full card (`.card`'s min-height).
const CARD_MIN_H: f32 = 106.0;
/// Card widths: an also card, a No stance card (the empty side's: `Dims`).
const ALSO_W: f32 = 170.0;
pub(super) const STRIP_W: f32 = 300.0;
/// A card's insides.
pub(super) const CARD_PAD_X: f32 = 10.0;
pub(super) const CARD_PAD_T: f32 = 6.0;
/// Lines a title takes, at most: a full card's, an also card's, a crux's.
const CARD_LINES: usize = 6;
const ALSO_LINES: usize = 2;
const CRUX_LINES: usize = 3;
const SETTLES_LINES: usize = 3;
/// The view's least height: the head, the plate, the column heads and a
/// crux row's worth of rows.
pub const MIN_H: f32 = 10.0 + HEAD_H + 8.0 + PLATE_H + 10.0 + COLS_H + 8.0 + 170.0;

impl Scene {
    /// Lays the view out; keeps the scroll in range and, after a key
    /// moved the choice, scrolls the chosen row into view.
    pub(super) fn sides_layout(&mut self) -> Plan {
        let Some(view) = self.sides_view().cloned() else { return Plan::default() };
        let r = self.sides_rect();
        let mut plan = if self.sides_size() == Some(Size::List) { self.sd_list_plan(&view, r) } else { self.sd_columns_plan(&view, r) };
        // Where the rows can scroll at all and no strip says so, the More
        // badge takes its own room at the rows' foot (7.6b-3b): it never
        // covers a card or a crux, and never runs past the view.
        if !self.sides_strip_shown() && plan.content_h > plan.area.h + 0.5 {
            plan.area.h = (plan.area.h - self.sd_badge_room()).max(0.0);
        }
        let area = plan.area;
        // The scroll: in range, and the chosen row in view after a key.
        let most = (plan.content_h - area.h).max(0.0);
        let mut scroll = view.scroll.clamp(0.0, most);
        if view.follow {
            if let Some(row) = plan.rows.iter().find(|row| row.row == view.row) {
                let (top, bottom) = (row.rect.y, row.rect.bottom());
                if bottom - scroll > area.h {
                    // (Past the last row's bottom is only the foot's room.)
                    scroll = if bottom + 10.5 >= plan.content_h { most } else { bottom - area.h };
                }
                if top < scroll {
                    scroll = top;
                }
                scroll = scroll.clamp(0.0, most);
            }
        }
        if let Some(v) = self.sides_view_mut() {
            v.scroll = scroll;
            v.follow = false;
        }
        plan.scroll = scroll;
        let dy = area.y - scroll;
        for row in &mut plan.rows {
            shift_row(row, dy);
            row.shown = row.rect.bottom() > area.y && row.rect.y < area.bottom();
        }
        // What a click chooses (cards, then each row's box), for the hand.
        let hits = plan.rows.iter().filter(|r| r.shown).flat_map(|r| r.cards.iter().map(|c| (r.row, c.index, c.rect)).chain(std::iter::once((r.row, None, r.centre)))).collect();
        if let Some(v) = self.sides_view_mut() {
            v.hits = hits;
            v.area = area;
            v.laid = r;
        }
        plan
    }

    /// The columns, large or compact (`sides_dims`), in `r`.
    fn sd_columns_plan(&mut self, view: &View, r: Rect) -> Plan {
        let d = self.sides_dims();
        let left = r.x + PAD;
        let right = r.right() - PAD;
        let head = Rect::new(left, r.y + 10.0, r.w - 2.0 * PAD, HEAD_H);
        let plate = Rect::new(left, head.bottom() + 8.0, r.w - 2.0 * PAD, d.plate_h);
        let cols_y = plate.bottom() + 10.0;
        let foot = if self.sides_strip_shown() { compact::STRIP_H } else { 0.0 };
        let area = Rect::new(r.x + 9.0, cols_y + COLS_H + 4.0, r.w - 18.0, (r.bottom() - 10.0 - foot - (cols_y + COLS_H + 4.0)).max(0.0));
        let crux_w = d.crux_w.min((right - left - 2.0 * d.wire - 2.0 * d.card_w).max(d.card_w));
        let crux_x = ((left + right) / 2.0 - crux_w / 2.0).round();
        let mut plan = Plan { head, plate, cols_y, area, left, right, crux_x, crux_w, ..Plan::default() };
        let mut y = 4.0;
        let n = view.data.cruxes.len();
        for (i, crux) in view.data.cruxes.iter().enumerate() {
            let cards = row_cards(&view.data, i);
            let tag = crux_tag(crux.for_.len(), crux.against.len(), crux.agent);
            let settles = if d.one_line { "" } else { &crux.settles };
            let row = self.sd_row(&plan, d, i, y, &cards, crux.title.clone(), tag, settles);
            y = row.rect.bottom();
            plan.rows.push(row);
        }
        // On no crux: a row of its own where something's loose (or there's
        // no crux at all); else words on the strip.
        let loose = !view.data.loose.for_.is_empty() || !view.data.loose.against.is_empty();
        if loose || n == 0 {
            let cards = row_cards(&view.data, n);
            let title = if n == 0 { NO_CRUXES } else { ON_NO_CRUX };
            let tag = side_counts(view.data.loose.for_.len(), view.data.loose.against.len());
            let row = self.sd_row(&plan, d, n, y, &cards, title.to_string(), tag, "");
            y = row.rect.bottom();
            plan.rows.push(row);
        }
        let (strip, none_row) = self.sd_strip(&plan, view, y, !loose && n > 0);
        y = strip.rect.bottom();
        if let Some(none_row) = none_row {
            plan.rows.push(none_row);
        }
        plan.rows.push(strip);
        plan.content_h = y + 10.0;
        plan
    }

    /// A crux's row (or On no crux's) from `y` (content coordinates): its
    /// box in the middle, For's cards to its left from the crux outward,
    /// Against's to its right, wrapping to more lines where they don't fit.
    #[allow(clippy::too_many_arguments)]
    fn sd_row(&mut self, plan: &Plan, d: &Dims, row: usize, y: f32, cards: &[(Side, &Card)], title: String, tag: String, settles: &str) -> RowAt {
        let inner = plan.crux_w - d.crux_pad_l - d.crux_pad;
        let (lh13, lh17) = (self.sd_line_h(LOOK_DATA), self.sd_line_h(d.crux_look));
        let title = self.sd_wrap(&title, d.crux_look, inner, CRUX_LINES);
        // (Room for the lead drawn bold, wider in some faces.)
        let bold = (self.sd_measure(SETTLE, LOOK_DATA_BOLD) - self.sd_measure(SETTLE, LOOK_DATA)).max(0.0);
        let settles = if settles.is_empty() { Vec::new() } else { self.sd_wrap(&format!("{SETTLE} {settles}"), LOOK_DATA, inner - bold, SETTLES_LINES) };
        let crux_h = (d.crux_pad_v + lh13 + 3.0 + title.len() as f32 * lh17 + if settles.is_empty() { 0.0 } else { 7.0 + settles.len() as f32 * lh13 } + d.crux_pad_v).max(d.crux_min_h);
        // Each side's cards with their sizes, the empty side a gap card.
        let side_w = plan.crux_x - d.wire - plan.left;
        let mut sides: Vec<(Side, Vec<CardAt>)> = Vec::new();
        for side in [Side::For, Side::Against] {
            let mine: Vec<(usize, &Card)> = cards.iter().enumerate().filter(|(_, (s, _))| *s == side).map(|(i, (_, c))| (i, *c)).collect();
            let mut out = Vec::new();
            if !cards.iter().any(|(s, _)| *s == side) {
                let w = d.gap_w.min(side_w);
                let words = self.sd_wrap(EMPTY_SIDE, LOOK_CARD_ALSO, w - 2.0 * CARD_PAD_X, 3);
                let h = CARD_PAD_T + words.len() as f32 * self.sd_line_h(LOOK_CARD_ALSO) + 4.0 + lh13 + 7.0;
                out.push(CardAt { index: None, id: None, side, kind: CardKind::Gap, rect: Rect::new(0.0, 0.0, w, h), title: words });
            }
            for (i, c) in mine {
                out.push(if d.one_line { self.sd_line_card(i, cards[i].0, c, side_w) } else { self.sd_card(i, cards[i].0, c, None) });
            }
            sides.push((side, out));
        }
        // Lines of cards on each side, nearest the crux first.
        let mut blocks = Vec::new();
        for (side, list) in sides {
            let mut lines: Vec<Vec<CardAt>> = Vec::new();
            let mut used = 0.0;
            for c in list {
                let w = c.rect.w;
                if lines.is_empty() || used + d.gap + w > side_w + 0.5 {
                    lines.push(Vec::new());
                    used = w;
                } else {
                    used += d.gap + w;
                }
                lines.last_mut().unwrap().push(c);
            }
            let heights: Vec<f32> = lines.iter().map(|l| l.iter().map(|c| c.rect.h).fold(0.0, f32::max)).collect();
            let h = heights.iter().sum::<f32>() + d.gap * (heights.len().max(1) - 1) as f32;
            blocks.push((side, lines, heights, h));
        }
        // The pages on no side (7.6b-3b): one-line dotted cards under the
        // crux's box, in its column. The sides centre on the box.
        let mut no_side: Vec<CardAt> = cards.iter().enumerate().filter(|(_, (s, _))| *s == Side::Neither).map(|(i, (_, c))| self.sd_no_side_card(i, c, plan.crux_w)).collect();
        let below: f32 = no_side.iter().map(|c| d.gap + c.rect.h).sum();
        let side_h = blocks.iter().map(|b| b.3).fold(0.0, f32::max);
        let cy = y + d.row_pad + crux_h.max(side_h) / 2.0;
        let h = (cy + crux_h / 2.0 + below).max(cy + side_h / 2.0) + d.row_pad - y;
        let centre = Rect::new(plan.crux_x, (cy - crux_h / 2.0).round(), plan.crux_w, crux_h);
        let mut ny = centre.bottom() + d.gap;
        for c in &mut no_side {
            c.rect = Rect::new(plan.crux_x, ny, plan.crux_w, c.rect.h);
            ny += c.rect.h + d.gap;
        }
        let mut placed = Vec::new();
        let mut wires = Vec::new();
        for (side, lines, heights, bh) in blocks {
            let mut top = cy - bh / 2.0;
            let near = if side == Side::For { plan.crux_x - d.wire } else { plan.crux_x + plan.crux_w + d.wire };
            let mut line_cys = Vec::new();
            let empty = lines.iter().flatten().all(|c| c.kind == CardKind::Gap);
            for (line, lh) in lines.into_iter().zip(heights) {
                let mut edge = near;
                let lcy = top + lh / 2.0;
                line_cys.push(lcy);
                let mut prev: Option<(f32, CardKind)> = None;
                for mut c in line {
                    let w = c.rect.w;
                    let x = if side == Side::For { edge - w } else { edge };
                    c.rect = Rect::new(x, (lcy - c.rect.h / 2.0).round(), w, c.rect.h);
                    // The bus between neighbours: from the outer card to the inner.
                    if let Some((at, kind)) = prev {
                        let outer = if side == Side::For { c.rect.right() } else { c.rect.x };
                        let dotted = matches!(kind, CardKind::Also(_)) || matches!(c.kind, CardKind::Also(_));
                        wires.push(WireAt { points: vec![[outer, lcy], [at, lcy]], dotted, empty: false, end: None });
                    }
                    prev = Some((if side == Side::For { c.rect.x } else { c.rect.right() }, c.kind));
                    edge = if side == Side::For { x - d.gap } else { x + w + d.gap };
                    placed.push(c);
                }
                top += lh + d.gap;
            }
            // The wire to the crux: one line straight across; more join a
            // bus halfway, which runs to the crux at the row's middle.
            let at_crux = if side == Side::For { plan.crux_x } else { plan.crux_x + plan.crux_w };
            let end = (!empty).then(|| [if side == Side::For { at_crux - 4.0 } else { at_crux + 4.0 }, cy]);
            if line_cys.len() <= 1 {
                let lcy = line_cys.first().copied().unwrap_or(cy);
                wires.push(WireAt { points: vec![[near, lcy], [at_crux, lcy]], dotted: false, empty, end });
            } else {
                let bus = (near + at_crux) / 2.0;
                for lcy in &line_cys {
                    wires.push(WireAt { points: vec![[near, *lcy], [bus, *lcy]], dotted: false, empty, end: None });
                }
                let (a, b) = (line_cys[0], *line_cys.last().unwrap());
                wires.push(WireAt { points: vec![[bus, a], [bus, b]], dotted: false, empty, end: None });
                wires.push(WireAt { points: vec![[bus, cy], [at_crux, cy]], dotted: false, empty, end });
            }
        }
        placed.extend(no_side);
        RowAt { row, rect: Rect::new(plan.area.x, y, plan.area.w, h), centre, title, tag, settles, cards: placed, wires, shown: true }
    }

    /// A card for page `c`, `index` in its row's ← → order, sized (placed
    /// later); `w` overrides its width (the strip's cards).
    pub(super) fn sd_card(&mut self, index: usize, side: Side, c: &Card, w: Option<f32>) -> CardAt {
        let lh13 = self.sd_line_h(LOOK_DATA);
        match c.also {
            Some(k) => {
                let w = w.unwrap_or(ALSO_W);
                let title = self.sd_wrap(&c.title, LOOK_CARD_ALSO, w - 2.0 * CARD_PAD_X, ALSO_LINES);
                let h = CARD_PAD_T + lh13 + 3.0 + title.len() as f32 * self.sd_line_h(LOOK_CARD_ALSO) + 7.0;
                CardAt { index: Some(index), id: Some(c.id.clone()), side, kind: CardKind::Also(k), rect: Rect::new(0.0, 0.0, w, h), title }
            }
            None => {
                let w = w.unwrap_or(CARD_W);
                let title = self.sd_wrap(&c.title, LOOK_CARD, w - 2.0 * CARD_PAD_X, CARD_LINES);
                let h = (CARD_PAD_T + lh13 + 3.0 + title.len() as f32 * self.sd_line_h(LOOK_CARD) + 3.0 + lh13 + 8.0).max(if w > CARD_W { 0.0 } else { CARD_MIN_H });
                CardAt { index: Some(index), id: Some(c.id.clone()), side, kind: CardKind::Full, rect: Rect::new(0.0, 0.0, w, h), title }
            }
        }
    }
}

/// A row's cards in ← → order: For's from the crux outward, then
/// Against's, then the pages under it on no side (row `n` is On no crux,
/// past it No stance).
pub(super) fn row_cards(data: &Sides, row: usize) -> Vec<(Side, &Card)> {
    fn tag(side: Side, list: &[Card]) -> Vec<(Side, &Card)> {
        list.iter().map(|c| (side, c)).collect()
    }
    match data.cruxes.get(row) {
        Some(c) => [tag(Side::For, &c.for_), tag(Side::Against, &c.against), tag(Side::Neither, &c.no_side)].concat(),
        None if row == data.cruxes.len() => [tag(Side::For, &data.loose.for_), tag(Side::Against, &data.loose.against)].concat(),
        None => tag(Side::NoStance, &data.no_stance),
    }
}

fn shift_row(row: &mut RowAt, dy: f32) {
    row.rect.y += dy;
    row.centre.y += dy;
    for c in &mut row.cards {
        c.rect.y += dy;
    }
    for w in &mut row.wires {
        for p in &mut w.points {
            p[1] += dy;
        }
        if let Some(e) = &mut w.end {
            e[1] += dy;
        }
    }
}
