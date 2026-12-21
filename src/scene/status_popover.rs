//! Upward status popover anchored above the bottom panel's status screen.
//! Shows every library scan problem (1..=N) with click/Enter jump-to-page,
//! plus the full wrapped current status message and recent change history.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::scrollbar;
use super::{Button, Modal, Scene};
use crate::gpu::{Gpu, Quad};
use crate::graph::Graph;
use crate::plex::Rect;
use crate::silicon;
use crate::text::Look;
use crate::theme::Rgb;

const LOOK_HEAD: Look = Look::data(12.0).bold();
const LOOK_HINT: Look = Look::data(12.0);
const LOOK_BODY: Look = Look::read(13.5);
const LOOK_INDEX: Look = Look::data(12.0);

const HEAD_H: f32 = 34.0;
const PAD_X: f32 = 14.0;
const BODY_PAD_Y: f32 = 8.0;
const ROW_PAD_Y: f32 = 7.0;
const ROW_GAP: f32 = 4.0;
const LINE_GAP: f32 = 4.0;
const MAX_WIDTH: f32 = 580.0;
const MAX_HEIGHT: f32 = 680.0;
const SCROLL_STEP: f32 = 40.0;
const MAX_UNDO_SHOWN: usize = 8;

/// Open state for the upward status popover (`Modal::Status`).
pub struct StatusPopover {
    /// Selected problem row index (0..graph.problems.len()).
    pub chosen: usize,
    /// Vertical scroll offset inside the popover body (logical px).
    scroll: f32,
    scroll_max: f32,
    /// Keep `chosen` row scrolled into view on the next draw.
    follow: bool,
    /// Outer popover rect drawn last frame (logical px).
    area: Option<Rect>,
    /// Scrollable body viewport rect drawn last frame (logical px).
    viewport: Option<Rect>,
    /// Problem row hit rects drawn last frame: (rect, problem index, resolved page id).
    rows: Vec<(Rect, usize, Option<String>)>,
}

impl Default for StatusPopover {
    fn default() -> Self {
        Self {
            chosen: 0,
            scroll: 0.0,
            scroll_max: 0.0,
            follow: false,
            area: None,
            viewport: None,
            rows: Vec::new(),
        }
    }
}

/// Resolves a scan problem line to an existing page id in `graph`.
/// Matches leading `pages/<slug>.md` / `thoughts/<slug>.md`, a leading page id
/// (bare or single-quoted), any `pages/<slug>.md` path in the line, or any
/// single-quoted `'slug'` that exists in `graph`.
pub(super) fn resolve_problem_page(problem: &str, graph: &Graph) -> Option<String> {
    let trimmed = problem.trim();
    if trimmed.is_empty() {
        return None;
    }
    fn trim_punct(s: &str) -> &str {
        s.trim_matches(|c: char| matches!(c, '\'' | '"' | ':' | ',' | ';' | '(' | ')' | '[' | ']' | '.'))
    }
    fn slug_from_path(token: &str) -> Option<&str> {
        let clean = trim_punct(token);
        let rest = clean.strip_prefix("pages/").or_else(|| clean.strip_prefix("thoughts/"))?;
        Some(rest.strip_suffix(".md").unwrap_or(rest))
    }

    // 1. Leading token: `pages/<slug>.md`, `'slug'`, or bare `slug:` (skip 1-char generic words like "a").
    if let Some(first) = trimmed.split_whitespace().next() {
        if let Some(slug) = slug_from_path(first) {
            if graph.get(slug).is_some() {
                return Some(slug.to_string());
            }
        }
        let quoted = first.starts_with('\'') || first.starts_with('"');
        let has_colon = first.ends_with(':');
        let bare = trim_punct(first);
        if (quoted || has_colon || bare.len() > 1) && graph.get(bare).is_some() {
            return Some(bare.to_string());
        }
    }

    // 2. Any `pages/<slug>.md` / `thoughts/<slug>.md` token in the line.
    for tok in trimmed.split_whitespace().skip(1) {
        if let Some(slug) = slug_from_path(tok) {
            if graph.get(slug).is_some() {
                return Some(slug.to_string());
            }
        }
    }

    // 3. Single-quoted `'slug'` segments in order.
    let mut rest = trimmed;
    while let Some(open) = rest.find('\'') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('\'') else { break };
        let inner = &after[..close];
        if !inner.is_empty() && !inner.contains(char::is_whitespace) && graph.get(inner).is_some() {
            return Some(inner.to_string());
        }
        rest = &after[close + 1..];
    }

    None
}

