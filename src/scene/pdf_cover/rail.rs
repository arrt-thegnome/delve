//! Collapsible left rail state, geometry, hit-testing, and input for `Cover::Pdf`
//! (step 10.2d-2): Outline (PDF bookmarks with highlight counts) and Pages
//! (rendered thumbnails with active-page rings and highlight counts).

use super::{RailTab, View};
use crate::plex::Rect;
use crate::scene::pdf_pane::{self, OutlineItem, Pane};
use crate::scene::Scene;

/// Left rail width in logical px when open.
pub(super) const RAIL_W: f32 = 248.0;
/// Minimum `layout.die.w` (logical px) for the left rail to fit.
pub(super) const RAIL_MIN: f32 = 960.0;
/// Height of the rail's top tab bar (`Outline` | `Pages`) in logical px.
pub(super) const RAIL_HEAD_H: f32 = 34.0;
/// Thumbnail image width in logical px inside the `Pages` tab.
pub(super) const THUMB_W: f32 = 140.0;
/// Why `O` refuses when the cover area is too narrow.
pub(super) const WIDEN_RAIL: &str = "Widen the window for the outline rail";

/// Clickable rects and scroll bounds recorded during the last frame's rail draw.
#[derive(Debug, Clone, Default)]
pub(super) struct RailHits {
    pub tab_outline: Option<Rect>,
    pub tab_pages: Option<Rect>,
    pub show_pages_btn: Option<Rect>,
    /// Visible clickable rows: `(hit_rect_logical, target_page_1based)`.
    pub items: Vec<(Rect, usize)>,
    pub content_h: f32,
    pub body_rect: Option<Rect>,
}

impl RailHits {
    pub(super) fn clear(&mut self) {
        self.tab_outline = None;
        self.tab_pages = None;
        self.show_pages_btn = None;
        self.items.clear();
        self.content_h = 0.0;
        self.body_rect = None;
    }

    pub(super) fn max_scroll(&self) -> f32 {
        let view_h = self.body_rect.map_or(0.0, |r| r.h);
        (self.content_h - view_h).max(0.0)
    }
}

/// Computes the inclusive `(start, end)` page range for each outline item so
/// highlight badges count highlights across the section's pages.
pub(super) fn outline_ranges(items: &[OutlineItem], total_pages: usize) -> Vec<Option<(usize, usize)>> {
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let Some(start) = item.page else {
            out.push(None);
            continue;
        };
        let next_start = items[i + 1..]
            .iter()
            .find(|other| other.depth <= item.depth && other.page.is_some())
            .and_then(|other| other.page);
        let end = match next_start {
            Some(np) if np > start => np - 1,
            Some(_) => start,
            None => total_pages.max(start),
        };
        out.push(Some((start, end)));
    }
    out
}

/// Index of the active outline item: the last bookmark whose page is `<= top_page`.
pub(super) fn active_outline_index(items: &[OutlineItem], top_page: usize) -> Option<usize> {
    items.iter().enumerate().rev().find(|(_, it)| it.page.is_some_and(|p| p <= top_page)).map(|(i, _)| i)
}

impl Scene {
    /// Builds a fresh `pdf_cover::View` with the default tab: `Outline` when
    /// the open PDF has bookmarks, else `Pages`.
    pub(super) fn new_pdf_cover_view(&self) -> View {
        let has_outline = self.pdf_pane_ref().is_some_and(|p| !p.outline().is_empty());
        View {
            spread_user: None,
            rail_user: None,
            rail_tab: if has_outline { RailTab::Outline } else { RailTab::Pages },
            rail_scroll: 0.0,
            rail_hits: RailHits::default(),
        }
    }

    /// True when the cover area is wide enough for the left rail (`>= RAIL_MIN`).
    pub(super) fn pdf_rail_fits(&self) -> bool {
        self.layout.die.w >= RAIL_MIN
    }

    /// True when `Cover::Pdf` is open AND the left rail is visible.
    pub fn pdf_rail_open(&self) -> bool {
        self.pdf_cover_view().is_some_and(|v| self.pdf_rail_fits() && v.rail_user.unwrap_or(true))
    }

