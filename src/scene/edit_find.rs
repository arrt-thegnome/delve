//! In-note `Ctrl+F` find bar controls and drawing for `Scene` (`edit_pane.rs` sibling).

use super::text_input::{InputAction, InputHit, InputStyle};
use super::*;

/// Vertical space (logical px) reserved at the top of the writing frame while
/// the inline find bar is open: bar at `area.y + 18` (height 30) + 6 px gap.
pub(super) const FIND_BAR_SHIFT: f32 = 38.0;
const FIND_BAR_TOP: f32 = 18.0;
const FIND_BAR_H: f32 = 30.0;

impl Scene {
    /// True while the open note editor's inline `Ctrl+F` find bar is active.
    pub fn edit_find_open(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.is_find_open())
    }

    /// Logical-pixel vertical shift applied to `text_top()` and the text clip
    /// region while the inline find bar is open.
    pub(super) fn edit_find_offset(&self) -> f32 {
        if self.edit_find_open() { FIND_BAR_SHIFT } else { 0.0 }
    }

    /// The inline find bar's bounding rectangle inside the writing frame (logical px).
    pub(super) fn edit_find_bar_rect(&self) -> Option<Rect> {
        if !self.edit_find_open() {
            return None;
        }
        let area = self.text_area();
        let (body_x, width) = self.body_column();
        Some(Rect::new(body_x - 6.0, area.y + FIND_BAR_TOP, width + 12.0, FIND_BAR_H))
    }

    /// Opens (or keeps open) the in-note find bar, pre-filling any single-line
    /// selection from the editor, and scrolls the active match into view.
    pub fn edit_find_start(&mut self) {
        let Some(edit) = &mut self.edit else { return };
        let prefill = edit.selected().filter(|s| !s.contains('\n'));
        edit.find_open(&mut self.text, prefill.as_deref());
        let query = edit.find_query().to_string();
        self.edit_mouse.find_input.set_text(query);
        self.edit_follow();
    }

    /// Closes the in-note find bar without closing or saving the editor.
    pub fn edit_find_close(&mut self) {
        self.edit_mouse.find_hit = None;
        self.edit_mouse.find_input.mouse_up();
        if let Some(edit) = &mut self.edit {
            edit.find_close();
            self.scroll_notes(0.0);
        }
    }

    /// Sets the in-note find query directly and scrolls the active match into view.
    pub fn edit_find_set_query(&mut self, query: &str) {
        self.edit_mouse.find_input.set_text(query);
        let Some(edit) = &mut self.edit else { return };
        edit.find_set_query(&mut self.text, query);
        self.edit_follow();
    }

    /// Selects a char range inside the in-note find bar (for shot harness verification).
    pub fn edit_find_select_chars(&mut self, start: usize, end: usize) {
        self.edit_mouse.find_input.select_chars(start, end);
    }

    fn sync_edit_find_query(&mut self) {
        let query = self.edit_mouse.find_input.as_str().to_string();
        if let Some(edit) = &mut self.edit {
            edit.find_set_query(&mut self.text, &query);
        }
        self.edit_follow();
    }

    /// Inserts IME-committed text at the in-note find caret (never the note body).
    pub fn edit_find_ime(&mut self, text: &str) {
        if self.edit_mouse.find_input.insert_single_line(text) {
            self.sync_edit_find_query();
        }
    }

    /// Handles a key press while the in-note `Ctrl+F` find bar is open.
    pub fn edit_find_key(
        &mut self,
        key: &winit::keyboard::Key,
        text: Option<&str>,
        ctrl: bool,
        shift: bool,
        alt: bool,
        paste: &dyn Fn() -> Option<String>,
    ) {
        use winit::keyboard::{Key, NamedKey};
        match key {
            Key::Named(NamedKey::Escape) => self.edit_find_close(),
            Key::Named(NamedKey::Enter) if shift => {
                self.edit_find_prev();
            }
            Key::Named(NamedKey::Enter) => {
                self.edit_find_next();
            }
            // (Ctrl+Shift+F is the Files pane's: not find, and not typed.)
            Key::Character(c) if ctrl && !shift && c.eq_ignore_ascii_case("f") => self.edit_find_start(),
            Key::Character(c) if ctrl && shift && c.eq_ignore_ascii_case("f") => {}
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("s") => self.edit_save(),
            Key::Character(c) if ctrl && shift && c.eq_ignore_ascii_case("z") => {
                self.edit_redo();
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("z") => {
                self.edit_undo();
            }
            _ if alt => {}
            _ => match self.edit_mouse.find_input.key(key, text, ctrl, shift, paste) {
                InputAction::Changed => self.sync_edit_find_query(),
                InputAction::Copy(s) => self.copied = Some(s),
                InputAction::Cut(s) => {
                    self.copied = Some(s);
                    self.sync_edit_find_query();
                }
                InputAction::Moved | InputAction::Ignored => {}
            },
        }
    }

    pub(super) fn edit_find_mouse_down(&mut self, lx: f32, ly: f32) -> bool {
        if !self.edit_find_open() || self.pane_shows() != side_pane::PaneShows::Notes {
            return false;
        }
        let Some(hit) = self.edit_mouse.find_hit.filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) else {
            return false;
        };
        let (phys, s) = (self.px(hit.look), self.scale);
        hit.mouse_down(&mut self.edit_mouse.find_input, &mut self.text, phys, s, lx);
        true
    }

    pub(super) fn edit_find_mouse_drag(&mut self, lx: f32) -> bool {
        let Some(hit) = self.edit_mouse.find_hit.filter(|h| self.here(h.rect)) else { return false };
        let (phys, s) = (self.px(hit.look), self.scale);
        hit.drag(&mut self.edit_mouse.find_input, &mut self.text, phys, s, lx)
    }

    pub(super) fn edit_find_mouse_up(&mut self) -> bool {
        self.edit_mouse.find_input.mouse_up()
    }

    pub(super) fn edit_find_dragging(&self) -> bool {
        self.edit_mouse.find_input.is_dragging()
    }

    pub(super) fn edit_find_click(&mut self, lx: f32, ly: f32) -> bool {
        let Some(bar) = self.edit_find_bar_rect().filter(|r| self.here(*r) && r.contains(lx, ly)) else {
            return false;
        };
        if let Some(hit) = self.edit_mouse.find_hit.filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) {
            let (phys, s) = (self.px(hit.look), self.scale);
            hit.click(&mut self.edit_mouse.find_input, &mut self.text, phys, s, lx);
        } else {
            let (phys, s) = (self.px(LOOK_META), self.scale);
            self.edit_mouse.find_input.set_cursor_at_x(&mut self.text, phys, s, bar.x + 10.0, (bar.w - 26.0).max(24.0), lx);
        }
        true
    }

    /// Jumps to the next match (wrapping) and keeps it scrolled into view.
    pub fn edit_find_next(&mut self) -> bool {
        let Some(edit) = &mut self.edit else { return false };
        let moved = edit.find_next(&mut self.text);
        if moved {
            self.edit_follow();
        }
        moved
    }

    /// Jumps to the previous match (wrapping) and keeps it scrolled into view.
    pub fn edit_find_prev(&mut self) -> bool {
        let Some(edit) = &mut self.edit else { return false };
        let moved = edit.find_prev(&mut self.text);
        if moved {
            self.edit_follow();
        }
        moved
    }

    /// Draws the inline find bar strip inside `bar` (fitted cleanly at 560×480 and 160%).
    pub(super) fn edit_find_bar_quads(&mut self, gpu: &Gpu, bar: Rect) -> Vec<Quad> {
        let Some(edit) = &self.edit else { return Vec::new() };
        let query = edit.find_query().to_string();
        let (active, total) = edit.find_matches();
        let t = self.theme.clone();
        let mut quads = self.look().input(&self.ctx(), bar);

        // Right-aligned match counter ("N / M" or "No matches") when a query is present.
        let mut right_reserved = 10.0;
        if !query.is_empty() {
            let (badge_text, badge_color) = if total > 0 {
                (format!("{} / {}", active.unwrap_or(0) + 1, total), t.ink)
            } else {
                ("No matches".to_string(), t.alarm)
            };
            let max_badge = (bar.w * 0.42).max(48.0);
            let (badge, _) = self.fitted(gpu, &badge_text, LOOK_GROUP, max_badge);
            let bx = bar.right() - 10.0 - badge.w;
            self.put(&mut quads, &badge, bx, bar.y + (bar.h - badge.h) / 2.0, badge_color, 1.0);
            right_reserved = badge.w + 20.0;
        }

        let left_x = bar.x + 10.0;
        let avail = (bar.w - 10.0 - right_reserved - 6.0).max(24.0);
        let geom = InputHit {
            rect: bar,
            clip: Rect::new(left_x, bar.y + 2.0, (avail + 4.0).max(4.0), (bar.h - 4.0).max(4.0)),
            text_x: left_x,
            avail_w: avail,
            look: LOOK_META,
        };
        self.edit_mouse.find_hit = Some(geom);
        if query.is_empty() {
            // Caret at start + hint text sized to fit narrow panes cleanly.
            self.solid(&mut quads, Rect::new(left_x, bar.y + 6.0, 2.0, bar.h - 12.0), t.accent_bright, 1.0);
            let hint_x = left_x + 6.0;
            let hint_avail = (avail - 6.0).max(20.0);
            let full = self.text(gpu, "Find in note · Enter next · Esc close", LOOK_GROUP);
            let shown = if full.w <= hint_avail {
                full
            } else {
                let short = self.text(gpu, "Find in note · Esc close", LOOK_GROUP);
                if short.w <= hint_avail { short } else { self.fitted(gpu, "Find in note", LOOK_GROUP, hint_avail).0 }
            };
            self.put(&mut quads, &shown, hint_x, bar.y + (bar.h - shown.h) / 2.0, t.dim, 1.0);
        } else {
            if self.edit_mouse.find_input.as_str() != query {
                self.edit_mouse.find_input.set_text(query);
            }
            let (phys, s) = (self.px(LOOK_META), self.scale);
            self.edit_mouse.find_input.sync_scroll(&mut self.text, phys, s, avail);
            let snapshot = self.edit_mouse.find_input.clone();
            let style = InputStyle {
                look: LOOK_META,
                text_color: t.ink_bright,
                placeholder_color: t.dim,
                selection_color: t.text_selected,
                caret_color: t.accent_bright,
                caret_top: bar.y + 6.0,
                caret_h: bar.h - 12.0,
                text_y: None,
                placeholder_gap: 6.0,
                show_caret: true,
            };
            quads.extend(self.text_input_quads(gpu, &snapshot, &geom, "", style));
        }
        quads
    }
}
