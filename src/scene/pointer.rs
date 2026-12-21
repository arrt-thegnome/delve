//! The pointer: the wheel, hovering, the text boxes' mouse, and a click on
//! the map (`click`).

use super::*;

impl Scene {
    /// Scrolls the side under the pointer, or the notes. `lines` > 0 is down.
    pub fn scroll_at(&mut self, x: f32, y: f32, lines: f32) {
        let (x, y) = (x / self.scale, y / self.scale);
        // The cards move under an open menu: it closes, as menus do.
        self.modal_wheel();
        // The wheel calls HEALTH's paid question off.
        self.side_pane_unask();
        // Overlays that scroll (status popover, run log, Find list) take the wheel first.
        if self.modal_scroll(lines) {
            return;
        }
        // A view in the map's place scrolls its rows (`cover.rs`), only in
        // the main window and not over a live right side panel beside it.
        if !super::page_window::in_page(Rect::new(x, y, 0.0, 0.0)) && !self.cover_in_side(x, y) && self.cover_scroll(x, y, lines) {
            return;
        }
        // HEALTH (in the pane, or its box over the map) scrolls its rows
        // (`side_pane.rs`).
        if self.side_pane_scroll(side_pane::Wheel::Rows, x, y, lines) {
            return;
        }
        // The merge screen (the review list on a merge row) scrolls its own.
        if self.merge_shown().is_some() && self.layout.notes.contains(x, y) {
            return self.merge_scroll_by(lines * 48.0);
        }
        // The guide's text, a debrief's left side.
        if self.side_pane_scroll(side_pane::Wheel::OverMap, x, y, lines) || self.props_scroll_at(x, y, lines) || self.page_wheel(x, y, lines) {
            return;
        }
        if let Some(group) = self.layout.group_at(x, y) {
            let at = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
            // A touchpad sends many small amounts: add them up, move a row at a time.
            if self.wheel_rows.signum() != lines.signum() {
                self.wheel_rows = 0.0;
            }
            self.wheel_rows += lines;
            let step = self.wheel_rows.trunc();
            if step != 0.0 {
                self.wheel_rows -= step;
                self.scroll[at] = (self.scroll[at] as isize + step as isize).max(0) as usize;
                self.relayout();
            }
        } else if self.side_pane_scroll(side_pane::Wheel::Pane, x, y, lines) {
            // The chat, or the settings' rows, in the notes' place.
        } else if self.text_area().contains(x, y) {
            self.scroll_notes(lines * 48.0);
        }
    }

    pub fn scroll_notes(&mut self, by: f32) {
        // A debrief's stop, in the notes' place, scrolls instead.
        if self.debrief_pane_rect().is_some() && !self.page_mode_on() {
            return self.debrief_scroll(by);
        }
        let s = self.notes_scale();
        let height = match &self.edit {
            Some(edit) => edit.height() / s,
            None => self.notes.as_ref().map(|n| n.height).unwrap_or(0.0),
        };
        let room = (self.text_area().h - 40.0 - self.edit_find_offset() - self.props_offset() - self.home_strip_offset()).max(20.0);
        self.notes_scroll = (self.notes_scroll + by).clamp(0.0, (height - room).max(0.0));
    }

