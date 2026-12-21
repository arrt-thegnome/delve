//! Writing a thought's text in the window (Ctrl+E): a multi-line editor on
//! cosmic-text's `Editor`, with a range-delta transaction core, grouped
//! undo/redo, Markdown list/quote ergonomics, mouse selection, and a pick list
//! of thought names after `[[`.
//!
//! This holds the text, the cursor, the edit history and the pick list.
//! Saving, file-level undo and drawing it on screen are the scene's
//! (`src/scene/edit_pane.rs`); keys are `src/app.rs`'s.

use std::ops::Range;
use std::time::Instant;

use cosmic_text::{Action, Buffer, Cursor, Edit, Editor, Metrics, Motion, Selection, Shaping};

use crate::text::{self, TextEngine};

mod delta;
mod ergonomics;
mod find;
mod history;
mod markdown;
mod render;
#[cfg(test)]
mod tests;

pub use delta::{RemoteCursor, TextDelta};

use find::EditFind;
use history::{EditHistory, EditKind};
use markdown::StyleKey;
use render::DrawCache;

/// Longest name the pick list looks for; past that, `[[` was just text.
const PICK_MAX: usize = 80;

pub struct BodyEdit {
    /// The thought being written.
    pub id: String,
    /// The whole file as it was when editing started: saving refuses if
    /// the file isn't this any more.
    pub since: String,
    /// The text when editing started, to tell whether anything changed.
    start: String,
    editor: Editor<'static>,
    /// Text size and wrap width the buffer is laid out for (physical).
    laid_out: (f32, f32),
    /// The `[[` the pick list was put away for (Esc): its line and byte.
    dismissed: Option<(usize, usize)>,
    /// The pick list's chosen row.
    pub chosen: usize,
    /// The file changed on disk, so the last save was refused.
    pub conflict: bool,
    /// Ctrl+S was pressed once after a refusal: the next one saves anyway.
    pub confirm: bool,
    /// Why the last save failed for a reason saving anyway can't fix (the
    /// thought is gone, its frontmatter broke). The next Esc keeps a copy.
    pub failed: Option<String>,
    /// Monotonic edit counter bumped on every applied mutation.
    revision: u64,
    /// In-editor grouped undo/redo stack.
    history: EditHistory,
    /// Optional remote peer carets/selections drawn beside the local caret.
    pub remote_cursors: Vec<RemoteCursor>,
    /// In-note `Ctrl+F` find state.
    find: EditFind,
    /// Cache key for lazy per-line Markdown restyling.
    style_key: Option<StyleKey>,
    /// Cached rasterized editor bitmap for unchanged frames.
    draw_cache: Option<DrawCache>,
    draw_generation: u64,
    cache_hits: u64,
}

/// Where text that couldn't be saved is kept: `~/.local/state/delve/unsaved`.
pub fn unsaved_dir() -> std::path::PathBuf {
    delve_base::state::home().join("delve/unsaved")
}

/// The text with no trailing blank lines: two texts that differ only there
/// are the same text.
fn normal(text: &str) -> &str {
    text.trim_end()
}

impl BodyEdit {
    /// Starts editing `body` (the text under the frontmatter of `since`),
    /// with the cursor at its end.
    pub fn new(engine: &mut TextEngine, id: &str, since: &str, body: &str, size: f32, width: f32) -> BodyEdit {
        // The notes' own face (a look's printout), else the reading face.
        let name = engine.notes_name();
        let (fonts, _) = engine.parts();
        let mut buffer = Buffer::new(fonts, Metrics::new(size, (size * 1.55).round()));
        buffer.set_size(Some(width.max(40.0)), None);
        // The editor's lines end in "\n", so a CRLF file isn't "changed" by opening it.
        let start = normal(&body.replace("\r\n", "\n")).to_string();
        buffer.set_text(body.trim_end_matches(['\n', '\r']), &text::plain_attrs(&name), Shaping::Advanced, None);
        let mut editor = Editor::new(buffer);
        editor.shape_as_needed(fonts, false);
        let mut edit = BodyEdit {
            id: id.to_string(),
            since: since.to_string(),
            start,
            editor,
            laid_out: (size, width),
            dismissed: None,
            chosen: 0,
            conflict: false,
            confirm: false,
            failed: None,
            revision: 0,
            history: EditHistory::default(),
            remote_cursors: Vec::new(),
            find: EditFind::default(),
            style_key: None,
            draw_cache: None,
            draw_generation: 0,
            cache_hits: 0,
        };
        edit.act(engine, Action::Motion(Motion::BufferEnd));
        edit
    }

