//! Selecting a page's text with the mouse (10.2e-1). The worker sends each
//! page's characters with its first render (`Done::Chars`; what's asked of
//! them is in `glyphs.rs`); a selection is
//! one page's characters from one index to another, in PDFium's text
//! order, so it stays through scrolling, zoom, G and the page window.
//!
//! A press lands on the character whose box holds the pointer, else the
//! nearest (the nearest line, then the nearest box along it); off any page
//! it starts nothing. A drag of `DRAG_THRESHOLD` or more selects from the
//! press's character to the pointer's, held to the press's page (past its
//! last line: its last character; above its first: its first). A press
//! and let go under it is a click: it clears. A double-click takes the
//! word under it, joined across a line-end hyphen (U+0002); Shift+click
//! extends from the selection's first end on the same page, or starts a
//! new one on another. Drawn as a tint and an underline per line, the
//! tint multiplied into the page (`Quad::multiply`), so its print stays
//! black under it and under the highlights' tints.

use std::collections::HashSet;
use std::time::Instant;

use super::super::text_select::{DRAG_THRESHOLD, MULTI_CLICK_DIST, MULTI_CLICK_WINDOW, SELECTION_ALPHA};
use super::super::Scene;
use super::glyphs::{copy_text, held, hit, no_text_words, rows, word, NO_TEXT};
use super::Pane;
use crate::gpu::Quad;
use crate::plex::Rect;
use crate::theme::{Rgb, Theme};

/// The selection: a page and two character indexes (the press's first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sel {
    page: usize,
    anchor: usize,
    end: usize,
}

impl Sel {
    fn range(self) -> (usize, usize) {
        (self.anchor.min(self.end), self.anchor.max(self.end))
    }
}

/// A press not let go yet: its page, the character it landed on (None on
/// a page with no text), where, whether it has moved 4 px, and whether its
/// let-go keeps the selection (a double-click, a Shift+click).
struct Press {
    page: usize,
    at: Option<usize>,
    point: (f32, f32),
    dragged: bool,
    keep: bool,
}

/// The reader's selection, its press, the last click (for a double), and
/// the pages Just changed has said have no text.
#[derive(Default)]
pub(super) struct Select {
    sel: Option<Sel>,
    press: Option<Press>,
    last_click: Option<(Instant, (f32, f32), u8)>,
    told: HashSet<usize>,
}

/// The selection's tint (the theme's selection colour, drawn at
/// `SELECTION_ALPHA`) and its underline: the first mark colour of the
/// focus ring, the link and the box outline that reads 3:1 on the white
/// paper and on every ground the pane sits on (the focus ring if none).
pub(in crate::scene) fn marks(t: &Theme) -> (Rgb, Rgb) {
    use crate::theme::contrast;
    let grounds = [super::draw::PAPER, t.bench, t.screen, super::draw::box_ground(t)];
    let line = [t.focus, t.accent_bright, t.link, t.cell_edge].into_iter().find(|c| grounds.iter().all(|g| contrast(*c, *g) >= 3.0)).unwrap_or(t.focus);
    (t.selected, line)
}

impl Pane {
    /// Page `page`'s point `(x, y)` (logical px, its rect `rect`) in points.
    fn points(&self, page: usize, rect: Rect, x: f32, y: f32) -> (f32, f32) {
        let (pw, ph) = self.sizes.get(page.wrapping_sub(1)).copied().unwrap_or((1.0, 1.0));
        ((x - rect.x) * pw / rect.w.max(1.0), (y - rect.y) * ph / rect.h.max(1.0))
    }

    /// A box in points on page `page` drawn at `rect` (any unit; the
    /// highlights too, `marks_draw.rs`).
    pub(super) fn place(&self, page: usize, rect: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        let (pw, ph) = self.sizes.get(page.wrapping_sub(1)).copied().unwrap_or((1.0, 1.0));
        let (kx, ky) = (rect[2] / pw.max(1.0), rect[3] / ph.max(1.0));
        [rect[0] + b[0] * kx, rect[1] + b[1] * ky, (b[2] - b[0]) * kx, (b[3] - b[1]) * ky]
    }

