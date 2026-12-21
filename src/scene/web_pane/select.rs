//! The web reader's text selection (10.10b-1c): a drag over the article's
//! cached pieces selects, a double-click takes a word, Ctrl+C copies, as
//! the debrief's body does (`pane_select.rs`). The selection lives on the
//! open reader (`Open::sel`), so it goes with a new answer or the reader.
//! A press on a link selects nothing: let go there (under the drag
//! threshold) and the click opens it; dragged on, it does nothing.

use std::time::Instant;

use super::super::text_select::{BlockSlice, DRAG_THRESHOLD};
use super::super::Scene;

impl Scene {
    /// A press in the reader (logical): on a link, held for the click; on
    /// the text, the selection starts (true: taken).
    pub(in crate::scene) fn web_text_mouse_down(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        if !self.web_rect().is_some_and(|r| r.contains(lx, ly)) {
            return false;
        }
        let on_link = self.web_link_at(lx, ly).is_some();
        let Some(open) = self.docs.web.open.as_mut() else { return false };
        if on_link {
            open.sel.select.clear();
            open.link_press = Some((lx, ly, false));
            return true;
        }
        open.link_press = None;
        let Some(cache) = open.cache.as_ref() else { return false };
        open.sel.down_pieces(&cache.pieces, lx, ly, now)
    }

    pub(in crate::scene) fn web_text_mouse_drag(&mut self, lx: f32, ly: f32) -> bool {
        let Some(open) = self.docs.web.open.as_mut() else { return false };
        if let Some((x, y, moved)) = open.link_press.as_mut() {
            *moved |= (lx - *x).hypot(ly - *y) >= DRAG_THRESHOLD;
            return false;
        }
        let Some(cache) = open.cache.as_ref() else { return false };
        open.sel.drag_pieces(&cache.pieces, lx, ly)
    }

    /// Let go: true when a drag (or a double-click) took the press, so no
    /// click follows; a press on a link not dragged clicks it.
    pub(in crate::scene) fn web_text_mouse_up(&mut self) -> bool {
        let Some(open) = self.docs.web.open.as_mut() else { return false };
        if let Some((_, _, moved)) = open.link_press.take() {
            return moved;
        }
        open.sel.select.mouse_up()
    }

    pub(in crate::scene) fn web_text_dragging(&self) -> bool {
        self.docs.web.open.as_ref().is_some_and(|o| o.link_press.is_some() || o.sel.select.is_pressed())
    }

    /// Clears the selection while the reader shows (true: there was one).
    pub(in crate::scene) fn web_clear_selection(&mut self) -> bool {
        if self.web_rect().is_none() {
            return false;
        }
        self.docs.web.open.as_mut().is_some_and(|o| {
            o.link_press = None;
            o.sel.select.clear()
        })
    }

    /// Ctrl+C: the selected words to the clipboard (false: none selected).
    pub(in crate::scene) fn web_copy_selection(&mut self) -> bool {
        if self.web_rect().is_none() {
            return false;
        }
        let text = self.docs.web.open.as_ref().and_then(|o| o.sel.select.selected_text(BlockSlice::Pieces(&o.cache.as_ref()?.pieces)));
        text.is_some_and(|t| self.copy_selected_string(t))
    }

    /// Shots: `pick` chooses the selection over the laid-out pieces.
    #[cfg(feature = "shot-harness")]
    pub(in crate::scene) fn web_shot_select_text(&mut self, pick: &dyn Fn(BlockSlice<'_>, &mut super::super::text_select::TextSelection) -> bool) -> bool {
        if self.web_rect().is_none() {
            return false;
        }
        self.docs.web.open.as_mut().is_some_and(|o| match o.cache.as_ref() {
            Some(cache) => pick(BlockSlice::Pieces(&cache.pieces), &mut o.sel.select),
            None => false,
        })
    }
}