    /// The text as it is now.
    pub fn text(&self) -> String {
        self.editor.with_buffer(|buffer| buffer.lines.iter().map(|line| line.text()).collect::<Vec<_>>().join("\n"))
    }

    /// Monotonic counter bumped on every applied mutation (local or remote).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// True when the text differs from where editing started.
    pub fn changed(&self) -> bool {
        normal(&self.text()) != self.start
    }

    /// Keeps the text in `folder` (`unsaved_dir`), for when it can't be
    /// saved where it belongs. Returns where it went.
    pub fn keep_copy(&self, folder: &std::path::Path) -> Result<std::path::PathBuf, String> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let path = folder.join(format!("{}-{stamp}.md", self.id));
        std::fs::create_dir_all(folder).and_then(|_| std::fs::write(&path, self.text())).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// Lays the text out again for a new size or width (physical pixels).
    pub fn fit(&mut self, engine: &mut TextEngine, size: f32, width: f32) {
        if self.laid_out == (size, width) {
            return;
        }
        self.laid_out = (size, width);
        let (fonts, _) = engine.parts();
        self.editor.with_buffer_mut(|buffer| {
            buffer.set_metrics_and_size(Metrics::new(size, (size * 1.55).round()), Some(width.max(40.0)), None);
        });
        self.editor.shape_as_needed(fonts, false);
    }

    fn act(&mut self, engine: &mut TextEngine, action: Action) {
        let (fonts, _) = engine.parts();
        self.editor.action(fonts, action);
        self.settle(engine);
    }

    /// Lays out what changed, and forgets a put-away pick list once the
    /// cursor has left its `[[`.
    pub(super) fn settle(&mut self, engine: &mut TextEngine) {
        let (fonts, _) = engine.parts();
        self.editor.shape_as_needed(fonts, false);
        if self.editor.cursor_position().is_none() {
            let cursor = self.editor.cursor();
            self.editor.with_buffer_mut(|buffer| buffer.shape_until_cursor(fonts, cursor, false));
        }
        let at = self.pick_at().map(|(c, _)| (c.line, c.index));
        if at != self.dismissed {
            self.dismissed = None;
        }
        self.sync_find();
    }

    // ---- navigation, editing & mouse selection ----

    /// Moves the cursor; with `select`, the selection grows from where the
    /// cursor was.
    pub fn motion(&mut self, engine: &mut TextEngine, motion: Motion, select: bool) {
        match (select, self.editor.selection()) {
            (true, Selection::None) => {
                let cursor = self.editor.cursor();
                self.editor.set_selection(Selection::Normal(cursor));
            }
            (true, _) => {}
            (false, _) => self.editor.set_selection(Selection::None),
        }
        self.act(engine, Action::Motion(motion));
    }

    /// Types text where the cursor is, over any selection. Line breaks are
    /// kept (dictation and paste); other control characters aren't.
    pub fn insert(&mut self, engine: &mut TextEngine, typed: &str) {
        let clean: String = typed.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect();
        if clean.is_empty() {
            return;
        }
        let range = self.active_or_cursor_range();
        self.commit_edit(engine, range, &clean, None, None, EditKind::Insert, Instant::now());
        self.chosen = 0;
    }

    fn active_or_cursor_range(&self) -> Range<usize> {
        let sel = self.editor.selection_bounds();
        let cursor = self.editor.cursor();
        self.editor.with_buffer(|buffer| {
            if let Some((start, end)) = sel.filter(|(s, e)| s != e) {
                delta::cursor_to_offset(buffer, start)..delta::cursor_to_offset(buffer, end)
            } else {
                let off = delta::cursor_to_offset(buffer, cursor);
                off..off
            }
        })
    }