    /// Left rail rect in logical px (below the 2 px progress strip) when open.
    pub fn pdf_rail_rect(&self) -> Option<Rect> {
        if !self.pdf_rail_open() {
            return None;
        }
        let r = self.pdf_cover_rect();
        Some(Rect::new(r.x, r.y + 2.0, RAIL_W.min(r.w), (r.h - 2.0).max(0.0)))
    }

    /// Reading desk rect in logical px: `pdf_cover_rect()` minus `RAIL_W` on
    /// the left while the rail is open.
    pub fn pdf_desk_rect(&self) -> Rect {
        let r = self.pdf_cover_rect();
        if self.pdf_rail_open() {
            Rect::new(r.x + RAIL_W, r.y, (r.w - RAIL_W).max(0.0), r.h)
        } else {
            r
        }
    }

    /// Active rail tab while `Cover::Pdf` is open.
    pub fn pdf_rail_tab(&self) -> Option<RailTab> {
        self.pdf_cover_view().map(|v| v.rail_tab)
    }

    /// Current vertical scroll offset (logical px) of the left rail.
    pub fn pdf_rail_scroll(&self) -> f32 {
        self.pdf_cover_view().map_or(0.0, |v| v.rail_scroll)
    }

    /// `O`: toggle the collapsible left rail, re-fitting the PDF desk width
    /// while keeping the same top page.
    pub(in crate::scene) fn pdf_rail_toggle(&mut self) {
        if !self.pdf_rail_fits() {
            self.say(WIDEN_RAIL.into(), false);
            return;
        }
        let next = !self.pdf_rail_open();
        if let Some(view) = self.pdf_cover_view_mut() {
            view.rail_user = Some(next);
            if !next {
                view.rail_hits.clear();
            }
        }
        if !next {
            self.pdf_clear_thumb_asks();
        }
        self.pdf_fit_width();
        self.say(if next { "Outline rail open" } else { "Outline rail hidden" }.into(), false);
    }

    /// Sets the active rail tab, resetting `rail_scroll` to `0.0`.
    pub(in crate::scene) fn pdf_rail_set_tab(&mut self, tab: RailTab) {
        if let Some(view) = self.pdf_cover_view_mut() {
            if view.rail_tab != tab {
                view.rail_tab = tab;
                view.rail_scroll = 0.0;
            }
        }
        if tab != RailTab::Pages {
            self.pdf_clear_thumb_asks();
        }
    }

    /// `Tab` (when rail is open): toggles `Outline` <-> `Pages` and resets scroll.
    pub(super) fn pdf_rail_switch_tab(&mut self) {
        let next = match self.pdf_rail_tab() {
            Some(RailTab::Outline) => RailTab::Pages,
            Some(RailTab::Pages) | None => RailTab::Outline,
        };
        self.pdf_rail_set_tab(next);
    }

    /// Wheel scroll inside the left rail (`lines > 0` scrolls down).
    pub(super) fn pdf_rail_wheel(&mut self, lines: f32) {
        if let Some(view) = self.pdf_cover_view_mut() {
            let max = view.rail_hits.max_scroll();
            view.rail_scroll = (view.rail_scroll + lines * pdf_pane::LINE).clamp(0.0, max);
        }
    }

    /// Click at logical `(x, y)` inside `Cover::Pdf`'s left rail.
    pub(super) fn pdf_rail_click(&mut self, x: f32, y: f32) -> bool {
        let Some(rail) = self.pdf_rail_rect() else { return false };
        if !rail.contains(x, y) {
            return false;
        }
        let hit = {
            let Some(view) = self.pdf_cover_view() else { return true };
            if view.rail_hits.tab_outline.is_some_and(|r| r.contains(x, y)) {
                Some(RailClick::Tab(RailTab::Outline))
            } else if view.rail_hits.tab_pages.is_some_and(|r| r.contains(x, y))
                || view.rail_hits.show_pages_btn.is_some_and(|r| r.contains(x, y))
            {
                Some(RailClick::Tab(RailTab::Pages))
            } else {
                view.rail_hits.items.iter().find(|(r, _)| r.contains(x, y)).map(|(_, page)| RailClick::Page(*page))
            }
        };
        match hit {
            Some(RailClick::Tab(tab)) => self.pdf_rail_set_tab(tab),
            Some(RailClick::Page(page)) => {
                if let Some((tops, _)) = self.pdf_geometry() {
                    self.pdf_scroll_to(Pane::target(&tops, page));
                }
            }
            None => {}
        }
        true
    }

