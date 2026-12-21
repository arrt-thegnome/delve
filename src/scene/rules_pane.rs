//! `SidePane::Rules` (step 10.8b-2): displays `<dir>/README.md` (Truth rules)
//! inside the side panel's notes place, or as a floating box over the map in
//! narrow windows (`layout.side.is_none()`). Read-only with keyboard/wheel
//! scrolling, `O` / `Ctrl+Alt+O` open-in-editor, clickable `[[link]]` and URL
//! targets, and `Ctrl+E` yield to writing.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::side_pane::PanePress;
use super::text_select::LinkTarget;
use super::{NotePiece, Scene};
use crate::plex::Rect;

mod draw;
#[cfg(test)]
pub(crate) use draw::{active_back_ink, blended_contrast};

/// Arrow-key scroll step (logical px).
const LINE_STEP: f32 = 48.0;
/// Page Up/Down / Space scroll step (logical px).
const PAGE_STEP: f32 = 240.0;

/// One interactive action pill in the Truth rules pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RulesHit {
    Back,
    Open,
}

/// Cached Markdown layout for `README.md`.
pub(super) struct RulesCache {
    pub(super) width_px: u32,
    pub(super) pieces: Vec<NotePiece>,
    pub(super) height: f32,
    pub(super) missing: bool,
}

/// Open state for the Truth rules (`README.md`) side pane.
#[derive(Default)]
pub struct Pane {
    /// Logical pixels scrolled down, and the maximum scroll offset.
    pub scroll: f32,
    pub scroll_max: f32,
    /// When true (e.g. `--rules end`), jump to `scroll_max` on next layout.
    pub(super) scroll_to_end: bool,
    /// As last drawn (logical px): Back and Open-in-editor button rects.
    pub(super) back_rect: Option<Rect>,
    pub(super) open_rect: Option<Rect>,
    /// Currently hovered action pill (`rules_point` / `rules_point_away`).
    pub(super) hovered: Option<RulesHit>,
    /// As last drawn (logical px): clickable Markdown links inside `README.md`.
    pub(super) links: Vec<(Rect, LinkTarget)>,
    /// Cached `README.md` pieces for the current width (invalidated on reload/restyle).
    pub(super) cache: Option<RulesCache>,
}

impl Scene {
    pub fn rules_open(&self) -> bool {
        self.docs.rules.is_some()
    }

    /// Toggles the Truth rules (`README.md`) pane. Returns false if blocked.
    pub fn toggle_rules(&mut self) -> bool {
        if self.docs.rules.is_some() {
            self.close_rules();
            return true;
        }
        self.open_rules()
    }

    /// Opens the Truth rules (`README.md`) pane in the notes' place (or as a
    /// floating box when `layout.side.is_none()`), following `files_pane.rs`.
    pub fn open_rules(&mut self) -> bool {
        if self.modal_refuses_panes() {
            return false;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then open Truth rules".into(), true);
            return false;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then open Truth rules".into(), true);
            return false;
        }
        if !self.end_edit() {
            return false;
        }
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_properties_under_pane();
        self.close_debrief();
        self.close_settings();
        self.close_studio();
        self.close_health();
        self.close_files();
        self.close_guide();
        self.close_web();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.player_gives_way();
        self.clear_text_selection();
        self.keys_to_map();
        self.docs.rules = Some(Pane::default());
        self.ripples.clear();
        self.relayout();
        self.say("Showing Truth rules (README.md) · Esc closes".into(), false);
        true
    }

