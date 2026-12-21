//! The chat's typing keys (moved out of `chat.rs` Dec 8 2026, when Esc
//! learned to close the chat): `side_pane.rs` asks.

use super::{held_in_chat, Picking, Scene};
use crate::scene::side_pane::{PanePress, PaneTook};
use crate::scene::text_input::InputAction;
use crate::scene::SidePane;

/// Just changed, when Esc first asks to close a chat with something said.
const CLOSE_ASK: &str = "Esc again closes the chat; it isn't kept";

impl Scene {
    /// Keys while the chat has them (and no box is open; moved from
    /// `app.rs` in refactor 3c, `side_pane.rs` asks): typing and editing go
    /// to its one-line `TextInput`, Enter sends, Ctrl+M steps to the next
    /// model. Esc steps back one thing at a time: stops a reply, clears a
    /// selection, hands the keys back to a debrief, clears the box, then
    /// closes the chat (a second Esc when something was said, since
    /// closing throws it away; Dec 8 2026).
    /// `None` lets the map handle the key (plain arrows/Home when empty,
    /// Ctrl+C with no selection, Alt shortcuts, etc.).
    pub(in crate::scene) fn chat_typing_key(&mut self, press: &PanePress) -> Option<PaneTook> {
        use winit::keyboard::{Key, NamedKey};
        let PanePress { key, text, ctrl, shift, alt, paste, .. } = *press;
        let input_empty = self.chat.as_ref()?.input.is_empty();
        // The ask lasts this one key, and only while its line still shows
        // (timed out or replaced, the next Esc asks again). Every other key
        // and press already called it off (`chat_call_off_close_ask`).
        let close_asked = self.chat_close_asked() && self.said.as_ref().is_some_and(|s| s.text == CLOSE_ASK);
        self.chat_call_off_close_ask();
        match key {
            Key::Named(NamedKey::Enter) if !ctrl && shift => return self.chat_send_run().then_some(PaneTook::Pointer),
            Key::Named(NamedKey::Enter) if !ctrl => return self.chat_send().then_some(PaneTook::Pointer),
            Key::Named(NamedKey::Enter) => { self.chat_send(); return Some(PaneTook::Pointer); }
            Key::Named(NamedKey::Escape) => {
                if self.chat_stop() { return Some(PaneTook::Pointer); }
                if input_empty && self.chat_clear_selection() { return Some(PaneTook::Pointer); }
                if input_empty && self.side_pane_is_open(SidePane::Debrief) { self.debrief_chat_keys(false); return Some(PaneTook::Pointer); }
                let pane = self.chat.as_mut()?;
                if !input_empty {
                    pane.input.clear();
                } else if pane.chat.turns.is_empty() || close_asked {
                    self.toggle_chat();
                } else {
                    pane.close_asked = true;
                    self.say(CLOSE_ASK.into(), false);
                }
                return Some(PaneTook::Pointer);
            }
            Key::Named(NamedKey::PageUp) => { self.chat_scroll(-240.0); return Some(PaneTook::Pointer); }
            Key::Named(NamedKey::PageDown) => { self.chat_scroll(240.0); return Some(PaneTook::Pointer); }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("m") => { self.next_model(Picking::Chat); return Some(PaneTook::Pointer); }
            // Ctrl+Y starts the live run card (step 10.1d); none, nothing.
            Key::Character(c) if ctrl && !shift && !alt && c.eq_ignore_ascii_case("y") => { self.chat_start_card(); return Some(PaneTook::Pointer); }
            _ => {}
        }
        if alt || (input_empty && !ctrl && matches!(key, Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End))) {
            return None;
        }
        match self.chat.as_mut()?.input.key(key, text, ctrl, shift, paste) {
            InputAction::Changed | InputAction::Moved => Some(PaneTook::Pointer),
            InputAction::Copy(s) | InputAction::Cut(s) => { self.copied = Some(s); Some(PaneTook::Copied) }
            InputAction::Ignored => {
                if ctrl && !shift && !alt && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("c")) && self.chat_copy_selection() {
                    return Some(PaneTook::Copied);
                }
                held_in_chat(key, ctrl).then_some(PaneTook::Pointer)
            }
        }
    }

    /// Esc asked to close a chat with something said, and waits for the
    /// next Esc (`Scene::asks`: a held Esc's repeats never answer it).
    pub fn chat_close_asked(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| p.close_asked)
    }

    /// Calls off Esc's close ask, and its line leaves Just changed (only
    /// its own words). The window calls it for every key but Esc
    /// (`App::key_in`) and every mouse press but one on a plain Esc cap
    /// (`cap_press`), before anything else sees them, so the ask lasts
    /// exactly one key even when a box or the debrief takes that key.
    pub fn chat_call_off_close_ask(&mut self) {
        let Some(pane) = self.chat.as_mut() else { return };
        if std::mem::take(&mut pane.close_asked) && self.said.as_ref().is_some_and(|s| s.text == CLOSE_ASK) {
            self.said = None;
        }
    }
}