    /// Backspace; with `word`, the word before the cursor.
    pub fn backspace(&mut self, engine: &mut TextEngine, word: bool) {
        let before = self.cursor_state();
        let has_sel = self.editor.selection_bounds().is_some_and(|(s, e)| s != e);
        if word && !has_sel {
            self.editor.set_selection(Selection::None);
            self.motion(engine, Motion::LeftWord, true);
        }
        let range = if let Some((start, end)) = self.editor.selection_bounds().filter(|(s, e)| s != e) {
            self.editor.with_buffer(|buffer| delta::cursor_to_offset(buffer, start)..delta::cursor_to_offset(buffer, end))
        } else {
            let cursor = self.editor.cursor();
            let Some(range) = self.editor.with_buffer(|buffer| {
                let end_off = delta::cursor_to_offset(buffer, cursor);
                if cursor.index > 0 {
                    let prev_col = buffer.lines[cursor.line].text()[..cursor.index].char_indices().next_back().map_or(0, |(i, _)| i);
                    let start_off = delta::line_start_offset(buffer, cursor.line) + prev_col;
                    Some(start_off..end_off)
                } else if cursor.line > 0 {
                    Some((end_off - 1)..end_off)
                } else {
                    None
                }
            }) else {
                self.editor.set_selection(Selection::None);
                return;
            };
            range
        };
        self.commit_edit(engine, range, "", Some(before), None, EditKind::Delete, Instant::now());
        self.chosen = 0;
    }

    /// Delete; with `word`, the word after the cursor.
    pub fn delete(&mut self, engine: &mut TextEngine, word: bool) {
        let before = self.cursor_state();
        let has_sel = self.editor.selection_bounds().is_some_and(|(s, e)| s != e);
        if word && !has_sel {
            self.editor.set_selection(Selection::None);
            self.motion(engine, Motion::RightWord, true);
        }
        let range = if let Some((start, end)) = self.editor.selection_bounds().filter(|(s, e)| s != e) {
            self.editor.with_buffer(|buffer| delta::cursor_to_offset(buffer, start)..delta::cursor_to_offset(buffer, end))
        } else {
            let cursor = self.editor.cursor();
            let Some(range) = self.editor.with_buffer(|buffer| {
                let start_off = delta::cursor_to_offset(buffer, cursor);
                let line_text = buffer.lines.get(cursor.line)?.text();
                if cursor.index < line_text.len() {
                    let ch = line_text[cursor.index..].chars().next()?;
                    Some(start_off..(start_off + ch.len_utf8()))
                } else if cursor.line + 1 < buffer.lines.len() {
                    Some(start_off..(start_off + 1))
                } else {
                    None
                }
            }) else {
                self.editor.set_selection(Selection::None);
                return;
            };
            range
        };
        self.commit_edit(engine, range, "", Some(before), None, EditKind::Delete, Instant::now());
    }

    pub fn select_all(&mut self, engine: &mut TextEngine) {
        self.editor.set_selection(Selection::None);
        self.act(engine, Action::Motion(Motion::BufferStart));
        let cursor = self.editor.cursor();
        self.editor.set_selection(Selection::Normal(cursor));
        self.act(engine, Action::Motion(Motion::BufferEnd));
    }

    /// The selected text, if any.
    pub fn selected(&self) -> Option<String> {
        self.editor.copy_selection().filter(|s| !s.is_empty())
    }

    /// Takes the selection out (after a copy, for Ctrl+X).
    pub fn delete_selection(&mut self, engine: &mut TextEngine) {
        let Some((start, end)) = self.editor.selection_bounds().filter(|(s, e)| s != e) else {
            return;
        };
        let range = self.editor.with_buffer(|buffer| delta::cursor_to_offset(buffer, start)..delta::cursor_to_offset(buffer, end));
        self.commit_edit(engine, range, "", None, None, EditKind::Delete, Instant::now());
    }

    /// A click at (x, y) in the text's own pixels: the cursor goes there.
    pub fn click(&mut self, engine: &mut TextEngine, x: f32, y: f32) {
        self.act(engine, Action::Click { x: x as i32, y: y as i32 });
    }

    /// Double-click at (x, y) in the text's own pixels: selects the word there.
    pub fn double_click(&mut self, engine: &mut TextEngine, x: f32, y: f32) {
        self.act(engine, Action::DoubleClick { x: x as i32, y: y as i32 });
    }

    /// Triple-click at (x, y) in the text's own pixels: selects the line there.
    pub fn triple_click(&mut self, engine: &mut TextEngine, x: f32, y: f32) {
        self.act(engine, Action::TripleClick { x: x as i32, y: y as i32 });
    }

    /// Drag to (x, y) in the text's own pixels: extends the active selection.
    pub fn drag(&mut self, engine: &mut TextEngine, x: f32, y: f32) {
        self.act(engine, Action::Drag { x: x as i32, y: y as i32 });
    }

