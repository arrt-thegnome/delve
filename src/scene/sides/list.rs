//! The Sides view's list (step 7.6b-3a, the mock-up's 800 px rules): no
//! columns, cards or wires. The head and the plate (pages, links
//! labelled, weak reads; no tallies, no CHECK), then a box per crux with
//! its number, title and count line (`for 3 · against 1`), On no crux
//! where something's loose, the No stance line, and under the rows the
//! choice strip: the chosen crux, or the page ← → chose in it. The strip
//! also shows under compact rows where no side pane says what's chosen.

use super::compact::STRIP_H;
use super::layout::{row_cards, RowAt};
use super::*;

/// The list's sizes (the mock-up's `.qbox`, `.cnt`, `.lr`, `.crux h3`).
pub(super) const LOOK_Q: Look = Look::read(15.0).bold();
pub(super) const LOOK_SMALL: Look = Look::data(12.0);
const LOOK_TITLE: Look = Look::read(14.0).bold();
const LOOK_NUM: Look = Look::data(14.0).bold();
/// The choice strip's words (`.strip`).
const LOOK_STRIP: Look = Look::read(14.0);
/// The plate: its head line, a row, its height (three rows).
pub(super) const PLATE_HEAD: f32 = 20.0;
pub(super) const PLATE_ROW: f32 = 20.0;
const PLATE_H: f32 = 4.0 + PLATE_HEAD + 3.0 * PLATE_ROW + 6.0;
const HEAD_H: f32 = 24.0;
/// The rows' sides and a box's insides (`.rows`, `.crux`, `.num`).
const SIDE: f32 = 16.0;
const ROW_PAD: f32 = 6.0;
const BOX_PAD_L: f32 = 40.0;
const BOX_PAD: f32 = 8.0;
const BOX_PAD_V: f32 = 6.0;
const NUM: f32 = 26.0;
const TITLE_LINES: usize = 2;
/// Where the rows start under the plate.
const ROWS_TOP: f32 = 10.0 + HEAD_H + 6.0 + PLATE_H + 6.0;
/// A box with a full title: its tag line, two title lines, its count line.
const BOX_MOST: f32 = BOX_PAD_V + 16.0 + 2.0 + 2.0 * 19.0 + 2.0 + 16.0 + BOX_PAD_V;
/// The least view the list draws in: the head, the plate, one crux row
/// whole, and the strip.
pub(super) const MIN_H: f32 = ROWS_TOP + BOX_MOST + 2.0 * ROW_PAD + STRIP_H + 10.0;

impl Scene {
    /// The list laid out in `r` (content coordinates for the rows).
    pub(super) fn sd_list_plan(&mut self, view: &View, r: Rect) -> Plan {
        let (left, right) = (r.x + SIDE, r.right() - SIDE);
        let head = Rect::new(left, r.y + 10.0, right - left, HEAD_H);
        let plate = Rect::new(left, head.bottom() + 6.0, right - left, PLATE_H);
        let top = r.y + ROWS_TOP;
        let area = Rect::new(r.x + 9.0, top, r.w - 18.0, (r.bottom() - 10.0 - STRIP_H - top).max(0.0));
        let mut plan = Plan { head, plate, cols_y: plate.bottom(), area, left, right, crux_x: left, crux_w: right - left, ..Plan::default() };
        let (lh, lh_title) = (self.sd_line_h(LOOK_SMALL), self.sd_line_h(LOOK_TITLE));
        let n = view.data.cruxes.len();
        let loose = !view.data.loose.for_.is_empty() || !view.data.loose.against.is_empty();
        let mut boxes: Vec<(usize, String, String)> = view.data.cruxes.iter().enumerate().map(|(i, c)| (i, c.title.clone(), if c.agent { "crux · agent's" } else { "crux" }.to_string())).collect();
        if loose || n == 0 {
            boxes.push((n, if n == 0 { NO_CRUXES } else { ON_NO_CRUX }.to_string(), String::new()));
        }
        let mut y = 0.0;
        for (row, title, tag) in boxes {
            let title = self.sd_wrap(&title, LOOK_TITLE, right - left - BOX_PAD_L - BOX_PAD, TITLE_LINES);
            let tag_h = if tag.is_empty() { 0.0 } else { lh + 2.0 };
            let h = BOX_PAD_V + tag_h + title.len() as f32 * lh_title + 2.0 + lh + BOX_PAD_V;
            let centre = Rect::new(left, y + ROW_PAD, right - left, h.max(NUM + 2.0 * BOX_PAD_V));
            let rect = Rect::new(area.x, y, area.w, centre.h + 2.0 * ROW_PAD);
            y = rect.bottom();
            plan.rows.push(RowAt { row, rect, centre, title, tag, settles: Vec::new(), cards: Vec::new(), wires: Vec::new(), shown: true });
        }
        // The No stance line, and "On no crux: none" at its right (its own
        // row, to choose) when nothing is loose.
        let line = Rect::new(left, y + ROW_PAD, right - left, lh + 4.0);
        let stance = RowAt { row: n + 1, rect: line.inset(-ROW_PAD), centre: line, title: Vec::new(), tag: String::new(), settles: Vec::new(), cards: Vec::new(), wires: Vec::new(), shown: true };
        if !loose && n > 0 {
            let w = self.sd_measure(&format!("{ON_NO_CRUX}: none"), LOOK_SMALL) + 8.0;
            let at = Rect::new(right - w, line.y, w, line.h);
            plan.rows.push(RowAt { row: n, rect: at, centre: at, title: Vec::new(), tag: String::new(), settles: Vec::new(), cards: Vec::new(), wires: Vec::new(), shown: true });
        }
        plan.rows.push(stance);
        plan.content_h = line.bottom() + ROW_PAD;
        plan
    }