    pub fn point_at(&mut self, x: f32, y: f32) -> bool {
        let before = self.hover;
        let (x, y) = (x / self.scale, y / self.scale);
        // A model's name under the pointer shows its full name.
        let tip_moved = self.model_tips.iter().position(|r| r.contains(x, y)) != self.model_tips.iter().position(|r| r.contains(self.pointer.0, self.pointer.1));
        let moved = self.pointer != (x, y);
        self.pointer = (x, y);
        let now = crate::clock::now();
        // Over the open menu or status popover: their rows answer, not the
        // cards under them. Only when the pointer really moved, so arrow keys
        // aren't snapped back to the row it rests on.
        let menu_moved = moved && (self.menu_point(x, y) || self.status_popover_point(x, y));
        let rules_moved = moved && self.rules_point(x, y);
        let over_menu = self.over_menu(x, y) || self.over_status_popover(x, y) || self.scrim_covers(x, y);
        let hit = self.hit_die(x, y, now).filter(|_| !over_menu);
        self.hover = hit.filter(|s| *s != Selection::Center);
        // Over the hub: its tip, when its title is cut (redrawn only then).
        let hub_before = self.hover_state.hub;
        self.hover_state.hub = hit == Some(Selection::Center) && !self.zooming(now);
        let hub_moved = hub_before != self.hover_state.hub && self.hub_cut_now();
        let bar_before = self.bar_hover.clone();
        self.bar_hover = self.button_at(x, y).filter(|b| !over_menu && matches!(b, Button::Ancestor(_) | Button::Up | Button::Down | Button::MapView(_) | Button::ToggleDeck | Button::StatusScreen | Button::Library | Button::HomeUtil(_)));
        // Buttons and found rows light up under the pointer: redraw over them.
        let lit = !over_menu && (self.button_at(x, y).is_some() || self.found.iter().any(|(r, _)| r.contains(x, y)));
        // A card's way home, a source tick and its line, a line and its ticks.
        let live = self.hover_motion_on();
        // Not while zooming: the pointer is over the shrunk new die then (a
        // click just went in), not over a card it means.
        self.hover_lit.set(self.hover.filter(|_| !self.zooming(now)), now, live);
        let via = if self.find.is_none() { self.via_at(x, y, now) } else { None };
        let via_moved = self.via_lit.wanted() != via.as_ref();
        self.via_lit.set(via, now, live);
        if let (true, Some((selection, tick))) = (via_moved, via) {
            if let Some((.., Some(number), true)) = self.vias().into_iter().find(|v| v.0 == selection && v.1 == tick) {
                self.reveal = Some(number);
            }
        }
        let source = if self.find.is_none() { self.source_rows.iter().find(|(r, _)| r.contains(x, y)).map(|(_, n)| *n) } else { None };
        let source_moved = self.source_lit.wanted() != source.as_ref();
        self.source_lit.set(source, now, live);
        let rippled = moved && self.ripple_moved(x, y, now);
        // A key cap under the pointer lifts (and the one left settles).
        let cap_moved = self.caps_point(x, y, now);
        let url_tip = self.hover_url_tip(x, y, over_menu);
        let text_drag = self.text_dragging() && self.text_mouse_drag(x * self.scale, y * self.scale);
        before != self.hover || bar_before != self.bar_hover || lit || via_moved || source_moved || tip_moved || menu_moved || rules_moved || hub_moved || rippled || cap_moved || url_tip || text_drag
    }

    /// The pointer moved to (x, y), logical: over the die, a ring may start
    /// or the wake follows it. True when there's something to draw.
    fn ripple_moved(&mut self, x: f32, y: f32, now: Instant) -> bool {
        if !self.ripple_on(now) {
            self.ripples.clear();
            return false;
        }
        if self.layout.die.contains(x, y) && !self.scrim_covers(x, y) {
            self.ripples.moved([x, y], now, self.settings.ripple);
        } else {
            self.ripples.left();
        }
        self.ripples.busy(now)
    }

    /// Shots: where the pointer is, logical pixels (nothing lights or
    /// ripples from it on its own; `--motion ripple` and `wake` start there).
    pub fn shot_pointer(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
    }

    /// Where the pointer is, physical pixels (shots).
    pub fn pointer_physical(&self) -> (f32, f32) {
        (self.pointer.0 * self.scale, self.pointer.1 * self.scale)
    }

    /// The pointer left the window: nothing under it. True when something was.
    pub fn point_away(&mut self) -> bool {
        let now = crate::clock::now();
        let live = self.hover_motion_on();
        let lit = self.via_lit.wanted().is_some() | self.source_lit.wanted().is_some();
        self.via_lit.set(None, now, live);
        self.source_lit.set(None, now, live);
        self.hover_lit.set(None, now, live);
        let hub = std::mem::take(&mut self.hover_state.hub) && self.hub_cut_now();
        // What's spreading fades on; coming back in starts a ring.
        self.ripples.left();
        let cap = self.caps_away();
        let rules = self.rules_point_away();
        self.hover.take().is_some() | self.bar_hover.take().is_some() | lit | hub | cap | rules
    }

