//! Range-delta transactions, byte-offset <-> cursor conversion, and remote cursor rendering.

use std::ops::Range;
use std::time::Instant;

use cosmic_text::{Buffer, Cursor, Edit, Selection};

use super::history::{CursorState, EditKind, UndoOp};
use super::BodyEdit;
use crate::text::{Bitmap, TextEngine};
use crate::theme::Rgb;

/// A UTF-8 byte-range text replacement emitted by every local edit and
/// replayed by `BodyEdit::apply_delta`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDelta {
    pub offset: usize,
    pub deleted_len: usize,
    pub inserted: String,
}

/// A remote peer's caret (and optional selection end) drawn beside the local
/// caret in `BodyEdit::draw`. Empty by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCursor {
    pub id: String,
    pub byte_offset: usize,
    pub selection_end: Option<usize>,
    pub label: String,
    pub colour: Rgb,
}

/// Alpha used for remote selection highlight tints.
const REMOTE_SEL_ALPHA: u8 = 64;

/// Total UTF-8 byte length of the `\n`-joined buffer lines.
pub(super) fn text_len(buffer: &Buffer) -> usize {
    if buffer.lines.is_empty() {
        return 0;
    }
    let chars: usize = buffer.lines.iter().map(|l| l.text().len()).sum();
    chars + buffer.lines.len() - 1
}

/// Starting byte offset of `line_i` in the `\n`-joined buffer text.
pub(super) fn line_start_offset(buffer: &Buffer, line_i: usize) -> usize {
    let mut pos = 0;
    for line in buffer.lines.iter().take(line_i) {
        pos += line.text().len() + 1;
    }
    pos
}

/// Converts a `cosmic_text::Cursor` into a UTF-8 byte offset in the `\n`-joined text.
pub(super) fn cursor_to_offset(buffer: &Buffer, cursor: Cursor) -> usize {
    if buffer.lines.is_empty() {
        return 0;
    }
    if cursor.line >= buffer.lines.len() {
        return text_len(buffer);
    }
    let start = line_start_offset(buffer, cursor.line);
    let col = cursor.index.min(buffer.lines[cursor.line].text().len());
    start + col
}

/// Converts a UTF-8 byte offset into a `cosmic_text::Cursor`, returning `None`
/// if `offset` is out of bounds or lands inside a multi-byte UTF-8 character.
pub(super) fn offset_to_cursor(buffer: &Buffer, offset: usize) -> Option<Cursor> {
    if buffer.lines.is_empty() {
        return (offset == 0).then_some(Cursor::new(0, 0));
    }
    let mut pos = 0;
    let last = buffer.lines.len() - 1;
    for (line_i, line) in buffer.lines.iter().enumerate() {
        let text = line.text();
        let line_end = pos + text.len();
        if offset <= line_end {
            let col = offset - pos;
            return text.is_char_boundary(col).then_some(Cursor::new(line_i, col));
        }
        if line_i == last {
            return None;
        }
        pos = line_end + 1;
    }
    None
}

/// Converts a byte offset into a valid `Cursor`, clamping out-of-range offsets
/// to the buffer end and snapping mid-character offsets down to a char boundary.
pub(super) fn offset_to_cursor_clamped(buffer: &Buffer, offset: usize) -> Cursor {
    if buffer.lines.is_empty() {
        return Cursor::new(0, 0);
    }
    let mut pos = 0;
    let last = buffer.lines.len() - 1;
    for (line_i, line) in buffer.lines.iter().enumerate() {
        let text = line.text();
        let line_end = pos + text.len();
        if offset <= line_end || line_i == last {
            let mut col = offset.saturating_sub(pos).min(text.len());
            while col > 0 && !text.is_char_boundary(col) {
                col -= 1;
            }
            return Cursor::new(line_i, col);
        }
        pos = line_end + 1;
    }
    Cursor::new(0, 0)
}

