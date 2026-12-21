//! Drawing the Sides view (the mock-up's direction A): its ground, the
//! head line, the column heads, and the rows with their crux boxes, cards
//! and wires, clipped to their area. The plate is `plate.rs`.

use super::compact::Size;
use super::layout::{CardAt, RowAt, WireAt, CARD_PAD_T, CARD_PAD_X};
use super::*;
use crate::gpu::{polyline, Stroke};

impl Scene {
    /// A text's width in logical pixels (the layout's and the drawing's).
    pub(super) fn sd_measure(&mut self, text: &str, look: Look) -> f32 {
        let px = self.px(look);
        self.text.measure(text, px) / self.scale
    }

    /// A line's height for `look`, in logical pixels.
    pub(super) fn sd_line_h(&self, look: Look) -> f32 {
        (self.logical_size(look) * 1.3).ceil()
    }

    /// `text` wrapped to `w` logical pixels, at most `lines` lines.
    pub(super) fn sd_wrap(&mut self, text: &str, look: Look, w: f32, lines: usize) -> Vec<String> {
        let px = self.px(look);
        self.text.wrap(text, px, w.max(1.0) * self.scale, lines)
    }

    /// The More badge's room under the rows: its box and 2 px each side.
    pub(super) fn sd_badge_room(&self) -> f32 {
        self.sd_line_h(LOOK_DATA_BOLD) + 6.0 + 4.0
    }

    /// The view in the map's place.
    pub(in crate::scene) fn sides_quads(&mut self, gpu: &Gpu, _now: Instant) -> Vec<Quad> {
        let r = self.sides_rect();
        let plan = self.sides_layout();
        let Some(view) = self.sides_view().cloned() else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        // The ground: the die's, with its grid, and a frame inside.
        self.solid(&mut quads, r, t.die, 1.0);
        let mut gx = r.x + 28.0;
        while gx < r.right() {
            self.solid(&mut quads, Rect::new(gx, r.y, 1.0, r.h), t.die_fill, 1.0);
            gx += 28.0;
        }
        let mut gy = r.y + 28.0;
        while gy < r.bottom() {
            self.solid(&mut quads, Rect::new(r.x, gy, r.w, 1.0), t.die_fill, 1.0);
            gy += 28.0;
        }
        let frame = r.inset(8.0);
        quads.push(Quad::outline(frame.x * s, frame.y * s, frame.w * s, frame.h * s, 0.0, 1.0 * s, 0.0, t.frame, 1.0));
        let mut content = Vec::new();
        let list = self.sides_size() == Some(Size::List);
        self.sd_head(gpu, &mut content, &plan, &view);
        self.sd_plate(gpu, &mut content, &plan, &view);
        if !list {
            self.sd_cols(gpu, &mut content, &plan, &view);
        }
        let mut rows = Vec::new();
        for row in plan.rows.iter().filter(|row| row.shown) {
            self.sd_row_quads(gpu, &mut rows, &plan, &view, row);
        }
        let a = plan.area;
        content.extend(rows.into_iter().map(|q| q.clipped(a.x * s, a.y * s, a.w * s, a.h * s)));
        // More below or above: said at the rows' foot, from where the rows'
        // boxes and cards are drawn (not the foot's padding).
        let drawn = plan.rows.iter().flat_map(|row| row.cards.iter().map(|c| c.rect).chain(std::iter::once(row.centre)));
        let (top, bottom) = drawn.fold((f32::MAX, f32::MIN), |(t, b), r| (t.min(r.y), b.max(r.bottom())));
        let words = if bottom > a.bottom() + 0.5 {
            Some("MORE BELOW · THE WHEEL")
        } else if top < a.y - 0.5 {
            Some("MORE ABOVE · THE WHEEL")
        } else {
            None
        };
        // Where the choice strip shows, it says so at its right instead,
        // off the rows (7.6b-3a).
        if self.sides_strip_shown() {
            self.sd_choice_strip(gpu, &mut content, &plan, &view, words);
        } else if let Some(words) = words {
            // In its own room under the rows (`sides_layout`), off them.
            let shown = self.text(gpu, &self.label(words), LOOK_DATA_BOLD);
            let b = Rect::new(a.right() - shown.w - 24.0, a.bottom() + 2.0, shown.w + 16.0, shown.h + 6.0);
            self.panel_box(&mut content, b, t.die, t.rule, false);
            self.put(&mut content, &shown, b.x + 8.0, b.y + 3.0, t.ink, 1.0);
        }
        // The view's own clip on the rest; the rows keep theirs (inside it).
        quads.extend(content.into_iter().map(|q| if q.clip.is_some() { q } else { q.clipped(r.x * s, r.y * s, r.w * s, r.h * s) }));
        quads
    }

