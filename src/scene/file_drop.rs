//! Drag-and-drop files onto pages (step 10.7b): map cards, page mode (reading
//! and writing), reading side pane, and detached page window.
//!
//! Hovering during an OS file drag highlights the target map card or draws a
//! thin horizontal insertion marker in reading text. Dropping copies the files
//! into `files/` (reusing `file_paste::copy_in`) and writes `![[name]]` lines
//! (or `file:` for the first PDF on a `kind: work` page with no `file:`) as one
//! atomic `Ctrl+Z`-undoable change.

pub(super) mod references;
mod text;

use std::path::PathBuf;

use super::file_paste::copy_in;
use super::page_window::in_page;
use super::{Quad, Rect, Scene, Selection, SidePane, What, side_pane};
use crate::write::{self, Change};
use text::{insert_at_line, resolve_drop_byte};

/// Grouped hover state on `Scene` so adding drag-hover keeps `struct Scene`
/// at or under its 152-field cap.
#[derive(Default)]
pub(super) struct HoverState {
    /// The pointer is over the hub (not while zooming).
    pub(super) hub: bool,
    /// Active OS file drag target, cleared immediately on leave or drop.
    pub(super) drag: Option<DragTarget>,
}

/// Where an active OS file drag would land if dropped now.
#[derive(Debug, Clone, PartialEq)]
pub enum DragTarget {
    /// A writable page card on the map (centre hub or visible neighbor card).
    MapPage { id: String, rect: Rect },
    /// A line/block boundary in the reading text column.
    ReadingLine {
        id: String,
        slot: usize,
        total_slots: usize,
        y: f32,
        x: f32,
        w: f32,
    },
    /// The active `Ctrl+E` writing editor.
    Writing,
}

impl Scene {
    /// Current OS file drag target, if any.
    #[cfg(test)]
    pub fn drag_target(&self) -> Option<&DragTarget> {
        self.hover_state.drag.as_ref()
    }

    /// Updates the drag-hover target for a pointer at physical `(x, y)`.
    /// Returns `true` only when the resolved target changed (avoiding needless redraws).
    pub fn drag_hover_at(&mut self, x: f32, y: f32) -> bool {
        let next = self.resolve_drag_target(x / self.scale, y / self.scale);
        if self.hover_state.drag == next {
            return false;
        }
        self.hover_state.drag = next;
        true
    }

    /// Clears the drag-hover target (`DragLeft` / `DragDropped`).
    /// Returns `true` if a target was active.
    pub fn drag_leave(&mut self) -> bool {
        self.hover_state.drag.take().is_some()
    }