    /// The characters of the pages whose pixels `Cache::trim` just dropped
    /// go too, but the selection's: a page's characters live as long as
    /// its picture (they come before it, so a page whose picture is on its
    /// way keeps them). The worker sends them again with its next render.
    pub(super) fn trim_chars(&mut self, dropped: &[usize]) {
        let sel = self.select.sel.map(|s| s.page);
        let gone: Vec<usize> = dropped.iter().copied().filter(|p| self.chars.contains_key(p) && sel != Some(*p)).collect();
        if !gone.is_empty() {
            for page in &gone {
                self.chars.remove(page);
                self.marks.forget(*page);
            }
            self.worker.forget(&gone);
        }
    }

    /// The selection's page and raw text.
    pub(super) fn selected(&self) -> Option<(usize, String)> {
        let sel = self.select.sel?;
        let (lo, hi) = sel.range();
        Some((sel.page, self.chars.get(&sel.page)?.get(lo..=hi)?.iter().map(|g| g.c).collect()))
    }

    /// The selection's page and its first and last index (H, `marks.rs`).
    #[cfg_attr(not(feature = "pdf"), allow(dead_code))]
    pub(super) fn sel_range(&self) -> Option<(usize, (usize, usize))> {
        self.select.sel.map(|s| (s.page, s.range()))
    }

    /// No selection (H kept it).
    #[cfg_attr(not(feature = "pdf"), allow(dead_code))]
    pub(super) fn sel_clear(&mut self) {
        self.select.sel = None;
    }
}

impl Scene {
    /// Shift is held as the button goes down (the App's own Shift).
    pub fn pointer_shift(&mut self, on: bool) {
        self.pdf_pane.shift = on;
    }

    /// Page `page`'s rect as laid out now (logical px), and the column.
    pub(super) fn pdf_page_box(&self, page: usize) -> Option<(Rect, Rect)> {
        let (col, (tops, _)) = (self.pdf_column()?, self.pdf_geometry()?);
        let pane = self.pdf_pane.pane.as_ref()?;
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let w = pane.pages_w(fit);
        let top = *tops.get(page.checked_sub(1)?)?;
        let x = pane.page_x(col, fit, spread, page);
        Some((col, Rect::new(x, col.y + top - pane.scroll, w, pane.page_h(page, w))))
    }

    /// The page under `(x, y)` in the column, and its rect.
    fn pdf_page_under(&self, x: f32, y: f32) -> Option<(usize, Rect)> {
        let (tops, view_h) = self.pdf_geometry()?;
        let col = self.pdf_column()?;
        let pane = self.pdf_pane.pane.as_ref()?;
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let (from, to) = pane.in_view(&tops, pane.pages_w(fit), view_h)?;
        let clip = self.pdf_pages_clip(col);
        (from..=to).filter_map(|p| self.pdf_page_box(p).map(|(_, r)| (p, r))).find(|(_, r)| clip.contains(x, y) && r.contains(x, y))
    }

