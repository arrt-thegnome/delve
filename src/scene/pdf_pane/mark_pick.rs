//! Interactive highlights (10.2e-3): clicking a found highlight selects it
//! (narrowest first, cycling on repeated clicks over overlapping highlights),
//! shows a docked highlight strip at the bottom of the PDF column, `Delete`
//! removes it with `Ctrl+Z` undo, and `N` opens an inline IME-safe margin-note
//! box (`  note: <text>` in `highlights/<name>.pdf.md`), also undoable.

use winit::keyboard::{Key, NamedKey};

use super::super::health_draw::clip_to;
use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, TextInput};
use super::super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::{Rgb, Theme};

const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_NOTE: Look = Look::data(13.0);
const LOOK_HINT: Look = Look::data(12.0);
const NOTE_PLACEHOLDER: &str = "type or dictate a margin note";

/// A selected highlight on a page: its 1-based page, 1-based line in the
/// highlights file, and saved quote (used to re-match after reload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picked {
    pub page: usize,
    pub line: usize,
    pub quote: String,
}

/// The inline margin-note editor (`N`) for a selected highlight.
pub(super) struct NoteEdit {
    pub input: TextInput,
    pub line: usize,
}

/// The ground the docked highlight strip sits on (`t.bench` in Default,
/// `t.screen` in SiliconRig).
pub(super) fn strip_ground(t: &Theme) -> Rgb {
    match t.look {
        crate::looks::Style::Default | crate::looks::Style::LivingGarden => t.bench,
        crate::looks::Style::SiliconRig => t.screen,
    }
}

