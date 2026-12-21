//! A key pressed in one of Delve's windows (`WindowEvent::KeyboardInput`),
//! first press or a held key's repeat. Polish 9.5c: a held key writes to
//! the library at most once per press, and a repeat never answers an ask.
//! Text boxes and moving around keep repeating, since they write nothing.

use winit::keyboard::{Key, NamedKey, PhysicalKey};

use super::platform::primary_modifier;
use super::{App, Win};

/// The key last pressed, and what the scene was when it went down.
pub(super) struct Held {
    key: PhysicalKey,
    /// `Scene::write_count` before the press.
    writes: u64,
    /// `Scene::asks` before the press.
    asks: crate::scene::held::Asks,
    /// `App::opened_count` before the press.
    opens: (u64, u64, u64),
    /// `Scene::debrief_switched` before the press.
    switched: Option<(bool, bool, bool)>,
    /// A repeat was dropped: the rest are too, until the next press.
    spent: bool,
}

impl App {
    /// A key went down in `win` (`repeat`: the key is held and this is its
    /// repeat). True when it means quit.
    pub(super) fn key_press(&mut self, win: Win, key: &Key, physical: PhysicalKey, text: Option<&str>, repeat: bool) -> bool {
        // The welcome screen (9.6b) has every key until a library opens.
        // Editing keys repeat there; Enter, Esc and Ctrl+O act once.
        if self.welcome.is_some() {
            return self.welcome_key(key, text, repeat);
        }
        if repeat && self.repeat_dropped(key, physical) {
            return false;
        }
        // A modifier alone doesn't take over: Wayland keeps repeating the
        // held key after a Shift press, and its repeats stay blocked.
        let modifier = matches!(key, Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph | NamedKey::Meta));
        if !repeat && !modifier {
            // (A web reader key that acts once is spent by its press: the
            // copy it opened may have the reader's place by the repeat.)
            let spent = self.web_key_once(key);
            self.held = Some(Held { key: physical, writes: self.scene.write_count(), asks: self.scene.asks(), opens: self.opened_count(), switched: self.scene.debrief_switched(), spent });
        }
        // Its cap on the bar sinks while the key is held.
        let m = self.modifiers;
        if !repeat && self.scene.cap_key_down(key, physical, primary_modifier(m), m.shift_key(), m.alt_key()) {
            self.redraw();
        }
        self.key_from(win, key, text)
    }

    /// How many links and files this window sent to the browser or the
    /// system's app, and how many times the web reader and the PDF reader
    /// were asked to open something.
    fn opened_count(&self) -> (u64, u64, u64) {
        (self.opens, self.scene.web_openings(), self.scene.pdf_openings())
    }

    /// `key` is one of the web reader's that act once a press
    /// (`Scene::web_key_acts_once`), pressed plain.
    fn web_key_once(&self, key: &Key) -> bool {
        !primary_modifier(self.modifiers) && !self.modifiers.alt_key() && self.scene.web_key_acts_once(key)
    }

    /// True when a held key's repeat does nothing: the palette and style
    /// toggles switch once, and so does Esc on a debrief; the web reader's
    /// `C`, `R` and Enter start one keep or read, or open one link or copy,
    /// a press; any key, once the library was written, the web reader, a
    /// link or a file opened (Enter in the notes or the Files pane,
    /// Ctrl+Shift+W, whatever it's bound to), a debrief's screen opened,
    /// closed or switched (V, L, the end), or an ask was raised (a fresh one over a spent one too) or answered since it went
    /// down. An ask called off (a held ↓ after Del asked) isn't
    /// one: the move keeps repeating (9.5c review).
    fn repeat_dropped(&mut self, key: &Key, physical: PhysicalKey) -> bool {
        if self.is_non_repeating_global(key) {
            return true;
        }
        let (writes, asks, switched) = (self.scene.write_count(), self.scene.asks(), self.scene.debrief_switched());
        let opens = self.opened_count();
        let ctrl = primary_modifier(self.modifiers);
        if self.web_key_once(key) {
            return true;
        }
        match self.held.as_mut() {
            Some(held) if held.key == physical => {
                // Esc steps out of a debrief one thing a press: a preview,
                // what's over the stop, then the debrief. Enter presses
                // what has its ring once.
                let stepped_out = held.switched.is_some() && matches!(key, Key::Named(NamedKey::Escape | NamedKey::Enter));
                held.spent = held.spent || stepped_out || writes != held.writes || opens != held.opens || switched != held.switched || asks.raised_since(&held.asks) || asks.answered_by(&held.asks, key, ctrl);
                held.spent
            }
            // A repeat whose first press the window never saw (it went
            // down before Delve had the keyboard): nothing is known about
            // it, so it does nothing (9.5c merge review, Gemini).
            _ => true,
        }
    }
}