    /// Puts the cursor at a line and column (characters), kept inside the text.
    pub fn cursor_to(&mut self, engine: &mut TextEngine, line: usize, column: usize) {
        let cursor = self.editor.with_buffer(|buffer| {
            let line = line.min(buffer.lines.len().saturating_sub(1));
            let text = buffer.lines.get(line).map(|l| l.text()).unwrap_or("");
            let index = text.char_indices().nth(column).map(|(i, _)| i).unwrap_or(text.len());
            Cursor::new(line, index)
        });
        self.editor.set_selection(Selection::None);
        self.editor.set_cursor(cursor);
        self.settle(engine);
    }

    // ---- the pick list after `[[` ----

    fn pick_at(&self) -> Option<(Cursor, String)> {
        let cursor = self.editor.cursor();
        self.editor.with_buffer(|buffer| {
            let line = buffer.lines.get(cursor.line)?.text();
            let before = line.get(..cursor.index)?;
            let open = before.rfind("[[")?;
            let typed = &before[open + 2..];
            if typed.contains(['[', ']']) || typed.chars().count() > PICK_MAX {
                return None;
            }
            if before[..open].matches('`').count() % 2 == 1 {
                return None;
            }
            let fences = buffer.lines[..cursor.line].iter().filter(|l| l.text().trim_start().starts_with("```") || l.text().trim_start().starts_with("~~~")).count();
            if fences % 2 == 1 {
                return None;
            }
            Some((Cursor::new(cursor.line, open), typed.to_string()))
        })
    }

    /// The name typed after `[[`, while the pick list is open.
    pub fn pick_query(&self) -> Option<String> {
        let (at, typed) = self.pick_at()?;
        (self.dismissed != Some((at.line, at.index))).then_some(typed)
    }

    /// The list is on files: a `!` comes just before its `[[` (`![[name]]`,
    /// a file in the library's `files/`). Choosing then writes the file's
    /// name the same way, and the `!` stays.
    pub fn pick_embed(&self) -> bool {
        let Some((at, _)) = self.pick_at() else { return false };
        self.editor.with_buffer(|buffer| buffer.lines.get(at.line).is_some_and(|l| l.text()[..at.index].ends_with('!')))
    }

    /// Esc on the list: it goes, and the text stays as typed.
    pub fn pick_dismiss(&mut self) {
        if let Some((at, _)) = self.pick_at() {
            self.dismissed = Some((at.line, at.index));
        }
    }

    /// Enter on a name: `[[` and what was typed become `[[Exact Title]]`
    /// (taking a `]]` just after the cursor along, if it was typed already).
    pub fn pick_choose(&mut self, engine: &mut TextEngine, title: &str) {
        let Some((at, _)) = self.pick_at() else { return };
        let cursor = self.editor.cursor();
        let range = self.editor.with_buffer(|buffer| {
            let closing = buffer.lines[cursor.line].text()[cursor.index..].starts_with("]]");
            let end = Cursor::new(cursor.line, cursor.index + if closing { 2 } else { 0 });
            delta::cursor_to_offset(buffer, at)..delta::cursor_to_offset(buffer, end)
        });
        self.commit_edit(engine, range, &format!("[[{title}]]"), None, None, EditKind::Atomic, Instant::now());
        self.chosen = 0;
    }

    // ---- where things are, and drawing ----

    /// The cursor's left, top and line height, in the text's own pixels.
    pub fn cursor_at(&self) -> Option<(f32, f32, f32)> {
        let (x, y) = self.editor.cursor_position()?;
        let height = self.editor.with_buffer(|buffer| buffer.metrics().line_height);
        Some((x as f32, y as f32, height))
    }

    /// The text's whole height, in its own pixels.
    pub fn height(&self) -> f32 {
        self.editor.with_buffer(|buffer| buffer.layout_runs().map(|run| run.line_top + run.line_height).fold(buffer.metrics().line_height, f32::max))
    }

    // ---- selecting a place from outside (plan 9.3d) ----

    /// Selects `range`, byte offsets into `text()` (kept inside it and on
    /// char boundaries), with the cursor at its end; an empty range puts
    /// the cursor there with nothing selected. Changes no text and no
    /// history; the scene scrolls it into view (`edit_follow`).
    pub fn select_bytes(&mut self, engine: &mut TextEngine, range: Range<usize>) {
        let (start, end) = self.editor.with_buffer(|buffer| {
            (delta::offset_to_cursor_clamped(buffer, range.start), delta::offset_to_cursor_clamped(buffer, range.end.max(range.start)))
        });
        self.editor.set_cursor(end);
        self.editor.set_selection(if start == end { Selection::None } else { Selection::Normal(start) });
        self.settle(engine);
    }
}