    /// The head line: the question on the selection's fill, then its
    /// counts, the cruxes in the agent's ink where they're an agent's.
    fn sd_head(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View) {
        let t = self.theme.clone();
        let h = plan.head;
        let title = self.graph.get(&view.data.question).map(|q| q.title.clone()).unwrap_or_default();
        // The list's are the mock-up's 800 px sizes.
        let small = self.sides_size() == Some(Size::List);
        let (look_q, look) = if small { (list::LOOK_Q, list::LOOK_SMALL) } else { (LOOK_Q, LOOK_DATA) };
        let (q, _) = self.fitted(gpu, &title, look_q, h.w * 0.6);
        self.solid(quads, Rect::new(h.x, h.y, q.w + 12.0, h.h), t.selected, 1.0);
        self.put(quads, &q, h.x + 6.0, h.y + (h.h - q.h) / 2.0, t.selected_ink, 1.0);
        let (counts, cruxes, agent) = head_words(&view.data);
        let x = h.x + q.w + if small { 20.0 } else { 26.0 };
        let (a, _) = self.fitted(gpu, &format!("{counts} · "), look, (h.right() - x).max(0.0));
        self.put(quads, &a, x, h.y + (h.h - a.h) / 2.0, t.ink2, 1.0);
        let (b, _) = self.fitted(gpu, &cruxes, look, (h.right() - x - a.w).max(0.0));
        self.put(quads, &b, x + a.w, h.y + (h.h - b.h) / 2.0, if agent { t.agent } else { t.ink2 }, 1.0);
    }

    /// The column heads: For N left, the cruxes over the middle, Against N right.
    fn sd_cols(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View) {
        let t = self.theme.clone();
        let (f, a, n) = (view.data.plate.for_.pages, view.data.plate.against.pages, view.data.cruxes.len());
        let y = plan.cols_y;
        let wire = self.sides_dims().wire;
        let heads = [
            (format!("For {f}"), " · left of the cruxes", plan.crux_x - wire, 1.0),
            (format!("Cruxes {n}"), if n == 0 { " · none yet" } else { " · where the sides part · ↑ ↓" }, plan.crux_x + plan.crux_w / 2.0, 0.5),
            (format!("Against {a}"), " · right of the cruxes", plan.crux_x + plan.crux_w + wire, 0.0),
        ];
        for (bold, rest, at, align) in heads {
            let b = self.text(gpu, &bold, LOOK_DATA_BOLD);
            let r = self.text(gpu, rest, LOOK_DATA);
            // Kept inside the frame (Against's head at the narrowest window).
            let x = (at - (b.w + r.w) * align).min(plan.right - b.w - r.w).max(plan.left);
            self.put(quads, &b, x, y, t.ink, 1.0);
            self.put(quads, &r, x + b.w, y, t.ink2, 1.0);
        }
    }