    /// Pointer hover check at logical `(x, y)` over the left rail.
    pub(super) fn pdf_rail_pointing(&self, x: f32, y: f32) -> bool {
        let Some(rail) = self.pdf_rail_rect() else { return false };
        if !rail.contains(x, y) {
            return false;
        }
        let Some(view) = self.pdf_cover_view() else { return false };
        view.rail_hits.tab_outline.is_some_and(|r| r.contains(x, y))
            || view.rail_hits.tab_pages.is_some_and(|r| r.contains(x, y))
            || view.rail_hits.show_pages_btn.is_some_and(|r| r.contains(x, y))
            || view.rail_hits.items.iter().any(|(r, _)| r.contains(x, y))
    }

    #[cfg(test)]
    pub fn pdf_rail_tab_rects(&self) -> (Option<Rect>, Option<Rect>) {
        self.pdf_cover_view().map_or((None, None), |v| (v.rail_hits.tab_outline, v.rail_hits.tab_pages))
    }

    #[cfg(test)]
    pub fn pdf_rail_item_rects(&self) -> Vec<(Rect, usize)> {
        self.pdf_cover_view().map_or_else(Vec::new, |v| v.rail_hits.items.clone())
    }

    #[cfg(test)]
    pub fn pdf_rail_active_outline_page(&self) -> Option<usize> {
        let (tops, _) = self.pdf_geometry()?;
        let pane = self.pdf_pane_ref()?;
        let idx = active_outline_index(pane.outline(), pane.top_page(&tops))?;
        pane.outline().get(idx)?.page
    }

    #[cfg(test)]
    pub fn pdf_rail_show_pages_rect(&self) -> Option<Rect> {
        self.pdf_cover_view().and_then(|v| v.rail_hits.show_pages_btn)
    }

    #[cfg(test)]
    pub fn pdf_thumbs_asked_empty(&self) -> bool {
        self.pdf_pane_ref().is_none_or(|p| p.thumbs_asked_empty())
    }
}

enum RailClick {
    Tab(RailTab),
    Page(usize),
}

#[cfg(test)]
mod range_tests {
    use super::*;

    fn item(title: &str, page: Option<usize>, depth: usize) -> OutlineItem {
        OutlineItem { title: title.into(), page, depth }
    }

    #[test]
    fn outline_ranges_handles_nesting_siblings_last_and_pageless() {
        let items = vec![
            item("Part 1", Some(1), 0),
            item("Ch 1", Some(1), 1),
            item("Ch 2", Some(4), 1),
            item("Interlude (no page)", None, 0),
            item("Part 2", Some(8), 0),
            item("Part 2b (same page)", Some(8), 0),
            item("Part 3 (last)", Some(12), 0),
        ];
        let ranges = outline_ranges(&items, 20);
        // Parent spans its children up to the next same-depth item minus 1 (skipping pageless).
        assert_eq!(ranges[0], Some((1, 7)));
        // Child stops before next same-or-shallower item.
        assert_eq!(ranges[1], Some((1, 3)));
        assert_eq!(ranges[2], Some((4, 7)));
        // Pageless item gets None and is skipped as a next start.
        assert_eq!(ranges[3], None);
        // Following sibling on the same page gives start..=start.
        assert_eq!(ranges[4], Some((8, 8)));
        assert_eq!(ranges[5], Some((8, 11)));
        // Last item runs to total_pages.
        assert_eq!(ranges[6], Some((12, 20)));
    }
}
