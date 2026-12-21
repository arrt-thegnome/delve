//! Drawing HEALTH › HUNCHES (`health_pane/hunches.rs`), laid out as the
//! other HEALTH lists: the head (`health_page`), a blurb, the four section
//! titles with their counts (folded ones as one line), each row on two
//! lines, and the foot's keys. A row's first line is its title or idea and
//! a word at the right (its state, or how it was sorted); its second,
//! dim, what would settle it, the page it's about and the run's date.

use delve::hunches::{Refusal, SortedBy, COULD_BE_WORDS};
use delve::report::Sort;

use super::super::health_pane::hunches::{List, Part};
use super::super::health_pane::Row;
use super::*;

/// The foot's keys, as the bar's (`side_pane_hints`) in its words (7.7c's
/// ⇧H isn't here yet).
pub(super) const FOOT: &str = "↑↓ choose, the map goes there · H make it a hunch · Del drop or archive · 1 2 3 sort · Ctrl+I settles · Space folds a title · Enter go there · Bksp health · Esc close · Ctrl+Z undo";
const BLURB: &str = "IDEAS WITH NO SOURCE YET: HUNCH PAGES, AND LINKS RUNS REFUSED FOR WANT OF ONE.";
const EMPTY: &str = "No hunches yet: a hunch page, or an idea a run refused, shows here.";

/// The word at a refusal's right: for one the keyword rule put in COULD
/// BE TRUE, the could-be word its reason has first (UNREAD, SNIPPET…);
/// else its sort's own words.
pub(super) fn sort_word(r: &Refusal) -> String {
    let matched = (r.sort == Sort::CouldBe && r.sorted_by == SortedBy::Keyword)
        .then(|| r.reason.as_deref().map(str::to_lowercase))
        .flatten()
        .and_then(|reason| COULD_BE_WORDS.iter().filter_map(|w| reason.find(w).map(|at| (at, *w))).min());
    match matched {
        Some((_, word)) => word.to_uppercase(),
        None => r.sort.said().to_uppercase(),
    }
}

impl Scene {
    /// The list's parts: the blurb, then each section's title (with its
    /// count) and, unless it's folded, its rows.
    pub(super) fn hunches_blocks(&mut self, w: f32, rows: &[Row]) -> Vec<Block> {
        // What the blocks need, read once (not the list itself).
        let Some((empty, heads)) = self.health.as_ref().map(|p| (p.hunches.is_empty(), Part::ALL.map(|part| (p.hunches.is_folded(part), p.hunches.count(part))))) else { return Vec::new() };
        let mut out = vec![Block::Words(self.text.wrap(BLURB, self.px(LOOK_HINT), w * self.scale, 3))];
        if empty {
            out.push(Block::Words(self.text.wrap(EMPTY, self.px(LOOK_HINT), w * self.scale, 3)));
        }
        for (part, (folded, count)) in Part::ALL.into_iter().zip(heads) {
            let at = rows.iter().position(|r| *r == Row::HunchHead(part)).unwrap_or(0);
            out.push(Block::Head(at, folded, format!("{} · {}", part.name(), count), None));
            if folded {
                continue;
            }
            let mine: Vec<usize> = (at + 1..rows.len()).take_while(|i| !matches!(rows[*i], Row::HunchHead(_))).collect();
            if mine.is_empty() && !empty {
                out.push(Block::Words(vec!["None now.".into()]));
            }
            out.extend(mine.into_iter().map(Block::Row));
        }
        out
    }

    /// A two-line row's second line, under the first (`ROW_H`, grown).
    pub(super) fn hunch_line2_h(&self) -> f32 {
        (self.logical_size(LOOK_RIGHT) * 1.4 + 2.0).round()
    }

    /// A row's words: (first line, the word at its right, second line,
    /// the run's day at its right, whether it's a refusal). A refusal's
    /// second line: its reason (or what would settle it), then the page
    /// it's about, marked first where it's the run's, so a long title
    /// never cuts the mark; the day stands apart, whole.
    fn hunch_row_words(&self, list: &List, row: Row) -> Option<(String, String, String, Option<String>, bool)> {
        match row {
            Row::Hunch(i) => {
                let p = list.data.pages.get(i)?;
                let second = p.settles.as_ref().map_or_else(|| "no settles: line yet".to_string(), |s| format!("settles: {s}"));
                Some((p.title.clone(), p.state.word().to_string(), second, None, false))
            }
            Row::Refusal(i) => {
                let r = list.data.refusals.get(i)?;
                let lead = r.reason.clone().or_else(|| r.settles.as_ref().map(|s| format!("settles: {s}")));
                let page = match &r.page {
                    Some(id) => {
                        let title = self.graph.get(id).map_or_else(|| id.clone(), |t| t.title.clone());
                        if r.page_is_runs { format!("the run's page: {title}") } else { title }
                    }
                    None => "no page".to_string(),
                };
                let second = match lead.filter(|l| !l.is_empty()) {
                    Some(lead) => format!("{lead} · {page}"),
                    None => page,
                };
                Some((r.idea().to_string(), sort_word(r), second, r.day(), true))
            }
            _ => None,
        }
    }

    /// A row's two lines in `r`: its title or idea, with its word at the
    /// right, then the dim line under it; each cut to the row's width.
    pub(super) fn hunch_row_quads(&mut self, gpu: &Gpu, row: Row, r: Rect, lit: bool) -> Vec<Quad> {
        let mut quads = Vec::new();
        // The row's words, borrowed from the list (never a copy of it), then drawn.
        let Some((first, word, second, day, refused)) = self.health.as_ref().and_then(|p| self.hunch_row_words(&p.hunches, row)) else { return quads };
        let t = self.theme.clone();
        let h1 = r.h - self.hunch_line2_h();
        // A refusal isn't a page yet: its idea in the dimmer ink, as the
        // section's title says in words.
        let ink = match (lit, refused) {
            (true, _) => t.ink_bright,
            (false, false) => t.ink,
            (false, true) => t.ink2,
        };
        let (right, _) = self.fitted(gpu, &word, LOOK_RIGHT, (r.w * 0.4).max(0.0));
        self.put(&mut quads, &right, r.right() - right.w, r.y + (h1 - right.h) / 2.0 + 2.0, t.ink2, 1.0);
        let (title, _) = self.fitted(gpu, &first, LOOK_ROW, (r.w - right.w - 12.0).max(0.0));
        self.put(&mut quads, &title, r.x, r.y + (h1 - title.h) / 2.0 + 2.0, ink, 1.0);
        let y2 = |h: f32| r.y + h1 + (r.bottom() - (r.y + h1) - h) / 2.0 - 2.0;
        let mut room = r.w;
        if let Some(day) = day {
            let (day, _) = self.fitted(gpu, &day, LOOK_RIGHT, (r.w * 0.4).max(0.0));
            self.put(&mut quads, &day, r.right() - day.w, y2(day.h), t.ink2, 1.0);
            room -= day.w + 12.0;
        }
        let (under, _) = self.fitted(gpu, &second, LOOK_RIGHT, room.max(0.0));
        self.put(&mut quads, &under, r.x, y2(under.h), t.ink2, 1.0);
        quads
    }
}