    /// A row: its wires under, its middle box, its cards, and the rule under it.
    fn sd_row_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View, row: &RowAt) {
        if self.sides_size() == Some(Size::List) {
            return self.sd_list_row(gpu, quads, view, row);
        }
        let t = self.theme.clone();
        let s = self.scale;
        let chosen = view.row == row.row;
        let strip = row.row == view.data.cruxes.len() + 1;
        let none_words = row.row == view.data.cruxes.len() && row.cards.is_empty() && row.title.is_empty();
        for w in &row.wires {
            self.sd_wire(quads, w);
        }
        if strip {
            self.sd_strip_words(gpu, quads, view, row, chosen);
        } else if none_words {
            let shown = self.text(gpu, &format!("{ON_NO_CRUX}: none"), LOOK_DATA);
            self.put(quads, &shown, row.centre.x, row.centre.y, t.ink2, 1.0);
            if chosen {
                let b = row.rect;
                quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.5 * s, 0.0, t.focus, 1.0));
            }
        } else {
            // The chosen row's crux is lit whether or not a card is chosen.
            self.sd_centre(gpu, quads, view, row, chosen);
        }
        for c in &row.cards {
            let lit = chosen && view.card.is_some() && c.index == view.card;
            // (A no-side card is one line at every size.)
            if self.sides_dims().one_line || c.kind == CardKind::NoSide {
                self.sd_line_card_quads(gpu, quads, view, row.row, c, lit);
            } else {
                self.sd_card_quads(gpu, quads, view, row.row, c, lit);
            }
        }
        if !none_words && !strip {
            // The dashed rule under the row (`.row`'s border).
            let y = row.rect.bottom() - 1.0;
            quads.push(Quad::outline(plan.left * s, y * s, (plan.right - plan.left) * s, 1.0 * s, 0.0, 1.0 * s, 4.0 * s, t.seal_outer, 1.0));
        }
    }

    /// The No stance strip's words, lit when it's the chosen row.
    fn sd_strip_words(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, view: &View, row: &RowAt, chosen: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let head = self.text(gpu, &layout::strip_head(view.data.no_stance.len()), LOOK_DATA_BOLD);
        self.put(quads, &head, row.centre.x, row.centre.y, t.ink, 1.0);
        let rest = self.text(gpu, STRIP_REST, LOOK_DATA);
        self.put(quads, &rest, row.centre.x + head.w, row.centre.y, t.ink2, 1.0);
        if chosen {
            let b = row.rect;
            quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.5 * s, 0.0, t.focus, 1.0));
        }
    }

    /// A crux's box (or On no crux's): its number, its tag line, its title
    /// and what would settle it; lit (the selection's fill) when chosen.
    fn sd_centre(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, view: &View, row: &RowAt, lit: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let b = row.centre;
        let crux = view.data.cruxes.get(row.row);
        let waiting = crux.is_some_and(|c| c.agent);
        let (fill, edge, dash) = match (lit, crux.is_some()) {
            (true, _) => (t.selected, t.selected_ink, if waiting { 6.0 } else { 0.0 }),
            (false, true) => (t.hub, if waiting { t.new_ink } else { t.hub_edge }, if waiting { 6.0 } else { 0.0 }),
            (false, false) => (t.die_fill, t.frame, 0.0),
        };
        self.solid(quads, b, fill, 1.0);
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 2.0 * s, dash * s, edge, 1.0));
        let (ink, ink2, agent_ink) = if lit { (t.selected_ink, t.selected_ink2, t.selected_agent) } else { (t.ink, t.ink2, t.agent) };
        let d = self.sides_dims();
        let x = b.x + d.crux_pad_l;
        let inner = b.w - d.crux_pad_l - d.crux_pad;
        // The number box, or none on On no crux.
        if crux.is_some() {
            let nb = Rect::new(b.x + d.num_at.0, b.y + d.num_at.1, d.num, d.num);
            quads.push(Quad::outline(nb.x * s, nb.y * s, nb.w * s, nb.h * s, 0.0, 1.5 * s, 0.0, ink, 1.0));
            let num = self.text(gpu, &(row.row + 1).to_string(), LOOK_NUM);
            self.put(quads, &num, nb.x + (nb.w - num.w) / 2.0, nb.y + (nb.h - num.h) / 2.0, ink, 1.0);
        }
        let lh13 = self.sd_line_h(LOOK_DATA);
        let lh17 = self.sd_line_h(d.crux_look);
        let mut y = b.y + d.crux_pad_v;
        // The tag line: "3 for · 1 against · crux", then "agent's" in its ink.
        let (head, agent) = match row.tag.strip_suffix(" · agent's") {
            Some(head) => (head.to_string(), true),
            None => (row.tag.clone(), false),
        };
        let (shown, _) = self.fitted(gpu, &head, LOOK_DATA, inner);
        self.put(quads, &shown, x, y, ink2, 1.0);
        if agent {
            let (more, _) = self.fitted(gpu, " · agent's", LOOK_DATA, (inner - shown.w).max(0.0));
            self.put(quads, &more, x + shown.w, y, agent_ink, 1.0);
        }
        y += lh13 + 3.0;
        for line in &row.title {
            let shown = self.text(gpu, line, d.crux_look);
            self.put(quads, &shown, x, y, ink, 1.0);
            y += lh17;
        }
        if !row.settles.is_empty() {
            y += 7.0;
            for (i, line) in row.settles.iter().enumerate() {
                match line.strip_prefix(SETTLE).filter(|_| i == 0) {
                    Some(rest) => {
                        let lead = self.text(gpu, SETTLE, LOOK_DATA_BOLD);
                        self.put(quads, &lead, x, y, ink, 1.0);
                        let (shown, _) = self.fitted(gpu, rest, LOOK_DATA, (inner - lead.w).max(0.0));
                        self.put(quads, &shown, x + lead.w, y, ink2, 1.0);
                    }
                    None => {
                        let shown = self.text(gpu, line, LOOK_DATA);
                        self.put(quads, &shown, x, y, ink2, 1.0);
                    }
                }
                y += lh13;
            }
        }
    }

    /// A card: in full (its kind and reads, title, link word and label),
    /// dotted (also on an earlier crux), or dashed (an empty side, `?`).
    #[allow(clippy::too_many_arguments)]
    fn sd_card_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, view: &View, row: usize, c: &CardAt, lit: bool) {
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
        let inner = b.w - 2.0 * CARD_PAD_X;
        let lh13 = self.sd_line_h(LOOK_DATA);
        let mut y = b.y + CARD_PAD_T;
        let card = c.index.and_then(|i| layout::row_cards(&view.data, row).get(i).map(|(_, c)| (*c).clone()));
        let centred = |w: f32| b.x + (b.w - w) / 2.0;
        match (c.kind, card) {
            (CardKind::Gap, _) => {
                let lh = self.sd_line_h(LOOK_CARD_ALSO);
                for line in &c.title {
                    let shown = self.text(gpu, line, LOOK_CARD_ALSO);
                    self.put(quads, &shown, b.x + CARD_PAD_X, y, t.ink2, 1.0);
                    y += lh;
                }
                let (ask, _) = self.fitted(gpu, ASK_SIDE, LOOK_DATA, inner);
                self.put(quads, &ask, b.x + CARD_PAD_X, y + 4.0, t.ink, 1.0);
            }
            (CardKind::Also(k), _) => {
                let (m, _) = self.fitted(gpu, &format!("also on crux {k}"), LOOK_DATA, inner);
                self.put(quads, &m, centred(m.w), y, t.dim, 1.0);
                y += lh13 + 3.0;
                let lh = self.sd_line_h(LOOK_CARD_ALSO);
                for line in &c.title {
                    let shown = self.text(gpu, line, LOOK_CARD_ALSO);
                    self.put(quads, &shown, centred(shown.w), y, t.ink, 1.0);
                    y += lh;
                }
            }
            (CardKind::Full, Some(card)) => {
                let (m, _) = self.fitted(gpu, &format!("{} · read {} of {}", card.kind.to_lowercase(), card.read, card.sources), LOOK_DATA, inner);
                self.put(quads, &m, centred(m.w), y, t.dim, 1.0);
                y += lh13 + 3.0;
                let lh = self.sd_line_h(LOOK_CARD);
                for line in &c.title {
                    let shown = self.text(gpu, line, LOOK_CARD);
                    self.put(quads, &shown, centred(shown.w), y, t.ink, 1.0);
                    y += lh;
                }
                // The foot: the link's glyph, its word and its label, at the bottom.
                let fy = b.bottom() - 7.0 - lh13;
                let (word, label, ink) = foot(&t, &card, c.side);
                let gw = if c.side == Side::NoStance { 0.0 } else { 34.0 + 7.0 };
                let ww = self.sd_measure(&word, LOOK_DATA);
                let (lab, _) = self.fitted(gpu, &label, LOOK_DATA, (inner - gw - ww).max(0.0));
                let x = centred(gw + ww + lab.w).max(b.x + CARD_PAD_X);
                if gw > 0.0 {
                    self.trace_glyph(quads, card.link_label, card.link_by_agent, 1, x, fy + lh13 / 2.0, t.bus_children);
                }
                let (w, _) = self.fitted(gpu, &word, LOOK_DATA, inner - gw);
                self.put(quads, &w, x + gw, fy, t.ink2, 1.0);
                self.put(quads, &lab, x + gw + w.w, fy, ink, 1.0);
            }
            // (Drawn one line, by `sd_line_card_quads`.)
            (CardKind::Full, None) | (CardKind::NoSide, _) => {}
        }
    }

    /// A wire as the map's bus: solid, dotted to an also card, dashed and
    /// dim to an empty side; a square where it meets the crux.
    fn sd_wire(&self, quads: &mut Vec<Quad>, w: &WireAt) {
        let t = &self.theme;
        let s = self.scale;
        let pts: Vec<[f32; 2]> = w.points.iter().map(|p| [p[0] * s, p[1] * s]).collect();
        let stroke = match (w.empty, w.dotted) {
            (true, _) => Stroke::new(2.0 * s).dashed(5.0 * s, 4.0 * s),
            (false, true) => Stroke::new(2.0 * s).dashed(2.0 * s, 3.0 * s),
            (false, false) => Stroke::new(2.0 * s),
        };
        quads.extend(polyline(&pts, stroke, if w.empty { t.dim } else { t.bus_children }, 1.0));
        if let Some([x, y]) = w.end {
            let b = Rect::new(x - 4.5, y - 4.5, 9.0, 9.0);
            self.solid(quads, b, t.die, 1.0);
            quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 2.0 * s, 0.0, t.bus_children, 1.0));
        }
    }
}

