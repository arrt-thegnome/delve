//! Reusable single-line IME-safe text input (`TextInput`): UTF-8 caret,
//! Shift/mouse selection, word jumps, Ctrl+A/C/X/V, horizontal scrolling,
//! and clipped theme-role rendering shared by Find/Add/Rename/`/`/`?`,
//! Navigator Chat, and the in-note `Ctrl+F` bar.

use std::ops::Range;
use winit::keyboard::{Key, NamedKey};

use super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::{Look, TextEngine};
use crate::theme::Rgb;

/// Selection highlight alpha behind bright input text (>= 7:1 contrast across themes).
const SELECTION_ALPHA: f32 = 0.28;
/// Caret width in logical pixels (still, never blinks).
const CARET_W: f32 = 2.0;
/// Maximum physical text width rasterized whole before slicing to the viewport.
const WHOLE_TEXT_MAX_PX: f32 = 4096.0;

/// What a single key press did to a [`TextInput`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    Ignored,
    Changed,
    Moved,
    Copy(String),
    Cut(String),
}

/// Geometry recorded while drawing a [`TextInput`] for clipping and mouse hit-testing.
#[derive(Debug, Clone, Copy)]
pub struct InputHit {
    pub rect: Rect,
    pub clip: Rect,
    pub text_x: f32,
    pub avail_w: f32,
    pub look: Look,
}

impl InputHit {
    pub fn mouse_down(self, input: &mut TextInput, engine: &mut TextEngine, physical: Look, scale: f32, lx: f32) {
        input.mouse_down(engine, physical, scale, self.text_x, self.avail_w, lx);
    }
    pub fn drag(self, input: &mut TextInput, engine: &mut TextEngine, physical: Look, scale: f32, lx: f32) -> bool {
        input.drag_to_x(engine, physical, scale, self.text_x, self.avail_w, lx)
    }
    pub fn click(self, input: &mut TextInput, engine: &mut TextEngine, physical: Look, scale: f32, lx: f32) {
        input.set_cursor_at_x(engine, physical, scale, self.text_x, self.avail_w, lx);
    }
}

/// Visual parameters for [`Scene::text_input_quads`] (all colours from `Theme`).
#[derive(Debug, Clone, Copy)]
pub struct InputStyle {
    pub look: Look,
    pub text_color: Rgb,
    pub placeholder_color: Rgb,
    pub selection_color: Rgb,
    pub caret_color: Rgb,
    pub caret_top: f32,
    pub caret_h: f32,
    pub text_y: Option<f32>,
    pub placeholder_gap: f32,
    pub show_caret: bool,
}

/// Reusable single-line, UTF-8/IME-safe text input state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextInput {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
    scroll_x: f32,
    dragging: bool,
}

impl TextInput {
    pub fn new() -> Self { Self::default() }

    pub fn with_text(text: impl Into<String>) -> Self {
        let text = text.into();
        let cursor = text.len();
        Self { text, cursor, anchor: None, scroll_x: 0.0, dragging: false }
    }

