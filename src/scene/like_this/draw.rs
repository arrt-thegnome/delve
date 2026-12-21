//! LIKE THIS as drawn: the section (its head, the rows, a state line, the
//! `↓ N more` row and, open, the keys' line) and THIS LINK's words for a
//! chosen row with no card on the map. Shut it's quiet: titles and where
//! each is, under the page's text, which keeps `TEXT_KEEPS` to read in.

use super::*;
use crate::scene::draw::LOOK_SAY;

/// The section's sizes (logical pixels): its top, head line and the gap
/// under it; a row; the keys' line and the room under it.
const TOP: f32 = 10.0;
const HEAD: f32 = 20.0;
const GAP: f32 = 4.0;
pub(super) const ROW: f32 = 25.0;
pub(super) const FOOT: f32 = 24.0;
pub(super) const BOTTOM: f32 = 8.0;
const SIDE: f32 = 14.0;
/// The score's column.
const SCORE_W: f32 = 46.0;

const LOOK_HEAD: Look = Look::data(13.0);
const LOOK_DATA: Look = Look::data(13.0);
const LOOK_TITLE: Look = Look::read(14.0);

/// The section's height for `lines` rows (state lines count as rows),
/// open: with the keys' line.
pub(super) fn height(lines: usize) -> f32 {
    TOP + HEAD + GAP + lines as f32 * ROW + FOOT + BOTTOM
}

/// The page's text keeps this much of the notes' place while the list is
/// shut (the owner, Dec 12 2026: "always usable and readable"): its first
/// heading and about seven lines at the reading size.
pub(super) const TEXT_KEEPS: f32 = 220.0;
/// Shut, the list shows at most this many rows (N lists all ten).
pub(super) const SHUT_ROWS: usize = 5;
/// Shut with no room for a row: the head line alone.
pub(super) const FOLDED_H: f32 = TOP + HEAD + BOTTOM;

/// The section's height shut, for `lines` rows (no keys' line: N is in
/// the head).
pub(super) fn shut_height(lines: usize) -> f32 {
    TOP + HEAD + GAP + lines as f32 * ROW + BOTTOM
}

/// How many of `rows` show shut in a section `h` tall: at most
/// `SHUT_ROWS`, over a `↓ N more` row when some are left.
pub(super) fn fits_shut(h: f32, rows: usize) -> usize {
    let slots = ((h - shut_height(0)) / ROW + 0.01).floor().max(0.0) as usize;
    let slots = slots.min(SHUT_ROWS + 1);
    if rows <= slots.min(SHUT_ROWS) || slots <= 1 { rows.min(slots).min(SHUT_ROWS) } else { slots - 1 }
}

/// The rows (and the more row) a shut list wants for `rows`.
pub(super) fn shut_lines(rows: usize) -> usize {
    rows.min(SHUT_ROWS) + usize::from(rows > SHUT_ROWS)
}

/// The notes' least height while the list is open in a window with no
/// side panel: the head, five rows and the more row, the keys' line.
pub(super) const NARROW_MIN: f32 = TOP + HEAD + GAP + 6.0 * ROW + FOOT + BOTTOM;

/// How many of `rows` show in a section `h` tall, under a state line
/// (`note`) and, when they don't all fit, over a `↓ N more` row.
pub(super) fn fits(h: f32, rows: usize, note: bool) -> usize {
    let slots = ((h - height(0)) / ROW + 0.01).floor().max(0.0) as usize;
    let slots = slots.saturating_sub(usize::from(note));
    // The more row takes a slot only when a row is left beside it.
    if rows <= slots || slots <= 1 { rows.min(slots) } else { slots - 1 }
}

/// The keys' line, while the list has them (shut, N is in the head).
const KEYS_OPEN: &str = "↑↓ · Enter goes · Ctrl+N links · Esc: map";
/// The keys' line while the list has the keys but no rows to choose.
const KEYS_EMPTY: &str = "N or Esc: map";
/// THIS LINK's hint for a chosen row with no card.
const DESK_HINT: &str = "Ctrl+N links it here · Enter goes there";