/// A card's foot: its link word ("for · ", "against · "), its label in
/// words, and the label's ink.
pub(super) fn foot(t: &Theme, c: &Card, side: Side) -> (String, String, Rgb) {
    let word = match side {
        Side::For => "for · ",
        Side::Against => "against · ",
        Side::Neither => "no side · ",
        Side::NoStance => "no stance · ",
    };
    if side == Side::NoStance || side == Side::Neither {
        return (word.into(), "set one on the map".into(), t.ink2);
    }
    let (label, ink) = match (c.link_label, c.link_by_agent) {
        (Label::None, _) => ("no label".to_string(), t.dim),
        (l, true) => (format!("agent says {}", l.word().to_lowercase()), t.agent),
        (l, false) => (l.word().to_lowercase(), crate::scene::draw::label_ink(t, l)),
    };
    (word.into(), label, ink)
}

/// The head line's words: the counts, the cruxes' count, and whether
/// they're an agent's ("3 CRUXES, AN AGENT'S").
pub(super) fn head_words(data: &Sides) -> (String, String, bool) {
    let n = data.cruxes.len();
    let agent = n > 0 && data.cruxes.iter().all(|c| c.agent);
    let counts = format!("{} FOR · {} AGAINST · {} NO STANCE", data.plate.for_.pages, data.plate.against.pages, data.no_stance_count);
    let cruxes = format!("{n} {}{}", if n == 1 { "CRUX" } else { "CRUXES" }, if agent { ", AN AGENT'S" } else { "" });
    (counts, cruxes, agent)
}