    /// A list row: a crux's (or On no crux's) box, lit when chosen, or the
    /// No stance line and "On no crux: none".
    pub(super) fn sd_list_row(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, view: &View, row: &RowAt) {
        let t = self.theme.clone();
        let s = self.scale;
        let n = view.data.cruxes.len();
        let chosen = view.row == row.row;
        let b = row.centre;
        if row.row == n + 1 || (row.row == n && row.title.is_empty()) {
            let (bold, rest) = if row.row == n { (format!("{ON_NO_CRUX}: none"), String::new()) } else { (strip_head(view.data.no_stance.len()), STRIP_REST.to_string()) };
            let head = self.text(gpu, &bold, if row.row == n { LOOK_SMALL } else { LOOK_SMALL.bold() });
            let y = b.y + (b.h - head.h) / 2.0;
            let x = if row.row == n { b.x + 4.0 } else { b.x };
            self.put(quads, &head, x, y, if row.row == n { t.ink2 } else { t.ink }, 1.0);
            // (Cut where "On no crux: none" sits at its right.)
            let none_w = if n > 0 && view.data.loose.for_.is_empty() && view.data.loose.against.is_empty() { self.sd_measure(&format!("{ON_NO_CRUX}: none"), LOOK_SMALL) + 16.0 } else { 0.0 };
            let (more, _) = self.fitted(gpu, &rest, LOOK_SMALL, (b.w - head.w - none_w).max(0.0));
            self.put(quads, &more, x + head.w, y, t.ink2, 1.0);
            if chosen {
                quads.push(Quad::outline(b.x * s - 2.0 * s, b.y * s - 2.0 * s, (b.w + 4.0) * s, (b.h + 4.0) * s, 0.0, 1.5 * s, 0.0, t.focus, 1.0));
            }
            return;
        }
        let crux = view.data.cruxes.get(row.row);
        let waiting = crux.is_some_and(|c| c.agent);
        let (fill, edge, dash) = match (chosen, crux.is_some()) {
            (true, _) => (t.selected, t.selected_ink, if waiting { 6.0 } else { 0.0 }),
            (false, true) => (t.hub, if waiting { t.new_ink } else { t.hub_edge }, if waiting { 6.0 } else { 0.0 }),
            (false, false) => (t.die_fill, t.frame, 0.0),
        };
        self.solid(quads, b, fill, 1.0);
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 2.0 * s, dash * s, edge, 1.0));
        let (ink, ink2, agent_ink) = if chosen { (t.selected_ink, t.selected_ink2, t.selected_agent) } else { (t.ink, t.ink2, t.agent) };
        if crux.is_some() {
            let nb = Rect::new(b.x + 6.0, b.y + 7.0, NUM, NUM);
            quads.push(Quad::outline(nb.x * s, nb.y * s, nb.w * s, nb.h * s, 0.0, 1.5 * s, 0.0, ink, 1.0));
            let num = self.text(gpu, &(row.row + 1).to_string(), LOOK_NUM);
            self.put(quads, &num, nb.x + (nb.w - num.w) / 2.0, nb.y + (nb.h - num.h) / 2.0, ink, 1.0);
        }
        let (x, inner) = (b.x + BOX_PAD_L, b.w - BOX_PAD_L - BOX_PAD);
        let (lh, lh_title) = (self.sd_line_h(LOOK_SMALL), self.sd_line_h(LOOK_TITLE));
        let mut y = b.y + BOX_PAD_V;
        if !row.tag.is_empty() {
            // "crux", then "agent's" in its ink.
            let word = self.text(gpu, "crux", LOOK_SMALL);
            self.put(quads, &word, x, y, ink2, 1.0);
            if waiting {
                let (more, _) = self.fitted(gpu, " · agent's", LOOK_SMALL, (inner - word.w).max(0.0));
                self.put(quads, &more, x + word.w, y, agent_ink, 1.0);
            }
            y += lh + 2.0;
        }
        for line in &row.title {
            let shown = self.text(gpu, line, LOOK_TITLE);
            self.put(quads, &shown, x, y, ink, 1.0);
            y += lh_title;
        }
        let (f, a, none) = match crux {
            Some(c) => (c.for_.len(), c.against.len(), c.no_side.len()),
            None => (view.data.loose.for_.len(), view.data.loose.against.len(), 0),
        };
        let (count, _) = self.fitted(gpu, &count_line(f, a, none), LOOK_SMALL, inner);
        self.put(quads, &count, x, y + 2.0, ink2, 1.0);
    }

    /// The choice strip under the rows: what's chosen, in one line cut
    /// with "…", on a rule; at its right "More below" (or above) where
    /// rows are hidden.
    pub(super) fn sd_choice_strip(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View, more: Option<&str>) {
        let t = self.theme.clone();
        let b = Rect::new(plan.area.x, plan.area.bottom(), plan.area.w, STRIP_H);
        self.solid(quads, b, t.die, 1.0);
        self.solid(quads, Rect::new(b.x, b.y, b.w, 1.0), t.rule, 1.0);
        let mut room = b.w - 2.0 * 10.0;
        // ("More below", short: the strip's line keeps the room.)
        if let Some(more) = more.and_then(|m| m.split(" · ").next()) {
            let shown = self.text(gpu, &self.label(more), LOOK_SMALL.bold());
            self.put(quads, &shown, b.right() - 10.0 - shown.w, b.y + (b.h - shown.h) / 2.0, t.ink2, 1.0);
            room -= shown.w + 16.0;
        }
        let (line, _) = self.fitted(gpu, &strip_words(view), LOOK_STRIP, room.max(0.0));
        self.put(quads, &line, b.x + 10.0, b.y + (b.h - line.h) / 2.0, t.ink, 1.0);
    }
}

