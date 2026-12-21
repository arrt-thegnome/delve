//! In-note case-insensitive `Ctrl+F` find state, navigation, and match highlight drawing.

use std::ops::Range;

use cosmic_text::{Buffer, Edit, Selection};

use super::delta;
use super::BodyEdit;
use crate::text::{Bitmap, TextEngine};
use crate::theme::Theme;

/// Alpha for non-active find match rectangles (keeps text contrast >= 4.5).
const FIND_MATCH_ALPHA: u8 = 64;
/// Alpha for the active find match rectangle (distinct from inactive matches).
const FIND_ACTIVE_ALPHA: u8 = 112;
/// Height (physical px) of the solid bottom underline on the active match.
const FIND_UNDERLINE_PX: i32 = 2;

/// Grouped in-note find state held inside `BodyEdit`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct EditFind {
    pub open: bool,
    pub query: String,
    pub matches: Vec<Range<usize>>,
    pub active: Option<usize>,
    pub synced_rev: u64,
}

/// Finds all non-overlapping case-insensitive occurrences of `query` in `text`,
/// returning exact UTF-8 char-boundary byte ranges in `text`.
pub(super) fn find_all_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    let needle = query.to_lowercase();
    if needle.is_empty() || text.is_empty() {
        return Vec::new();
    }
    // Track original-byte start/end per folded byte so multi-byte case folding
    // (e.g. 'İ', 'K') always maps back to valid UTF-8 char boundaries in `text`.
    let mut folded = String::with_capacity(text.len());
    let mut orig_start = Vec::with_capacity(text.len());
    let mut orig_end = Vec::with_capacity(text.len());
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        let before = folded.len();
        for lc in ch.to_lowercase() {
            folded.push(lc);
        }
        let added = folded.len() - before;
        orig_start.extend(std::iter::repeat_n(start, added));
        orig_end.extend(std::iter::repeat_n(end, added));
    }

    let (mut matches, mut search) = (Vec::new(), 0usize);
    while search + needle.len() <= folded.len() {
        let Some(rel) = folded[search..].find(&needle) else { break };
        let f_start = search + rel;
        let f_end = f_start + needle.len();
        let aligned = (f_start == 0 || orig_start[f_start] != orig_start[f_start - 1])
            && (f_end == folded.len() || orig_start[f_end] != orig_start[f_end - 1]);
        if aligned {
            matches.push(orig_start[f_start]..orig_end[f_end - 1]);
            search = f_end;
        } else {
            search = f_start + folded[f_start..].chars().next().map_or(1, char::len_utf8);
        }
    }
    matches
}

/// Draws translucent match rectangles behind text for all active find hits.
pub(super) fn draw_find_highlights(
    buffer: &Buffer,
    find: &EditFind,
    left: i32,
    top: i32,
    theme: &Theme,
    bitmap: &mut Bitmap,
) {
    if !find.open || find.matches.is_empty() {
        return;
    }
    for (idx, range) in find.matches.iter().enumerate() {
        let is_active = find.active == Some(idx);
        let fill = if is_active { theme.accent_bright } else { theme.accent };
        let alpha = if is_active { FIND_ACTIVE_ALPHA } else { FIND_MATCH_ALPHA };
        let start = delta::offset_to_cursor_clamped(buffer, range.start);
        let end = delta::offset_to_cursor_clamped(buffer, range.end);
        if start == end { continue; }
        for run in buffer.layout_runs() {
            if run.line_i < start.line || run.line_i > end.line { continue; }
            let y0 = top + run.line_top as i32;
            let rh = run.line_height.round().max(1.0) as i32;
            for (rx, rw) in run.highlight(start, end) {
                let x0 = left + rx as i32;
                let w = rw.ceil().max(1.0) as i32;
                for dy in 0..rh {
                    for dx in 0..w {
                        bitmap.blend(x0 + dx, y0 + dy, fill, alpha);
                    }
                }
                if is_active {
                    for dy in (rh - FIND_UNDERLINE_PX).max(0)..rh {
                        for dx in 0..w {
                            bitmap.blend(x0 + dx, y0 + dy, theme.accent_bright, 255);
                        }
                    }
                }
            }
        }
    }
}