    /// Closes the Truth rules pane and restores the notes area.
    pub fn close_rules(&mut self) {
        if self.docs.rules.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// Where the Truth rules pane draws now: `layout.notes` in a wide window,
    /// or `health_box_rect()` in a narrow window (`layout.side.is_none()`).
    pub(super) fn rules_rect(&self) -> Option<Rect> {
        self.docs.rules.as_ref()?;
        if self.layout.side.is_some() {
            return (self.pane_shows() == super::side_pane::PaneShows::Rules).then_some(self.layout.notes);
        }
        Some(self.health_box_rect())
    }

    /// Drops cached Markdown pieces so theme/size changes or on-disk `README.md`
    /// edits redraw fresh.
    pub(super) fn rules_drop_cache(&mut self) {
        if let Some(pane) = self.docs.rules.as_mut() {
            pane.cache = None;
        }
    }

    /// Opens `<dir>/README.md` in the external editor, or says if absent.
    pub fn rules_open_in_editor(&mut self) {
        let path = self.dir.join("README.md");
        if !path.is_file() {
            self.say("No README.md in this library yet".into(), false);
            return;
        }
        self.note_links.open_file = Some(path);
        self.say("Opened README.md in your editor".into(), false);
    }

    /// Scrolls the Truth rules body by `by` logical pixels (> 0 is down).
    pub fn rules_scroll(&mut self, by: f32) {
        if let Some(pane) = self.docs.rules.as_mut() {
            pane.scroll_to_end = false;
            pane.scroll = (pane.scroll + by).clamp(0.0, pane.scroll_max);
        }
    }

    /// Keyboard input at `KeyAt::UnderBoxes` while Truth rules is open.
    /// Returns true if consumed; passes unhandled `Ctrl`/`Alt` chords through.
    pub(super) fn rules_key(&mut self, press: &PanePress) -> bool {
        let (key, ctrl, shift, alt) = (press.key, press.ctrl, press.shift, press.alt);
        let plain = !ctrl && !alt;
        match key {
            Key::Named(NamedKey::Escape) => {
                self.close_rules();
                true
            }
            Key::Named(NamedKey::ArrowUp) if plain => {
                self.rules_scroll(-LINE_STEP);
                true
            }
            Key::Named(NamedKey::ArrowDown) if plain => {
                self.rules_scroll(LINE_STEP);
                true
            }
            Key::Named(NamedKey::PageUp) if plain => {
                self.rules_scroll(-PAGE_STEP);
                true
            }
            Key::Named(NamedKey::PageDown) if plain => {
                self.rules_scroll(PAGE_STEP);
                true
            }
            k if super::caps::is_space(k) && plain => {
                self.rules_scroll(if shift { -PAGE_STEP } else { PAGE_STEP });
                true
            }
            Key::Named(NamedKey::Home) if plain => {
                if let Some(pane) = self.docs.rules.as_mut() {
                    pane.scroll_to_end = false;
                    pane.scroll = 0.0;
                }
                true
            }
            Key::Named(NamedKey::End) if plain => {
                if let Some(pane) = self.docs.rules.as_mut() {
                    pane.scroll_to_end = false;
                    pane.scroll = pane.scroll_max;
                }
                true
            }
            Key::Character(c) if plain && !shift && c.eq_ignore_ascii_case("o") => {
                self.rules_open_in_editor();
                true
            }
            Key::Character(c) if ctrl && alt && !shift && c.eq_ignore_ascii_case("o") => {
                self.rules_open_in_editor();
                true
            }
            Key::Character(c) if ctrl && !shift && !alt && c.eq_ignore_ascii_case("e") => {
                self.close_rules();
                self.start_edit();
                true
            }
            // Consume unhandled plain keys so map hotkeys (L, T, B, N, Backspace)
            // never fire while reading Truth rules, while letting Ctrl/Alt chords pass.
            _ if plain => true,
            _ => false,
        }
    }

    /// True when narrow floating Truth rules' dimmed modal scrim covers `(x, y)`
    /// in the main window (above `panel.y`, leaving bottom-bar caps live).
    pub(in crate::scene) fn rules_scrim_covers(&self, _x: f32, y: f32) -> bool {
        self.docs.rules.is_some() && self.layout.side.is_none() && !self.drawing_page() && y < self.layout.panel.y
    }

    /// Mouse click (logical px) while Truth rules is open.
    pub(super) fn rules_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let Some(rect) = self.rules_rect() else { return false };
        if !rect.contains(x, y) {
            if self.rules_scrim_covers(x, y) {
                self.close_rules();
                return true;
            }
            return false;
        }
        let (back, open, link) = match self.docs.rules.as_ref() {
            Some(p) => (
                p.back_rect.is_some_and(|r| r.contains(x, y)),
                p.open_rect.is_some_and(|r| r.contains(x, y)),
                p.links.iter().find(|(r, _)| r.contains(x, y)).map(|(_, t)| t.clone()),
            ),
            None => return false,
        };
        if back {
            self.close_rules();
            return true;
        }
        if open {
            self.rules_open_in_editor();
            return true;
        }
        if let Some(target) = link {
            match target {
                LinkTarget::DebriefFix { .. } => return false,
                LinkTarget::Page(id) => {
                    if self.layout.side.is_none() {
                        self.close_rules();
                    }
                    if id != self.focus {
                        self.go(&id, now, true);
                    }
                }
                LinkTarget::Url(url) => {
                    self.queue_open_url(&url);
                }
                LinkTarget::File(name) => {
                    self.open_chip(&name);
                }
                LinkTarget::PdfCite(cite) => {
                    self.open_pdf_at(&cite);
                }
                // (README.md has no source lines.)
                LinkTarget::SourceLink(link) => {
                    self.open_source_link(&link);
                }
            }
            return true;
        }
        self.layout.side.is_none()
    }

