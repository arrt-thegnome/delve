//! Zoom (`-` `=` `0`, 10.2c-3): the pages at a step of the column's text
//! width (100 is the fit width), centred under 100, wider than the column
//! over it and scrolled across (`←` `→`, Shift+wheel, a sideways wheel). A
//! zoom keeps the page at the top and how far down it (`pdf_fit_width`
//! sees the new width) and the point at the view's middle across.

use super::super::Scene;
use super::column::{LINE, MARGIN};
use super::Pane;
use crate::plex::Rect;

/// The zoom's steps, per cent of the column's text width.
pub(super) const ZOOMS: [u32; 8] = [50, 67, 80, 100, 125, 150, 200, 300];

/// A zoom key's way.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Zoom {
    In,
    Out,
    Fit,
}

impl Pane {
    /// The pages' width at this zoom, for a column whose text is `fit` wide.
    pub(super) fn pages_w(&self, fit: f32) -> f32 {
        fit * self.zoom as f32 / 100.0
    }

    /// Total width of one row at this zoom (`2*w + SPREAD_GAP` in spread).
    pub(super) fn row_w(&self, fit: f32, spread: bool) -> f32 {
        let w = self.pages_w(fit);
        if spread && self.sizes.len() >= 2 { 2.0 * w + crate::scene::pdf_cover::SPREAD_GAP } else { w }
    }

    /// The most the pages scroll across in `col` (0 when the row fits).
    pub(super) fn across_max_layout(&self, col: Rect, fit: f32, spread: bool) -> f32 {
        let avail = (col.w - 2.0 * MARGIN).max(40.0);
        (self.row_w(fit, spread) - avail).max(0.0)
    }

    /// Where a row's left edge is in `col`: centred when it fits, else the
    /// margin less how far across.
    pub(super) fn row_x(&self, col: Rect, fit: f32, spread: bool) -> f32 {
        let avail = (col.w - 2.0 * MARGIN).max(40.0);
        let rw = self.row_w(fit, spread);
        if rw <= avail { col.x + (col.w - rw) / 2.0 } else { col.x + MARGIN - self.across.clamp(0.0, rw - avail) }
    }

    /// Where `page` (1-indexed)'s left edge is in `col`: single column, or
    /// left/right slot in a 2-page spread (an odd last page sits centred).
    pub(super) fn page_x(&self, col: Rect, fit: f32, spread: bool, page: usize) -> f32 {
        let rx = self.row_x(col, fit, spread);
        if !spread {
            return rx;
        }
        let w = self.pages_w(fit);
        if page % 2 == 1 && page == self.sizes.len() {
            rx + (self.row_w(fit, spread) - w) / 2.0
        } else if page % 2 == 1 {
            rx
        } else {
            rx + w + crate::scene::pdf_cover::SPREAD_GAP
        }
    }
}

impl Scene {
    /// `=` (`+`), `-` or `0`: the next step, or the fit width. At the ends
    /// it stays and says nothing.
    pub(super) fn pdf_zoom_key(&mut self, way: Zoom) {
        let Some(now) = self.pdf_pane.pane.as_ref().map(|p| p.zoom) else { return };
        let to = match way {
            Zoom::In => ZOOMS.iter().copied().find(|z| *z > now),
            Zoom::Out => ZOOMS.iter().rev().copied().find(|z| *z < now),
            Zoom::Fit => (now != 100).then_some(100),
        };
        if let Some(zoom) = to {
            self.pdf_set_zoom(zoom);
            self.say(format!("Zoom {zoom}%"), false);
        }
    }

    /// The pages at `zoom` per cent: the same page at the top as far down
    /// it, and the same point of the page at the view's middle across.
    pub(super) fn pdf_set_zoom(&mut self, zoom: u32) {
        self.pdf_fit_width();
        let Some(col) = self.pdf_column() else { return };
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| p.opened) else { return };
        let old_rw = pane.row_w(fit, spread).max(1.0);
        let mid = (col.x + col.w / 2.0 - pane.row_x(col, fit, spread)) / old_rw;
        pane.zoom = zoom;
        let rw = pane.row_w(fit, spread);
        pane.across = (MARGIN + mid * rw - col.w / 2.0).clamp(0.0, pane.across_max_layout(col, fit, spread));
        self.pdf_fit_width();
    }

    /// `←` `→` or the wheel across: `by` logical px, kept on the page.
    pub(crate) fn pdf_across_by(&mut self, by: f32) {
        let Some(col) = self.pdf_column() else { return };
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        let most = pane.across_max_layout(col, fit, spread);
        pane.across = (pane.across.clamp(0.0, most) + by).clamp(0.0, most);
    }

    /// `←` (back) or `→`: across a line, over 100 only (at 100 or under
    /// they do nothing and say nothing).
    pub(super) fn pdf_across_key(&mut self, forward: bool) {
        if self.pdf_pane.pane.as_ref().is_some_and(|p| p.zoom > 100) {
            self.pdf_across_by(if forward { LINE } else { -LINE });
        }
    }

    /// Shift+wheel or a sideways wheel at `x`, `y` (physical, as
    /// `scroll_at`): over the reader at a zoom over 100 it scrolls across
    /// (true); else it passes on (the wheel then scrolls as it did).
    pub fn scroll_across_at(&mut self, x: f32, y: f32, lines: f32) -> bool {
        let (x, y) = (x / self.scale, y / self.scale);
        let over = self.pdf_has_keys() && self.pdf_rect().is_some_and(|r| r.contains(x, y));
        if !over || !self.pdf_pane.pane.as_ref().is_some_and(|p| p.zoom > 100) {
            return false;
        }
        self.pdf_across_by(lines * LINE);
        true
    }

    /// Tests: the zoom, per cent.
    #[cfg(test)]
    pub fn pdf_zoom(&self) -> u32 {
        self.pdf_pane.pane.as_ref().map_or(0, |p| p.zoom)
    }

    /// Tests: logical px scrolled across.
    #[cfg(test)]
    pub fn pdf_across(&self) -> f32 {
        self.pdf_pane.pane.as_ref().map_or(0.0, |p| p.across)
    }

    /// Tests: the most it scrolls across now.
    #[cfg(test)]
    pub fn pdf_across_max(&self) -> f32 {
        let (Some(col), Some(pane)) = (self.pdf_column(), self.pdf_pane.pane.as_ref()) else { return 0.0 };
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        pane.across_max_layout(col, fit, spread)
    }
}