impl BodyEdit {
    /// Recomputes find matches whenever `self.revision` changed since last sync.
    pub(super) fn sync_find(&mut self) {
        if !self.find.open {
            return;
        }
        if self.find.synced_rev != self.revision {
            self.recompute_find_matches();
        }
    }

    fn recompute_find_matches(&mut self) {
        self.find.matches = find_all_matches(&self.text(), &self.find.query);
        self.find.synced_rev = self.revision;
        self.find.active = if self.find.matches.is_empty() {
            None
        } else {
            Some(self.find.active.map_or(0, |i| i.min(self.find.matches.len() - 1)))
        };
    }

    fn jump_to_active_match(&mut self, engine: &mut TextEngine) {
        let Some(range) = self.find.active.and_then(|i| self.find.matches.get(i)).cloned() else { return };
        let cursor = self.editor.with_buffer(|buffer| delta::offset_to_cursor_clamped(buffer, range.start));
        self.editor.set_selection(Selection::None);
        self.editor.set_cursor(cursor);
        self.settle(engine);
    }

    fn select_nearest_match_from_cursor(&mut self, engine: &mut TextEngine) {
        if self.find.matches.is_empty() {
            self.find.active = None;
            return;
        }
        let state = self.cursor_state();
        let anchor = state.selection.map_or(state.cursor, |(a, h)| a.min(h));
        let idx = self.find.matches.iter().position(|r| r.start >= anchor).unwrap_or(0);
        self.find.active = Some(idx);
        self.jump_to_active_match(engine);
    }

    /// Opens the in-note find bar, optionally pre-filling the query.
    pub fn find_open(&mut self, engine: &mut TextEngine, prefill: Option<&str>) {
        self.find.open = true;
        if let Some(text) = prefill.filter(|s| !s.is_empty()) {
            self.find.query = text.to_string();
        }
        self.recompute_find_matches();
        if !self.find.matches.is_empty() {
            self.select_nearest_match_from_cursor(engine);
        }
    }

    /// Closes the in-note find bar without closing the editor.
    pub fn find_close(&mut self) {
        self.find.open = false;
    }

    /// True while the in-note find bar is open.
    pub fn is_find_open(&self) -> bool {
        self.find.open
    }

    /// Current in-note find query.
    pub fn find_query(&self) -> &str {
        &self.find.query
    }

    /// Replaces the in-note find query, recomputes matches, and jumps to the
    /// nearest match from the current cursor.
    pub fn find_set_query(&mut self, engine: &mut TextEngine, query: &str) {
        self.find.query = query.to_string();
        self.recompute_find_matches();
        self.select_nearest_match_from_cursor(engine);
    }

    /// Jumps to the next match (wrapping). Returns `false` when no matches exist.
    pub fn find_next(&mut self, engine: &mut TextEngine) -> bool {
        self.sync_find();
        let len = self.find.matches.len();
        if len == 0 { self.find.active = None; return false; }
        self.find.active = Some(self.find.active.map_or(0, |i| (i + 1) % len));
        self.jump_to_active_match(engine);
        true
    }

    /// Jumps to the previous match (wrapping). Returns `false` when no matches exist.
    pub fn find_prev(&mut self, engine: &mut TextEngine) -> bool {
        self.sync_find();
        let len = self.find.matches.len();
        if len == 0 { self.find.active = None; return false; }
        self.find.active = Some(match self.find.active { Some(0) | None => len - 1, Some(i) => i - 1 });
        self.jump_to_active_match(engine);
        true
    }

    /// Returns `(active_0_based_index, total_matches)` for the current query.
    pub fn find_matches(&self) -> (Option<usize>, usize) {
        (self.find.active, self.find.matches.len())
    }
}
