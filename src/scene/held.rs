//! What a held key needs to know (polish 9.5c): whether the library was
//! written, and whether an ask was raised or answered. The window notes
//! both when a key goes down, and drops the key's repeats once either
//! happened (`App::key_press`), so a held key writes at most once per press
//! and a repeat never answers an ask.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::Scene;

/// Every ask that waits on the user's answer, as its owner holds it: the
/// map's first Delete on the centre (or the menu's Archive) and its
/// deadline, HEALTH's paid gardener question and Del's deadline on the
/// marked strays, the run the review list's first ⇧Delete asked about, and
/// writing's Ctrl+S or Esc asked twice, and the chat's Esc asking to close
/// it. (A single stray's Del is the map's Delete: `armed`.) Each carries
/// what tells a fresh ask from a spent one.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Asks {
    armed: Option<(String, Instant)>,
    garden: bool,
    del_marks: Option<Instant>,
    run: Option<String>,
    save: bool,
    conflict: bool,
    failed: Option<String>,
    chat_close: bool,
}

impl Asks {
    /// An ask waits now that wasn't there at `before`: a new one, or a fresh
    /// one over one that ran out (9.5c review: it said "an ask waits" both
    /// times, so the repeats answered it). Calling an ask off isn't raising
    /// one, so a held move after it keeps moving.
    pub fn raised_since(&self, before: &Asks) -> bool {
        fn fresh<T: PartialEq>(now: &Option<T>, then: &Option<T>) -> bool {
            now.is_some() && now != then
        }
        fresh(&self.armed, &before.armed)
            || (self.garden && !before.garden)
            || fresh(&self.del_marks, &before.del_marks)
            || fresh(&self.run, &before.run)
            || (self.save && !before.save)
            || (self.conflict && !before.conflict)
            || fresh(&self.failed, &before.failed)
            || (self.chat_close && !before.chat_close)
    }

    /// An ask open at `before` is gone, and `key` (`ctrl` held) is the key
    /// that answers it. That counts even when nothing was written (a put
    /// back refused, ⇧G's run started), so the repeats don't ask again and
    /// answer again. Any other key only called it off, and a held move keeps
    /// repeating (9.5c merge review, Gemini).
    pub fn answered_by(&self, before: &Asks, key: &Key, ctrl: bool) -> bool {
        let gone = |was: bool, is: bool| was && !is;
        let delete = matches!(key, Key::Named(NamedKey::Delete));
        let escape = matches!(key, Key::Named(NamedKey::Escape));
        let letter = |l: &str| matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(l));
        (delete && (gone(before.armed.is_some(), self.armed.is_some()) || gone(before.del_marks.is_some(), self.del_marks.is_some()) || gone(before.run.is_some(), self.run.is_some())))
            || (ctrl && letter("s") && (gone(before.save, self.save) || gone(before.conflict, self.conflict)))
            || (escape && gone(before.failed.is_some(), self.failed.is_some()))
            || (escape && gone(before.chat_close, self.chat_close))
            || ((escape || letter("g") || matches!(key, Key::Named(NamedKey::Enter))) && gone(before.garden, self.garden))
    }
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;

impl Scene {
    /// Library writes so far: every change `done` keeps (and each undo)
    /// moves it on. A new write that skipped `done` wouldn't count, so
    /// `only_done_pushes_a_change_for_undo` keeps them there.
    pub fn write_count(&self) -> u64 {
        self.undo.writes()
    }

    /// Tests: the last change Just changed holds (`done` sets it).
    #[cfg(test)]
    pub fn last_change_text(&self) -> Option<&str> {
        self.last_change.as_deref()
    }

    /// The asks waiting now, each through its owner.
    pub fn asks(&self) -> Asks {
        let (garden, del_marks) = self.health_asks();
        // The Files pane's Del asks as Strays' does (10.2b-3).
        let del_marks = del_marks.or(self.files_del_asked());
        let (save, conflict, failed) = self.edit_asks();
        Asks { armed: self.armed.clone(), garden, del_marks, run: self.review_asks(), save, conflict, failed, chat_close: self.chat_close_asked() }
    }
}
