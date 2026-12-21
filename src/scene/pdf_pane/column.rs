//! The reader's column: where each page sits (every page at the column's
//! width, its height from its size in points, a gap between), which pages
//! are in view, the page at the top, and the pixels kept for them (up to
//! `CAP_BYTES`, the pages farthest from view going first).

use std::collections::HashMap;

use super::super::Scene;
use super::Pane;
use crate::gpu::{Gpu, Picture};
use crate::plex::Rect;
use crate::text::Bitmap;

/// The head line's band above the column, logical px.
pub(super) const HEAD_H: f32 = 44.0;
/// Each side of the pages, and between them.
pub(in crate::scene) const MARGIN: f32 = 24.0;
pub(super) const GAP: f32 = 16.0;
/// ↑ ↓ and a wheel notch; Page Up/Down keep one of these in view.
pub(in crate::scene) const LINE: f32 = 48.0;
/// The pixels kept, at most: 96 MB (estimate: about ten pages at a 2560
/// window's side pane).
const CAP_BYTES: usize = 96 << 20;
/// The widest and tallest a page is drawn (`pdf::WIDTHS`, `pdf::MAX_HEIGHT`).
const MOST_W: u32 = 8192;
const MOST_H: u32 = 16384;

/// One page's pixels on the GPU, at the width they were drawn.
pub(super) struct Kept {
    pub width: u32,
    pub picture: Picture,
    bytes: usize,
}

/// The pages' pixels: kept, and landed from the worker but not yet sent
/// to the GPU.
#[derive(Default)]
pub(super) struct Cache {
    pub pages: HashMap<usize, Kept>,
    pub landed: Vec<(usize, u32, Bitmap)>,
    pub bytes: usize,
    pub cap: Option<usize>,
}

impl Pane {
    /// Page `page`'s height at `w` wide.
    pub(super) fn page_h(&self, page: usize, w: f32) -> f32 {
        let (pw, ph) = self.sizes.get(page.wrapping_sub(1)).copied().unwrap_or((1.0, 1.0));
        w * ph / pw.max(1.0)
    }

    /// Each page's top in the column at `w` wide (logical px), in 1-page
    /// or 2-page spread `(1, 2), (3, 4), ...` layout.
    pub(super) fn tops_layout(&self, w: f32, spread: bool) -> Vec<f32> {
        if !spread {
            let mut y = GAP;
            return (1..=self.sizes.len())
                .map(|p| {
                    let top = y;
                    y += self.page_h(p, w) + GAP;
                    top
                })
                .collect();
        }
        let n = self.sizes.len();
        let mut out = vec![0.0; n];
        let mut y = GAP;
        let mut p = 1;
        while p <= n {
            out[p - 1] = y;
            let mut rh = self.page_h(p, w);
            if p < n {
                out[p] = y;
                rh = rh.max(self.page_h(p + 1, w));
            }
            y += rh + GAP;
            p += 2;
        }
        out
    }

    /// Where the view goes to show page `page` (from 1) at its top: the
    /// first row's is the column's top, gap and all.
    pub(in crate::scene) fn target(tops: &[f32], page: usize) -> f32 {
        let first = tops.first().copied().unwrap_or(0.0);
        let top = tops.get(page.wrapping_sub(1)).copied().unwrap_or(0.0);
        if page <= 1 || (top - first).abs() < 0.5 { 0.0 } else { top }
    }

    /// The page at the top of the view: the first page of the last row whose
    /// target is at or above it.
    pub(in crate::scene) fn top_page(&self, tops: &[f32]) -> usize {
        let p = (1..=tops.len()).rev().find(|&p| Self::target(tops, p) <= self.scroll + 0.5).unwrap_or(1);
        if p > 1 && (Self::target(tops, p - 1) - Self::target(tops, p)).abs() < 0.5 { p - 1 } else { p }
    }

