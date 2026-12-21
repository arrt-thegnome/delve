//! G, go to a page (10.2c-3): plain `g` in the reader opens a one-line
//! box in the head line's right half ("Go to p. ▏"), the shared
//! `TextInput`, dictation through `side_pane_ime`. Enter reads what's
//! typed (`p.`, `p`, `pp.` and spaces dropped): a printed page label first,
//! matched case-blind, else a whole number N from 1 to M, the Nth page.
//! A match closes the box with that page's top at the view's top; a miss
//! keeps the box and its text and says why. Esc closes the box only.

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, InputHit, InputStyle, TextInput};
use super::super::Scene;
use super::Pane;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;

const LOOK_BOX: Look = Look::data(13.0);
const LOOK_WORDS: Look = Look::data(13.0);
const WORDS: &str = "Go to p.";
const HINT: &str = "a page or its number";

/// G's box: what's typed.
pub(super) struct Goto {
    input: TextInput,
}

/// `s` with its spaces dropped, in lower case.
fn flat(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

/// What was typed, read: `p.`, `p`, `pp.` and spaces dropped, lower case.
fn cleaned(typed: &str) -> String {
    let flat = flat(typed);
    ["pp.", "p.", "pp", "p"].iter().find_map(|p| flat.strip_prefix(p).filter(|rest| !rest.is_empty())).unwrap_or(&flat).to_string()
}

/// What G's Enter found.
pub(super) enum Named {
    Page(usize),
    /// No label read so far matches, and some aren't read yet: it may be
    /// one of them, so nothing guesses the Nth page.
    LabelsComing,
    Miss,
}

impl Pane {
    /// The page `typed` names: a printed label (case-blind; as typed, or
    /// with `p.` dropped), else, once every label is read, the Nth.
    pub(super) fn page_named(&self, typed: &str) -> Named {
        let (whole, want) = (flat(typed), cleaned(typed));
        if want.is_empty() {
            return Named::Miss;
        }
        if let Some(i) = self.labels.iter().position(|l| l.as_deref().map(flat).is_some_and(|l| l == whole || l == want)) {
            return Named::Page(i + 1);
        }
        if self.labels_in < self.sizes.len() {
            return Named::LabelsComing;
        }
        match want.parse::<usize>().ok().filter(|n| (1..=self.sizes.len()).contains(n)) {
            Some(n) => Named::Page(n),
            None => Named::Miss,
        }
    }

    /// Why nothing matched: the labels' range and the pages'.
    fn miss_words(&self, typed: &str) -> String {
        let pages = self.sizes.len();
        let first = self.labels.iter().flatten().next();
        let last = self.labels.iter().rev().flatten().next();
        match (first, last) {
            (Some(a), Some(b)) => format!("No page \"{typed}\" here: labels {a} to {b}, or 1 to {pages}"),
            _ => format!("No page \"{typed}\" here: 1 to {pages}"),
        }
    }
}

impl Scene {
    /// G's box is open (the App's tests ask too).
    pub(crate) fn pdf_going_to(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.goto.is_some())
    }

    /// `g`: the box opens, empty.
    pub(super) fn pdf_goto_open(&mut self) {
        self.pdf_find_close();
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.marks.note_edit = None;
            pane.marks.extract_edit = None;
            pane.goto = Some(Goto { input: TextInput::new() });
        }
    }

    /// Dictation into the box (true: it took it).
    pub(in crate::scene) fn pdf_goto_ime(&mut self, text: &str) -> bool {
        let Some(goto) = self.pdf_pane.pane.as_mut().and_then(|p| p.goto.as_mut()) else { return false };
        goto.input.insert_single_line(text);
        true
    }

    /// A key while the box is open: every plain key types into it (true);
    /// Ctrl+A, C, X and V edit it; other Ctrl and Alt keys pass on.
    pub(in crate::scene) fn pdf_goto_key(&mut self, press: &PanePress) -> bool {
        let edits = |c: &str| ["a", "c", "x", "v"].iter().any(|k| c.eq_ignore_ascii_case(k));
        if press.alt || (press.ctrl && !matches!(press.key, Key::Character(c) if edits(c))) {
            return false;
        }
        let Some(goto) = self.pdf_pane.pane.as_mut().and_then(|p| p.goto.as_mut()) else { return false };
        match press.key {
            Key::Named(NamedKey::Enter) => self.pdf_goto_enter(),
            Key::Named(NamedKey::Escape) => {
                if let Some(pane) = self.pdf_pane.pane.as_mut() {
                    pane.goto = None;
                }
            }
            key => {
                let text = press.text.or(crate::scene::caps::is_space(key).then_some(" "));
                match goto.input.key(key, text, press.ctrl, press.shift, press.paste) {
                    InputAction::Copy(s) | InputAction::Cut(s) => self.copied = Some(s),
                    InputAction::Ignored | InputAction::Changed | InputAction::Moved => {}
                }
            }
        }
        true
    }

    /// Enter: that page's top at the view's top, the box closed; or the
    /// box kept, saying why not.
    pub(super) fn pdf_goto_enter(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return };
        let Some(typed) = pane.goto.as_ref().map(|g| g.input.as_str().trim().to_string()) else { return };
        match pane.page_named(&typed) {
            Named::Page(page) => {
                if let Some(pane) = self.pdf_pane.pane.as_mut() {
                    pane.goto = None;
                }
                if let Some((tops, _)) = self.pdf_geometry() {
                    self.pdf_scroll_to(Pane::target(&tops, page));
                }
            }
            Named::LabelsComing => self.say("Still reading the page labels: Enter again in a moment".into(), false),
            Named::Miss => {
                let words = pane.miss_words(&typed);
                self.say(words, false);
            }
        }
    }

    /// The box in `b` (the head line's right half): "Go to p." and the
    /// text, in the F2 box's look.
    pub(in crate::scene) fn pdf_goto_quads(&mut self, gpu: &Gpu, b: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let mut quads = vec![
            Quad::rounded(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), t.bench, 1.0),
            Quad::outline(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), round(1.0).max(1.0), 0.0, t.accent_bright, 1.0),
        ];
        let words = self.text(gpu, WORDS, LOOK_WORDS);
        let text_h = self.text(gpu, "Ag", LOOK_BOX).h;
        let ty = b.y + (b.h - text_h) / 2.0;
        self.put(&mut quads, &words, b.x + 8.0, b.y + (b.h - words.h) / 2.0, t.ink2, 1.0);
        let text_x = b.x + 8.0 + words.w + 6.0;
        let avail_w = (b.right() - 8.0 - text_x).max(20.0);
        let geom = InputHit { rect: b, clip: Rect::new(text_x, b.y + 2.0, avail_w, b.h - 4.0), text_x, avail_w, look: LOOK_BOX };
        let phys = self.px(LOOK_BOX);
        let Some(goto) = self.pdf_pane.pane.as_mut().and_then(|p| p.goto.as_mut()) else { return quads };
        goto.input.sync_scroll(&mut self.text, phys, s, avail_w);
        let snap = goto.input.clone();
        let style = InputStyle { look: LOOK_BOX, text_color: t.fg_bright, placeholder_color: t.muted, selection_color: t.text_selected, caret_color: t.accent_bright, caret_top: ty + 1.0, caret_h: (text_h - 2.0).max(12.0), text_y: Some(ty), placeholder_gap: 6.0, show_caret: true };
        quads.extend(self.text_input_quads(gpu, &snap, &geom, HINT, style));
        quads
    }

    /// Tests: only the first `n` pages' labels read so far.
    #[cfg(test)]
    pub fn pdf_labels_only_to(&mut self, n: usize) {
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.labels.truncate(n);
            pane.labels_in = n;
        }
    }

    /// Tests: the box's text while it's open.
    #[cfg(test)]
    pub fn pdf_goto_text(&self) -> Option<String> {
        self.pdf_pane.pane.as_ref().and_then(|p| p.goto.as_ref()).map(|g| g.input.as_str().to_string())
    }
}
