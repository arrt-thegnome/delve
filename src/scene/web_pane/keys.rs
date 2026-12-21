//! The web reader's keys (`web_key`, at `KeyAt::UnderBoxes`) and its
//! scroll: ↑ ↓ PgUp PgDn Space Home End scroll, Tab and Enter choose and
//! open a link (`links.rs`; none chosen, Enter reads the kept copy), R tries again (`again.rs`), C keeps a copy
//! (`keep.rs`), Esc lets go of the selection, then the chosen link, then
//! closes.

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::Scene;

/// Arrow-key scroll step (logical px).
const LINE_STEP: f32 = 48.0;
/// Page Up/Down / Space scroll step (logical px).
const PAGE_STEP: f32 = 240.0;

impl Scene {
    /// Scrolls the body by `by` logical px (> 0 is down). Any scroll lets
    /// go of the chosen link; the selection stays.
    pub(in crate::scene) fn web_scroll(&mut self, by: f32) {
        if let Some(open) = self.docs.web.open.as_mut() {
            open.to_end = false;
            open.chosen = None;
            open.scroll = (open.scroll + by).clamp(0.0, open.scroll_max);
        }
    }

    fn web_scroll_to(&mut self, end: bool) {
        if let Some(open) = self.docs.web.open.as_mut() {
            open.to_end = false;
            open.chosen = None;
            open.scroll = if end { open.scroll_max } else { 0.0 };
        }
    }

    /// Keys at `KeyAt::UnderBoxes` while the reader is open (true: taken).
    /// Plain keys it doesn't use are taken too, so no map key fires under
    /// it; Ctrl and Alt chords go on (Ctrl+Shift+W to `core.open_link`).
    pub(in crate::scene) fn web_key(&mut self, press: &PanePress) -> bool {
        let plain = !press.ctrl && !press.alt;
        match press.key {
            // The selection first, then the chosen link, then the reader.
            Key::Named(NamedKey::Escape) if plain => {
                if !self.web_clear_selection() && !self.web_unchoose() {
                    self.close_web();
                }
            }
            Key::Named(NamedKey::Tab) if plain => self.web_tab(!press.shift),
            Key::Named(NamedKey::Enter) if plain => self.web_enter(),
            Key::Named(NamedKey::ArrowUp) if plain => self.web_scroll(-LINE_STEP),
            Key::Named(NamedKey::ArrowDown) if plain => self.web_scroll(LINE_STEP),
            Key::Named(NamedKey::PageUp) if plain => self.web_scroll(-PAGE_STEP),
            Key::Named(NamedKey::PageDown) if plain => self.web_scroll(PAGE_STEP),
            k if super::super::caps::is_space(k) && plain => self.web_scroll(if press.shift { -PAGE_STEP } else { PAGE_STEP }),
            Key::Named(NamedKey::Home) if plain => self.web_scroll_to(false),
            Key::Named(NamedKey::End) if plain => self.web_scroll_to(true),
            Key::Character(c) if plain && c.eq_ignore_ascii_case("r") => self.web_again(),
            Key::Character(c) if plain && c.eq_ignore_ascii_case("c") => self.web_keep(),
            _ if plain => {}
            _ => return false,
        }
        true
    }
}