    /// Page `page`'s row share of the column at `w` wide: from its target
    /// to the next row's (the last row: its height and a gap).
    fn span(&self, tops: &[f32], page: usize, w: f32, spread: bool) -> f32 {
        let top = tops[page - 1];
        let next = tops.iter().copied().find(|&t| t > top + 0.5).unwrap_or_else(|| {
            let rh = if spread {
                let left = if page % 2 == 1 { page } else { page - 1 };
                let rh = self.page_h(left, w);
                if left < self.sizes.len() { rh.max(self.page_h(left + 1, w)) } else { rh }
            } else {
                self.page_h(page, w)
            };
            top + rh + GAP
        });
        (next - Self::target(tops, page)).max(1.0)
    }

    /// Where the view is, at pages `w` wide: the page at its top and how
    /// far down that row's share it is (0 to 1).
    pub(super) fn place_at(&self, w: f32, spread: bool) -> (usize, f32) {
        let tops = self.tops_layout(w, spread);
        let page = self.top_page(&tops);
        let into = self.scroll - Self::target(&tops, page);
        (page, (into / self.span(&tops, page, w, spread)).clamp(0.0, 1.0))
    }

    /// The scroll for `place_at`'s answer at pages `w` wide.
    pub(super) fn scroll_for(&self, w: f32, spread: bool, page: usize, frac: f32) -> f32 {
        let tops = self.tops_layout(w, spread);
        if tops.is_empty() {
            return 0.0;
        }
        let page = page.clamp(1, tops.len());
        Self::target(&tops, page) + frac * self.span(&tops, page, w, spread)
    }

    /// The most the view scrolls: the last row at its top.
    pub(in crate::scene) fn scroll_max(tops: &[f32]) -> f32 {
        Self::target(tops, tops.len())
    }

    /// The pages in view, first and last (from 1), for a view `h` tall.
    pub(super) fn in_view(&self, tops: &[f32], w: f32, h: f32) -> Option<(usize, usize)> {
        let (from, to) = (self.scroll, self.scroll + h);
        let seen: Vec<usize> = (1..=tops.len()).filter(|&p| tops[p - 1] < to && tops[p - 1] + self.page_h(p, w) > from).collect();
        Some((*seen.first()?, *seen.last()?))
    }

    /// The width page `page` is drawn at for a column `w` logical px wide
    /// at `scale`: its device pixels, no wider or taller than PDFium and
    /// the GPU draw (`most` the GPU's side).
    pub(super) fn device_w(&self, page: usize, w: f32, scale: f32, most: u32) -> u32 {
        let (pw, ph) = self.sizes.get(page.wrapping_sub(1)).copied().unwrap_or((1.0, 1.0));
        let tall = MOST_H.min(most) as f32;
        let by_h = (tall * pw / ph.max(1.0)).floor();
        ((w * scale).round().min(by_h).min(MOST_W.min(most) as f32)).max(16.0) as u32
    }
}

impl Cache {
    /// Landed pages onto the GPU; one at an old width doesn't replace one
    /// at the width wanted now (`want`: page to width).
    pub(super) fn upload(&mut self, gpu: &Gpu, want: &HashMap<usize, u32>) {
        for (page, width, bitmap) in std::mem::take(&mut self.landed) {
            if self.pages.get(&page).is_some_and(|k| want.get(&page) == Some(&k.width) && k.width != width) {
                continue;
            }
            let bytes = bitmap.data.len();
            let picture = gpu.picture(std::slice::from_ref(&bitmap));
            if let Some(old) = self.pages.insert(page, Kept { width, picture, bytes }) {
                self.bytes -= old.bytes;
            }
            self.bytes += bytes;
        }
    }

    /// The pages farthest from `view` (the first and last the column asks
    /// for: in view and one each side) go while the kept pixels are over
    /// the cap; never one of those. Returns the pages it dropped.
    pub(super) fn trim(&mut self, view: (usize, usize)) -> Vec<usize> {
        let cap = self.cap.unwrap_or(CAP_BYTES);
        let far = |p: usize| if p < view.0 { view.0 - p } else { p.saturating_sub(view.1) };
        let mut dropped = Vec::new();
        while self.bytes > cap {
            let Some(page) = self.pages.keys().copied().filter(|&p| far(p) > 0).max_by_key(|&p| (far(p), p)) else { break };
            if let Some(gone) = self.pages.remove(&page) {
                self.bytes -= gone.bytes;
                dropped.push(page);
            }
        }
        dropped
    }
}

