//! Markdown writing ergonomics: list and blockquote continuation on `Enter`,
//! and 2-space indent/outdent on `Tab` / `Shift+Tab`.

use std::ops::Range;
use std::time::Instant;

use cosmic_text::{Buffer, Cursor, Edit};

use super::delta::{cursor_to_offset, line_start_offset};
use super::history::{CursorState, EditKind};
use super::BodyEdit;
use crate::text::TextEngine;

/// Two-space indentation unit for Markdown lists and multi-line blocks.
const INDENT: &str = "  ";

/// Parsed list or blockquote prefix at the start of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LinePrefix {
    /// Byte length of the prefix (indentation + marker + trailing space).
    pub prefix_len: usize,
    /// Prefix to insert on the following line when continuing.
    pub continuation: String,
}

/// Recognizes `- `, `* `, `<N>. `, and `> ` / nested `> > ` with any leading
/// space or tab indentation.
pub(super) fn parse_line_prefix(line: &str) -> Option<LinePrefix> {
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let indent = &line[..indent_len];
    let rest = &line[indent_len..];

    // Blockquote: `> ` or nested `> > `
    if rest.starts_with("> ") {
        let mut end = indent_len;
        while line[end..].starts_with("> ") {
            end += 2;
        }
        return Some(LinePrefix {
            prefix_len: end,
            continuation: line[..end].to_string(),
        });
    }

    // Unordered list: `- ` or `* `
    if rest.starts_with("- ") || rest.starts_with("* ") {
        return Some(LinePrefix {
            prefix_len: indent_len + 2,
            continuation: line[..indent_len + 2].to_string(),
        });
    }

    // Ordered list: `<digits>. `
    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len > 0 && rest[digit_len..].starts_with(". ") {
        let n: u64 = rest[..digit_len].parse().ok()?;
        let next = n.saturating_add(1);
        return Some(LinePrefix {
            prefix_len: indent_len + digit_len + 2,
            continuation: format!("{indent}{next}. "),
        });
    }

    None
}

/// Plans the single byte-range replacement for pressing `Enter`.
pub(super) fn enter_plan(
    buffer: &Buffer,
    cursor: Cursor,
    selection: Option<(Cursor, Cursor)>,
) -> (Range<usize>, String) {
    if let Some((start, end)) = selection.filter(|(s, e)| s != e) {
        let a = cursor_to_offset(buffer, start);
        let b = cursor_to_offset(buffer, end);
        return (a..b, "\n".to_string());
    }
    let line_text = buffer.lines.get(cursor.line).map(|l| l.text()).unwrap_or("");
    let line_start = line_start_offset(buffer, cursor.line);
    let at = line_start + cursor.index.min(line_text.len());

    if let Some(prefix) = parse_line_prefix(line_text) {
        if cursor.index < prefix.prefix_len {
            // Cursor is inside the leading prefix before content: plain newline.
            return (at..at, "\n".to_string());
        }
        if line_text[prefix.prefix_len..].trim().is_empty() {
            // Empty marker line: strip the prefix cleanly instead of continuing.
            return (line_start..(line_start + line_text.len()), String::new());
        }
        return (at..at, format!("\n{}", prefix.continuation));
    }

    (at..at, "\n".to_string())
}

/// Selected line range `(start_line, end_line)` for multi-line block operations.
fn selection_lines(start: Cursor, end: Cursor) -> (usize, usize) {
    let end_line = if end.index == 0 && end.line > start.line {
        end.line - 1
    } else {
        end.line
    };
    (start.line, end_line.max(start.line))
}

/// Byte offset of `(line_i, col)` after applying per-line column deltas over
/// `start_line..=end_line`.
fn shifted_offset(
    buffer: &Buffer,
    pos: Cursor,
    start_line: usize,
    end_line: usize,
    line_deltas: &[isize],
) -> usize {
    let mut off = 0usize;
    for line_i in 0..pos.line.min(buffer.lines.len()) {
        let orig_len = buffer.lines[line_i].text().len() as isize;
        let d = if line_i >= start_line && line_i <= end_line {
            line_deltas[line_i - start_line]
        } else {
            0
        };
        off += (orig_len + d).max(0) as usize + 1;
    }
    let col = if pos.line >= start_line && pos.line <= end_line {
        let d = line_deltas[pos.line - start_line];
        if d >= 0 {
            pos.index + d as usize
        } else {
            pos.index.saturating_sub((-d) as usize)
        }
    } else {
        pos.index
    };
    off + col
}