    /// A press at `(x, y)` (logical) in the reader: on a page whose
    /// characters have come it starts a press there (true); a double-click
    /// takes the word, Shift extends. Off the pages, or before the page's
    /// characters come, nothing (false).
    pub(in crate::scene) fn pdf_text_mouse_down(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !self.pdf_has_keys() {
            return false;
        }
        let Some((page, rect)) = self.pdf_page_under(x, y) else { return false };
        let shift = self.pdf_pane.shift;
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return false };
        let Some(glyphs) = pane.chars.get(&page) else { return false };
        let (px, py) = pane.points(page, rect, x, y);
        let at = hit(glyphs, px, py);
        let s = &mut pane.select;
        let count = match s.last_click {
            Some((t, p, 1)) if now.saturating_duration_since(t) <= MULTI_CLICK_WINDOW && (x - p.0).hypot(y - p.1) <= MULTI_CLICK_DIST => 2,
            _ => 1,
        };
        s.last_click = Some((now, (x, y), count));
        let mut keep = false;
        if let Some(i) = at {
            if shift {
                s.sel = Some(match s.sel {
                    Some(sel) if sel.page == page => Sel { end: i, ..sel },
                    _ => Sel { page, anchor: i, end: i },
                });
                keep = true;
            } else if count == 2 {
                if let Some((a, b)) = word(glyphs, i) {
                    s.sel = Some(Sel { page, anchor: a, end: b });
                    keep = true;
                }
            }
        }
        if keep {
            pane.marks.picked = None;
            pane.marks.note_edit = None;
        }
        s.press = Some(Press { page, at, point: (x, y), dragged: false, keep });
        // One selection at a time across Delve.
        self.chat_clear_selection();
        self.debrief_clear_selection();
        true
    }

    /// The pointer moved with the press held: from 4 px on, the selection
    /// runs from the press's character to the pointer's, on its page.
    pub(in crate::scene) fn pdf_text_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(press) = self.pdf_pane.pane.as_ref().and_then(|p| p.select.press.as_ref()) else { return false };
        if !press.dragged && (x - press.point.0).hypot(y - press.point.1) < DRAG_THRESHOLD {
            return false;
        }
        let (page, from) = (press.page, press.at);
        let rect = self.pdf_page_box(page).map(|(_, r)| r);
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return false };
        let first = pane.select.press.as_mut().is_some_and(|p| !std::mem::replace(&mut p.dragged, true));
        if first {
            pane.marks.picked = None;
            pane.marks.note_edit = None;
        }
        let Some(from) = from else {
            // A page with no text selects nothing, so an older selection
            // goes, as a click there takes it; said once a page while
            // it's open.
            if first {
                pane.select.sel = None;
            }
            if first && pane.select.told.insert(page) {
                let label = pane.label(page).map_or_else(|| page.to_string(), str::to_string);
                self.say(format!("No text on page {label} to select: it's a picture of the page"), false);
            }
            return first;
        };
        let (Some(rect), Some(glyphs)) = (rect, pane.chars.get(&page)) else { return false };
        let (px, py) = pane.points(page, rect, x, y);
        let Some(to) = held(glyphs, px, py) else { return false };
        let sel = Some(Sel { page, anchor: from, end: to });
        let changed = pane.select.sel != sel;
        pane.select.sel = sel;
        changed
    }

    /// Let go: true when a drag, a double-click, a Shift+click, or a click on
    /// a saved highlight took it (no click follows); a plain click on
    /// unhighlighted text or blank paper clears selection and picked highlight.
    pub(in crate::scene) fn pdf_text_mouse_up(&mut self) -> bool {
        let Some(press) = self.pdf_pane.pane.as_mut().and_then(|p| p.select.press.take()) else { return false };
        let taken = press.dragged || press.keep;
        if !taken {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.select.sel = None;
            }
            return self.pdf_click_mark(press.page, press.at);
        }
        taken
    }

    /// A press in the reader is held.
    pub(in crate::scene) fn pdf_text_dragging(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.select.press.is_some())
    }

    /// Ctrl+C with a selection in the reader: its text copied, and Just
    /// changed says what and from which page (true).
    pub(in crate::scene) fn pdf_copy_selection(&mut self) -> bool {
        if !self.pdf_has_keys() {
            return false;
        }
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return false };
        let Some((page, raw)) = pane.selected() else { return false };
        let text = copy_text(&raw);
        if text.is_empty() {
            return false;
        }
        let label = pane.label(page).map_or_else(|| page.to_string(), str::to_string);
        let head: String = text.chars().take(40).collect();
        let more = if text.chars().count() > 40 { "…" } else { "" };
        let mut line = format!("Copied \"{}{more}\" (p. {label})", head.trim_end());
        if let Some(more) = no_text_words(text.matches(NO_TEXT).count()) {
            line.push_str(&format!(", {more}"));
        }
        self.say(line.clone(), false);
        self.pdf_pane.copy_line = Some(line);
        self.copied = Some(text);
        true
    }

    /// Clears the reader's selection while it shows (true: there was one).
    pub(in crate::scene) fn pdf_clear_selection(&mut self) -> bool {
        self.pdf_has_keys() && self.pdf_pane.pane.as_mut().is_some_and(|p| p.select.sel.take().is_some())
    }

    /// Just changed shows the reader's copy line (the App then adds none).
    pub(in crate::scene) fn pdf_copy_said(&self) -> bool {
        self.pdf_pane.copy_line.as_deref().is_some_and(|l| self.said_text() == Some(l))
    }

    /// `shot --pdf select:PAGE:FROM-TO`: characters FROM to TO of PAGE.
    pub(super) fn pdf_select_range(&mut self, page: usize, from: usize, to: usize) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let n = pane.chars.get(&page).map_or(0, Vec::len);
        if from > to || to >= n {
            return Err(format!("--pdf select:{page}:{from}-{to}: page {page} has {n} characters (0 to {})", n.saturating_sub(1)));
        }
        pane.select.sel = Some(Sel { page, anchor: from, end: to });
        Ok(())
    }

    /// The selection over its page as drawn (`draw.rs`): a tint over each
    /// line it touches and a 2 px underline along its foot, physical px.
    pub(super) fn pdf_selection_quads(&self, s: f32) -> Vec<Quad> {
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return Vec::new() };
        let Some(sel) = pane.select.sel else { return Vec::new() };
        let (Some((_, r)), Some(glyphs)) = (self.pdf_page_box(sel.page), pane.chars.get(&sel.page)) else { return Vec::new() };
        let (lo, hi) = sel.range();
        let px = [(r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round()];
        let (tint, line) = marks(&self.theme);
        let u = (2.0 * s).round().max(1.0);
        let mut quads = Vec::new();
        for row in rows(glyphs.get(lo..=hi).unwrap_or_default()) {
            let [x, y, w, h] = pane.place(sel.page, px, row);
            quads.push(Quad::solid(x, y, w, h, tint, SELECTION_ALPHA).multiply());
            quads.push(Quad::solid(x, y + h - u, w, u, line, 1.0));
        }
        quads
    }

    /// Tests: page `page`'s characters as drawn now, boxes in logical px
    /// (none before they come).
    #[cfg(test)]
    pub fn pdf_glyphs(&self, page: usize) -> Vec<(char, Option<Rect>)> {
        let (Some(pane), Some((_, r))) = (self.pdf_pane.pane.as_ref(), self.pdf_page_box(page)) else { return Vec::new() };
        let at = [r.x, r.y, r.w, r.h];
        let glyphs = pane.chars.get(&page).map(Vec::as_slice).unwrap_or_default();
        glyphs.iter().map(|g| (g.c, g.rect.map(|b| pane.place(page, at, b)).map(|[x, y, w, h]| Rect::new(x, y, w, h)))).collect()
    }

    /// Tests: the selection's page and raw text.
    #[cfg(test)]
    pub fn pdf_selected(&self) -> Option<(usize, String)> {
        self.pdf_pane.pane.as_ref()?.selected()
    }

    /// Tests: the selection's page and its first and last index.
    #[cfg(test)]
    pub fn pdf_selection_range(&self) -> Option<(usize, (usize, usize))> {
        self.pdf_pane.pane.as_ref()?.select.sel.map(|s| (s.page, s.range()))
    }

    /// Tests: page `page`'s rect as laid out now, logical px.
    #[cfg(test)]
    pub fn pdf_page_rect(&self, page: usize) -> Option<Rect> {
        self.pdf_page_box(page).map(|(_, r)| r)
    }
}