struct ProblemLayout {
    index: usize,
    target: Option<String>,
    lines: Vec<String>,
    height: f32,
}

struct StatusEntry {
    lines: Vec<String>,
    look: Look,
    colour: Rgb,
    gap_after: f32,
}

impl Scene {
    #[cfg(test)]
    pub(super) fn status_popover_area(&self) -> Option<Rect> {
        self.status_popover.as_ref().and_then(|p| p.area)
    }

    #[cfg(test)]
    pub(super) fn status_popover_row_rect(&self, index: usize) -> Option<Rect> {
        self.status_popover
            .as_ref()?
            .rows
            .iter()
            .find(|(_, i, _)| *i == index)
            .map(|(r, _, _)| *r)
    }

    #[cfg(test)]
    pub(super) fn status_popover_chosen(&self) -> Option<usize> {
        self.status_popover.as_ref().map(|p| p.chosen)
    }

    #[cfg(test)]
    pub(super) fn status_popover_scroll_offset(&self) -> f32 {
        self.status_popover.as_ref().map_or(0.0, |p| p.scroll)
    }

    #[cfg(test)]
    pub(super) fn status_popover_scroll_max(&self) -> f32 {
        self.status_popover.as_ref().map_or(0.0, |p| p.scroll_max)
    }

    /// Compact right-edge cue on the bottom status screen when there are
    /// multiple scan problems or the popover is open.
    pub(super) fn status_screen_cue(&self) -> Option<String> {
        let problems = self.graph.problems.len();
        let open = self.modal_is_open(Modal::Status);
        match (problems > 1, open) {
            (true, true) => Some(format!("{problems} ▼")),
            (true, false) => Some(format!("{problems} ▲")),
            (false, true) => Some("▼".into()),
            (false, false) => None,
        }
    }

    /// Toggles `Modal::Status` open or closed. Opening closes other modals.
    pub fn toggle_status_popover(&mut self) {
        if self.status_popover.take().is_some() {
            return;
        }
        self.health_unask();
        self.modal_close(Modal::Menu);
        self.modal_close(Modal::Picker);
        self.modal_close(Modal::RunLog);
        self.modal_close(Modal::Find);
        self.status_popover = Some(StatusPopover::default());
    }

    /// True when logical `(x, y)` lies inside the drawn status popover.
    pub(super) fn over_status_popover(&self, x: f32, y: f32) -> bool {
        self.status_popover
            .as_ref()
            .and_then(|p| p.area)
            .is_some_and(|a| a.contains(x, y))
    }

    /// True when logical `(x, y)` is over a problem row that resolves to a page.
    pub(super) fn over_status_popover_link_row(&self, x: f32, y: f32) -> bool {
        let Some(p) = self.status_popover.as_ref() else { return false };
        if !p.viewport.is_some_and(|v| v.contains(x, y)) {
            return false;
        }
        p.rows
            .iter()
            .any(|(r, _, target)| target.is_some() && r.contains(x, y))
    }

    /// Hovering a problem row selects it. Returns true when selection changed.
    pub(super) fn status_popover_point(&mut self, x: f32, y: f32) -> bool {
        let Some(p) = self.status_popover.as_mut() else { return false };
        if !p.viewport.is_some_and(|v| v.contains(x, y)) {
            return false;
        }
        let Some(&(_, idx, _)) = p.rows.iter().find(|(r, _, _)| r.contains(x, y)) else {
            return false;
        };
        let changed = p.chosen != idx;
        p.chosen = idx;
        changed
    }

    /// Scrolls the popover body by `by` logical pixels (> 0 scrolls down).
    pub(super) fn status_popover_scroll(&mut self, by: f32) {
        if let Some(p) = self.status_popover.as_mut() {
            p.scroll = (p.scroll + by).clamp(0.0, p.scroll_max);
            p.follow = false;
        }
    }

