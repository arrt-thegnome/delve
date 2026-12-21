//! Extract to Claim (`E`) from a selected PDF highlight (10.2e-4a): inline
//! IME-safe title composer in the docked strip, atomic draft claim creation
//! via `write::extract_claim`, jump-to-claim when already extracted, and
//! contrast-checked colours for the strip claim link and page claim dot.

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, InputHit, InputStyle, TextInput};
use super::super::Scene;
use super::draw::PAPER;
use super::mark_pick::strip_ground;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::{contrast, Rgb, Theme};

const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_HINT: Look = Look::data(12.0);
const LOOK_BOX: Look = Look::data(13.0);
const EXTRACT_PLACEHOLDER: &str = "title for the new claim";
const TITLE_MAX: usize = 60;

/// The inline claim-title composer (`E`) for a selected highlight.
pub(super) struct ExtractEdit {
    pub input: TextInput,
    pub line: usize,
    pub quote: String,
}

/// Short suggested claim title from `quote`: trims whitespace, strips outer
/// quotes, and truncates at the last word boundary <= 60 chars with no
/// trailing punctuation or spaces. Never empty when `quote` is non-empty.
pub(super) fn suggested_title(quote: &str) -> String {
    let trimmed = quote.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed.trim_matches(|c: char| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')).trim();
    let base = if stripped.is_empty() { trimmed } else { stripped };
    let chars: Vec<char> = base.chars().collect();
    if chars.len() <= TITLE_MAX {
        return base.to_string();
    }
    let slice: String = chars[..TITLE_MAX].iter().collect();
    let cut = match slice.rfind(char::is_whitespace) {
        Some(pos) if pos > 0 => &slice[..pos],
        _ => slice.as_str(),
    };
    let clean = cut.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.' | '!' | '?' | '-' | '—' | '–' | '(' | '['));
    if clean.is_empty() {
        slice.trim().to_string()
    } else {
        clean.to_string()
    }
}

/// Colour for the `Claim: <title>` line inside the docked highlight strip:
/// `t.link` when it meets 4.5:1 on `strip_ground`, else `t.ink`.
pub(super) fn strip_claim_color(t: &Theme) -> Rgb {
    let ground = strip_ground(t);
    if contrast(t.link, ground) >= 4.5 {
        t.link
    } else {
        t.ink
    }
}

/// Colour for the 4x4 claim cue dot on white paper beside an unselected
/// extracted highlight: >= 3:1 against `PAPER`, preferring `t.link`.
pub(super) fn claim_dot_color(t: &Theme) -> Rgb {
    [t.link, t.focus, t.accent_bright, t.highlight_edge]
        .into_iter()
        .find(|&c| contrast(c, PAPER) >= 3.0)
        .unwrap_or(t.highlight_edge)
}

impl Scene {
    /// Whether the inline claim-title composer (`E`) is open.
    pub fn pdf_extracting(&self) -> bool {
        self.pdf_pane.pane.as_ref().is_some_and(|p| p.marks.extract_edit.is_some())
    }

    /// Shared bottom-bar hints when any PDF inline box (`Ctrl+F`, `G`, `N`, `E`) is open.
    pub(in crate::scene) fn pdf_box_hints(&self) -> Option<(&'static str, String)> {
        if self.pdf_finding() {
            return Some(("FIND", "Enter next · Shift+Enter prev · Esc close · dictation types here too".into()));
        }
        if self.pdf_going_to() {
            return Some(("GO TO", "Enter goes there · Esc closes the box · dictation types here too".into()));
        }
        if self.pdf_editing_note() {
            return Some(("NOTE", "Enter saves · Esc cancels · dictation types here too".into()));
        }
        if self.pdf_extracting() {
            return Some(("EXTRACT", "Enter creates draft claim · Esc cancels · dictation types here too".into()));
        }
        None
    }

    /// `E`: jumps to an already-extracted live claim, or opens the inline
    /// claim-title composer pre-filled with a selected suggested title.
    pub(super) fn pdf_extract_open(&mut self) {
        let Some((line, quote, live_claim)) = self.pdf_pane.pane.as_ref().and_then(|p| {
            let picked = p.marks.picked.as_ref()?;
            let live = p
                .marks
                .by_line(picked.line)
                .and_then(|h| h.claim())
                .and_then(|id| self.graph.get(id).map(|t| (id.to_string(), t.title.clone())));
            Some((picked.line, picked.quote.clone(), live))
        }) else {
            self.say("Click a highlight first to extract a claim".into(), false);
            return;
        };
        if let Some((id, title)) = live_claim {
            let now = self.frame_now;
            self.go(&id, now, true);
            if self.cover_has_pdf() {
                self.say(format!("Opened claim \"{title}\" (V for map)"), false);
            }
            return;
        }
        let mut input = TextInput::with_text(suggested_title(&quote));
        input.select_all();
        self.pdf_find_close();
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.goto = None;
            pane.marks.note_edit = None;
            pane.marks.extract_edit = Some(ExtractEdit { input, line, quote });
        }
        self.pdf_ensure_picked_visible();
    }

    /// Dictation into the open extract composer (`E`).
    pub(super) fn pdf_extract_ime(&mut self, text: &str) -> bool {
        let Some(edit) = self.pdf_pane.pane.as_mut().and_then(|p| p.marks.extract_edit.as_mut()) else {
            return false;
        };
        edit.input.insert_single_line(text);
        true
    }

    /// A key while the inline claim-title composer (`E`) is open.
    pub(super) fn pdf_extract_key(&mut self, press: &PanePress) -> bool {
        if press.ctrl && !press.alt && matches!(press.key, Key::Character(c) if c.eq_ignore_ascii_case("z")) {
            return true;
        }
        let edits = |c: &str| ["a", "c", "x", "v"].iter().any(|k| c.eq_ignore_ascii_case(k));
        if press.alt || (press.ctrl && !matches!(press.key, Key::Character(c) if edits(c))) {
            return false;
        }
        let Some(edit) = self.pdf_pane.pane.as_mut().and_then(|p| p.marks.extract_edit.as_mut()) else {
            return false;
        };
        match press.key {
            Key::Named(NamedKey::Enter) => self.pdf_extract_commit(),
            Key::Named(NamedKey::Escape) => {
                if let Some(pane) = self.pdf_pane.pane.as_mut() {
                    pane.marks.extract_edit = None;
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

    /// `Enter` in the extract composer: verifies the highlight still matches on
    /// disk, runs `write::extract_claim` via `Scene::done`, and closes the box
    /// while keeping the highlight selected.
    fn pdf_extract_commit(&mut self) {
        let Some((name, line, quote, typed)) = self.pdf_pane.pane.as_ref().and_then(|p| {
            let edit = p.marks.extract_edit.as_ref()?;
            Some((p.name.clone(), edit.line, edit.quote.clone(), edit.input.as_str().to_string()))
        }) else {
            return;
        };
        let still_there = delve::highlights::read(&self.dir, &name)
            .ok()
            .and_then(|h| h.list.into_iter().find(|h| h.line == line))
            .is_some_and(|h| h.quote == quote);
        if !still_there {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.marks.extract_edit = None;
            }
            self.pdf_reload();
            self.say("Highlights file changed: click the highlight again".into(), false);
            return;
        }
        let fallback = Some(self.focus.as_str());
        let result = delve::write::extract_claim(&self.dir, &self.graph, &name, line, &typed, fallback).map(|(_, change)| change);
        if self.done(result) {
            if let Some(pane) = self.pdf_pane.pane.as_mut() {
                pane.marks.extract_edit = None;
            }
        }
    }

    /// Draws the extract composer rows inside `strip`.
    pub(super) fn pdf_extract_strip_quads(&mut self, gpu: &Gpu, strip: Rect, cite_page: &str, pad: f32, avail: f32) -> Vec<Quad> {
        let hint_str = if strip.w < 580.0 { "Enter · Esc" } else { "Enter create · Esc cancel" };
        let work_title = self.pdf_pane.pane.as_ref().and_then(|p| {
            self.graph
                .thoughts
                .values()
                .filter(|t| t.what == delve::graph::What::Work && t.file.trim() == p.name)
                .min_by(|a, b| a.id.cmp(&b.id))
                .map(|w| w.title.clone())
        });
        let base_head = format!("Extract claim · {cite_page}");
        let head_text = match work_title {
            Some(w) if strip.w >= 580.0 => format!("{base_head} · under {w}"),
            _ => base_head,
        };
        self.pdf_strip_input_quads(gpu, strip, pad, avail, &head_text, hint_str, EXTRACT_PLACEHOLDER, true)
    }

    /// Shared two-row inline input drawer inside the docked highlight strip
    /// (used by both `N` margin note and `E` extract claim).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pdf_strip_input_quads(
        &mut self,
        gpu: &Gpu,
        strip: Rect,
        pad: f32,
        avail: f32,
        head_text: &str,
        hint_str: &str,
        placeholder: &str,
        extract: bool,
    ) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let mut quads = Vec::new();
        let hint = self.text(gpu, hint_str, LOOK_HINT);
        let (head, _) = self.fitted(gpu, head_text, LOOK_HEAD, (avail - hint.w - 12.0).max(40.0));
        let y1 = strip.y + 8.0;
        self.put(&mut quads, &head, strip.x + pad, y1, t.ink, 1.0);
        self.put(&mut quads, &hint, strip.right() - pad - hint.w, y1 + (head.h - hint.h) / 2.0, t.ink2, 1.0);
        let b = Rect::new(strip.x + pad, strip.y + 30.0, avail, 32.0);
        quads.push(Quad::rounded(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), t.bench, 1.0));
        quads.push(Quad::outline(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), round(1.0).max(1.0), 0.0, t.accent_bright, 1.0));
        let text_h = self.text(gpu, "Ag", LOOK_BOX).h;
        let ty = b.y + (b.h - text_h) / 2.0;
        let text_x = b.x + 8.0;
        let avail_w = (b.w - 16.0).max(20.0);
        let geom = InputHit { rect: b, clip: Rect::new(text_x, b.y + 2.0, avail_w, b.h - 4.0), text_x, avail_w, look: LOOK_BOX };
        let phys = self.px(LOOK_BOX);
        let input = self.pdf_pane.pane.as_mut().and_then(|p| {
            if extract {
                p.marks.extract_edit.as_mut().map(|e| &mut e.input)
            } else {
                p.marks.note_edit.as_mut().map(|e| &mut e.input)
            }
        });
        if let Some(input) = input {
            input.sync_scroll(&mut self.text, phys, s, avail_w);
            let snap = input.clone();
            let style = InputStyle {
                look: LOOK_BOX,
                text_color: t.fg_bright,
                placeholder_color: t.muted,
                selection_color: t.text_selected,
                caret_color: t.accent_bright,
                caret_top: ty + 1.0,
                caret_h: (text_h - 2.0).max(12.0),
                text_y: Some(ty),
                placeholder_gap: 6.0,
                show_caret: true,
            };
            quads.extend(self.text_input_quads(gpu, &snap, &geom, placeholder, style));
        }
        quads
    }

    /// `shot --pdf ... extract:TITLE`: opens the extract composer with `TITLE` typed.
    pub(super) fn pdf_shot_extract_edit(&mut self, title: &str) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let picked = pane.marks.picked.as_ref().ok_or("--pdf extract: requires mark:LINE first")?;
        let (line, quote) = (picked.line, picked.quote.clone());
        pane.marks.note_edit = None;
        pane.marks.extract_edit = Some(ExtractEdit { input: TextInput::with_text(title), line, quote });
        self.pdf_ensure_picked_visible();
        Ok(())
    }

    /// `shot --pdf ... claim:ID`: sets `  claim: ID` in memory on the picked
    /// highlight without modifying the fixture file on disk.
    pub(super) fn pdf_shot_claim_saved(&mut self, id: &str) -> Result<(), String> {
        let pane = self.pdf_pane.pane.as_mut().ok_or("--pdf: no reader")?;
        let line = pane.marks.picked.as_ref().ok_or("--pdf claim: requires mark:LINE first")?.line;
        pane.marks.set_claim_in_memory(line, id);
        pane.marks.extract_edit = None;
        Ok(())
    }
}
