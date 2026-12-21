//! In-editor word- and pause-grouped undo/redo history.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use cosmic_text::Edit;

use super::delta::{self, TextDelta};
use super::BodyEdit;
use crate::text::TextEngine;

/// Maximum undo groups retained for one editing session.
pub(super) const MAX_GROUPS: usize = 500;

/// Consecutive single-char non-whitespace insertions within this window
/// coalesce into one undo group.
pub(super) const COALESCE_WINDOW: Duration = Duration::from_millis(600);

/// Category of an edit, used to break undo coalescing on mode switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditKind {
    Insert,
    Delete,
    Atomic,
}

/// Snapshot of local cursor and selection (in UTF-8 byte offsets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CursorState {
    pub cursor: usize,
    /// `(anchor, head)` when a selection is active.
    pub selection: Option<(usize, usize)>,
}

/// One reversible delta inside an `UndoGroup`.
#[derive(Debug, Clone)]
pub(super) struct UndoOp {
    pub forward: TextDelta,
    pub deleted: String,
}

impl UndoOp {
    /// Returns the delta that undoes `self.forward`.
    pub(super) fn reverse(&self) -> TextDelta {
        TextDelta {
            offset: self.forward.offset,
            deleted_len: self.forward.inserted.len(),
            inserted: self.deleted.clone(),
        }
    }
}

/// A grouped transaction that undoes and redoes as a single step.
#[derive(Debug, Clone)]
pub(super) struct UndoGroup {
    pub ops: Vec<UndoOp>,
    pub before: CursorState,
    pub after: CursorState,
    pub kind: EditKind,
    pub coalescible: bool,
    pub last_at: Instant,
}

/// Bounded undo/redo history for an active `BodyEdit`.
#[derive(Debug, Default)]
pub(super) struct EditHistory {
    undo: VecDeque<UndoGroup>,
    redo: Vec<UndoGroup>,
    sealed: bool,
}

fn is_single_word_char(s: &str) -> bool {
    let mut chars = s.chars();
    matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_whitespace())
}

impl EditHistory {
    /// Records one local edit, coalescing consecutive single-char
    /// non-whitespace insertions within `COALESCE_WINDOW`.
    pub(super) fn record(
        &mut self,
        op: UndoOp,
        before: CursorState,
        after: CursorState,
        kind: EditKind,
        now: Instant,
    ) {
        self.redo.clear();
        let word_insert = kind == EditKind::Insert
            && op.forward.deleted_len == 0
            && is_single_word_char(&op.forward.inserted);

        if !self.sealed && word_insert {
            if let Some(prev) = self.undo.back_mut() {
                if prev.kind == EditKind::Insert
                    && prev.coalescible
                    && now.saturating_duration_since(prev.last_at) <= COALESCE_WINDOW
                    && op.forward.offset == prev.after.cursor
                {
                    prev.ops.push(op);
                    prev.after = after;
                    prev.last_at = now;
                    return;
                }
            }
        }

        self.sealed = false;
        self.undo.push_back(UndoGroup {
            ops: vec![op],
            before,
            after,
            kind,
            coalescible: word_insert,
            last_at: now,
        });
        while self.undo.len() > MAX_GROUPS {
            self.undo.pop_front();
        }
    }

    /// Rebases disjoint undo/redo history entries after a remote `TextDelta`
    /// is applied, dropping any entry (and entries depending on it) whose byte
    /// range overlaps the remote edit so stale offsets can never corrupt text.
    pub(super) fn rebase_remote(&mut self, remote: &TextDelta) {
        self.sealed = true;
        self.undo = rebase_undo_stack(&self.undo, remote);
        self.redo = rebase_redo_stack(&self.redo, remote);
    }

    pub(super) fn pop_undo(&mut self) -> Option<UndoGroup> {
        let group = self.undo.pop_back()?;
        self.sealed = true;
        Some(group)
    }

    pub(super) fn push_redo(&mut self, group: UndoGroup) {
        self.redo.push(group);
    }

    pub(super) fn pop_redo(&mut self) -> Option<UndoGroup> {
        let group = self.redo.pop()?;
        self.sealed = true;
        Some(group)
    }

    pub(super) fn push_undo_from_redo(&mut self, mut group: UndoGroup) {
        group.coalescible = false;
        self.undo.push_back(group);
        while self.undo.len() > MAX_GROUPS {
            self.undo.pop_front();
        }
        self.sealed = true;
    }
}

impl BodyEdit {
    /// Undoes the last grouped edit inside this editing session.
    pub fn undo(&mut self, engine: &mut TextEngine) -> bool {
        let Some(group) = self.history.pop_undo() else {
            return false;
        };
        if !can_apply_ops(&self.text(), group.ops.iter().rev().map(|op| (op.reverse(), op.forward.inserted.as_str()))) {
            return false;
        }
        for op in group.ops.iter().rev() {
            let rev = op.reverse();
            let end_off = rev.offset + rev.deleted_len;
            if let Some((start, end, _)) = self.editor.with_buffer(|buffer| delta::extract_range(buffer, rev.offset..end_off)) {
                self.apply_raw_replace(start, end, &rev.inserted);
            }
        }
        self.restore_cursor_state(group.before);
        self.revision = self.revision.wrapping_add(1);
        self.history.push_redo(group);
        self.settle(engine);
        self.chosen = 0;
        true
    }