/// "3 for · 1 against · crux · agent's" (the columns' tag line; moved
/// here from `layout.rs` with the other words, 7.6b-3a).
pub(super) fn crux_tag(f: usize, a: usize, agent: bool) -> String {
    format!("{} · crux{}", side_counts(f, a), if agent { " · agent's" } else { "" })
}

/// "3 for · 1 against".
pub(super) fn side_counts(f: usize, a: usize) -> String {
    format!("{f} for · {a} against")
}

/// "No stance 1", or "No stance: none".
pub(super) fn strip_head(n: usize) -> String {
    if n == 0 { "No stance: none".into() } else { format!("No stance {n}") }
}

/// "for 3 · against 1", or "for 2 · against: no page linked yet", then
/// "· 1 no side" where pages under the crux take no side (7.6b-3b).
pub(super) fn count_line(f: usize, a: usize, no_side: usize) -> String {
    let part = |word: &str, n: usize| if n == 0 { format!("{word}: no page linked yet") } else { format!("{word} {n}") };
    let none = if no_side == 0 { String::new() } else { format!(" · {no_side} no side") };
    format!("{} · {}{none}", part("for", f), part("against", a))
}

/// The strip's words: "Crux 1 · for 3 · against 1 · TITLE", or the page
/// ← → chose: "For · TITLE · read 2 of 3".
pub(super) fn strip_words(view: &View) -> String {
    let data = &view.data;
    let n = data.cruxes.len();
    if let Some(i) = view.card {
        if let Some((side, c)) = row_cards(data, view.row).get(i) {
            let side = match side {
                Side::For => "For",
                Side::Against => "Against",
                Side::Neither => "No side",
                Side::NoStance => "No stance",
            };
            return format!("{side} · {} · read {} of {}", c.title, c.read, c.sources);
        }
    }
    match data.cruxes.get(view.row) {
        Some(c) => format!("Crux {} · {} · {}", view.row + 1, count_line(c.for_.len(), c.against.len(), c.no_side.len()), c.title),
        None if view.row == n => format!("{} · {}", if n == 0 { NO_CRUXES } else { ON_NO_CRUX }, count_line(data.loose.for_.len(), data.loose.against.len(), 0)),
        None => format!("{NO_STANCE} · {} page{}", data.no_stance.len(), if data.no_stance.len() == 1 { "" } else { "s" }),
    }
}
