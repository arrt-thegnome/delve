//! Writing the centre's text in the notes' place (Ctrl+E; refactor 3d
//! moved it here from `scene.rs`): the editor (`Scene::edit`, a
//! `BodyEdit`), its save and refusals, the `[[` pick list, and clicks on
//! the notes' `[[Name]]` links.

use super::*;

/// Rows in the `[[` pick list.
const PICK_ROWS: usize = 6;

/// Maximum interval and distance (logical px) for double/triple-click selection.
const MULTI_CLICK_WINDOW: Duration = Duration::from_millis(400);
const MULTI_CLICK_DIST: f32 = 6.0;

/// Mouse drag, multi-click selection, in-note find input, and cached GPU texture state for the active note editor.
#[derive(Default)]
pub(super) struct EditMouse {
    pub dragging: bool,
    pub last_click_at: Option<Instant>,
    pub last_click_pos: (f32, f32),
    pub click_count: u8,
    /// Cached GPU texture for `BodyEdit::draw_cached`: `(draw_gen, drawn_era, scale_bits, shown)`.
    pub(super) cached_shown: Option<(u64, u32, u32, Shown)>,
    /// Shared single-line `TextInput` and hit geometry for the inline `Ctrl+F` find bar.
    pub(super) find_input: text_input::TextInput,
    pub(super) find_hit: Option<text_input::InputHit>,
    /// Writing was opened by a double-click on reading's text (plan 9.3d,
    /// `write_at.rs`): a third click within the window selects the line
    /// the selection is on, not the one under the pointer (reading and
    /// writing lay the text out differently).
    pub(super) handoff: bool,
    /// That double-click's button is still down: its release is used up,
    /// so it doesn't fall through to a click.
    pub(super) held: bool,
}

impl EditMouse {
    pub(super) fn reset(&mut self) {
        self.dragging = false;
        self.last_click_at = None;
        self.last_click_pos = (0.0, 0.0);
        self.click_count = 0;
        self.cached_shown = None;
        self.find_hit = None;
        self.find_input.mouse_up();
        self.handoff = false;
        self.held = false;
    }

    pub(super) fn clear_cache(&mut self) {
        self.cached_shown = None;
    }
}

impl Scene {
    /// The notes column's left and width, logical pixels.
    pub(super) fn body_column(&self) -> (f32, f32) {
        let area = self.text_area();
        let pad = if area.w >= 700.0 { 48.0 } else { 20.0 };
        let w = (area.w - pad * 2.0).clamp(160.0, NOTES_MAX_W);
        // Page mode's middle column: centred in it.
        let x = if self.page_mode_on() { area.x + ((area.w - w) / 2.0).max(pad) } else { area.x + pad };
        (x, w)
    }

    /// Where the text's first line sits, logical pixels down the window
    /// (page mode's `text_area` is under its kind, title and meta line).
    pub(super) fn text_top(&self) -> f32 {
        self.text_area().y + 22.0 + self.edit_find_offset() + self.props_offset() + self.home_strip_offset() - self.notes_scroll
    }

    /// The writing frame round the text being written (Ctrl+E), logical
    /// pixels.
    pub(super) fn edit_frame(&self) -> Rect {
        let (body_x, width) = self.body_column();
        let area = self.text_area();
        Rect::new(body_x - 14.0, area.y + 8.0, width + 28.0, area.h - 16.0)
    }