    /// Redoes the last undone edit inside this editing session.
    pub fn redo(&mut self, engine: &mut TextEngine) -> bool {
        let Some(group) = self.history.pop_redo() else {
            return false;
        };
        if !can_apply_ops(&self.text(), group.ops.iter().map(|op| (op.forward.clone(), op.deleted.as_str()))) {
            return false;
        }
        for op in &group.ops {
            let end_off = op.forward.offset + op.forward.deleted_len;
            if let Some((start, end, _)) = self.editor.with_buffer(|buffer| delta::extract_range(buffer, op.forward.offset..end_off)) {
                self.apply_raw_replace(start, end, &op.forward.inserted);
            }
        }
        self.restore_cursor_state(group.after);
        self.revision = self.revision.wrapping_add(1);
        self.history.push_undo_from_redo(group);
        self.settle(engine);
        self.chosen = 0;
        true
    }
}

/// Validates that a sequence of deltas lands strictly on UTF-8 boundaries,
/// stays within bounds, and matches the expected bytes before mutating the
/// editor buffer, cursor, or revision.
fn can_apply_ops<'a>(initial: &str, ops: impl Iterator<Item = (TextDelta, &'a str)>) -> bool {
    let mut text = initial.to_string();
    for (op, expected) in ops {
        let Some(end) = op.offset.checked_add(op.deleted_len) else {
            return false;
        };
        if end > text.len() || !text.is_char_boundary(op.offset) || !text.is_char_boundary(end) {
            return false;
        }
        if &text[op.offset..end] != expected {
            return false;
        }
        text.replace_range(op.offset..end, &op.inserted);
    }
    true
}

/// Transforms a local edit `through` (`offset..offset + deleted_len` -> `inserted`)
/// against a disjoint `remote` delta applied immediately before `through`,
/// returning `(new_local_offset, translated_remote)` from one shared placement
/// check, or `None` if `remote` overlaps or splits `through`.
fn transform_disjoint(through: &TextDelta, remote: &TextDelta) -> Option<(usize, TextDelta)> {
    let op_start = through.offset;
    let op_end = op_start.checked_add(through.deleted_len)?;
    let rem_end = remote.offset.checked_add(remote.deleted_len)?;
    let remote_before = if remote.deleted_len == 0 {
        remote.offset <= op_start
    } else {
        rem_end <= op_start
    };
    if remote_before {
        let new_op = op_start.checked_sub(remote.deleted_len)?.checked_add(remote.inserted.len())?;
        return Some((new_op, remote.clone()));
    }
    let remote_after = remote.offset >= op_end;
    if remote_after {
        let new_rem = remote.offset.checked_sub(through.deleted_len)?.checked_add(through.inserted.len())?;
        return Some((
            op_start,
            TextDelta { offset: new_rem, deleted_len: remote.deleted_len, inserted: remote.inserted.clone() },
        ));
    }
    None
}

fn adjust_cursor_state(state: CursorState, remote: &TextDelta) -> CursorState {
    CursorState {
        cursor: delta::adjust_offset(state.cursor, remote),
        selection: state
            .selection
            .map(|(a, h)| (delta::adjust_offset(a, remote), delta::adjust_offset(h, remote)))
            .filter(|(a, h)| a != h),
    }
}

fn rebase_undo_stack(undo: &VecDeque<UndoGroup>, remote: &TextDelta) -> VecDeque<UndoGroup> {
    let mut kept = Vec::new();
    let mut cur_remote = remote.clone();
    for group in undo.iter().rev() {
        let after = adjust_cursor_state(group.after, &cur_remote);
        let mut shifted_ops = group.ops.clone();
        let mut ok = true;
        for op in shifted_ops.iter_mut().rev() {
            let rev = op.reverse();
            let Some((new_offset, next_remote)) = transform_disjoint(&rev, &cur_remote) else {
                ok = false;
                break;
            };
            op.forward.offset = new_offset;
            cur_remote = next_remote;
        }
        if !ok {
            break;
        }
        let before = adjust_cursor_state(group.before, &cur_remote);
        kept.push(UndoGroup { ops: shifted_ops, before, after, ..group.clone() });
    }
    kept.reverse();
    kept.into()
}

fn rebase_redo_stack(redo: &[UndoGroup], remote: &TextDelta) -> Vec<UndoGroup> {
    let mut kept = Vec::new();
    let mut cur_remote = remote.clone();
    for group in redo.iter().rev() {
        let before = adjust_cursor_state(group.before, &cur_remote);
        let mut shifted_ops = group.ops.clone();
        let mut ok = true;
        for op in &mut shifted_ops {
            let Some((new_offset, next_remote)) = transform_disjoint(&op.forward, &cur_remote) else {
                ok = false;
                break;
            };
            op.forward.offset = new_offset;
            cur_remote = next_remote;
        }
        if !ok {
            break;
        }
        let after = adjust_cursor_state(group.after, &cur_remote);
        kept.push(UndoGroup { ops: shifted_ops, before, after, ..group.clone() });
    }
    kept.reverse();
    kept
}
