//! Rich `Ctrl+K` (`Mode::Go`) modal: empty-state Pinned + Recent sections,
//! full-text + `sources:` + filter hits with 2-line snippets, variable-height
//! scrolling (`↑`/`↓`, `PageUp`/`PageDown`, mouse wheel), and strictly clipped
//! clickable hit rects.

use super::text_input::{InputHit, InputStyle, TextInput};
use super::{Mode, Scene};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;

/// Typography constants (all >= 12 px at 2560x1402).
const LOOK_FIND_TAG: Look = Look::data(12.0);
const LOOK_FIND_SECTION: Look = Look::data(12.0);
const LOOK_FIND_TITLE: Look = Look::read(15.0);
/// A row's second line (a body or source match, an `aka:` name); the add
/// box's aka words use it too (step 7.5g).
pub(super) const LOOK_FIND_SNIPPET: Look = Look::read(12.5);
const LOOK_FIND_BADGE: Look = Look::data(12.0);
const LOOK_FIND_EMPTY: Look = Look::data(13.0);

const HEADER_TOP: f32 = 30.0;
const INPUT_RULE: f32 = HEADER_TOP + 36.0;
const SECTION_H: f32 = 22.0;
const ROW_1_H: f32 = 32.0;
const ROW_2_H: f32 = 50.0;
const ROW_GAP: f32 = 2.0;
pub(super) const MAX_HITS: usize = 50;

/// Optional section group header for empty `Ctrl+K` rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GoSection {
    Pinned,
    Recent,
}

impl GoSection {
    fn label(self) -> &'static str {
        match self {
            GoSection::Pinned => "PINNED",
            GoSection::Recent => "RECENT",
        }
    }
}

/// One displayed row inside `Ctrl+K` (`Mode::Go`).
#[derive(Debug, Clone)]
pub(super) struct GoRow {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) badge: Option<&'static str>,
    pub(super) badge_accent: bool,
    pub(super) snippet: Option<String>,
    pub(super) section: Option<GoSection>,
}

impl GoRow {
    fn height(&self) -> f32 {
        if self.snippet.is_some() { ROW_2_H } else { ROW_1_H }
    }

    fn step(&self) -> f32 {
        self.height() + ROW_GAP
    }
}

impl Scene {
    /// Builds the ranked/grouped rows for `Mode::Go` given `query`.
    pub(super) fn find_go_rows(&self, query: &str) -> Vec<GoRow> {
        if query.trim().is_empty() {
            let mut rows = Vec::new();
            for id in self.pinned_ids() {
                if let Some(t) = self.graph.get(&id) {
                    rows.push(GoRow {
                        id,
                        title: t.title.clone(),
                        badge: Some("PINNED"),
                        badge_accent: true,
                        snippet: None,
                        section: Some(GoSection::Pinned),
                    });
                }
            }
            for id in self.recent_ids() {
                if let Some(t) = self.graph.get(&id) {
                    rows.push(GoRow {
                        id,
                        title: t.title.clone(),
                        badge: Some("RECENT"),
                        badge_accent: false,
                        snippet: None,
                        section: Some(GoSection::Recent),
                    });
                }
            }
            return rows;
        }

        self.ensure_go_search_cached(query);
        self.nav
            .search
            .borrow()
            .last
            .as_ref()
            .map(|c| c.rows.clone())
            .unwrap_or_default()
    }

    /// Maximum vertical height available for the `Mode::Go` list above the bottom panel.
    pub(super) fn find_go_max_list_h(&self) -> f32 {
        let y = self.layout.top.bottom() + 12.0;
        let avail = self.layout.panel.y - (y + INPUT_RULE + 14.0);
        avail.max(ROW_2_H + ROW_GAP)
    }

    /// Smallest `first` index such that all rows `first..rows.len()` fit whole inside `max_h`.
    pub(super) fn find_go_max_scroll(rows: &[GoRow], max_h: f32) -> usize {
        if rows.is_empty() {
            return 0;
        }
        let mut best = rows.len() - 1;
        for cand in (0..rows.len()).rev() {
            let needed = Self::find_go_span_height(rows, cand, rows.len());
            if needed <= max_h {
                best = cand;
            } else {
                break;
            }
        }
        best
    }

