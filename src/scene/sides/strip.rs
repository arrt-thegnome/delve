//! The Sides view's No stance strip, laid out (moved out of `layout.rs`,
//! 7.6b-3b, so the crux column's no-side cards have room there).

use super::layout::{strip_head, CardAt, Plan, RowAt, CARD_GAP, ROW_PAD, STRIP_W};
use super::*;

impl Scene {
    /// The No stance strip from `y`: "No stance N · on no side, no crux",
    /// its cards flowing right, and, when nothing is loose, "On no crux:
    /// none" at the right of its first line (its own row, to choose).
    pub(super) fn sd_strip(&mut self, plan: &Plan, view: &View, y: f32, none_words: bool) -> (RowAt, Option<RowAt>) {
        let n = view.data.cruxes.len();
        let lh13 = self.sd_line_h(LOOK_DATA);
        let label_w = self.sd_measure(&strip_head(view.data.no_stance.len()), LOOK_DATA_BOLD) + self.sd_measure(STRIP_REST, LOOK_DATA);
        let none_w = if none_words { self.sd_measure(&format!("{ON_NO_CRUX}: none"), LOOK_DATA) } else { 0.0 };
        let x0 = plan.left + label_w + 16.0;
        let x1 = plan.right - if none_words { none_w + 16.0 } else { 0.0 };
        let one_line = self.sides_dims().one_line;
        let w = if one_line { self.sd_line_strip_w() } else { STRIP_W }.min((x1 - x0).max(CARD_W));
        let mut cards: Vec<CardAt> = view.data.no_stance.iter().enumerate().map(|(i, c)| if one_line { self.sd_line_card(i, Side::NoStance, c, w) } else { self.sd_card(i, Side::NoStance, c, Some(w)) }).collect();
        // Flow: left to right, wrapping.
        let (mut x, mut top, mut line_h) = (x0, y + ROW_PAD, lh13);
        let (mut first_line_h, mut first_end) = (None, None);
        for c in &mut cards {
            if x + c.rect.w > x1 + 0.5 && x > x0 {
                first_line_h.get_or_insert(line_h);
                first_end.get_or_insert(x);
                top += line_h + CARD_GAP;
                x = x0;
                line_h = lh13;
            }
            c.rect.x = x;
            c.rect.y = top;
            line_h = line_h.max(c.rect.h);
            x += c.rect.w + CARD_GAP;
        }
        let first_h = first_line_h.unwrap_or(line_h);
        let h = top + line_h + ROW_PAD - y;
        // (A little wider than its measure: the words' bitmaps run over it.)
        let label = Rect::new(plan.left, y + ROW_PAD + (first_h - lh13) / 2.0, label_w + 8.0, lh13);
        let strip = RowAt { row: n + 1, rect: Rect::new(plan.area.x, y, plan.area.w, h), centre: label, title: Vec::new(), tag: String::new(), settles: Vec::new(), cards, wires: Vec::new(), shown: true };
        // "On no crux: none" just after the first line's cards (the mock-up's).
        let none_x = first_end.unwrap_or(x) + 4.0;
        let none = none_words.then(|| {
            let at = Rect::new(none_x.min(plan.right - none_w), label.y, none_w, lh13);
            // (Its box a little wider than the words' measure: their glyphs' quads.)
            RowAt { row: n, rect: at.inset(-4.0), centre: Rect::new(at.x, at.y, at.w + 4.0, at.h), title: Vec::new(), tag: String::new(), settles: Vec::new(), cards: Vec::new(), wires: Vec::new(), shown: true }
        });
        (strip, none)
    }
}