    /// Handles keys owned by the status popover (`Esc`, `↑`, `↓`, `PageUp`,
    /// `PageDown`, `Enter`). Returns `true` if consumed; other keys pass
    /// through so shortcuts like `Ctrl+K` or `Ctrl+H` can open their modal.
    pub(super) fn status_popover_key(&mut self, key: &Key, now: Instant) -> bool {
        if self.status_popover.is_none() {
            return false;
        }
        let problem_count = self.graph.problems.len();
        match key {
            Key::Named(NamedKey::Escape) => {
                self.status_popover = None;
                true
            }
            Key::Named(NamedKey::ArrowDown) => {
                if let Some(p) = self.status_popover.as_mut() {
                    if problem_count > 0 && p.chosen + 1 < problem_count {
                        p.chosen += 1;
                        p.follow = true;
                    } else {
                        p.scroll = (p.scroll + SCROLL_STEP).clamp(0.0, p.scroll_max);
                        p.follow = false;
                    }
                }
                true
            }
            Key::Named(NamedKey::ArrowUp) => {
                if let Some(p) = self.status_popover.as_mut() {
                    if problem_count > 0 && p.chosen > 0 {
                        p.chosen -= 1;
                        p.follow = true;
                    } else {
                        p.scroll = (p.scroll - SCROLL_STEP).clamp(0.0, p.scroll_max);
                        p.follow = false;
                    }
                }
                true
            }
            Key::Named(NamedKey::PageDown) => {
                let page = self
                    .status_popover
                    .as_ref()
                    .and_then(|p| p.viewport)
                    .map_or(240.0, |v| (v.h * 0.8).max(SCROLL_STEP));
                self.status_popover_scroll(page);
                true
            }
            Key::Named(NamedKey::PageUp) => {
                let page = self
                    .status_popover
                    .as_ref()
                    .and_then(|p| p.viewport)
                    .map_or(240.0, |v| (v.h * 0.8).max(SCROLL_STEP));
                self.status_popover_scroll(-page);
                true
            }
            Key::Named(NamedKey::Enter) => {
                let chosen = self.status_popover.as_ref().map(|p| p.chosen).unwrap_or(0);
                if let Some(problem) = self.graph.problems.get(chosen).cloned() {
                    if let Some(id) = resolve_problem_page(&problem, &self.graph) {
                        self.jump_from_status_popover(&id, now);
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Handles a left click (logical px) while the popover is open:
    /// - Re-clicking `Button::StatusScreen` closes it.
    /// - Clicking a resolvable problem row focuses that page and closes it.
    /// - Clicking elsewhere inside the popover keeps it open.
    /// - Clicking outside closes it.
    pub(super) fn status_popover_click(&mut self, x: f32, y: f32, now: Instant) {
        if self.button_at(x, y) == Some(Button::StatusScreen) {
            self.status_popover = None;
            return;
        }
        let Some(p) = self.status_popover.as_ref() else { return };
        if !p.area.is_some_and(|a| a.contains(x, y)) {
            self.status_popover = None;
            return;
        }
        if p.viewport.is_some_and(|v| v.contains(x, y)) {
            if let Some((_, idx, target)) = p.rows.iter().find(|(r, _, _)| r.contains(x, y)).cloned() {
                if let Some(p) = self.status_popover.as_mut() {
                    p.chosen = idx;
                }
                if let Some(id) = target {
                    self.jump_from_status_popover(&id, now);
                }
            }
        }
    }

    fn jump_from_status_popover(&mut self, id: &str, now: Instant) {
        self.status_popover = None;
        if self.cover_open() {
            self.cover_back(now);
        }
        self.go(id, now, true);
    }

    /// Wraps `text` into lines that fit within `max_logical` px without ever
    /// truncating long paths or words with an ellipsis.
    pub(super) fn wrap_untruncated(&mut self, text: &str, look: Look, max_logical: f32) -> Vec<String> {
        let max_px = (max_logical * self.scale).max(24.0);
        let px_look = self.px(look);
        let mut out = Vec::new();
        for para in text.split('\n') {
            let trimmed = para.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut current = String::new();
            for word in trimmed.split_whitespace() {
                if current.is_empty() {
                    if self.text.measure(word, px_look) <= max_px {
                        current.push_str(word);
                    } else {
                        self.push_broken_token(word, px_look, max_px, &mut out, &mut current);
                    }
                } else {
                    let candidate = format!("{current} {word}");
                    if self.text.measure(&candidate, px_look) <= max_px {
                        current = candidate;
                    } else {
                        out.push(std::mem::take(&mut current));
                        if self.text.measure(word, px_look) <= max_px {
                            current.push_str(word);
                        } else {
                            self.push_broken_token(word, px_look, max_px, &mut out, &mut current);
                        }
                    }
                }
            }
            if !current.is_empty() {
                out.push(current);
            }
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }

    /// Splits an overlong single token (such as a long `pages/...md` path)
    /// across lines cleanly, preferring `/` or `-` boundaries when possible.
    fn push_broken_token(&mut self, token: &str, px_look: Look, max_px: f32, out: &mut Vec<String>, tail: &mut String) {
        let chars: Vec<char> = token.chars().collect();
        let mut start = 0;
        while start < chars.len() {
            let mut end = start + 1;
            let mut last_sep = None;
            while end <= chars.len() {
                let slice: String = chars[start..end].iter().collect();
                if self.text.measure(&slice, px_look) > max_px {
                    end = (end - 1).max(start + 1);
                    break;
                }
                if matches!(chars[end - 1], '/' | '-' | '_' | ':') && end < chars.len() {
                    last_sep = Some(end);
                }
                end += 1;
            }
            let end = end.min(chars.len());
            let cut = if end < chars.len() {
                last_sep.filter(|&sep| sep > start && sep <= end).unwrap_or(end)
            } else {
                end
            };
            let piece: String = chars[start..cut].iter().collect();
            if cut == chars.len() {
                *tail = piece;
            } else {
                out.push(piece);
            }
            start = cut;
        }
    }

    /// Builds the status/change history entries for the popover's status section.
    fn build_status_entries(&mut self, text_w: f32, has_problems: bool) -> Vec<StatusEntry> {
        let t = self.theme.clone();
        let mut entries = Vec::new();
        let mut said_clean: Option<String> = None;

        if let Some(said) = &self.said {
            let clean = said.text.trim_end_matches(" · Ctrl+Z undoes").to_string();
            let colour = if said.error { t.alarm } else { t.new_ink };
            let lines = self.wrap_untruncated(&clean, LOOK_BODY, text_w);
            entries.push(StatusEntry { lines, look: LOOK_BODY, colour, gap_after: 6.0 });
            said_clean = Some(clean);
        }

        let last_change = self.last_change.clone();
        if let Some(last) = &last_change {
            let same_as_said = said_clean.as_deref() == Some(last.as_str());
            if !same_as_said {
                let lines = self.wrap_untruncated(last, LOOK_BODY, text_w);
                entries.push(StatusEntry { lines, look: LOOK_BODY, colour: t.ink, gap_after: 3.0 });
            }
            let follow = if self.undo.last().is_some_and(|c| c.what == *last) {
                "Ctrl+Z puts it back"
            } else {
                "Saved to the library"
            };
            entries.push(StatusEntry {
                lines: vec![follow.into()],
                look: LOOK_HINT,
                colour: t.ink2,
                gap_after: 8.0,
            });
        }

        let skip_top = usize::from(
            last_change
                .as_ref()
                .is_some_and(|last| self.undo.last().is_some_and(|c| c.what == *last)),
        );
        let earlier: Vec<String> = self
            .undo
            .iter()
            .rev()
            .skip(skip_top)
            .take(MAX_UNDO_SHOWN)
            .map(|c| c.what.clone())
            .collect();
        for what in earlier {
            let lines = self.wrap_untruncated(&what, LOOK_BODY, text_w);
            entries.push(StatusEntry { lines, look: LOOK_BODY, colour: t.ink2, gap_after: 5.0 });
        }

        if entries.is_empty() && !has_problems {
            entries.push(StatusEntry {
                lines: vec!["Nothing yet".into()],
                look: LOOK_BODY,
                colour: t.ink2,
                gap_after: 4.0,
            });
        }
        entries
    }

    /// Draws the upward status popover anchored directly above the bottom
    /// status screen (`Depth::Lists` and `Depth::OverCover`).
    pub(super) fn status_popover_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(chosen_raw) = self.status_popover.as_ref().map(|p| p.chosen) else {
            return Vec::new();
        };
        let t = self.theme.clone();
        let s = self.scale;
        let (sw, sh) = self.layout.size;
        let margin = 10.0;
        let anchor = self
            .buttons
            .iter()
            .rev()
            .find(|(_, b)| *b == Button::StatusScreen)
            .map(|(r, _)| *r)
            .unwrap_or_else(|| {
                let py = if self.layout.panel.h > 0.0 { self.layout.panel.y + 6.0 } else { (sh - 44.0).max(40.0) };
                Rect::new(margin, py, 340.0f32.min(sw - 2.0 * margin), 38.0)
            });

        let w = MAX_WIDTH.clamp(anchor.w.min((sw - 2.0 * margin).max(160.0)), (sw - 2.0 * margin).max(160.0));
        let x = anchor.x.min(sw - w - margin).max(margin);
        let top_limit = self.layout.top.bottom() + 10.0;
        let bottom = (anchor.y - 8.0).min(sh - margin);
        let avail_h = (bottom - top_limit).max(60.0);
        let max_h = avail_h.min(MAX_HEIGHT);

        let problems = self.graph.problems.clone();
        let problem_count = problems.len();
        let chosen = if problem_count > 0 { chosen_raw.min(problem_count - 1) } else { 0 };

        let body_line_h = self.text(gpu, "Ag", LOOK_BODY).h;
        let hint_line_h = self.text(gpu, "Ag", LOOK_HINT).h;
        let open_shown = self.text(gpu, "Open →", LOOK_HEAD);
        let open_gutter = open_shown.w + 16.0;
        let idx_sample = format!("{}.", problem_count.max(1));
        let idx_w = self.text(gpu, &idx_sample, LOOK_INDEX).w + 10.0;

        // Leave room on the right for the scrollbar when overflowing.
        let scroll_gutter = 14.0;
        let inner_w = (w - PAD_X - scroll_gutter).max(100.0);

        let mut prob_layouts: Vec<ProblemLayout> = Vec::with_capacity(problem_count);
        for (i, problem) in problems.iter().enumerate() {
            let target = resolve_problem_page(problem, &self.graph);
            let right_reserve = if target.is_some() { open_gutter } else { 8.0 };
            let text_w = (inner_w - 10.0 - idx_w - right_reserve).max(60.0);
            let lines = self.wrap_untruncated(problem, LOOK_BODY, text_w);
            let h = ROW_PAD_Y * 2.0
                + lines.len() as f32 * body_line_h
                + lines.len().saturating_sub(1) as f32 * LINE_GAP;
            prob_layouts.push(ProblemLayout { index: i, target, lines, height: h });
        }

        let status_entries = self.build_status_entries((inner_w - 8.0).max(80.0), problem_count > 0);

        // Compute total scrollable body height and chosen row vertical span.
        let mut content_h = BODY_PAD_Y;
        let mut chosen_span = (0.0f32, 0.0f32);
        for (i, row) in prob_layouts.iter().enumerate() {
            if i == chosen {
                chosen_span = (content_h, content_h + row.height);
            }
            content_h += row.height + ROW_GAP;
        }
        let show_status_divider = problem_count > 0 && !status_entries.is_empty();
        if show_status_divider {
            content_h += 8.0 + hint_line_h + 8.0;
        }
        for entry in &status_entries {
            let lh = if entry.look == LOOK_HINT { hint_line_h } else { body_line_h };
            content_h += entry.lines.len() as f32 * lh
                + entry.lines.len().saturating_sub(1) as f32 * LINE_GAP
                + entry.gap_after;
        }
        content_h += BODY_PAD_Y;

        let desired_h = (HEAD_H + 3.0 + content_h).max(88.0);
        let h = desired_h.min(max_h);
        let y = (bottom - h).max(top_limit);
        let area = Rect::new(x, y, w, h);
        let viewport = Rect::new(x + 2.0, y + HEAD_H + 1.0, (w - 4.0).max(20.0), (h - HEAD_H - 3.0).max(20.0));

        // Clamp scroll and follow keyboard-selected row.
        let (scroll, scroll_max) = {
            let Some(p) = self.status_popover.as_mut() else { return Vec::new() };
            p.chosen = chosen;
            p.scroll_max = (content_h - viewport.h).max(0.0);
            if p.follow && problem_count > 0 {
                if chosen_span.0 - BODY_PAD_Y < p.scroll {
                    p.scroll = (chosen_span.0 - BODY_PAD_Y).max(0.0);
                } else if chosen_span.1 + BODY_PAD_Y > p.scroll + viewport.h {
                    p.scroll = (chosen_span.1 + BODY_PAD_Y - viewport.h).min(chosen_span.0);
                }
                p.follow = false;
            }
            p.scroll = p.scroll.clamp(0.0, p.scroll_max);
            (p.scroll, p.scroll_max)
        };

        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.menu(&c, area);

        // ---- Header ----
        let head_cy = y + HEAD_H / 2.0;
        let mut left_end = x + PAD_X;
        if problem_count > 0 {
            let title = self.text(gpu, "SCAN PROBLEMS", LOOK_HEAD);
            self.put(&mut quads, &title, left_end, head_cy - title.h / 2.0, t.label_disputed, 1.0);
            left_end += title.w + 8.0;

            let count_str = problem_count.to_string();
            let badge_txt = self.text(gpu, &count_str, LOOK_HEAD);
            let bw = (badge_txt.w + 12.0).max(22.0);
            let bh = (badge_txt.h + 4.0).max(18.0);
            let br = Rect::new(left_end, head_cy - bh / 2.0, bw, bh);
            let (bx, by, bwp, bhp) = ((br.x * s).round(), (br.y * s).round(), (br.w * s).round(), (br.h * s).round());
            let rad = (bh * 0.5 * s).min(bwp.min(bhp) * 0.5);
            quads.push(Quad::rounded(bx, by, bwp, bhp, rad, t.cell, 1.0));
            quads.push(Quad::outline(bx, by, bwp, bhp, rad, silicon::px(1.0, s), 0.0, t.label_disputed, 0.9));
            self.put(&mut quads, &badge_txt, br.x + (br.w - badge_txt.w) / 2.0, br.y + (br.h - badge_txt.h) / 2.0, t.ink_bright, 1.0);
            left_end = br.right() + 10.0;
        } else {
            let title = self.text(gpu, "JUST CHANGED", LOOK_HEAD);
            self.put(&mut quads, &title, left_end, head_cy - title.h / 2.0, t.ink2, 1.0);
            left_end += title.w + 10.0;
        }

        let hint_room = (area.right() - PAD_X - left_end).max(0.0);
        if hint_room > 24.0 {
            let full_hint = if problem_count > 0 { "Click row to open · Esc closes" } else { "Esc closes" };
            let full_shown = self.text(gpu, full_hint, LOOK_HINT);
            let hint_shown = if full_shown.w <= hint_room {
                full_shown
            } else {
                self.fitted(gpu, "Esc closes", LOOK_HINT, hint_room).0
            };
            if hint_shown.w <= hint_room + 1.0 {
                self.put(
                    &mut quads,
                    &hint_shown,
                    area.right() - PAD_X - hint_shown.w,
                    head_cy - hint_shown.h / 2.0,
                    t.ink2,
                    1.0,
                );
            }
        }
        self.solid(&mut quads, Rect::new(x + 1.0, y + HEAD_H, w - 2.0, 1.0), t.rule, 1.0);

        // ---- Scrollable Body ----
        let clip = |q: Quad| {
            q.clipped(
                (viewport.x * s).round(),
                (viewport.y * s).round(),
                (viewport.w * s).round(),
                (viewport.h * s).round(),
            )
        };
        let mut body_quads = Vec::new();
        let mut row_hits = Vec::new();
        let mut cy = viewport.y + BODY_PAD_Y - scroll;
        let row_x = x + PAD_X - 4.0;
        let row_w = (w - (PAD_X - 4.0) - scroll_gutter).max(80.0);

        for row in &prob_layouts {
            let r = Rect::new(row_x, cy, row_w, row.height);
            cy += row.height + ROW_GAP;
            if r.bottom() >= viewport.y && r.y <= viewport.bottom() {
                let is_active = row.index == chosen;
                if is_active {
                    let (rx, ry, rw, rh) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
                    let rad = (4.0 * s).min(rw.min(rh) * 0.5);
                    body_quads.push(Quad::rounded(rx, ry, rw, rh, rad, t.cell, 1.0));
                    body_quads.push(Quad::solid(rx, ry, silicon::px(2.5, s), rh, t.focus, 1.0));
                }

                let idx_label = format!("{}.", row.index + 1);
                let idx_shown = self.text(gpu, &idx_label, LOOK_INDEX);
                self.put(
                    &mut body_quads,
                    &idx_shown,
                    r.x + 10.0,
                    r.y + ROW_PAD_Y + (body_line_h - idx_shown.h) / 2.0,
                    if is_active { t.focus } else { t.ink2 },
                    1.0,
                );

                let text_x = r.x + 10.0 + idx_w;
                let mut ly = r.y + ROW_PAD_Y;
                let ink = if is_active { t.ink_bright } else { t.ink };
                for line in &row.lines {
                    let shown = self.text(gpu, line, LOOK_BODY);
                    self.put(&mut body_quads, &shown, text_x, ly, ink, 1.0);
                    ly += body_line_h + LINE_GAP;
                }

                if is_active && row.target.is_some() {
                    self.put(
                        &mut body_quads,
                        &open_shown,
                        r.right() - open_shown.w - 8.0,
                        r.y + ROW_PAD_Y + (body_line_h - open_shown.h) / 2.0,
                        t.focus,
                        1.0,
                    );
                }
                row_hits.push((r, row.index, row.target.clone()));
            }
        }

        if show_status_divider {
            cy += 4.0;
            if cy >= viewport.y && cy <= viewport.bottom() {
                self.solid(&mut body_quads, Rect::new(x + PAD_X, cy, row_w - 4.0, 1.0), t.rule, 1.0);
            }
            cy += 8.0;
            if cy + hint_line_h >= viewport.y && cy <= viewport.bottom() {
                let sub = self.text(gpu, "JUST CHANGED", LOOK_HEAD);
                self.put(&mut body_quads, &sub, x + PAD_X, cy, t.ink2, 1.0);
            }
            cy += hint_line_h + 4.0;
        }

        for entry in &status_entries {
            let lh = if entry.look == LOOK_HINT { hint_line_h } else { body_line_h };
            for line in &entry.lines {
                if cy + lh >= viewport.y && cy <= viewport.bottom() {
                    let shown = self.text(gpu, line, entry.look);
                    self.put(&mut body_quads, &shown, x + PAD_X, cy, entry.colour, 1.0);
                }
                cy += lh + LINE_GAP;
            }
            cy += entry.gap_after - LINE_GAP;
        }

        quads.extend(body_quads.into_iter().map(clip));

        if scroll_max > 0.5 {
            quads.extend(scrollbar::scrollbar_quads(viewport, content_h, scroll, s, &t, true));
        }

        if let Some(p) = self.status_popover.as_mut() {
            p.area = Some(area);
            p.viewport = Some(viewport);
            p.rows = row_hits;
        }

        quads
    }

    /// `delve shot --status-popover problems|scroll|status|empty`: sets up a
    /// realistic status popover state in memory (nothing written).
    #[cfg(feature = "shot-harness")]
    pub fn shot_status_popover(&mut self, what: &str) -> Result<(), String> {
        let mut ids: Vec<String> = self
            .graph
            .thoughts
            .keys()
            .filter(|id| id.as_str() != self.focus)
            .cloned()
            .collect();
        ids.sort();
        let p0 = ids.first().cloned().unwrap_or_else(|| self.focus.clone());
        let p1 = ids.get(1).cloned().unwrap_or_else(|| p0.clone());
        let p2 = ids.get(2).cloned().unwrap_or_else(|| p0.clone());

        match what {
            "problems" => {
                self.graph.problems = vec![
                    format!("pages/{p0}.md: label 'VERIFIED' is not DOCUMENTED, DISPUTED or FALSE"),
                    format!("'{p1}' and '{p2}' give their link different labels; shown as DISPUTED"),
                    "a link points to 'missing-archive-record', which doesn't exist".into(),
                    format!("pages/{p2}.md: source 3 isn't in its sources list (2 sources listed)"),
                    format!("pages/{p1}.md is marked long: true but has no body text under its frontmatter"),
                ];
                self.shot_changed();
                self.said = None;
                self.toggle_status_popover();
            }
            "scroll" => {
                self.graph.problems = (1..=14)
                    .map(|i| {
                        if i % 3 == 0 {
                            format!("a link points to 'missing-reference-{i:02}', which doesn't exist")
                        } else {
                            let id = if i % 2 == 0 { &p1 } else { &p0 };
                            format!("pages/{id}.md: scan check #{i} found an incomplete metadata field that needs review")
                        }
                    })
                    .collect();
                self.shot_changed();
                self.said = None;
                self.toggle_status_popover();
            }
            "status" => {
                self.graph.problems.clear();
                self.shot_changed();
                self.say(
                    "Sync warning: remote host timed out while checking upstream branch; your local changes remain saved in the library".into(),
                    true,
                );
                self.toggle_status_popover();
            }
            "empty" => {
                self.graph.problems.clear();
                self.said = None;
                self.last_change = None;
                self.toggle_status_popover();
            }
            other => {
                return Err(format!(
                    "--status-popover takes problems, scroll, status or empty, not '{other}'"
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