    /// Computes how many rows starting at `first` fit whole within `max_h` (always at least 1 if non-empty).
    pub(super) fn find_go_visible_end(rows: &[GoRow], first: usize, max_h: f32) -> (usize, f32) {
        if first >= rows.len() {
            return (rows.len(), 0.0);
        }
        let mut used = 0.0;
        let mut end = first;
        for i in first..rows.len() {
            let need_sec = rows[i].section.is_some() && (i == first || rows[i].section != rows[i - 1].section);
            let add = if need_sec { SECTION_H } else { 0.0 } + rows[i].step();
            if i > first && used + add > max_h {
                break;
            }
            used += add;
            end = i + 1;
        }
        (end, used)
    }

    fn find_go_span_height(rows: &[GoRow], start: usize, end: usize) -> f32 {
        let mut used = 0.0;
        for i in start..end {
            let need_sec = rows[i].section.is_some() && (i == start || rows[i].section != rows[i - 1].section);
            if need_sec {
                used += SECTION_H;
            }
            used += rows[i].step();
        }
        used
    }

    /// Adjusts `scroll` so `chosen` is visible in `Mode::Go` and clamped to `max_scroll`.
    pub(super) fn find_go_follow_chosen(&self, query: &str, chosen: usize, scroll: usize) -> usize {
        let rows = self.find_go_rows(query);
        if rows.is_empty() {
            return 0;
        }
        let max_h = self.find_go_max_list_h();
        let max_scroll = Self::find_go_max_scroll(&rows, max_h);
        let mut first = scroll.min(max_scroll);
        if chosen < first {
            first = chosen;
        } else {
            loop {
                let (end, _) = Self::find_go_visible_end(&rows, first, max_h);
                if chosen < end || first >= max_scroll {
                    break;
                }
                first += 1;
            }
        }
        first.min(max_scroll)
    }

    /// PageUp/PageDown step size for `Mode::Go` based on currently visible rows.
    pub(super) fn find_go_page_step(&self, query: &str, scroll: usize) -> usize {
        let rows = self.find_go_rows(query);
        if rows.is_empty() {
            return 1;
        }
        let max_h = self.find_go_max_list_h();
        let first = scroll.min(Self::find_go_max_scroll(&rows, max_h));
        let (end, _) = Self::find_go_visible_end(&rows, first, max_h);
        end.saturating_sub(first).max(1)
    }

