//! Side-pane text selection & copy routing (`Debrief` and `Chat`)
//! gated strictly on the currently visible pane rects so hidden selections
//! never intercept clicks or `Ctrl+C` when another pane is on top.

use std::collections::HashMap;
use std::time::Instant;

use super::text_select::{BlockSlice, LinkTarget};
use super::Scene;
use crate::plex::Rect;
use crate::text::{Look, TextEngine};

/// `text` as lines no wider than `max` (physical pixels), its own line
/// breaks kept, blank lines kept once. Each entry carries `hard_break`: true
/// on blank lines and the last visual line of a source paragraph, false on
/// soft-wrapped interior lines.
pub(super) fn wrap_all(
    engine: &mut TextEngine,
    cache: &mut HashMap<(String, u32), Vec<(String, bool)>>,
    text: &str,
    look: Look,
    max: f32,
) -> Vec<(String, bool)> {
    let key = (format!("{}|{text}", look.size), max as u32);
    if let Some(lines) = cache.get(&key) {
        return lines.clone();
    }
    let mut out: Vec<(String, bool)> = Vec::new();
    for para in text.lines() {
        if para.trim().is_empty() {
            if out.last().is_some_and(|(l, _)| !l.is_empty()) {
                out.push((String::new(), true));
            }
        } else {
            let wrapped = engine.wrap(para, look, max, 10_000);
            let last = wrapped.len().saturating_sub(1);
            for (i, line) in wrapped.into_iter().enumerate() {
                out.push((line, i == last));
            }
        }
    }
    if cache.len() > 400 {
        cache.clear();
    }
    cache.insert(key, out.clone());
    out
}

/// Clickable `[[Name]]` wiki links and `[text](http/https)` web URLs drawn in
/// the active prose pane last frame, plus any pending web URL and hover state,
/// and the notes' scrollbar thumb while it's held (`scene/scrollbar.rs`).
#[derive(Default)]
pub(super) struct NoteLinks {
    pub(super) hits: Vec<(Rect, LinkTarget)>,
    pub(super) open_url: Option<String>,
    /// A file a chip's click queued for its system app (`file_chips.rs`).
    pub(super) open_file: Option<std::path::PathBuf>,
    pub(super) hovered_url: Option<String>,
    /// The thumb, held: where on it (logical px from its top).
    pub(super) bar_grab: Option<f32>,
    /// Measured height (logical px) of the quiet Home utility strip (`home_strip.rs`).
    pub(super) home_strip_h: f32,
}

impl NoteLinks {
    pub(super) fn clear(&mut self) {
        self.hits.clear();
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }
}

impl Scene {
    /// Zeroes stale selection clip rects for any side-pane text surface that is
    /// not currently visible (called at the start of `side_pane_quads`).
    pub(super) fn clear_hidden_selection_clips(&mut self) {
        let body_visible = self.active_debrief_body_rect().is_some();
        if let Some(pane) = self.debrief.as_mut().filter(|_| !body_visible) {
            pane.body_sel.clip = Rect::default();
        }
        if self.chat_pane_rect().is_none() {
            if let Some(pane) = self.chat.as_mut() {
                pane.transcript_sel.clip = Rect::default();
            }
        }
    }

    /// Active rect for the debrief stop body (the reading frame, or its part
    /// of it beside the chat).
    fn active_debrief_body_rect(&self) -> Option<Rect> {
        if self.studio_is_expanded() || self.cover_open() {
            return None;
        }
        self.debrief_pane_rect()
    }

    pub(super) fn debrief_text_mouse_down(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        let body_hit = self.active_debrief_body_rect().is_some_and(|r| r.contains(lx, ly));
        let Some(pane) = self.debrief.as_mut() else {
            return false;
        };
        if body_hit && pane.drawn.as_ref().is_some_and(|(_, p, _)| pane.body_sel.down_pieces(p, lx, ly, now)) {
            pane.chat_keys = false;
            return true;
        }
        false
    }