impl Scene {
    /// The section, where `like_layout` put it (nothing when it isn't laid
    /// out, or a pane has the text's place). Its rows' rects go in `hits`.
    pub(in crate::scene) fn like_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        self.like.hits.clear();
        let Some(r) = self.like.rect.filter(|_| self.pane_shows() == side_pane::PaneShows::Notes) else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = self.look().desk(&self.ctx(), r);
        let (x, right) = (r.x + SIDE, r.right() - SIDE);
        // (`s`: the state line wraps at physical pixels.)
        let open = self.like_has_keys();
        // The head: LIKE THIS · BY MEANING, and N at its right. Shut, a
        // stale index's count goes before it (its sentence shows open),
        // and with no row's room, how many pages it holds.
        let rows = self.like.rows.len();
        let mut tail = Vec::new();
        if !open && rows > 0 {
            if let Some((_, _, changed)) = self.like.stale.filter(|_| self.like.note.is_some()) {
                tail.push(format!("{changed} changed"));
            }
            // No row, or rows with no room for the more row under them:
            // the head says how many there are.
            let fit = self.like.fit;
            if fit < rows && (fit == 0 || r.h + 0.5 < shut_height(fit + 1)) {
                tail.push(format!("{rows} page{}", if rows == 1 { "" } else { "s" }));
            }
        }
        tail.push("N".to_string());
        let tail = self.text(gpu, &tail.join(" · "), LOOK_HEAD);
        self.put(&mut quads, &tail, right - tail.w, r.y + TOP, t.ink2, 1.0);
        let room = (right - x - tail.w - 12.0).max(0.0);
        let look = self.label_face(LOOK_HEAD);
        let long = self.heading_label("LIKE THIS · BY MEANING");
        let words = if self.measure_logical(&long, look) <= room { long } else { self.heading_label("LIKE THIS") };
        let (head, _) = self.fitted(gpu, &words, look, room);
        self.put(&mut quads, &head, x, r.y + TOP, t.like, 1.0);
        let mut y = r.y + TOP + HEAD + GAP;
        // (Shut, there's no keys' line: the rows go to the bottom.)
        let foot_y = if open { r.bottom() - BOTTOM - FOOT } else { r.bottom() - BOTTOM };
        // The state line: why there's no list, or (open) how stale it is.
        if let Some(note) = self.like.note.clone().filter(|_| open || self.like.rows.is_empty()) {
            let lines = if self.like.rows.is_empty() { ((foot_y - y) / ROW).floor().max(1.0) as usize } else { 1 };
            for line in self.text.wrap(&note, self.px(LOOK_DATA), (right - x) * s, lines) {
                let (shown, _) = self.fitted(gpu, &line, LOOK_DATA, right - x);
                if y + ROW > foot_y + 0.5 {
                    break;
                }
                self.put(&mut quads, &shown, x, y + (ROW - shown.h) / 2.0, t.ink2, 1.0);
                y += ROW;
            }
        }
        let (first, fit) = (self.like.scroll, self.like.fit);
        let end = (first + fit).min(self.like.rows.len());
        for i in first..end {
            let row = Rect::new(r.x + 8.0, y, r.w - 16.0, ROW);
            self.like_row(gpu, &mut quads, row, i, open);
            self.like.hits.push((row, i));
            y += ROW;
        }
        // (With one slot left the row has it, and no more row is drawn.)
        if end < self.like.rows.len() && end > first && y + ROW <= foot_y + 0.5 {
            let more = format!("↓ {} more · {}", self.like.rows.len() - end, if open { "↑↓ scrolls" } else { "N lists them" });
            let (shown, _) = self.fitted(gpu, &more, LOOK_DATA, right - x);
            self.put(&mut quads, &shown, x, y + (ROW - shown.h) / 2.0, t.ink2, 1.0);
        }
        let keys = match (open, self.like.rows.is_empty()) {
            (true, true) => KEYS_EMPTY,
            (true, false) => KEYS_OPEN,
            (false, _) => return quads,
        };
        let (shown, _) = self.fitted(gpu, keys, LOOK_DATA, right - x);
        self.put(&mut quads, &shown, x, foot_y + (FOOT - shown.h) / 2.0, t.ink2, 1.0);
        quads
    }

    /// One row: the title cut to fit, and where it is on the map at its
    /// right ("far" in the like colour); open (N), the score before the
    /// title, and the chosen row lit. Shut it's the title and the word
    /// only, with no rules between rows (the owner, Dec 12 2026: "too busy").
    fn like_row(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, row: Rect, i: usize, open: bool) {
        let t = self.theme.clone();
        let Some(r) = self.like.rows.get(i).cloned() else { return };
        let chosen = open && i == self.like.chosen;
        if chosen {
            self.solid(quads, row, t.selected, 1.0);
        }
        let (ink, ink2) = if chosen { (t.selected_ink, t.selected_ink2) } else { (t.ink, t.ink2) };
        if open {
            let score = self.text(gpu, &format!("{:.2}", r.score), LOOK_DATA);
            self.put(quads, &score, row.x + 6.0, row.y + (ROW - score.h) / 2.0, ink2, 1.0);
        }
        let word = self.text(gpu, r.at.word(), LOOK_DATA);
        let wx = row.right() - 8.0 - word.w;
        let word_ink = if r.at == Where::Far && !chosen { t.like } else { ink2 };
        self.put(quads, &word, wx, row.y + (ROW - word.h) / 2.0, word_ink, 1.0);
        let tx = row.x + 6.0 + if open { SCORE_W } else { 0.0 };
        let (title, _) = self.fitted(gpu, &r.title, LOOK_TITLE, (wx - 12.0 - tx).max(0.0));
        self.put(quads, &title, tx, row.y + (ROW - title.h) / 2.0, ink, 1.0);
    }

    /// THIS LINK for a chosen row with no card on the map: the page's
    /// title cut to one line, its score on the next (a long title never
    /// pushes it out), then what it is and how far, and the keys.
    pub(in crate::scene) fn like_desk_quads(&mut self, gpu: &Gpu, r: Rect, title: &str, score: &str, rest: &str) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = self.look().desk(&self.ctx(), r);
        let (x, mut y) = (r.x + 20.0, r.y + 12.0);
        let head = self.heading_label("THIS LINK · LIKE THIS");
        let (tag, _) = self.fitted(gpu, &head, self.label_face(LOOK_HEAD), r.w - 40.0);
        self.put(&mut quads, &tag, x, y, self.label_colour(), 1.0);
        y += 22.0;
        let hint = self.fitted(gpu, DESK_HINT, LOOK_DATA, r.w - 40.0).0;
        let hint_y = r.bottom() - hint.h - 6.0;
        // The title on one line, then the score and where it is in the
        // lines left: the score first, so a short box cuts only the end of
        // where it is (with "…"), never the score.
        let (name, _) = self.fitted(gpu, title, LOOK_SAY, r.w - 40.0);
        let line_h = name.h + 2.0;
        if y + 2.0 * line_h <= hint_y + 2.0 {
            self.put(&mut quads, &name, x, y, t.notes, 1.0);
            y += line_h;
        }
        let room = ((hint_y - y + 2.0) / line_h).floor().clamp(0.0, 3.0) as usize;
        for line in self.text.wrap(&format!("{score} {rest}"), self.px(LOOK_SAY), (r.w - 40.0) * self.scale, room) {
            let (shown, _) = self.fitted(gpu, &line, LOOK_SAY, r.w - 40.0);
            self.put(&mut quads, &shown, x, y, t.notes, 1.0);
            y += line_h;
        }
        self.put(&mut quads, &hint, x, hint_y, t.ink2, 1.0);
        quads
    }
}
