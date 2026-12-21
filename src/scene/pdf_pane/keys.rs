//! The reader's keys (`[` `]`, ↑ ↓, Page Up/Down, Space, Home End, Esc;
//! since 10.2c-3 `g`, `-` `=` `+` `0`, and ← → across over 100%),
//! the wheel, holding its renders for shots and tests, and what tests
//! read of it. H (10.2e-2b-1) is `marks.rs`'s.

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::Scene;
use super::column::LINE;
use super::zoom::Zoom;
use super::Pane;

impl Scene {
    /// The wheel or ↑ ↓ over the column: down is > 0.
    pub(in crate::scene) fn pdf_scroll(&mut self, by: f32) {
        self.pdf_fit_width();
        let y = self.pdf_pane.pane.as_ref().map_or(0.0, |p| p.scroll) + by;
        self.pdf_scroll_to(y);
    }

    /// `[` (back) or `]`: the previous or next row's top (2 pages in spread,
    /// 1 page in 1-page). On the first or last row it stays, saying nothing.
    fn pdf_page_step(&mut self, forward: bool) {
        let Some((tops, _)) = self.pdf_geometry() else { return };
        let spread = self.pdf_spread_active();
        let step = if spread { 2 } else { 1 };
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return };
        let page = pane.top_page(&tops);
        let to = match forward {
            true if page + step <= tops.len() => page + step,
            // Partway down a row, `[` goes to its own top first.
            false if pane.scroll > Pane::target(&tops, page) + 0.5 => page,
            false if page > 1 => page.saturating_sub(step).max(1),
            true | false => return,
        };
        self.pdf_scroll_to(Pane::target(&tops, to));
    }

    /// Navigation, zoom, go-to, and highlight keys shared by the side-pane
    /// reader and `Cover::Pdf`.
    pub(in crate::scene) fn pdf_nav_key(&mut self, key: &Key, shift: bool, tops: &[f32], view_h: f32) {
        let vis_h = self.pdf_column().map_or(view_h, |c| self.pdf_pages_clip(c).h);
        let page_step = (vis_h - LINE).max(LINE);
        match key {
            Key::Named(NamedKey::ArrowDown) => self.pdf_scroll(LINE),
            Key::Named(NamedKey::ArrowUp) => self.pdf_scroll(-LINE),
            Key::Named(NamedKey::PageDown) => self.pdf_scroll(page_step),
            Key::Named(NamedKey::PageUp) => self.pdf_scroll(-page_step),
            k if crate::scene::caps::is_space(k) => self.pdf_scroll(if shift { -page_step } else { page_step }),
            Key::Named(NamedKey::Home) => self.pdf_scroll_to(0.0),
            Key::Named(NamedKey::End) => self.pdf_scroll_to(Pane::scroll_max(tops)),
            Key::Named(NamedKey::ArrowRight) => self.pdf_across_key(true),
            Key::Named(NamedKey::ArrowLeft) => self.pdf_across_key(false),
            Key::Character(c) if c.as_str() == "]" => self.pdf_page_step(true),
            Key::Character(c) if c.as_str() == "[" => self.pdf_page_step(false),
            Key::Character(c) if c.eq_ignore_ascii_case("g") => self.pdf_goto_open(),
            Key::Character(c) if matches!(c.as_str(), "=" | "+") => self.pdf_zoom_key(Zoom::In),
            Key::Character(c) if c.as_str() == "-" => self.pdf_zoom_key(Zoom::Out),
            Key::Character(c) if c.as_str() == "0" => self.pdf_zoom_key(Zoom::Fit),
            // The selection kept as a highlight (`marks.rs`).
            #[cfg(feature = "pdf")]
            Key::Character(c) if c.eq_ignore_ascii_case("h") => self.pdf_highlight(),
            // Selected highlight actions (`mark_pick.rs`, `mark_extract.rs`):
            // Del removes, N notes, E extracts/opens claim.
            Key::Named(NamedKey::Delete) => self.pdf_remove_picked(),
            Key::Character(c) if c.eq_ignore_ascii_case("n") => self.pdf_note_open(),
            Key::Character(c) if c.eq_ignore_ascii_case("e") => self.pdf_extract_open(),
            // Any other key does nothing and says nothing.
            _ => {}
        }
    }

    /// A key while the reader has the keys: all but Ctrl and Alt keys,
    /// which go on (true: it took this one). G's box, while it's open,
    /// has them first (`goto.rs`).
    pub(in crate::scene) fn pdf_key(&mut self, press: &PanePress) -> bool {
        if !self.pdf_has_keys() {
            return false;
        }
        if press.ctrl && !press.shift && !press.alt && matches!(press.key, Key::Character(c) if c.eq_ignore_ascii_case("f")) {
            self.pdf_find_open();
            return true;
        }
        if let Some(taken) = self.pdf_box_key(press) {
            return taken;
        }
        if press.ctrl || press.alt {
            return false;
        }
        self.pdf_fit_width();
        let Some((tops, view_h)) = self.pdf_geometry() else { return true };
        match press.key {
            // Text selection, then picked highlight, then the reader.
            Key::Named(NamedKey::Escape) if self.pdf_escape_inner() => {}
            Key::Named(NamedKey::Escape) => self.pdf_close(press.now),
            Key::Character(c) if c.eq_ignore_ascii_case("v") => self.toggle_pdf_cover(press.now),
            key => self.pdf_nav_key(key, press.shift, &tops, view_h),
        }
        true
    }

    /// Shots and tests: renders wait (`true`) until let go (`false`).
    pub fn pdf_hold(&mut self, on: bool) {
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.held = on;
            if !on {
                pane.worker.ask(pane.asked.clone());
                pane.worker.ask_thumbs(pane.thumbs_asked.clone());
            }
        }
    }

    /// The pages the column asks for now (`draw.rs`): sent to the worker
    /// when the list changed, unless held.
    pub(super) fn pdf_ask(&mut self, want: Vec<(usize, u32)>) {
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| !p.stopped) else { return };
        if want != pane.asked {
            pane.asked = want;
            if !pane.held {
                pane.worker.ask(pane.asked.clone());
            }
        }
    }

    /// The thumbnails the left rail asks for now (`rail_draw.rs`): low-priority
    /// render-only queue, separate from main pages.
    pub(in crate::scene) fn pdf_ask_thumbs(&mut self, want: Vec<(usize, u32)>, near: (usize, usize), widths: std::collections::HashMap<usize, u32>) {
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| !p.stopped) else { return };
        pane.thumbs_near = near;
        pane.thumbs_widths = widths;
        if want != pane.thumbs_asked {
            pane.thumbs_asked = want;
            if !pane.held {
                pane.worker.ask_thumbs(pane.thumbs_asked.clone());
            }
        }
    }

    /// Clears pending thumbnail requests (when leaving `Pages` tab or hiding rail)
    /// while keeping already-rendered thumbnails cached in `Pane::thumbs`.
    pub(in crate::scene) fn pdf_clear_thumb_asks(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| !p.stopped) else { return };
        if !pane.thumbs_asked.is_empty() {
            pane.thumbs_asked.clear();
            if !pane.held {
                pane.worker.ask_thumbs(Vec::new());
            }
        }
    }

    /// Tests: logical pixels scrolled down the column.
    #[cfg(test)]
    pub fn pdf_scroll_y(&self) -> f32 {
        self.pdf_pane.pane.as_ref().map_or(0.0, |p| p.scroll)
    }

    /// Tests: where the view goes for page `page` at its top.
    #[cfg(test)]
    pub fn pdf_page_top(&self, page: usize) -> Option<f32> {
        let (tops, _) = self.pdf_geometry()?;
        (page >= 1 && page <= tops.len()).then(|| Pane::target(&tops, page))
    }

    /// Tests: the page at the top of the view.
    #[cfg(test)]
    pub fn pdf_top_page(&self) -> usize {
        let Some((tops, _)) = self.pdf_geometry() else { return 0 };
        self.pdf_pane.pane.as_ref().map_or(0, |p| p.top_page(&tops))
    }

    /// Tests: the column's height on screen.
    #[cfg(test)]
    pub fn pdf_view_h(&self) -> f32 {
        self.pdf_geometry().map_or(0.0, |(_, h)| h)
    }

    /// Tests: the pages whose pixels are kept, and at what width.
    #[cfg(test)]
    pub fn pdf_kept(&self) -> Vec<(usize, u32)> {
        let mut kept: Vec<(usize, u32)> = self.pdf_pane.pane.as_ref().map(|p| p.cache.pages.iter().map(|(k, v)| (*k, v.width)).collect()).unwrap_or_default();
        kept.sort();
        kept
    }

    /// Tests: the kept pixels' cap, in bytes.
    #[cfg(test)]
    pub fn pdf_set_cap(&mut self, bytes: usize) {
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.cache.cap = Some(bytes);
        }
    }

    /// Tests: page `page` came back from the worker as failing.
    #[cfg(test)]
    pub fn pdf_fail_page(&mut self, page: usize, width: u32) {
        self.pdf_take(super::worker::Done::Page { page, width, out: Err("PDFium couldn't draw it".into()) });
    }

    /// Tests: the worker's thread is gone after the PDF opened.
    #[cfg(test)]
    pub fn pdf_stop_worker(&mut self) {
        self.pdf_worker_gone();
    }

    /// Tests: what's asked of the worker and not landed yet.
    #[cfg(test)]
    pub fn pdf_asked(&self) -> Vec<(usize, u32)> {
        self.pdf_pane.pane.as_ref().map(|p| p.asked.clone()).unwrap_or_default()
    }

    /// Tests: the pages whose thumbnail pixels are kept, and at what width.
    #[cfg(test)]
    pub fn pdf_thumbs_kept(&self) -> Vec<(usize, u32)> {
        let mut kept: Vec<(usize, u32)> = self.pdf_pane.pane.as_ref().map(|p| p.thumbs.pages.iter().map(|(k, v)| (*k, v.width)).collect()).unwrap_or_default();
        kept.sort();
        kept
    }

    /// Tests: sorted page numbers whose characters are currently loaded in `Pane::chars`.
    #[cfg(test)]
    pub fn pdf_chars_pages(&self) -> Vec<usize> {
        let mut pages: Vec<usize> = self.pdf_pane.pane.as_ref().map(|p| p.chars.keys().copied().collect()).unwrap_or_default();
        pages.sort_unstable();
        pages
    }
}