/// Validates `range` against `buffer` and returns `(start, end, deleted_text)`.
pub(super) fn extract_range(buffer: &Buffer, range: Range<usize>) -> Option<(Cursor, Cursor, String)> {
    if range.start > range.end {
        return None;
    }
    let start = offset_to_cursor(buffer, range.start)?;
    let end = offset_to_cursor(buffer, range.end)?;
    let mut deleted = String::with_capacity(range.end - range.start);
    if start.line == end.line {
        if let Some(line) = buffer.lines.get(start.line) {
            deleted.push_str(&line.text()[start.index..end.index]);
        }
    } else {
        deleted.push_str(&buffer.lines[start.line].text()[start.index..]);
        for line in &buffer.lines[(start.line + 1)..end.line] {
            deleted.push('\n');
            deleted.push_str(line.text());
        }
        deleted.push('\n');
        deleted.push_str(&buffer.lines[end.line].text()[..end.index]);
    }
    Some((start, end, deleted))
}

/// Adjusts a local byte offset `pos` after applying `delta`.
pub(super) fn adjust_offset(pos: usize, delta: &TextDelta) -> usize {
    let end = delta.offset.saturating_add(delta.deleted_len);
    if pos <= delta.offset {
        pos
    } else if pos >= end {
        pos - delta.deleted_len + delta.inserted.len()
    } else {
        delta.offset
    }
}

/// Orders two cursors into `(start, end)`.
fn order_cursors(a: Cursor, b: Cursor) -> (Cursor, Cursor) {
    if (a.line, a.index) <= (b.line, b.index) { (a, b) } else { (b, a) }
}

/// Draws translucent selection tints for any remote cursors with `selection_end`.
pub(super) fn draw_remote_selections(
    buffer: &Buffer,
    remote_cursors: &[RemoteCursor],
    left: i32,
    top: i32,
    bitmap: &mut Bitmap,
) {
    for rc in remote_cursors {
        let Some(sel_end) = rc.selection_end.filter(|&end| end != rc.byte_offset) else {
            continue;
        };
        let a = offset_to_cursor_clamped(buffer, rc.byte_offset);
        let b = offset_to_cursor_clamped(buffer, sel_end);
        let (start, end) = order_cursors(a, b);
        for run in buffer.layout_runs() {
            if run.line_i < start.line || run.line_i > end.line {
                continue;
            }
            let y0 = top + run.line_top as i32;
            let rh = run.line_height.round().max(1.0) as i32;
            for (rx, rw) in run.highlight(start, end) {
                let x0 = left + rx as i32;
                let w = rw.ceil().max(1.0) as i32;
                for dy in 0..rh {
                    for dx in 0..w {
                        bitmap.blend(x0 + dx, y0 + dy, rc.colour, REMOTE_SEL_ALPHA);
                    }
                }
            }
        }
    }
}

/// Draws vertical carets for remote cursors beside the local caret.
pub(super) fn draw_remote_carets(
    buffer: &Buffer,
    remote_cursors: &[RemoteCursor],
    left: i32,
    top: i32,
    caret_width: i32,
    bitmap: &mut Bitmap,
) {
    for rc in remote_cursors {
        let cursor = offset_to_cursor_clamped(buffer, rc.byte_offset);
        let Some((x, y, line)) = buffer.layout_runs().find_map(|run| {
            let x = run.cursor_position(&cursor)?;
            Some((x as i32, run.line_top as i32, run.line_height.round().max(1.0) as i32))
        }) else {
            continue;
        };
        for dy in 0..line {
            for dx in 0..caret_width {
                bitmap.blend(left + x + dx - 1, top + y + dy, rc.colour, 255);
            }
        }
    }
}

impl BodyEdit {
    pub(super) fn anchor_and_head(&self) -> Option<(Cursor, Cursor)> {
        let (start, end) = self.editor.selection_bounds()?;
        if start == end {
            return None;
        }
        let cursor = self.editor.cursor();
        match self.editor.selection() {
            Selection::Normal(_) if cursor == start => Some((end, start)),
            _ => Some((start, end)),
        }
    }

    pub(super) fn cursor_state(&self) -> CursorState {
        let cursor = self.editor.cursor();
        let anchor_head = self.anchor_and_head();
        self.editor.with_buffer(|buffer| {
            let cursor_off = cursor_to_offset(buffer, cursor);
            let selection = anchor_head.map(|(a, h)| (cursor_to_offset(buffer, a), cursor_to_offset(buffer, h)));
            CursorState { cursor: cursor_off, selection }
        })
    }