    /// Ctrl+E: write the centre's text in the notes pane. Only thought files.
    pub fn start_edit(&mut self) {
        if self.edit.is_some() {
            return;
        }
        if self.side_pane_refuses(side_pane::Behind::Writing) {
            return;
        }
        self.hunches_drop();
        // A debrief has the window: back to the page first.
        self.close_debrief();
        // (In page mode docked Properties has the side panel, not the
        // text's place, even under a pane; floating over the text, with no
        // side panel, it goes.)
        if !self.page_mode_on() || self.layout.side.is_none() {
            self.close_properties();
        }
        self.clear_text_selection();
        let thought = self.thought().clone();
        let why = match thought.kind {
            Kind::Thought => None,
            Kind::Note => Some(format!("\"{}\" is a long note; Delve writes only thought files (Ctrl+Alt+O opens it)", thought.title)),
            Kind::Topic => Some(format!("\"{}\" is a topic from the root page (README); edit the README to change it (Ctrl+Alt+O)", thought.title)),
            Kind::Root => Some(format!("\"{}\" is the root page (README); edit it in your editor (Ctrl+Alt+O)", thought.title)),
        };
        if let Some(why) = why {
            self.say(why, true);
            return;
        }
        let Some(path) = thought.path.clone() else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                self.say(format!("Can't read {}: {e}", path.display()), true);
                return;
            }
        };
        let Some(start) = write::body_start(&text) else {
            self.say(format!("\"{}\" has no frontmatter, so its text can't be told apart; fix it in your editor (Ctrl+Alt+O)", thought.title), true);
            return;
        };
        // Laid out in the notes' window (the page window's pixels, open).
        let (size, s) = self.on_notes_window(|scene| (scene.notes_px(), scene.scale));
        let (_, width) = self.body_column();
        self.close_find();
        self.selection = Selection::Center;
        self.armed = None;
        self.edit = Some(BodyEdit::new(&mut self.text, &thought.id, &text, &text[start..], size, width * s));
        self.edit_mouse.reset();
        if self.layout_cfg.side_placement == delve::layout::SidePlacement::Hidden {
            self.relayout();
            let (_, width) = self.body_column();
            let (size, s) = self.on_notes_window(|scene| (scene.notes_px(), scene.scale));
            if let Some(edit) = self.edit.as_mut() {
                edit.fit(&mut self.text, size, width * s);
            }
        }
        self.edit_follow();
    }

    /// Writing waits on an answer: Ctrl+S's "again saves over the newer
    /// file", or Esc's "again keeps a copy" after a save that failed
    /// (`Scene::asks`): whether Ctrl+S asks, whether the file changed on
    /// disk ("Ctrl S twice saves it over the file"), and the failed save's
    /// reason.
    pub(super) fn edit_asks(&self) -> (bool, bool, Option<String>) {
        self.edit.as_ref().map(|e| (e.confirm, e.conflict, e.failed.clone())).unwrap_or_default()
    }

    /// Runs a change on the editor, then keeps the cursor in view.
    pub fn edit_with(&mut self, change: impl FnOnce(&mut BodyEdit, &mut TextEngine)) {
        let Some(edit) = &mut self.edit else { return };
        edit.confirm = false;
        change(edit, &mut self.text);
        let count = self.pick_results().len();
        if let Some(edit) = &mut self.edit {
            edit.chosen = edit.chosen.min(count.saturating_sub(1));
        }
        self.edit_follow();
    }

    /// Scrolls the notes so the cursor's line shows.
    pub(super) fn edit_follow(&mut self) {
        if self.edit.is_none() {
            return;
        }
        // (Its pixels are the notes' window's: the page window's, open.)
        let s = self.notes_scale();
        let Some(edit) = &self.edit else { return };
        let Some((_, y, line)) = edit.cursor_at() else { return };
        let (y, line) = (y / s, line / s);
        let room = (self.text_area().h - 40.0 - self.edit_find_offset()).max(20.0);
        if y < self.notes_scroll {
            self.notes_scroll = y;
        } else if y + line > self.notes_scroll + room {
            self.notes_scroll = y + line - room;
        }
        self.notes_scroll = self.notes_scroll.max(0.0);
    }

    /// Saves the text and stops writing: Esc, or moving away. False when it
    /// couldn't be saved, so the editor stays open with the text in it.
    pub fn end_edit(&mut self) -> bool {
        let Some(edit) = &mut self.edit else { return true };
        let title = self.graph.get(&edit.id).map(|t| t.title.clone()).unwrap_or_else(|| edit.id.clone());
        if !edit.changed() {
            self.edit = None;
            self.edit_mouse.reset();
            if self.layout_cfg.side_placement == delve::layout::SidePlacement::Hidden {
                self.relayout();
            }
            self.say(format!("No changes to \"{title}\""), false);
            return true;
        }
        // A second try after a save that can't work (the thought is gone, its
        // frontmatter broke): the text is kept in a copy, and writing stops.
        let failed_before = edit.failed.clone();
        let body = edit.text();
        match write::write_body(&self.graph, &edit.id, &body, Some(&edit.since)) {
            Ok(change) => {
                self.edit = None;
                self.edit_mouse.reset();
                self.done(Ok(change));
                if self.layout_cfg.side_placement == delve::layout::SidePlacement::Hidden {
                    self.relayout();
                }
                true
            }
            Err(BodyError::ChangedOnDisk) => {
                // The file is back (different): a conflict now, not a failure.
                edit.failed = None;
                edit.conflict = true;
                edit.confirm = false;
                self.say(format!("\"{title}\" changed on disk while you wrote, so it wasn't saved. Your text is still here; Ctrl S twice saves it over the file"), true);
                false
            }
            Err(BodyError::Failed(why)) => {
                // Tried again and it still can't work: keep a copy and stop.
                if failed_before.is_some() {
                    return self.close_with_copy(&why);
                }
                edit.failed = Some(why.clone());
                self.say(format!("Not saved: {why}. Your text is still here; Esc again keeps it in {} and stops", self.unsaved.display()), true);
                false
            }
        }
    }

    /// Stops writing, keeping the text in a copy outside the library. True
    /// if the copy was made (else the editor stays open).
    pub fn close_with_copy(&mut self, why: &str) -> bool {
        let Some(edit) = &self.edit else { return true };
        match edit.keep_copy(&self.unsaved) {
            Ok(path) => {
                self.edit = None;
                self.edit_mouse.reset();
                if self.layout_cfg.side_placement == delve::layout::SidePlacement::Hidden {
                    self.relayout();
                }
                self.say(format!("Not saved ({why}). Your text is kept in {}", path.display()), true);
                true
            }
            Err(e) => {
                self.say(format!("Not saved ({why}), and a copy couldn't be kept ({e}); your text is still here"), true);
                false
            }
        }
    }

    /// Why the text being written can't be saved, if a save was refused.
    pub fn edit_refused(&self) -> Option<String> {
        let edit = self.edit.as_ref()?;
        match (&edit.failed, edit.conflict) {
            (Some(why), _) => Some(why.clone()),
            (None, true) => Some("the file changed on disk".into()),
            (None, false) => None,
        }
    }

    /// Ctrl+S while writing: saves and stops, like Esc. After the file
    /// changed on disk, the first press asks and the second saves anyway.
    pub fn edit_save(&mut self) {
        let Some(edit) = &mut self.edit else { return };
        if !edit.conflict {
            self.end_edit();
            return;
        }
        if !edit.confirm {
            edit.confirm = true;
            self.say("Press Ctrl S again to save your text over the newer file (Ctrl Z then puts the newer one back)".into(), true);
            return;
        }
        let body = edit.text();
        match write::write_body(&self.graph, &edit.id, &body, None) {
            Ok(change) => {
                self.edit = None;
                self.edit_mouse.reset();
                self.done(Ok(change));
                if self.layout_cfg.side_placement == delve::layout::SidePlacement::Hidden {
                    self.relayout();
                }
            }
            Err(BodyError::ChangedOnDisk) => unreachable!("only checked against an earlier copy"),
            Err(BodyError::Failed(why)) => {
                if let Some(edit) = &mut self.edit {
                    edit.failed = Some(why.clone());
                }
                self.say(format!("Not saved: {why}. Your text is still here; Esc keeps it in {} and stops", self.unsaved.display()), true);
            }
        }
    }

    /// The pick list's rows after `[[`, as (id, title); empty while nothing
    /// is typed yet or the list is closed. After `![[`, the files in
    /// `files/` instead, as (name, name): those no page names first, then
    /// by name, narrowed by what's typed (any case).
    pub fn pick_results(&self) -> Vec<(String, String)> {
        let Some(query) = self.edit.as_ref().and_then(|e| e.pick_query()) else { return Vec::new() };
        if self.pick_files() {
            return self.file_picks(&query);
        }
        let editing = self.edit.as_ref().map(|e| e.id.clone()).unwrap_or_default();
        self.graph.find(&query, PICK_ROWS + 1).into_iter().filter(|t| t.id != editing).take(PICK_ROWS).map(|t| (t.id.clone(), t.title.clone())).collect()
    }

    /// True while the pick list is on files (`![[`).
    pub(super) fn pick_files(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.pick_embed())
    }

    /// `files/`'s names holding `query` (any case), the ones no page names
    /// first, at most a list's rows.
    fn file_picks(&self, query: &str) -> Vec<(String, String)> {
        let query = query.trim().to_lowercase();
        let named: HashSet<String> = self.graph.thoughts.values().flat_map(|t| std::iter::once(t.file.clone()).chain(wiki::embeds(&t.body).into_iter().map(|e| e.name))).collect();
        // Only names a `![[name]]` line reads back as (a bracket or a line
        // break, from a file manager, would break the line).
        let holds = |n: &str| wiki::embeds(&format!("![[{n}]]")).first().is_some_and(|e| e.name == n);
        let mut names: Vec<String> = delve::files::list(&self.dir).into_iter().map(|f| f.name).filter(|n| holds(n) && n.to_lowercase().contains(&query)).collect();
        names.sort_by_key(|n| (named.contains(n), n.clone()));
        names.into_iter().take(PICK_ROWS).map(|n| (n.clone(), n)).collect()
    }

    /// True while the pick list is showing.
    pub fn pick_open(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.pick_query().is_some())
    }

    /// Enter on the pick list: writes the chosen name. False when there was
    /// nothing to choose (Enter then makes a new line).
    pub fn pick_enter(&mut self) -> bool {
        let results = self.pick_results();
        let Some(edit) = &self.edit else { return false };
        let Some((id, title)) = results.get(edit.chosen).cloned() else { return false };
        // A file's name as it is; a thought's title, or its id when the
        // title wouldn't read back as this thought.
        let name = if self.pick_files() { id } else { wiki::name_for(&self.graph, &id, &title) };
        self.edit_with(|e, t| e.pick_choose(t, &name));
        true
    }

    /// A click while writing: in the text it moves the cursor, on the pick
    /// list it chooses. True if it was used.
    pub(super) fn pick_click(&mut self, x: f32, y: f32) -> bool {
        let Some(row) = self.pick_rows.iter().position(|(r, _)| r.contains(x, y)) else { return false };
        if let Some(edit) = &mut self.edit {
            edit.chosen = row;
        }
        self.pick_enter();
        true
    }

    /// Undoes one grouped edit inside the open editor without closing it.
    pub fn edit_undo(&mut self) -> bool {
        let mut done = false;
        self.edit_with(|e, t| done = e.undo(t));
        done
    }

    /// Redoes one undone edit inside the open editor.
    pub fn edit_redo(&mut self) -> bool {
        let mut done = false;
        self.edit_with(|e, t| done = e.redo(t));
        done
    }

    /// Left button pressed at physical `(x, y)` while editing: handles single,
    /// double (word), and triple (line) clicks inside the editor column and
    /// begins a drag selection. Ignores hits on an open `[[` pick list or
    /// overlays so those clicks behave as before.
    pub fn edit_mouse_down(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if self.edit.is_none()
            || !self.modals().is_empty()
            || self.cover_open()
            || self.pane_shows() != side_pane::PaneShows::Notes
            || self.side_pane_is_open(side_pane::SidePane::Health)
            || self.side_pane_is_open(side_pane::SidePane::Player)
        {
            return false;
        }
        let s = self.scale;
        let (lx, ly) = (x / s, y / s);
        if self.pick_open() && self.pick_rows.iter().any(|(r, _)| r.contains(lx, ly)) {
            return false;
        }
        if self.button_at(lx, ly).is_some() {
            return false;
        }
        if self.edit_find_bar_rect().is_some_and(|r| r.contains(lx, ly)) {
            return false;
        }
        let (body_x, width) = self.body_column();
        let area = self.text_area();
        if !Rect::new(body_x - 12.0, area.y, width + 24.0, area.h).contains(lx, ly) {
            return false;
        }
        let rapid = self.edit_mouse.last_click_at.is_some_and(|at| now.saturating_duration_since(at) <= MULTI_CLICK_WINDOW);
        let (px, py) = self.edit_mouse.last_click_pos;
        let close = (lx - px).hypot(ly - py) <= MULTI_CLICK_DIST;
        let count = if rapid && close {
            match self.edit_mouse.click_count {
                1 => 2,
                2 => 3,
                _ => 1,
            }
        } else {
            1
        };
        self.edit_mouse.last_click_at = Some(now);
        self.edit_mouse.last_click_pos = (lx, ly);
        self.edit_mouse.click_count = count;
        self.edit_mouse.dragging = true;
        let top = self.text_top();
        let (mut tx, mut ty) = ((lx - body_x) * s, (ly - top) * s);
        // The third click after a double-click on reading's text: the line
        // the selected word is on.
        if std::mem::take(&mut self.edit_mouse.handoff) && count == 3 {
            if let Some((cx, cy, line)) = self.edit.as_ref().and_then(|e| e.cursor_at()) {
                (tx, ty) = (cx, cy + line / 2.0);
            }
        }
        match count {
            1 => self.edit_with(|e, t| e.click(t, tx, ty)),
            2 => self.edit_with(|e, t| e.double_click(t, tx, ty)),
            _ => self.edit_with(|e, t| e.triple_click(t, tx, ty)),
        }
        true
    }

    /// Pointer moved to physical `(x, y)` while dragging in the editor: extends
    /// the selection and scrolls the cursor into view.
    pub fn edit_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        if !self.edit_mouse.dragging || self.edit.is_none() {
            return false;
        }
        let s = self.scale;
        let (lx, ly) = (x / s, y / s);
        let (body_x, _) = self.body_column();
        let top = self.text_top();
        self.edit_with(|e, t| e.drag(t, (lx - body_x) * s, (ly - top) * s));
        true
    }

    /// Left button released: ends an active editor drag, returning `true` so
    /// the release does not fall through to `click` and collapse the selection.
    pub fn edit_mouse_up(&mut self) -> bool {
        // (The release of the double-click that opened writing: used up.)
        if std::mem::take(&mut self.edit_mouse.held) {
            return true;
        }
        if self.edit_mouse.dragging {
            self.edit_mouse.dragging = false;
            true
        } else {
            false
        }
    }

    /// True while a mouse drag selection is active in the note editor.
    pub fn edit_dragging(&self) -> bool {
        self.edit_mouse.dragging
    }

    pub(super) fn edit_click(&mut self, x: f32, y: f32) -> bool {
        if self.edit_find_click(x, y) {
            return true;
        }
        let (body_x, width) = self.body_column();
        let area = self.text_area();
        if Rect::new(body_x - 12.0, area.y, width + 24.0, area.h).contains(x, y) {
            let s = self.scale;
            let top = self.text_top();
            self.edit_with(|e, t| e.click(t, (x - body_x) * s, (y - top) * s));
            return true;
        }
        false
    }

    /// The text being written, where the notes were.
    pub(super) fn edit_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        // Written where the notes are, in the notes' inks.
        let t = self.theme.clone();
        let s = self.scale;
        let area = self.text_area();
        let (body_x, width) = self.body_column();
        let top = self.text_top();
        let (look, c) = (self.look(), self.ctx());
        let size = self.notes_px();
        // A quiet frame says it's being written.
        let frame = self.edit_frame();
        let Some(edit) = &mut self.edit else { return Vec::new() };
        edit.fit(&mut self.text, size, width * s);
        let mut quads = Vec::new();
        let alarm = edit.conflict || edit.failed.is_some();
        quads.extend(look.writing(&c, frame, alarm));
        // The picture fills the frame below its top edge (and below the find bar when open);
        // the text sits `top` down the pane, with a little room for the caret at the left.
        let pad = 4.0;
        let find_bar = self.edit_find_bar_rect();
        let clip = area.y + 16.0 + self.edit_find_offset();
        let (w, h) = (((width + pad * 2.0) * s).ceil() as u32, ((area.bottom() - 10.0 - clip) * s).ceil().max(1.0) as u32);
        let era = self.drawn_era;
        let scale_bits = s.to_bits();
        let last_gen = self
            .edit_mouse
            .cached_shown
            .as_ref()
            .filter(|(_, e, sb, _)| *e == era && *sb == scale_bits)
            .map(|(g, _, _, _)| *g);
        let updated = {
            let Some(edit) = &mut self.edit else { return Vec::new() };
            edit.draw_cached(&mut self.text, w, h, (pad * s, (top - clip) * s), &t, last_gen)
        };
        if let Some((gen, bitmap)) = updated {
            let shown = show(gpu, bitmap, s);
            self.edit_mouse.cached_shown = Some((gen, era, scale_bits, shown));
        }
        if let Some((_, _, _, shown)) = self.edit_mouse.cached_shown.clone() {
            self.put(&mut quads, &shown, body_x - pad, clip, crate::theme::NO_TINT, 1.0);
        }
        if let Some(bar) = find_bar {
            quads.extend(self.edit_find_bar_quads(gpu, bar));
        }
        // What's going on, set into the frame's top edge.
        let conflict = edit_conflict(&self.edit);
        let failed = self.edit.as_ref().is_some_and(|e| e.failed.is_some());
        let tag = match (failed, conflict) {
            (true, _) => "NOT SAVED  ·  ESC KEEPS A COPY",
            (false, true) => "NOT SAVED  ·  THE FILE CHANGED ON DISK",
            _ => "WRITING  ·  ESC SAVES",
        };
        let tag = self.text(gpu, tag, LOOK_TAG);
        let tx = frame.right() - 16.0 - tag.w;
        self.solid(&mut quads, Rect::new(tx - 6.0, frame.y - 2.0, tag.w + 12.0, 4.0), t.bg, 1.0);
        self.put(&mut quads, &tag, tx, frame.y - tag.h / 2.0, if conflict || failed { t.alarm } else { t.accent_bright }, 1.0);
        quads
    }

    /// The `[[` pick list, under the cursor (over it near the bottom).
    pub(super) fn pick_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        // (In the window the text being written is in: the page window's,
        // while it's open.)
        if !self.here(self.text_area()) {
            return Vec::new();
        }
        self.pick_rows.clear();
        if !self.pick_open() {
            return Vec::new();
        }
        let Some((cx, cy, line)) = self.edit.as_ref().and_then(|e| e.cursor_at()) else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let results = self.pick_results();
        let chosen = self.edit.as_ref().map(|e| e.chosen).unwrap_or(0);
        let (body_x, _) = self.body_column();
        let window = self.window_of(self.text_area());
        let win_w = window.w;
        // On files (`![[`), its own words, and a list wide enough for the
        // line that says how to add one.
        let files = self.pick_files();
        let typed = self.edit.as_ref().and_then(|e| e.pick_query()).unwrap_or_default();
        let none = match (files, typed.trim().is_empty()) {
            (true, _) if delve::files::list(&self.dir).is_empty() => "No files in files/ yet. Paste one, or use delve files add",
            (true, _) => "No file by that name",
            (false, true) => "Type a thought's name",
            (false, false) => "No thought by that name",
        };
        let none_words = none;
        let none = self.text(gpu, none, LOOK_META);
        let wide = if files && results.is_empty() { none.w + 28.0 } else { 0.0 };
        let w = 380.0f32.max(wide).min(win_w - 24.0);
        let rows = results.len().max(1);
        let h = 30.0 + rows as f32 * 30.0 + 8.0;
        let x = (body_x + cx / s - 12.0).min(window.x + win_w - w - 12.0).max(window.x + 12.0);
        let below = self.text_top() + (cy + line) / s + 6.0;
        let y = if below + h > window.h - 8.0 { self.text_top() + cy / s - h - 6.0 } else { below };
        let mut quads = self.look().pick_list(&self.ctx(), Rect::new(x, y, w, h));
        let (long, short) = if files { ("LINK A FILE  ·  ENTER PUTS IT IN  ·  ESC LEAVES THE TEXT", "LINK A FILE  ·  ENTER  ·  ESC") } else { ("LINK A THOUGHT  ·  ENTER PUTS IT IN  ·  ESC LEAVES THE TEXT", "LINK A THOUGHT  ·  ENTER  ·  ESC") };
        let tag = self.text(gpu, long, LOOK_TAG);
        let (tag, _) = if tag.w > w - 28.0 { self.fitted(gpu, short, LOOK_TAG, w - 28.0) } else { (tag, false) };
        self.put(&mut quads, &tag, x + 14.0, y + 10.0, t.accent_bright, 1.0);
        if results.is_empty() {
            // (Cut with "…" only where the window is narrower than the line.)
            let none = if none.w > w - 28.0 { self.fitted(gpu, none_words, LOOK_META, w - 28.0).0 } else { none };
            self.put(&mut quads, &none, x + 14.0, y + 30.0 + (30.0 - none.h) / 2.0, t.muted, 1.0);
        }
        for (i, (id, title)) in results.iter().enumerate() {
            let ry = y + 30.0 + i as f32 * 30.0;
            let row = Rect::new(x + 6.0, ry, w - 12.0, 28.0);
            if i == chosen {
                quads.extend(self.look().row_picked(&self.ctx(), row));
            }
            let (shown, _) = self.fitted(gpu, title, LOOK_NAME, w - 36.0);
            self.put(&mut quads, &shown, x + 14.0, ry + (28.0 - shown.h) / 2.0, if i == chosen { t.selected_ink } else { t.ink }, 1.0);
            self.pick_rows.push((row, id.clone()));
        }
        quads
    }

    /// A click on a `[[Name]]` or `[text](http/https)` link in the notes: true if it was one.
    pub(super) fn click_note_link(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let Some(target) = self.note_links.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, t)| t.clone()) else { return false };
        self.follow_link(target, now)
    }

    /// What a click on a link does, or Enter on one in a debrief: true if
    /// it went anywhere.
    pub(super) fn follow_link(&mut self, target: super::text_select::LinkTarget, now: Instant) -> bool {
        match target {
            super::text_select::LinkTarget::DebriefFix { at, .. } => {
                if !self.debrief_ended() || self.previewing().is_some() || self.modal_open() {
                    return false;
                }
                self.debrief_go_stop(at, now);
                true
            }
            super::text_select::LinkTarget::Page(id) => {
                if id == self.focus {
                    if self.debrief_here(now) {
                        return true;
                    }
                    self.say("That link is to this thought".into(), false);
                } else {
                    self.go(&id, now, true);
                }
                true
            }
            super::text_select::LinkTarget::Url(url) => self.queue_open_url(&url),
            super::text_select::LinkTarget::File(name) => self.open_chip(&name),
            super::text_select::LinkTarget::PdfCite(cite) => self.open_pdf_at(&cite),
            super::text_select::LinkTarget::SourceLink(link) => self.open_source_link(&link),
        }
    }

    /// The text being written, for `delve shot --edit` and tests: puts the
    /// cursor at a line and column (in characters) of it.
    pub fn edit_cursor_to(&mut self, line: usize, column: usize) {
        self.edit_with(|e, t| e.cursor_to(t, line, column));
    }
}

/// True when the last save of the text being written was refused.
pub(super) fn edit_conflict(edit: &Option<BodyEdit>) -> bool {
    edit.as_ref().is_some_and(|e| e.conflict || e.failed.is_some())
}