    pub(super) fn debrief_text_mouse_drag(&mut self, lx: f32, ly: f32) -> bool {
        let Some(pane) = self.debrief.as_mut() else {
            return false;
        };
        if pane.body_sel.select.is_pressed() {
            return pane.drawn.as_ref().is_some_and(|(_, p, _)| pane.body_sel.drag_pieces(p, lx, ly));
        }
        false
    }

    pub(super) fn debrief_text_mouse_up(&mut self) -> bool {
        self.debrief
            .as_mut()
            .is_some_and(|p| p.body_sel.select.mouse_up())
    }

    pub(super) fn debrief_text_dragging(&self) -> bool {
        self.debrief
            .as_ref()
            .is_some_and(|p| p.body_sel.select.is_pressed())
    }

    pub(super) fn debrief_clear_selection(&mut self) -> bool {
        let body_visible = self.active_debrief_body_rect().is_some();
        body_visible && self.debrief.as_mut().is_some_and(|p| p.body_sel.select.clear())
    }

    pub(super) fn debrief_copy_selection(&mut self) -> bool {
        if self.active_debrief_body_rect().is_none() {
            return false;
        }
        let text = self.debrief.as_ref().and_then(|p| p.drawn.as_ref().and_then(|(_, ps, _)| p.body_sel.select.selected_text(BlockSlice::Pieces(ps))));
        text.is_some_and(|t| self.copy_selected_string(t))
    }

    #[cfg(feature = "shot-harness")]
    pub(super) fn debrief_shot_select_text(
        &mut self,
        pick: &dyn Fn(BlockSlice<'_>, &mut super::text_select::TextSelection) -> bool,
    ) -> bool {
        if self.active_debrief_body_rect().is_none() {
            return false;
        }
        self.debrief
            .as_mut()
            .is_some_and(|pane| pane.drawn.as_ref().is_some_and(|(_, p, _)| pick(BlockSlice::Pieces(p), &mut pane.body_sel.select)))
    }

    pub(super) fn chat_text_mouse_down(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        let in_chat = self.chat_pane_rect().is_some_and(|r| r.contains(lx, ly));
        if !in_chat {
            return false;
        }
        let hit = self.chat.as_mut().is_some_and(|p| {
            let down = p.transcript_sel
                .select
                .mouse_down(BlockSlice::Blocks(&p.transcript_blocks), p.transcript_sel.origin, p.transcript_sel.clip, lx, ly, now);
            if down {
                p.input.clear_selection();
            }
            down
        });
        if hit {
            self.debrief_chat_keys(true);
        }
        hit
    }

    pub(super) fn chat_text_mouse_drag(&mut self, lx: f32, ly: f32) -> bool {
        self.chat.as_mut().is_some_and(|p| {
            p.transcript_sel
                .select
                .mouse_drag(BlockSlice::Blocks(&p.transcript_blocks), p.transcript_sel.origin, lx, ly)
        })
    }

    pub(super) fn chat_text_mouse_up(&mut self) -> bool {
        self.chat.as_mut().is_some_and(|p| p.transcript_sel.select.mouse_up())
    }

    pub(super) fn chat_text_dragging(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| p.transcript_sel.select.is_pressed())
    }

    pub(super) fn chat_clear_selection(&mut self) -> bool {
        if self.chat_pane_rect().is_none() {
            return false;
        }
        self.chat.as_mut().is_some_and(|p| p.transcript_sel.select.clear())
    }

    pub(super) fn chat_copy_selection(&mut self) -> bool {
        if self.chat_pane_rect().is_none() {
            return false;
        }
        let text = self
            .chat
            .as_ref()
            .and_then(|p| p.transcript_sel.select.selected_text(BlockSlice::Blocks(&p.transcript_blocks)));
        text.is_some_and(|t| self.copy_selected_string(t))
    }

    #[cfg(feature = "shot-harness")]
    pub(super) fn chat_shot_select_text(
        &mut self,
        pick: &dyn Fn(BlockSlice<'_>, &mut super::text_select::TextSelection) -> bool,
    ) -> bool {
        if self.chat_pane_rect().is_none() {
            return false;
        }
        self.chat
            .as_mut()
            .is_some_and(|p| pick(BlockSlice::Blocks(&p.transcript_blocks), &mut p.transcript_sel.select))
    }
}