    pub fn pointing(&self, x: f32, y: f32) -> bool {
        let (x, y) = (x / self.scale, y / self.scale);
        let link = self.edit.is_none() && self.note_links.hits.iter().any(|(r, _)| r.contains(x, y));
        let pick = self.pick_rows.iter().any(|(r, _)| r.contains(x, y));
        // Over the menu: its rows and the caps (`modal.rs`).
        if let Some(on) = self.modal_pointing(x, y) {
            return on;
        }
        // A view in the map's place: its own targets, the caps and a live
        // board's buttons, nothing under it (`cover.rs`).
        if let Some(on) = self.cover_pointing(x, y) {
            return on;
        }
        // The side panes: none changes the hand yet (`side_pane.rs`).
        if let Some(on) = self.side_pane_pointing(x, y).or_else(|| self.props_pointing(x, y)).or_else(|| self.page_pointing(x, y)) {
            return on;
        }
        link || pick || self.cap_at(x, y).is_some() || self.over_preview(x, y) || self.hit_die(x, y, crate::clock::now()).is_some_and(|s| s != Selection::Center) || self.found.iter().any(|(r, _)| r.contains(x, y)) || self.button_at(x, y).is_some()
    }

    /// Left mouse button pressed at physical `(x, y)`: places caret and begins
    /// drag selection inside an open single-line `TextInput` (`Find`, in-note
    /// `Ctrl+F`, or `Navigator Chat`). Respects higher overlays and covers.
    pub fn input_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if self.modal_is_open(Modal::Menu) || self.modal_is_open(Modal::Picker) || self.modal_is_open(Modal::Status) || self.modal_is_open(Modal::RunLog) {
            return false;
        }
        let (lx, ly) = (x / self.scale, y / self.scale);
        if self.modal_is_open(Modal::Find) {
            return self.find_input_mouse_down(lx, ly);
        }
        if self.cover_open() {
            return false;
        }
        if self.props_input_mouse_down(lx, ly) {
            return true;
        }
        if self.button_at(lx, ly).is_some() {
            return false;
        }
        if self.edit_find_open()
            && !(self.pick_open() && self.pick_rows.iter().any(|(r, _)| r.contains(lx, ly)))
            && self.edit_find_mouse_down(lx, ly)
        {
            return true;
        }
        self.side_pane_is_open(SidePane::Chat) && self.chat_input_mouse_down(lx, ly)
    }

    /// Pointer moved to physical `(x, y)` while dragging in a single-line `TextInput`.
    pub fn input_mouse_drag(&mut self, x: f32, _y: f32) -> bool {
        let lx = x / self.scale;
        if self.find_input_dragging() {
            return self.find_input_mouse_drag(lx);
        }
        if self.edit_find_dragging() {
            return self.edit_find_mouse_drag(lx);
        }
        if self.props_input_dragging() {
            return self.props_input_mouse_drag(lx);
        }
        if self.chat_input_dragging() {
            return self.chat_input_mouse_drag(lx);
        }
        false
    }

    /// Left mouse button released: ends any active single-line `TextInput` drag.
    pub fn input_mouse_up(&mut self) -> bool {
        self.find_input_mouse_up() || self.edit_find_mouse_up() || self.props_input_mouse_up() || self.chat_input_mouse_up()
    }

    /// True while a mouse drag selection is active in any single-line `TextInput`.
    pub fn input_dragging(&self) -> bool {
        self.find_input_dragging() || self.edit_find_dragging() || self.props_input_dragging() || self.chat_input_dragging()
    }

    /// Click at physical `(x, y)`. Returns `Some(action_id)` when a Command Palette
    /// row was clicked (after closing the palette), for `App::run_palette_action`.
    pub fn click(&mut self, x: f32, y: f32, now: Instant) -> Option<String> {
        let (x, y) = (x / self.scale, y / self.scale);
        // Any click calls HEALTH's paid question off (Enter after it never
        // starts a run).
        self.side_pane_unask();
        // And takes the ring off what the debrief's Tab was on.
        self.debrief_unring();
        // An open model list is on top of everything: a row picks, anywhere
        // else closes it. So is the right-click menu: a row does its
        // thing, anywhere else closes it (and the click does nothing more).
        if self.modal_click_first(x, y, now) {
            return None;
        }
        // A view in the map's place (`cover.rs`): lineage's page centres,
        // a line's words read whole; the timeline's row centres, its
        // question's title selects the question, and a click on What's
        // running beside it goes to its buttons. Nothing under it.
        if self.cover_click(x, y, now) {
            return None;
        }
        // And the run log: a row opens its debrief; outside, closes.
        if self.modal_click(x, y, now) {
            return None;
        }
        // The guide: a tab, step or chapter does what its key does; nothing
        // under it is clicked. HEALTH as a box over the map (a window with
        // no side pane): a row chooses it; anywhere else in the box does
        // nothing, and never reaches the map under it. The chat or the
        // debrief clicked takes the keys (`side_pane.rs`).
        if self.find.is_none() && (self.side_pane_click(x, y, now) || self.props_click(x, y) || self.page_click(x, y, now) || self.like_click(x, y)) {
            return None;
        }
        // (A click on the map takes LIKE THIS's keys back too. With no side
        // panel the list had the text's place under the map strip, and
        // closing it lays the map out again, so the click lands nowhere.)
        if self.layout.die.contains(x, y) && self.like.open {
            self.toggle_like();
            if self.layout.side.is_none() {
                self.keys_to_map();
                return None;
            }
        }
        // A click on the map gives it the keys; in the notes (reading, with
        // no box or chat open), the notes.
        if self.find.is_none() && self.layout.die.contains(x, y) && !self.text_area().contains(x, y) {
            self.keys_to_map();
        } else if self.find.is_none() && !self.side_pane_blocks_notes_keys() && self.edit.is_none() && self.text_area().contains(x, y) {
            self.notes_keys = true;
            self.board_keys = false;
        }
        // A box's model chip or Add role pill answers while the box is open.
        if self.find.is_some() {
            if let Some(button @ (Button::BoxModel | Button::AddRole(_))) = self.button_at(x, y) {
                self.press(button, now);
                return None;
            }
        }
        // The pick list and the board's buttons sit on top, so they come first.
        if self.find.is_none() && self.pick_click(x, y) {
            return None;
        }
        if self.find.is_none() {
            if let Some(button) = self.button_at(x, y) {
                match button {
                    Button::DebriefDecide(choice) => self.debrief_choice_click(choice, x, y, now),
                    _ => self.press(button, now),
                }
                return None;
            }
        }
        // While writing: a click in the text moves the cursor; anywhere else
        // saves first (and stays if it can't), then does what it does.
        if self.edit.is_some() && self.find.is_none() && (self.edit_click(x, y) || !self.end_edit()) {
            return None;
        }
        if self.edit.is_none() && self.find.is_none() && self.click_note_link(x, y, now) {
            return None;
        }
        if let Some(row) = self.found.iter().position(|(r, _)| r.contains(x, y)) {
            if let Some(find) = &mut self.find {
                find.chosen = self.found_first + row;
            }
            return self.find_choose(now);
        }
        if self.find.is_some() {
            if self.find_input_click(x, y) {
                return None;
            }
            self.close_find();
            return None;
        }
        if let Some(button) = self.button_at(x, y) {
            self.press(button, now);
            return None;
        }
        // The preview opens the page it shows, as a click on its cell does.
        if self.click_preview(x, y, now) {
            return None;
        }
        match self.hit_die(x, y, now) {
            Some(Selection::Center) => self.selection = Selection::Center,
            // A click on the fold of agent pages opens it, as Enter does.
            Some(selection @ Selection::Cell(group, _)) if self.fold_at(selection) => {
                self.selection = selection;
                self.unfold(group);
            }
            Some(selection) => {
                if let Some(id) = self.selected_id(selection) {
                    self.go(&id, now, true);
                }
            }
            None => {}
        }
        None
    }

    pub fn background(&self) -> Rgb {
        self.theme.bg
    }
}