    /// Updates hovered Truth rules action pill on pointer movement (logical px).
    /// Returns true only when hover state changes so `point_at` repaints cleanly.
    pub(super) fn rules_point(&mut self, x: f32, y: f32) -> bool {
        if self.docs.rules.is_none() {
            return false;
        }
        let blocked = self.over_menu(x, y) || self.over_status_popover(x, y);
        let next = if blocked {
            None
        } else {
            self.docs.rules.as_ref().and_then(|p| {
                if p.back_rect.is_some_and(|r| r.contains(x, y)) {
                    Some(RulesHit::Back)
                } else if p.open_rect.is_some_and(|r| r.contains(x, y)) {
                    Some(RulesHit::Open)
                } else {
                    None
                }
            })
        };
        let Some(pane) = self.docs.rules.as_mut() else { return false };
        if pane.hovered == next {
            return false;
        }
        pane.hovered = next;
        true
    }

    /// Clears hovered Truth rules pill when the pointer leaves the window.
    pub(super) fn rules_point_away(&mut self) -> bool {
        self.docs.rules.as_mut().and_then(|p| p.hovered.take()).is_some()
    }

    /// Pointer cursor over Truth rules: hand over buttons and Markdown links;
    /// suppresses map hover over the narrow floating box and its dimmed veil
    /// above `panel.y` while leaving bottom-bar caps live.
    pub(super) fn rules_pointing(&self, x: f32, y: f32) -> Option<bool> {
        let pane = self.docs.rules.as_ref()?;
        if pane.back_rect.is_some_and(|r| r.contains(x, y))
            || pane.open_rect.is_some_and(|r| r.contains(x, y))
            || pane.links.iter().any(|(r, _)| r.contains(x, y))
        {
            return Some(true);
        }
        if self.rules_scrim_covers(x, y) {
            return Some(false);
        }
        None
    }

    /// Shot harness helper: opens Truth rules (optionally scrolled to `:end`).
    #[cfg(feature = "shot-harness")]
    pub fn shot_rules(&mut self, what: &str) -> Result<(), String> {
        if !self.open_rules() {
            return Err("could not open Truth rules pane for shot".into());
        }
        if matches!(what, "end" | "bottom") {
            if let Some(pane) = self.docs.rules.as_mut() {
                pane.scroll_to_end = true;
            }
        }
        Ok(())
    }
}