impl Scene {
    /// Where the column draws: under the cover's 2 px progress strip while
    /// `Cover::Pdf` is open, else under the side pane's head line, shifted
    /// down by the docked find bar when open.
    pub(crate) fn pdf_column(&self) -> Option<Rect> {
        let r = self.pdf_rect()?;
        let head = if self.cover_has_pdf() { 2.0 } else { HEAD_H } + self.pdf_find_bar_height();
        Some(Rect::new(r.x, r.y + head, r.w, (r.h - head).max(0.0)))
    }

    /// The column's text width (the pages' at 100%) in a side-pane column.
    pub(super) fn pdf_page_w(col: Rect) -> f32 {
        (col.w - 2.0 * MARGIN).max(40.0)
    }

    /// One page's fit width at 100% in `col`, respecting cover single-page
    /// and 2-page spread caps. In 2-page spread, also caps by desk height so
    /// both pages fit whole vertically at 100% zoom.
    pub(in crate::scene) fn pdf_fit_w(&self, col: Rect, spread: bool) -> f32 {
        if !self.cover_has_pdf() {
            return Self::pdf_page_w(col);
        }
        if spread {
            let by_w = ((col.w - 2.0 * MARGIN - crate::scene::pdf_cover::SPREAD_GAP) / 2.0)
                .clamp(40.0, crate::scene::pdf_cover::SPREAD_MAX_W);
            let avail_h = (col.h - 2.0 * GAP).max(40.0);
            let max_ratio = self
                .pdf_pane
                .pane
                .as_ref()
                .and_then(|p| p.sizes.iter().map(|&(pw, ph)| ph / pw.max(1.0)).reduce(f32::max))
                .filter(|&r| r > 0.0)
                .unwrap_or(1.0);
            by_w.min((avail_h / max_ratio).max(40.0))
        } else {
            (col.w - 2.0 * MARGIN).clamp(40.0, crate::scene::pdf_cover::SINGLE_MAX_W)
        }
    }

    /// The column's tops and its view height now (None: no column, or
    /// the PDF hasn't opened yet).
    pub(in crate::scene) fn pdf_geometry(&self) -> Option<(Vec<f32>, f32)> {
        let col = self.pdf_column()?;
        let pane = self.pdf_pane.pane.as_ref().filter(|p| p.opened)?;
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        Some((pane.tops_layout(pane.pages_w(fit), spread), col.h))
    }

    /// The pages' width or spread mode changed (a resize, cover promote,
    /// `2` toggle, or zoom): the same page at the top, as far down it.
    pub(in crate::scene) fn pdf_fit_width(&mut self) {
        let Some(col) = self.pdf_column() else { return };
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| p.opened) else { return };
        let w = pane.pages_w(fit);
        pane.across = pane.across.clamp(0.0, pane.across_max_layout(col, fit, spread));
        if pane.at_w > 0.0 && ((pane.at_w - w).abs() > 0.25 || pane.at_spread != spread) {
            let (page, frac) = pane.place_at(pane.at_w, pane.at_spread);
            pane.scroll = pane.scroll_for(w, spread, page, frac);
        }
        pane.at_w = w;
        pane.at_spread = spread;
        let y = pane.scroll;
        self.pdf_scroll_to(y);
    }

    /// Scrolls the column to `y`, kept between its top and the last row.
    pub(in crate::scene) fn pdf_scroll_to(&mut self, y: f32) {
        let Some((tops, _)) = self.pdf_geometry() else { return };
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.scroll = y.clamp(0.0, Pane::scroll_max(&tops));
        }
    }
}