    /// Draws the rich `Mode::Go` modal, returning its quads, the `InputHit`, and clamped scroll offset.
    pub(super) fn find_go_quads(&mut self, gpu: &Gpu, input: &mut TextInput, chosen: usize, scroll: usize) -> (Vec<Quad>, InputHit, usize) {
        let t = self.theme.clone();
        let query = input.as_str().to_string();
        let rows = self.find_go_rows(&query);
        let total = if query.trim().is_empty() { rows.len() } else { self.find_go_match_total(&query) };
        let w = Self::find_box_w(Mode::Go, self.layout.size.0);
        let x = (self.layout.size.0 - w) / 2.0;
        let y = self.layout.top.bottom() + 12.0;
        let max_h = self.find_go_max_list_h();
        let max_scroll = Self::find_go_max_scroll(&rows, max_h);
        let first = scroll.min(max_scroll);
        let (vis_end, used_h) = Self::find_go_visible_end(&rows, first, max_h);
        self.found_first = first;

        let list_h = if rows.is_empty() { ROW_1_H + ROW_GAP } else { used_h.min(max_h) };
        let h = INPUT_RULE + 6.0 + list_h + 8.0;
        let box_rect = Rect::new(x, y, w, h);
        self.find_box = Some(box_rect);

        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), box_rect, veil);

        let tag = if total > rows.len() {
            format!(
                "FIND · {}–{} OF {} (TOP {}) · FILTERS (kind: label: from: weak: sources:) · > COMMANDS",
                first + 1,
                vis_end,
                total,
                rows.len()
            )
        } else if total > vis_end.saturating_sub(first) {
            format!(
                "FIND · {}–{} OF {} · FILTERS (kind: label: from: weak: sources:) · > COMMANDS",
                first + 1,
                vis_end,
                total
            )
        } else {
            "FIND · TYPE TEXT OR FILTERS (kind: label: from: weak: sources:) · > COMMANDS".to_string()
        };
        let (shown_tag, _) = self.fitted(gpu, &tag, LOOK_FIND_TAG, (w - 40.0).max(40.0));
        self.put(&mut quads, &shown_tag, x + 20.0, y + 11.0, t.accent_bright, 1.0);

        let look = Look::read(17.0);
        let avail_w = (w - 44.0).max(20.0);
        let geom = InputHit {
            rect: Rect::new(x + 12.0, y + HEADER_TOP - 4.0, (w - 24.0).max(20.0), (INPUT_RULE - HEADER_TOP + 4.0).max(24.0)),
            clip: Rect::new(x + 20.0, y + HEADER_TOP - 2.0, (w - 40.0).max(20.0), 26.0),
            text_x: x + 20.0,
            avail_w,
            look,
        };
        let (phys, s) = (self.px(look), self.scale);
        input.sync_scroll(&mut self.text, phys, s, avail_w);
        let style = InputStyle {
            look,
            text_color: t.fg_bright,
            placeholder_color: t.muted,
            selection_color: t.text_selected,
            caret_color: t.accent_bright,
            caret_top: y + HEADER_TOP + 1.0,
            caret_h: 20.0,
            text_y: Some(y + HEADER_TOP),
            placeholder_gap: 6.0,
            show_caret: true,
        };
        let placeholder = "Find by title, notes, or sources (type > for commands)";
        quads.extend(self.text_input_quads(gpu, input, &geom, placeholder, style));
        self.solid(&mut quads, Rect::new(x, y + INPUT_RULE, w, 1.0), t.bg_light, 1.0);

        if rows.is_empty() {
            let msg = if query.trim().is_empty() {
                "Start typing to search titles, notes, and sources — Ctrl+D pins pages here"
            } else {
                "No matching pages"
            };
            let (none, _) = self.fitted(gpu, msg, LOOK_FIND_EMPTY, (w - 40.0).max(40.0));
            self.put(&mut quads, &none, x + 20.0, y + INPUT_RULE + 12.0, t.muted, 1.0);
            return (quads, geom, 0);
        }

        let content_bottom = box_rect.bottom() - 4.0;
        let mut cursor_y = y + INPUT_RULE + 6.0;
        for (i, item) in rows.iter().enumerate().take(vis_end).skip(first) {
            let need_sec = item.section.is_some() && (i == first || item.section != rows[i - 1].section);
            if need_sec {
                if let Some(sec) = item.section {
                    let count = rows.iter().filter(|r| r.section == Some(sec)).count();
                    let head = format!("{} · {count}", sec.label());
                    let (shown_sec, _) = self.fitted(gpu, &head, LOOK_FIND_SECTION, (w - 40.0).max(40.0));
                    let sy = cursor_y + SECTION_H - shown_sec.h - 3.0;
                    self.put(&mut quads, &shown_sec, x + 20.0, sy, t.accent_bright, 1.0);
                    cursor_y += SECTION_H;
                }
            }
            let rh = item.height();
            let row = Rect::new(x + 6.0, cursor_y, w - 12.0, rh);
            // Clip hit rect strictly inside the modal box.
            let hit_bottom = row.bottom().min(content_bottom);
            if hit_bottom <= row.y {
                break;
            }
            let hit_rect = Rect::new(row.x, row.y, row.w, hit_bottom - row.y);
            if i == chosen {
                quads.extend(self.look().row_lit(&self.ctx(), hit_rect));
            }
            let badge_w = match item.badge {
                Some(word) => {
                    let shown = self.text(gpu, word, LOOK_FIND_BADGE);
                    let colour = if item.badge_accent {
                        t.accent_bright
                    } else if i == chosen {
                        t.fg_bright
                    } else {
                        t.muted
                    };
                    let by = if item.snippet.is_some() {
                        row.y + 6.0
                    } else {
                        row.y + (rh - shown.h) / 2.0
                    };
                    self.put(&mut quads, &shown, row.right() - 14.0 - shown.w, by, colour, 1.0);
                    shown.w + 16.0
                }
                None => 0.0,
            };
            let title_room = (w - 40.0 - badge_w).max(40.0);
            let title_colour = if i == chosen { t.fg_bright } else { t.fg };
            let (title_shown, _) = self.fitted(gpu, &item.title, LOOK_FIND_TITLE, title_room);
            if let Some(snippet) = &item.snippet {
                self.put(&mut quads, &title_shown, x + 20.0, row.y + 5.0, title_colour, 1.0);
                let snip_colour = if i == chosen { t.ink2 } else { t.muted };
                let (snip_shown, _) = self.fitted(gpu, snippet, LOOK_FIND_SNIPPET, (w - 40.0).max(40.0));
                self.put(&mut quads, &snip_shown, x + 20.0, row.y + 27.0, snip_colour, 1.0);
            } else {
                self.put(&mut quads, &title_shown, x + 20.0, row.y + (rh - title_shown.h) / 2.0, title_colour, 1.0);
            }
            self.found.push((hit_rect, item.id.clone()));
            cursor_y += item.step();
        }
        (quads, geom, first)
    }
}