    pub(super) fn restore_cursor_state(&mut self, state: CursorState) {
        let (cursor, selection) = self.editor.with_buffer(|buffer| match state.selection {
            Some((a, h)) if a != h => {
                let ac = offset_to_cursor_clamped(buffer, a);
                let hc = offset_to_cursor_clamped(buffer, h);
                if ac != hc {
                    (hc, Selection::Normal(ac))
                } else {
                    (hc, Selection::None)
                }
            }
            _ => (offset_to_cursor_clamped(buffer, state.cursor), Selection::None),
        });
        self.editor.set_selection(selection);
        self.editor.set_cursor(cursor);
    }

    pub(super) fn apply_raw_replace(&mut self, start: Cursor, end: Cursor, inserted: &str) -> Cursor {
        self.editor.set_selection(Selection::None);
        if start != end {
            self.editor.delete_range(start, end);
        }
        let next = if inserted.is_empty() {
            start
        } else {
            self.editor.insert_at(start, inserted, None)
        };
        self.editor.set_cursor(next);
        self.editor.set_redraw(true);
        next
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn commit_edit(
        &mut self,
        engine: &mut TextEngine,
        range: Range<usize>,
        inserted: &str,
        before_override: Option<CursorState>,
        after_override: Option<CursorState>,
        kind: EditKind,
        now: Instant,
    ) -> Option<TextDelta> {
        let before = before_override.unwrap_or_else(|| self.cursor_state());
        let (start, end, deleted) = self.editor.with_buffer(|buffer| extract_range(buffer, range.clone()))?;
        let text_delta = TextDelta {
            offset: range.start,
            deleted_len: deleted.len(),
            inserted: inserted.to_string(),
        };
        if deleted.is_empty() && inserted.is_empty() {
            return Some(text_delta);
        }
        self.apply_raw_replace(start, end, inserted);
        let after = after_override.unwrap_or(CursorState {
            cursor: range.start + inserted.len(),
            selection: None,
        });
        self.restore_cursor_state(after);
        self.revision = self.revision.wrapping_add(1);
        self.history.record(UndoOp { forward: text_delta.clone(), deleted }, before, after, kind, now);
        self.settle(engine);
        Some(text_delta)
    }

    /// Replaces UTF-8 byte `range` with `inserted`, emitting its `TextDelta`
    /// and recording undo history. Returns `None` on invalid or out-of-bounds
    /// byte ranges without mutating the buffer.
    pub fn replace(&mut self, engine: &mut TextEngine, range: Range<usize>, inserted: &str) -> Option<TextDelta> {
        self.replace_at(engine, range, inserted, Instant::now())
    }

    /// Deterministic-clock version of [`Self::replace`] for grouped undo tests.
    pub fn replace_at(&mut self, engine: &mut TextEngine, range: Range<usize>, inserted: &str, now: Instant) -> Option<TextDelta> {
        self.commit_edit(engine, range, inserted, None, None, EditKind::Insert, now)
    }

    /// Replays a remote `TextDelta` without pushing onto local undo history.
    /// Adjusts the local cursor/selection cleanly and returns `false` on
    /// out-of-bounds or mid-UTF-8-char offsets.
    pub fn apply_delta(&mut self, engine: &mut TextEngine, text_delta: &TextDelta) -> bool {
        let Some(end_off) = text_delta.offset.checked_add(text_delta.deleted_len) else {
            return false;
        };
        let Some((start, end, _)) = self.editor.with_buffer(|buffer| extract_range(buffer, text_delta.offset..end_off)) else {
            return false;
        };
        let state = self.cursor_state();
        self.apply_raw_replace(start, end, &text_delta.inserted);
        let adjusted = CursorState {
            cursor: adjust_offset(state.cursor, text_delta),
            selection: state
                .selection
                .map(|(a, h)| (adjust_offset(a, text_delta), adjust_offset(h, text_delta)))
                .filter(|(a, h)| a != h),
        };
        self.restore_cursor_state(adjusted);
        self.revision = self.revision.wrapping_add(1);
        self.history.rebase_remote(text_delta);
        self.settle(engine);
        true
    }
}