impl Scene {
    /// Whether the inline margin-note box (`N`) is open.
    pub fn pdf_editing_note(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.marks.note_edit.is_some())
    }

    /// Whether any PDF text box (`G`, `N`, `E`, or `Ctrl+F`) wants IME dictation commits.
    pub(in crate::scene) fn pdf_wants_ime(&self) -> bool {
        self.pdf_has_keys() && (self.pdf_finding() || self.pdf_going_to() || self.pdf_editing_note() || self.pdf_extracting())
    }

    /// Dictation into an open PDF text box (`Ctrl+F`, `G`, `N`, or `E`).
    pub fn pdf_ime(&mut self, text: &str) -> bool {
        if !self.pdf_has_keys() {
            return false;
        }
        if self.pdf_finding() {
            return self.pdf_find_ime(text);
        }
        if self.pdf_going_to() {
            return self.pdf_goto_ime(text);
        }
        if self.pdf_extracting() {
            return self.pdf_extract_ime(text);
        }
        let Some(edit) = self.pdf_pane.pane.as_mut().and_then(|p| p.marks.note_edit.as_mut()) else {
            return false;
        };
        edit.input.insert_single_line(text);
        true
    }

    /// Handles keys while `Ctrl+F`, `G`, `N`, or `E`'s text box is open. Returns
    /// `Some(taken)` when a box is open, or `None` when none is open.
    pub(in crate::scene) fn pdf_box_key(&mut self, press: &PanePress) -> Option<bool> {
        if self.pdf_finding() {
            return Some(self.pdf_find_key(press));
        }
        if self.pdf_going_to() {
            return Some(self.pdf_goto_key(press));
        }
        if self.pdf_editing_note() {
            return Some(self.pdf_note_key(press));
        }
        if self.pdf_extracting() {
            return Some(self.pdf_extract_key(press));
        }
        None
    }

    /// Clears a text selection first, then a picked highlight (`Esc` inner
    /// layers shared by side-pane reader and `Cover::Pdf`).
    pub(in crate::scene) fn pdf_escape_inner(&mut self) -> bool {
        self.pdf_clear_selection() || self.pdf_clear_picked()
    }

    /// Clears the selected highlight (and any open note/extract box).
    pub(super) fn pdf_clear_picked(&mut self) -> bool {
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return false };
        let had = pane.marks.picked.take().is_some();
        pane.marks.note_edit = None;
        pane.marks.extract_edit = None;
        had
    }

    /// Plain click on `page` at character `at`: selects the narrowest matching
    /// found highlight (tie-break: later in file order), cycles through
    /// overlapping highlights on repeated clicks, or clears the selection on
    /// unhighlighted text / blank paper.
    pub(super) fn pdf_click_mark(&mut self, page: usize, at: Option<usize>) -> bool {
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return false };
        let Some(char_idx) = at else {
            pane.marks.picked = None;
            pane.marks.note_edit = None;
            pane.marks.extract_edit = None;
            return false;
        };
        let mut hits: Vec<(usize, usize, usize)> = pane
            .marks
            .found_with_lines(page)
            .enumerate()
            .filter(|(_, (_, r))| r.start <= char_idx && char_idx < r.end)
            .map(|(order, (line, r))| (order, line, r.len()))
            .collect();
        if hits.is_empty() {
            pane.marks.picked = None;
            pane.marks.note_edit = None;
            pane.marks.extract_edit = None;
            return false;
        }
        hits.sort_by_key(|&(order, _, len)| (len, std::cmp::Reverse(order)));
        let chosen_line = match pane.marks.picked.as_ref().filter(|p| p.page == page) {
            Some(cur) => match hits.iter().position(|&(_, line, _)| line == cur.line) {
                Some(pos) if hits.len() > 1 => hits[(pos + 1) % hits.len()].1,
                Some(pos) => hits[pos].1,
                None => hits[0].1,
            },
            None => hits[0].1,
        };
        let Some(h) = pane.marks.by_line(chosen_line) else { return false };
        pane.marks.picked = Some(Picked { page, line: h.line, quote: h.quote.clone() });
        if pane.marks.note_edit.as_ref().is_some_and(|e| e.line != chosen_line) {
            pane.marks.note_edit = None;
        }
        if pane.marks.extract_edit.as_ref().is_some_and(|e| e.line != chosen_line) {
            pane.marks.extract_edit = None;
        }
        pane.sel_clear();
        self.pdf_ensure_picked_visible();
        true
    }

    /// Scrolls the PDF column down if the picked highlight's last line sits
    /// below the visible clip above the docked highlight strip.
    pub(super) fn pdf_ensure_picked_visible(&mut self) {
        let Some(col) = self.pdf_column() else { return };
        let limit = self.pdf_pages_clip(col).bottom() - 8.0;
        let overlap = (|| {
            let pane = self.pdf_pane.pane.as_ref()?;
            let picked = pane.marks.picked.as_ref()?;
            let (_, r) = self.pdf_page_box(picked.page)?;
            let glyphs = pane.chars.get(&picked.page)?;
            let (_, at) = pane.marks.found_with_lines(picked.page).find(|(l, _)| *l == picked.line)?;
            let last = super::glyphs::rows(glyphs.get(at.clone())?).into_iter().last()?;
            let [_, y, _, h] = pane.place(picked.page, [r.x, r.y, r.w, r.h], last);
            (y + h > limit).then_some(y + h - limit)
        })();
        if let Some(by) = overlap {
            self.pdf_scroll(by);
        }
    }

    /// `Delete`: removes the selected highlight (and its note) via `Scene::done`,
    /// so `Ctrl+Z` restores both. Does nothing quietly if none is selected.
    pub(super) fn pdf_remove_picked(&mut self) {
        let Some((name, line, quote)) = self.pdf_pane.pane.as_ref().and_then(|p| {
            let picked = p.marks.picked.as_ref()?;
            Some((p.name.clone(), picked.line, picked.quote.clone()))
        }) else {
            return;
        };
        if delve::highlights::read(&self.dir, &name).ok().and_then(|h| h.list.into_iter().find(|h| h.line == line)).is_none_or(|h| h.quote != quote) {
            self.pdf_reload();
            self.say("Highlights file changed: click the highlight again".into(), false);
            return;
        }
        let result = delve::highlights::remove(&self.dir, &name, line);
        if self.done(result) {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.marks.picked = None;
                pane.marks.note_edit = None;
                pane.marks.extract_edit = None;
            }
        }
    }

    /// `N`: opens the inline margin-note box pre-filled with the selected
    /// highlight's current note, or says to click a highlight first.
    pub(super) fn pdf_note_open(&mut self) {
        let (line, current) = match self.pdf_pane.pane.as_ref().and_then(|p| {
            let picked = p.marks.picked.as_ref()?;
            let current = p.marks.by_line(picked.line).and_then(|h| h.note()).unwrap_or("").to_string();
            Some((picked.line, current))
        }) {
            Some(v) => v,
            None => {
                if self.pdf_pane.pane.is_some() {
                    self.say("Click a highlight first to add a note".into(), false);
                }
                return;
            }
        };
        self.pdf_find_close();
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        pane.goto = None;
        pane.marks.extract_edit = None;
        pane.marks.note_edit = Some(NoteEdit { input: TextInput::with_text(current), line });
        self.pdf_ensure_picked_visible();
    }

    /// A key while the margin-note box is open.
    fn pdf_note_key(&mut self, press: &PanePress) -> bool {
        if press.ctrl && !press.alt && matches!(press.key, Key::Character(c) if c.eq_ignore_ascii_case("z")) {
            return true;
        }
        let edits = |c: &str| ["a", "c", "x", "v"].iter().any(|k| c.eq_ignore_ascii_case(k));
        if press.alt || (press.ctrl && !matches!(press.key, Key::Character(c) if edits(c))) {
            return false;
        }
        let Some(edit) = self.pdf_pane.pane.as_mut().and_then(|p| p.marks.note_edit.as_mut()) else {
            return false;
        };
        match press.key {
            Key::Named(NamedKey::Enter) => self.pdf_note_save(),
            Key::Named(NamedKey::Escape) => {
                if let Some(pane) = self.pdf_pane.pane.as_mut() {
                    pane.marks.note_edit = None;
                }
            }
            key => {
                let text = press.text.or(crate::scene::caps::is_space(key).then_some(" "));
                match edit.input.key(key, text, press.ctrl, press.shift, press.paste) {
                    InputAction::Copy(s) | InputAction::Cut(s) => self.copied = Some(s),
                    InputAction::Ignored | InputAction::Changed | InputAction::Moved => {}
                }
            }
        }
        true
    }

    /// `Enter` in the note box: saves or clears `  note: <text>` via `Scene::done`,
    /// keeping the highlight selected.
    fn pdf_note_save(&mut self) {
        let Some((name, line, typed, existing)) = self.pdf_pane.pane.as_ref().and_then(|p| {
            let edit = p.marks.note_edit.as_ref()?;
            let existing = p.marks.by_line(edit.line).and_then(|h| h.note()).map(str::to_string);
            Some((p.name.clone(), edit.line, edit.input.as_str().to_string(), existing))
        }) else {
            return;
        };
        let cleaned = typed.split_whitespace().collect::<Vec<_>>().join(" ");
        if (cleaned.is_empty() && existing.is_none()) || existing.as_deref() == Some(cleaned.as_str()) {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.marks.note_edit = None;
            }
            return;
        }
        let result = delve::highlights::set_note(&self.dir, &name, line, &cleaned);
        if self.done(result) {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.marks.note_edit = None;
            }
        }
    }

    /// Logical height of the docked highlight strip at the bottom of `col`
    /// (`0.0` when no highlight is selected).
    pub(super) fn pdf_strip_height(&self) -> f32 {
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return 0.0 };
        let Some(picked) = pane.marks.picked.as_ref() else { return 0.0 };
        if pane.marks.note_edit.is_some() || pane.marks.extract_edit.is_some() {
            return 72.0;
        }
        let h = pane.marks.by_line(picked.line);
        let has_note = h.and_then(|h| h.note()).is_some();
        let has_claim = h.and_then(|h| h.claim()).is_some_and(|id| self.graph.get(id).is_some());
        match (has_claim, has_note) {
            (true, true) => 90.0,
            (true, false) => 72.0,
            (false, true) => 74.0,
            (false, false) => 58.0,
        }
    }

    /// The visible pages area of `col` above the docked highlight strip.
    pub(super) fn pdf_pages_clip(&self, col: Rect) -> Rect {
        let sh = self.pdf_strip_height().min(col.h);
        Rect::new(col.x, col.y, col.w, (col.h - sh).max(0.0))
    }

    /// Draws the docked highlight strip at the bottom of `col` when a highlight
    /// is selected (shared by side-pane reader, page window, and `Cover::Pdf`).
    pub(super) fn pdf_strip_quads(&mut self, gpu: &Gpu, col: Rect) -> Vec<Quad> {
        let sh = self.pdf_strip_height().min(col.h);
        if sh < 20.0 {
            return Vec::new();
        }
        let Some((place, cite_page, quote, note, claim_title, editing, extracting)) = self.pdf_pane.pane.as_ref().and_then(|p| {
            let picked = p.marks.picked.as_ref()?;
            let h = p.marks.by_line(picked.line);
            let place = h.map(delve::highlights::Highlight::place).unwrap_or_else(|| delve::highlights::place(picked.page, p.label(picked.page)));
            let cite_page = h.map(delve::highlights::Highlight::cite_page).unwrap_or_else(|| format!("p. {}", picked.page));
            let note = h.and_then(|h| h.note()).map(str::to_string);
            let claim_title = h.and_then(|h| h.claim()).and_then(|id| self.graph.get(id)).map(|t| t.title.clone());
            Some((place, cite_page, picked.quote.clone(), note, claim_title, p.marks.note_edit.is_some(), p.marks.extract_edit.is_some()))
        }) else {
            return Vec::new();
        };
        let strip = Rect::new(col.x, col.bottom() - sh, col.w, sh);
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let ground = strip_ground(&t);
        let mut quads = Vec::new();
        self.solid(&mut quads, strip, ground, 1.0);
        // 1 px top rule separating strip from the pages.
        quads.push(Quad::solid(round(strip.x), round(strip.y), round(strip.w), s.max(1.0).round(), t.cell_edge, 1.0));
        let pad = if strip.w >= 640.0 { 16.0 } else { 12.0 };
        let avail = (strip.w - 2.0 * pad).max(40.0);
        if extracting {
            quads.extend(self.pdf_extract_strip_quads(gpu, strip, &cite_page, pad, avail));
        } else if editing {
            let hint_str = if strip.w < 580.0 { "Enter · Esc" } else { "Enter save · Esc cancel" };
            quads.extend(self.pdf_strip_input_quads(gpu, strip, pad, avail, &format!("Note on {place}"), hint_str, NOTE_PLACEHOLDER, false));
        } else {
            let hint_str = if strip.w < 600.0 {
                "E · N · Del · Esc"
            } else if claim_title.is_some() {
                "E open · N note · Del · Esc"
            } else {
                "E claim · N note · Del · Esc"
            };
            let hint = self.text(gpu, hint_str, LOOK_HINT);
            let (head, _) = self.fitted(gpu, &format!("{place} · \"{quote}\""), LOOK_HEAD, (avail - hint.w - 12.0).max(40.0));
            let y1 = strip.y + 9.0;
            self.put(&mut quads, &head, strip.x + pad, y1, t.ink, 1.0);
            self.put(&mut quads, &hint, strip.right() - pad - hint.w, y1 + (head.h - hint.h) / 2.0, t.ink2, 1.0);
            let y2 = if let Some(ct) = claim_title {
                let (shown, _) = self.fitted(gpu, &format!("Claim: {ct}"), LOOK_NOTE, avail);
                self.put(&mut quads, &shown, strip.x + pad, strip.y + 29.0, super::mark_extract::strip_claim_color(&t), 1.0);
                strip.y + 48.0
            } else {
                strip.y + 30.0
            };
            match note {
                Some(text) => {
                    let phys = self.px(LOOK_NOTE);
                    let lines = self.text.wrap(&text, phys, avail * s, 2);
                    for (i, line) in lines.iter().enumerate() {
                        let (shown, _) = self.fitted(gpu, line, LOOK_NOTE, avail);
                        self.put(&mut quads, &shown, strip.x + pad, y2 + i as f32 * 18.0, t.ink2, 1.0);
                    }
                }
                None => {
                    let (shown, _) = self.fitted(gpu, "No note · press N to add", LOOK_NOTE, avail);
                    self.put(&mut quads, &shown, strip.x + pad, y2, t.ink2, 1.0);
                }
            }
        }
        quads.into_iter().map(|q| clip_to(q, strip, s)).collect()
    }

    /// `shot --pdf ... mark:LINE`: selects the highlight on 1-based file line `LINE`.
    pub(super) fn pdf_shot_pick_line(&mut self, line: usize) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let h = pane.marks.by_line(line).cloned().ok_or_else(|| format!("--pdf mark:{line}: no highlight on line {line}"))?;
        pane.marks.picked = Some(Picked { page: h.page, line: h.line, quote: h.quote });
        pane.marks.note_edit = None;
        pane.marks.extract_edit = None;
        self.pdf_ensure_picked_visible();
        Ok(())
    }

    /// `shot --pdf ... note:TEXT`: opens the note box with `TEXT` typed.
    pub(super) fn pdf_shot_note_edit(&mut self, text: &str) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let line = pane.marks.picked.as_ref().ok_or("--pdf note: requires mark:LINE first")?.line;
        pane.marks.note_edit = Some(NoteEdit { input: TextInput::with_text(text), line });
        self.pdf_ensure_picked_visible();
        Ok(())
    }

    /// `shot --pdf ... note-saved:TEXT`: sets a saved note in memory on the
    /// picked highlight without modifying the fixture file on disk.
    pub(super) fn pdf_shot_note_saved(&mut self, text: &str) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let line = pane.marks.picked.as_ref().ok_or("--pdf note-saved: requires mark:LINE first")?.line;
        pane.marks.set_note_in_memory(line, text);
        pane.marks.note_edit = None;
        Ok(())
    }

    /// Tests: the currently selected highlight `(line, page, quote)`.
    #[cfg(test)]
    pub fn pdf_picked_highlight(&self) -> Option<(usize, usize, String)> {
        self.pdf_pane.pane.as_ref()?.marks.picked.as_ref().map(|p| (p.line, p.page, p.quote.clone()))
    }
}