    pub fn as_str(&self) -> &str { &self.text }
    pub fn is_empty(&self) -> bool { self.text.is_empty() }
    pub fn cursor(&self) -> usize { self.cursor }
    pub fn scroll_x(&self) -> f32 { self.scroll_x }
    pub fn is_dragging(&self) -> bool { self.dragging }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = None;
        self.scroll_x = 0.0;
        self.dragging = false;
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.cursor = self.text.len();
        self.anchor = None;
        self.scroll_x = 0.0;
        self.dragging = false;
    }

    pub fn selected_range(&self) -> Option<Range<usize>> {
        let a = self.anchor?;
        (a != self.cursor).then(|| a.min(self.cursor)..a.max(self.cursor))
    }

    pub fn selected_text(&self) -> Option<&str> {
        self.selected_range().map(|r| &self.text[r])
    }

    pub fn clear_selection(&mut self) { self.anchor = None; }

    pub fn select_all(&mut self) {
        if self.text.is_empty() {
            self.anchor = None;
            self.cursor = 0;
        } else {
            self.anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    /// Selects by char indices (`start` anchor to `end` caret; equal collapses to caret).
    pub fn select_chars(&mut self, start: usize, end: usize) {
        let byte_of = |idx: usize| self.text.char_indices().nth(idx).map_or(self.text.len(), |(b, _)| b);
        let (a, b) = (byte_of(start), byte_of(end));
        self.cursor = b;
        self.anchor = (a != b).then_some(a);
    }

    fn delete_selection(&mut self) -> bool {
        let Some(range) = self.selected_range() else { return false };
        self.text.drain(range.clone());
        self.cursor = range.start;
        self.anchor = None;
        true
    }

    fn move_cursor(&mut self, next: usize, shift: bool) {
        if shift {
            self.anchor.get_or_insert(self.cursor);
            self.cursor = next;
            if self.anchor == Some(self.cursor) { self.anchor = None; }
        } else {
            self.anchor = None;
            self.cursor = next;
        }
    }

    /// Inserts normalized single-line text at the caret (replacing any active
    /// selection), collapsing whitespace runs and dropping control characters.
    pub fn insert_single_line(&mut self, raw: &str) -> bool {
        let removed = self.delete_selection();
        let mut clean = String::with_capacity(raw.len());
        let mut prev_space = false;
        for c in raw.chars() {
            if c.is_whitespace() {
                if !prev_space { clean.push(' '); prev_space = true; }
            } else if !c.is_control() {
                clean.push(c);
                prev_space = false;
            }
        }
        let before_space = self.cursor > 0 && self.text[..self.cursor].ends_with(' ');
        if clean.starts_with(' ') && (before_space || (self.cursor == 0 && self.text.is_empty())) { clean.remove(0); }
        if clean.len() > 1 && clean.ends_with(' ') && self.text[self.cursor..].starts_with(' ') { clean.pop(); }
        if clean.is_empty() { return removed; }
        self.text.insert_str(self.cursor, &clean);
        self.cursor += clean.len();
        self.anchor = None;
        true
    }

    /// Handles a single key press. Callers guard `alt` so Alt-navigation still works.
    pub fn key(&mut self, key: &Key, text: Option<&str>, ctrl: bool, shift: bool, paste: &dyn Fn() -> Option<String>) -> InputAction {
        match key {
            Key::Named(NamedKey::ArrowLeft) => {
                if !shift && !ctrl {
                    if let Some(r) = self.selected_range() { self.cursor = r.start; self.anchor = None; return InputAction::Moved; }
                }
                let next = if ctrl { prev_word(&self.text, self.cursor) } else { prev_char(&self.text, self.cursor) };
                self.move_cursor(next, shift);
                InputAction::Moved
            }
            Key::Named(NamedKey::ArrowRight) => {
                if !shift && !ctrl {
                    if let Some(r) = self.selected_range() { self.cursor = r.end; self.anchor = None; return InputAction::Moved; }
                }
                let next = if ctrl { next_word(&self.text, self.cursor) } else { next_char(&self.text, self.cursor) };
                self.move_cursor(next, shift);
                InputAction::Moved
            }
            Key::Named(NamedKey::Home) => { self.move_cursor(0, shift); InputAction::Moved }
            Key::Named(NamedKey::End) => { self.move_cursor(self.text.len(), shift); InputAction::Moved }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("a") => { self.select_all(); InputAction::Moved }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("c") => {
                self.selected_text().map_or(InputAction::Ignored, |s| InputAction::Copy(s.to_string()))
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("x") => match self.selected_text().map(str::to_string) {
                Some(sel) => { self.delete_selection(); InputAction::Cut(sel) }
                None => InputAction::Ignored,
            },
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("v") => {
                if paste().is_some_and(|p| self.insert_single_line(&p)) { InputAction::Changed } else { InputAction::Moved }
            }
            Key::Named(NamedKey::Backspace) => {
                if self.delete_selection() { return InputAction::Changed; }
                if self.cursor == 0 { return InputAction::Moved; }
                let start = if ctrl { prev_word(&self.text, self.cursor) } else { prev_char(&self.text, self.cursor) };
                self.text.drain(start..self.cursor);
                self.cursor = start;
                self.anchor = None;
                InputAction::Changed
            }
            Key::Named(NamedKey::Delete) => {
                if self.delete_selection() { return InputAction::Changed; }
                if self.cursor >= self.text.len() { return InputAction::Moved; }
                let end = if ctrl { next_word(&self.text, self.cursor) } else { next_char(&self.text, self.cursor) };
                self.text.drain(self.cursor..end);
                self.anchor = None;
                InputAction::Changed
            }
            _ => match text.filter(|t| !ctrl && !t.chars().any(char::is_control)) {
                Some(typed) if self.insert_single_line(typed) => InputAction::Changed,
                Some(_) => InputAction::Moved,
                None => InputAction::Ignored,
            },
        }
    }

    /// Updates `scroll_x` so the caret stays visible within `[0, avail_w]`.
    pub fn sync_scroll(&mut self, engine: &mut TextEngine, physical: Look, scale: f32, avail_w: f32) {
        let avail = avail_w.max(4.0);
        let total_w = measure_logical(engine, &self.text, physical, scale);
        if total_w <= avail {
            self.scroll_x = 0.0;
            return;
        }
        let caret_w = measure_logical(engine, &self.text[..self.cursor], physical, scale);
        if caret_w < self.scroll_x {
            self.scroll_x = caret_w;
        } else if caret_w > self.scroll_x + avail {
            self.scroll_x = caret_w - avail;
        }
        self.scroll_x = self.scroll_x.clamp(0.0, (total_w - avail).max(0.0));
    }

    /// Maps logical `target_x` (relative to text start, after `scroll_x`) to the nearest UTF-8 boundary.
    pub fn offset_at_x(&self, engine: &mut TextEngine, physical: Look, scale: f32, target_x: f32) -> usize {
        if target_x <= 0.0 || self.text.is_empty() {
            return 0;
        }
        if target_x >= measure_logical(engine, &self.text, physical, scale) {
            return self.text.len();
        }
        let mut bounds: Vec<usize> = self.text.char_indices().map(|(i, _)| i).collect();
        bounds.push(self.text.len());
        let (mut lo, mut hi) = (0usize, bounds.len() - 1);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if measure_logical(engine, &self.text[..bounds[mid]], physical, scale) <= target_x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let w_lo = measure_logical(engine, &self.text[..bounds[lo]], physical, scale);
        let w_hi = measure_logical(engine, &self.text[..bounds[hi]], physical, scale);
        if (target_x - w_lo) <= (w_hi - target_x) { bounds[lo] } else { bounds[hi] }
    }

    pub fn set_cursor_at_x(&mut self, engine: &mut TextEngine, physical: Look, scale: f32, text_x: f32, avail_w: f32, lx: f32) {
        self.cursor = self.offset_at_x(engine, physical, scale, (lx - text_x) + self.scroll_x);
        self.anchor = None;
        self.sync_scroll(engine, physical, scale, avail_w);
    }

    pub fn mouse_down(&mut self, engine: &mut TextEngine, physical: Look, scale: f32, text_x: f32, avail_w: f32, lx: f32) {
        let at = self.offset_at_x(engine, physical, scale, (lx - text_x) + self.scroll_x);
        self.cursor = at;
        self.anchor = Some(at);
        self.dragging = true;
        self.sync_scroll(engine, physical, scale, avail_w);
    }

    pub fn drag_to_x(&mut self, engine: &mut TextEngine, physical: Look, scale: f32, text_x: f32, avail_w: f32, lx: f32) -> bool {
        if !self.dragging {
            return false;
        }
        self.cursor = self.offset_at_x(engine, physical, scale, ((lx - text_x) + self.scroll_x).max(0.0));
        self.sync_scroll(engine, physical, scale, avail_w);
        true
    }

    pub fn mouse_up(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        if self.anchor == Some(self.cursor) {
            self.anchor = None;
        }
        true
    }
}

fn prev_char(s: &str, pos: usize) -> usize {
    s[..pos].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_char(s: &str, pos: usize) -> usize {
    if pos >= s.len() { s.len() } else { pos + s[pos..].chars().next().map_or(0, char::len_utf8) }
}

fn prev_word(s: &str, mut i: usize) -> usize {
    while let Some((p, c)) = s[..i].char_indices().next_back().filter(|(_, c)| c.is_whitespace()) {
        let _ = c;
        i = p;
    }
    while let Some((p, c)) = s[..i].char_indices().next_back().filter(|(_, c)| !c.is_whitespace()) {
        let _ = c;
        i = p;
    }
    i
}

fn next_word(s: &str, mut i: usize) -> usize {
    while let Some(c) = s[i..].chars().next().filter(|c| c.is_whitespace()) {
        i += c.len_utf8();
    }
    while let Some(c) = s[i..].chars().next().filter(|c| !c.is_whitespace()) {
        i += c.len_utf8();
    }
    i
}

fn measure_logical(engine: &mut TextEngine, text: &str, physical: Look, scale: f32) -> f32 {
    if text.is_empty() { 0.0 } else { engine.measure(text, physical) / scale.max(0.01) }
}

impl Scene {
    /// Renders a single-line [`TextInput`] strictly clipped inside `geom.clip`:
    /// selection highlight (translucent theme role), scrolled text or empty
    /// placeholder, and a crisp still 2 px caret.
    pub(super) fn text_input_quads(&mut self, gpu: &Gpu, input: &TextInput, geom: &InputHit, placeholder: &str, style: InputStyle) -> Vec<Quad> {
        let (clip_rect, text_x, avail_w, s) = (geom.clip, geom.text_x, geom.avail_w, self.scale);
        let physical = self.px(style.look);
        let clip = |q: Quad| q.clipped((clip_rect.x * s).round(), (clip_rect.y * s).round(), (clip_rect.w.max(1.0) * s).round(), (clip_rect.h.max(1.0) * s).round());
        let mut quads = Vec::new();
        if input.is_empty() {
            if !placeholder.is_empty() {
                let shown = self.text(gpu, placeholder, style.look);
                let draw_y = style.text_y.unwrap_or_else(|| clip_rect.y + (clip_rect.h - shown.h) / 2.0);
                #[cfg(test)]
                self.note_put(&shown);
                quads.push(clip(Quad::picture(((text_x + style.placeholder_gap) * s).round(), (draw_y * s).round(), shown.w * s, shown.h * s, &shown.picture, style.placeholder_color, 1.0)));
            }
            if style.show_caret {
                let cx = text_x.clamp(clip_rect.x, (clip_rect.right() - CARET_W).max(clip_rect.x));
                quads.push(clip(Quad::solid(cx * s, style.caret_top * s, CARET_W * s, style.caret_h * s, style.caret_color, 1.0)));
            }
            return quads;
        }
        if let Some(range) = input.selected_range() {
            let x0 = text_x + measure_logical(&mut self.text, &input.as_str()[..range.start], physical, s) - input.scroll_x();
            let x1 = text_x + measure_logical(&mut self.text, &input.as_str()[..range.end], physical, s) - input.scroll_x();
            let (left, right) = (x0.max(clip_rect.x), x1.min(clip_rect.right()));
            if right > left {
                quads.push(clip(Quad::solid(left * s, style.caret_top * s, (right - left) * s, style.caret_h * s, style.selection_color, SELECTION_ALPHA)));
            }
        }
        let (slice, start_off) = if self.text.measure(input.as_str(), physical) <= WHOLE_TEXT_MAX_PX {
            (input.as_str().to_string(), 0.0)
        } else {
            let vs = input.offset_at_x(&mut self.text, physical, s, (input.scroll_x() - 32.0).max(0.0));
            let ve = input.offset_at_x(&mut self.text, physical, s, input.scroll_x() + avail_w + 32.0);
            (input.as_str()[vs..ve].to_string(), measure_logical(&mut self.text, &input.as_str()[..vs], physical, s))
        };
        let shown = self.text(gpu, &slice, style.look);
        let draw_y = style.text_y.unwrap_or_else(|| clip_rect.y + (clip_rect.h - shown.h) / 2.0);
        #[cfg(test)]
        self.note_put(&shown);
        quads.push(clip(Quad::picture(((text_x + start_off - input.scroll_x()) * s).round(), (draw_y * s).round(), shown.w * s, shown.h * s, &shown.picture, style.text_color, 1.0)));
        if style.show_caret {
            let off = measure_logical(&mut self.text, &input.as_str()[..input.cursor()], physical, s);
            let cx = (text_x + off - input.scroll_x() + if off > 0.0 { 1.0 } else { 0.0 }).clamp(clip_rect.x, (clip_rect.right() - CARET_W).max(clip_rect.x));
            quads.push(clip(Quad::solid(cx * s, style.caret_top * s, CARET_W * s, style.caret_h * s, style.caret_color, 1.0)));
        }
        quads
    }
}

#[cfg(test)]
#[path = "text_input_tests.rs"]
mod tests;