/// Plans `Tab` (`indent`): returns `(byte_range, replacement, after_cursor_state)`.
pub(super) fn indent_plan(
    buffer: &Buffer,
    cursor: Cursor,
    selection: Option<(Cursor, Cursor)>,
    anchor_head: Option<(Cursor, Cursor)>,
) -> (Range<usize>, String, CursorState) {
    // 1. Multi-line selection: prepend 2 spaces to every selected line.
    if let Some((start, end)) = selection.filter(|(s, e)| s.line < e.line) {
        let (first_line, last_line) = selection_lines(start, end);
        let range_start = line_start_offset(buffer, first_line);
        let range_end = line_start_offset(buffer, last_line) + buffer.lines[last_line].text().len();
        let mut out = String::new();
        let mut deltas = Vec::with_capacity(last_line - first_line + 1);
        for (idx, line) in buffer.lines[first_line..=last_line].iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(INDENT);
            out.push_str(line.text());
            deltas.push(INDENT.len() as isize);
        }
        let (anc, hd) = anchor_head.unwrap_or((start, end));
        let new_anchor = shifted_offset(buffer, anc, first_line, last_line, &deltas);
        let new_head = shifted_offset(buffer, hd, first_line, last_line, &deltas);
        return (
            range_start..range_end,
            out,
            CursorState { cursor: new_head, selection: Some((new_anchor, new_head)) },
        );
    }

    // 2. Single-line non-empty selection: replace selection with two spaces.
    if let Some((start, end)) = selection.filter(|(s, e)| s != e) {
        let a = cursor_to_offset(buffer, start);
        let b = cursor_to_offset(buffer, end);
        return (a..b, INDENT.to_string(), CursorState { cursor: a + INDENT.len(), selection: None });
    }

    // 3. Single line, no selection: if on a list/quote line and cursor is at or
    //    before content start, indent the whole line; otherwise insert two spaces.
    let line_text = buffer.lines.get(cursor.line).map(|l| l.text()).unwrap_or("");
    let line_start = line_start_offset(buffer, cursor.line);
    let at = line_start + cursor.index.min(line_text.len());
    if let Some(prefix) = parse_line_prefix(line_text) {
        if cursor.index <= prefix.prefix_len {
            return (
                line_start..line_start,
                INDENT.to_string(),
                CursorState { cursor: at + INDENT.len(), selection: None },
            );
        }
    }
    (at..at, INDENT.to_string(), CursorState { cursor: at + INDENT.len(), selection: None })
}

fn outdent_strip_len(line: &str) -> usize {
    if line.starts_with('\t') {
        1
    } else if line.starts_with("  ") {
        2
    } else if line.starts_with(' ') {
        1
    } else {
        0
    }
}

/// Plans `Shift+Tab` (`outdent`): strips up to 2 leading spaces or 1 leading
/// `\t` on the current line (or every line of a multi-line selection).
/// Returns `None` if nothing can be stripped.
pub(super) fn outdent_plan(
    buffer: &Buffer,
    cursor: Cursor,
    selection: Option<(Cursor, Cursor)>,
    anchor_head: Option<(Cursor, Cursor)>,
) -> Option<(Range<usize>, String, CursorState)> {
    let (first_line, last_line) = match selection.filter(|(s, e)| s.line < e.line) {
        Some((start, end)) => selection_lines(start, end),
        None => (cursor.line, cursor.line),
    };
    if last_line >= buffer.lines.len() {
        return None;
    }

    let mut deltas = Vec::with_capacity(last_line - first_line + 1);
    let mut any = false;
    let mut out = String::new();
    for (idx, line) in buffer.lines[first_line..=last_line].iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let text = line.text();
        let strip = outdent_strip_len(text);
        if strip > 0 {
            any = true;
        }
        out.push_str(&text[strip..]);
        deltas.push(-(strip as isize));
    }
    if !any {
        return None;
    }

    let range_start = line_start_offset(buffer, first_line);
    let range_end = line_start_offset(buffer, last_line) + buffer.lines[last_line].text().len();
    let after = match anchor_head.filter(|(a, h)| a != h) {
        Some((anc, hd)) => {
            let new_anchor = shifted_offset(buffer, anc, first_line, last_line, &deltas);
            let new_head = shifted_offset(buffer, hd, first_line, last_line, &deltas);
            CursorState { cursor: new_head, selection: Some((new_anchor, new_head)) }
        }
        None => {
            let new_cursor = shifted_offset(buffer, cursor, first_line, last_line, &deltas);
            CursorState { cursor: new_cursor, selection: None }
        }
    };
    Some((range_start..range_end, out, after))
}

impl BodyEdit {
    /// Inserts a newline, continuing Markdown list and blockquote prefixes or
    /// stripping an empty marker line cleanly.
    pub fn enter(&mut self, engine: &mut TextEngine) {
        let cursor = self.editor.cursor();
        let sel = self.editor.selection_bounds();
        let (range, inserted) = self.editor.with_buffer(|buffer| enter_plan(buffer, cursor, sel));
        self.commit_edit(engine, range, &inserted, None, None, EditKind::Atomic, Instant::now());
        self.chosen = 0;
    }

    /// Indents by 2 spaces across a multi-line selection or on a list/quote
    /// line at or before content start; inserts `"  "` otherwise.
    pub fn indent(&mut self, engine: &mut TextEngine) {
        let cursor = self.editor.cursor();
        let sel = self.editor.selection_bounds();
        let anchor_head = self.anchor_and_head();
        let (range, inserted, after) = self.editor.with_buffer(|buffer| indent_plan(buffer, cursor, sel, anchor_head));
        self.commit_edit(engine, range, &inserted, None, Some(after), EditKind::Atomic, Instant::now());
        self.chosen = 0;
    }

    /// Outdents by up to 2 leading spaces or 1 leading `\t` on the current line
    /// or every line of a multi-line selection.
    pub fn outdent(&mut self, engine: &mut TextEngine) {
        let cursor = self.editor.cursor();
        let sel = self.editor.selection_bounds();
        let anchor_head = self.anchor_and_head();
        let Some((range, inserted, after)) = self.editor.with_buffer(|buffer| outdent_plan(buffer, cursor, sel, anchor_head)) else {
            return;
        };
        self.commit_edit(engine, range, &inserted, None, Some(after), EditKind::Atomic, Instant::now());
        self.chosen = 0;
    }
}