    /// Executes a file drop at physical `(x, y)`.
    /// Clears drag hover immediately; returns `true` when the scene changed or spoke.
    pub fn drop_files_at(&mut self, x: f32, y: f32, paths: &[PathBuf]) -> bool {
        self.hover_state.drag = None;
        let (lx, ly) = (x / self.scale, y / self.scale);
        let target = match self.resolve_drag_target(lx, ly) {
            Some(target) => target,
            // Reference files where no drop lands: the hub being written
            // still takes them, other places say why not.
            None => match self.untargeted_references(lx, ly, paths) {
                Ok(target) => target,
                Err(spoke) => return spoke,
            },
        };
        if paths.is_empty() {
            return false;
        }
        // Validate every path before copying or writing anything.
        if let Some(dir_path) = paths.iter().find(|p| p.is_dir()) {
            let shown = display_name(dir_path);
            self.say(format!("Not dropped: {shown} is a folder (only files go in files/)"), true);
            return true;
        }
        if let Some(bad) = paths.iter().find(|p| !p.is_file()) {
            let shown = display_name(bad);
            self.say(format!("Not dropped: {shown} isn't a file (only files go in files/)"), true);
            return true;
        }
        if let Some(spoke) = self.drop_references(&target, paths) {
            return spoke;
        }
        let folder = delve::files::files_dir(&self.dir);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.say(format!("Not dropped: couldn't make files/: {e}"), true);
            return true;
        }
        let mut names = Vec::with_capacity(paths.len());
        for path in paths {
            match copy_in(&folder, path) {
                Ok(name) => names.push(name),
                Err(why) => {
                    self.say(format!("Not dropped: {why}"), true);
                    return true;
                }
            }
        }
        match target {
            DragTarget::Writing => self.apply_drop_writing(&names),
            DragTarget::MapPage { id, .. } => self.apply_drop_page(&id, None, &names),
            DragTarget::ReadingLine { id, slot, total_slots, .. } => self.apply_drop_page(&id, Some((slot, total_slots)), &names),
        }
    }

    /// Resolves what writable target sits under logical `(lx, ly)`.
    fn resolve_drag_target(&mut self, lx: f32, ly: f32) -> Option<DragTarget> {
        if self.drop_blocked(lx, ly) {
            return None;
        }
        let now = crate::clock::now();
        // Writing editor (`Ctrl+E`) takes drops inside `text_area()`.
        if self.edit.is_some() {
            let area = self.text_area();
            let visible = (self.page_mode_on() && self.layout.side.is_some())
                || (self.pane_shows() == side_pane::PaneShows::Notes && !self.side_pane_is_open(SidePane::Player));
            if visible && area.w > 0.0 && area.h > 0.0 && area.contains(lx, ly) {
                return Some(DragTarget::Writing);
            }
        }
        // Reading text (page mode middle column, reading side pane, or detached page window).
        let reading_area = self.notes_glass_below_props();
        if self.reading_visible() && reading_area.w > 0.0 && reading_area.h > 0.0 && reading_area.contains(lx, ly) {
            let thought = self.thought().clone();
            if references::takes_drop(&thought) {
                let (slot, total_slots, y) = self.reading_drop_slot(reading_area, ly);
                let (x, w) = self.body_column();
                return Some(DragTarget::ReadingLine { id: thought.id, slot, total_slots, y, x, w });
            }
            return None;
        }
        // Map cards (centre hub or visible neighbor cards) when not in page mode or page window.
        if self.page_mode_on() || in_page(Rect::new(lx, ly, 0.0, 0.0)) {
            return None;
        }
        let sel = self.hit_die(lx, ly, now)?;
        let id = self.selected_id(sel)?;
        // Avoid writing to disk behind an active Ctrl+E editor for the same page.
        if self.edit.is_some() && id == self.focus {
            return None;
        }
        if !references::takes_drop(self.graph.get(&id)?) {
            return None;
        }
        let rect = match sel {
            Selection::Center => self.layout.hub,
            Selection::Cell(group, index) => self.layout.group(group)?.station(index)?.plate,
        };
        Some(DragTarget::MapPage { id, rect })
    }

    /// A modal, a cover, a scrim or floating pane, or a zoom takes no drop here.
    fn drop_blocked(&mut self, lx: f32, ly: f32) -> bool {
        self.modal_open() || self.cover_open() || self.debrief_screen_on() || self.scrim_covers(lx, ly) || self.floating_pane_covers(lx, ly) || self.zooming(crate::clock::now())
    }

    /// Non-scrim floating panes over the map block drops onto cards underneath.
    fn floating_pane_covers(&self, lx: f32, ly: f32) -> bool {
        self.layout.side.is_none()
            && (self.health_rect().is_some_and(|r| r.contains(lx, ly))
                || self.files_rect().is_some_and(|r| r.contains(lx, ly))
                || self.pdf_rect().is_some_and(|r| r.contains(lx, ly))
                || self.rules_rect().is_some_and(|r| r.contains(lx, ly)))
    }

    /// Maps logical `ly` in reading text to `(slot, total_slots, marker_y)`.
    fn reading_drop_slot(&mut self, area: Rect, ly: f32) -> (usize, usize, f32) {
        let top = self.text_top();
        let clamp_y = |y: f32| y.clamp(area.y + 2.0, (area.bottom() - 2.0).max(area.y + 2.0));
        let Some(body_range) = self.body_pieces() else {
            return (0, 0, clamp_y(ly));
        };
        let Some(notes) = self.notes.as_ref() else {
            return (0, 0, clamp_y(ly));
        };
        let pieces = &notes.pieces[body_range];
        if pieces.is_empty() {
            return (0, 0, clamp_y(area.y + 22.0));
        }
        let mut slot = pieces.len();
        for (i, p) in pieces.iter().enumerate() {
            let mid = top + p.y + p.shown.h * 0.5;
            if ly < mid {
                slot = i;
                break;
            }
        }
        let y = if slot == 0 {
            top + pieces[0].y - 4.0
        } else if slot >= pieces.len() {
            top + pieces[pieces.len() - 1].y + pieces[pieces.len() - 1].shown.h + 4.0
        } else {
            let prev = &pieces[slot - 1];
            let next = &pieces[slot];
            (top + prev.y + prev.shown.h + top + next.y) * 0.5
        };
        (slot, pieces.len(), clamp_y(y))
    }

    /// Inserts `![[name]]` lines at the cursor while `Ctrl+E` writing is open.
    fn apply_drop_writing(&mut self, names: &[String]) -> bool {
        let text = names.iter().map(|n| format!("![[{n}]]")).collect::<Vec<_>>().join("\n");
        self.edit_with(|e, t| e.insert(t, &text));
        let listed: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut unlist_err = None;
        match delve::files::unlist(&self.dir, &listed) {
            Ok(Some(change)) => self.written.push((change.paths(), change.what)),
            Ok(None) => {}
            Err(e) => unlist_err = Some(e),
        }
        let (msg, err) = match (names, unlist_err) {
            (_, Some(e)) => (format!("Dropped files; couldn't update trash list: {e}"), true),
            ([one], None) => (format!("Dropped {one}: copied into files/, linked in the text"), false),
            (many, None) => (format!("Dropped {} files: copied into files/, linked in the text", many.len()), false),
        };
        self.say(msg, err);
        true
    }

    /// Writes `file:` (for the first PDF on a `kind: work` page without one)
    /// and/or `![[name]]` lines onto page `id`, as one atomic `Change::joined`.
    fn apply_drop_page(&mut self, id: &str, insert_slot: Option<(usize, usize)>, copied: &[String]) -> bool {
        let Some(thought) = self.graph.get(id).cloned() else { return false };
        let Some(path) = thought.path.clone() else { return false };
        let mut embed_names = copied.to_vec();
        let mut pdf_for_file: Option<String> = None;
        if thought.what == What::Work && thought.file.is_empty() {
            if let Some(pos) = embed_names.iter().position(|n| n.to_ascii_lowercase().ends_with(".pdf")) {
                pdf_for_file = Some(embed_names.remove(pos));
            }
        }
        let mut changes: Vec<Change> = Vec::new();
        if let Some(ref pdf_name) = pdf_for_file {
            match write::set_file(&self.graph, id, pdf_name) {
                Ok(c) => changes.push(c),
                Err(e) => {
                    self.say(format!("Not dropped: {e}"), true);
                    return true;
                }
            }
        }
        if !embed_names.is_empty() {
            let raw_text = match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    undo_all(&changes);
                    self.say(format!("Not dropped: can't read {}: {e}", path.display()), true);
                    return true;
                }
            };
            let Some(start) = write::body_start(&raw_text) else {
                undo_all(&changes);
                self.say(format!("Not dropped: \"{}\" has no frontmatter", thought.title), true);
                return true;
            };
            let raw_body = &raw_text[start..];
            let lines = embed_names.iter().map(|n| format!("![[{n}]]")).collect::<Vec<_>>().join("\n");
            let byte = resolve_drop_byte(raw_body, thought.long, insert_slot);
            let new_body = insert_at_line(raw_body, byte, &lines);
            match write::set_body(&self.graph, id, &new_body) {
                Ok(c) => changes.push(c),
                Err(e) => {
                    undo_all(&changes);
                    self.say(format!("Not dropped: {e}"), true);
                    return true;
                }
            }
        }
        let listed: Vec<&str> = copied.iter().map(String::as_str).collect();
        let mut unlist_err = None;
        match delve::files::unlist(&self.dir, &listed) {
            Ok(Some(c)) => changes.push(c),
            Ok(None) => {}
            Err(e) => unlist_err = Some(e),
        }
        let title = &thought.title;
        let what = match (pdf_for_file.as_deref(), embed_names.as_slice()) {
            (Some(pdf), []) => format!("Dropped {pdf} onto \"{title}\" (set file:)"),
            (None, [one]) => format!("Dropped {one} onto \"{title}\""),
            _ => format!("Dropped {} files onto \"{title}\"", copied.len()),
        };
        let joined = Change::joined(changes, what);
        self.done(Ok(joined));
        if let Some(e) = unlist_err {
            self.say(format!("Dropped onto \"{title}\"; couldn't update trash list: {e}"), true);
        }
        true
    }

    /// Map card drop highlight quads (drawn in `map_quads`).
    pub(super) fn file_drop_map_quads(&self) -> Vec<Quad> {
        let Some(DragTarget::MapPage { rect, .. }) = &self.hover_state.drag else {
            return Vec::new();
        };
        let s = self.scale;
        let col = self.theme.focus;
        let r = rect.inset(-2.0);
        let b = (2.5 * s).round().max(2.0);
        let (x, y, w, h) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        let (fx, fy, fw, fh) = ((rect.x * s).round(), (rect.y * s).round(), (rect.w * s).round(), (rect.h * s).round());
        vec![
            Quad::solid(fx, fy, fw, fh, col, 0.14),
            Quad::solid(x, y, w, b, col, 1.0),
            Quad::solid(x, y + h - b, w, b, col, 1.0),
            Quad::solid(x, y, b, h, col, 1.0),
            Quad::solid(x + w - b, y, b, h, col, 1.0),
        ]
    }

    /// Thin horizontal insertion marker in reading text (drawn in `notes_quads`).
    pub(super) fn file_drop_reading_quads(&self, clip: (f32, f32, f32, f32)) -> Vec<Quad> {
        let Some(DragTarget::ReadingLine { x, y, w, .. }) = self.hover_state.drag else {
            return Vec::new();
        };
        // Only draw in the window that owns this target.
        if in_page(Rect::new(x, y, 0.0, 0.0)) != in_page(self.text_area()) {
            return Vec::new();
        }
        let s = self.scale;
        let col = self.theme.focus;
        let h = (2.0 * s).round().max(2.0);
        let (lx, ly, lw) = ((x * s).round(), (y * s - h * 0.5).round(), (w * s).round());
        let cap_w = (4.0 * s).round().max(3.0);
        let cap_h = (6.0 * s).round().max(5.0);
        let cap_y = (y * s - cap_h * 0.5).round();
        vec![
            Quad::solid(lx, ly, lw, h, col, 1.0).clipped(clip.0, clip.1, clip.2, clip.3),
            Quad::solid(lx - cap_w * 0.5, cap_y, cap_w, cap_h, col, 1.0).clipped(clip.0, clip.1, clip.2, clip.3),
        ]
    }
}

fn display_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

fn undo_all(changes: &[Change]) {
    for c in changes.iter().rev() {
        let _ = c.undo();
    }
}
