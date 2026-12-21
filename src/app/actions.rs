//! Unified keyboard & UI-cap action dispatch (`ActionRegistry`), plus safe
//! execution of `plugin.<plugin>.<action>` and `workflow.<id>` actions.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::time::Instant;

use delve::actions::{ActionScope, CoreAction};
use winit::keyboard::{Key, NamedKey};

use super::platform::{open_target, paste, primary_modifier};
use super::{add_text, App};
use crate::plex::{Dir, Selection};
use crate::scene::{self, KeyAt, Modal, PanePress, Scene, SidePane, Took};
use crate::write::Role;

/// Builds template substitution variables from the focused page (plus single-valued
/// `extra_fields` whose keys pass `delve::plugin::valid_id`).
pub(super) fn plugin_action_vars(scene: &Scene) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    let t = scene.thought();
    let selected = scene.selected_id(scene.selection).unwrap_or_else(|| t.id.clone());
    let kind = scene.focused_kind().to_ascii_lowercase();
    vars.insert("id".into(), t.id.clone());
    vars.insert("page_id".into(), t.id.clone());
    vars.insert("selected".into(), selected);
    vars.insert("kind".into(), kind);
    for (k, vals) in &t.extra_fields {
        if vals.len() == 1
            && delve::plugin::valid_id(k)
            && !matches!(k.as_str(), "id" | "page_id" | "selected" | "kind")
        {
            vars.insert(k.clone(), vals[0].clone());
        }
    }
    vars
}

impl App {
    /// Resolves a winit key event in `scope` through the scene's `ActionRegistry`.
    pub(super) fn resolve_action(&self, scope: ActionScope, key: &Key, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
        let spec = scene::caps::key_spec_from_winit(key, ctrl, shift, alt)?;
        self.scene.actions.resolve(scope, &spec).map(str::to_string)
    }

    /// True when holding this key down should not repeat: the palette and
    /// style toggles, which write no page. A key that writes pages or asks
    /// needs no entry here: `App::key_press` drops its repeats (`held.rs`).
    pub(super) fn is_non_repeating_global(&self, key: &Key) -> bool {
        let ctrl = primary_modifier(self.modifiers);
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        matches!(
                self.resolve_action(ActionScope::Global, key, ctrl, shift, alt).as_deref(),
                Some("core.toggle_palette" | "core.cycle_style")
            )
    }

    /// Drains completed background plugin `command` outcomes onto `Just changed`.
    pub(super) fn poll_plugin_actions(&mut self) -> bool {
        let mut any = false;
        while let Ok((msg, is_error)) = self.plugin_rx.try_recv() {
            self.plugin_pending = self.plugin_pending.saturating_sub(1);
            self.scene.say(msg, is_error);
            any = true;
        }
        any
    }

    /// True when `action_id` may run from a UI cap click in the current modal/pane
    /// state (matching `route_key`'s exact precedence guards).
    fn action_allowed_now(&self, action_id: &str) -> bool {
        if self.scene.modal_is_open(Modal::Menu) {
            return matches!(CoreAction::from_id(action_id), Some(CoreAction::Quit));
        }
        if self.scene.debrief_action_refused(action_id).is_some() {
            return false;
        }
        if let Some(core) = CoreAction::from_id(action_id) {
            return match core {
                CoreAction::Quit
                | CoreAction::CycleStyle
                | CoreAction::ToggleLine
                | CoreAction::TogglePageWindow
                | CoreAction::TogglePalette
                | CoreAction::ReadingSizeUp
                | CoreAction::ReadingSizeDown
                | CoreAction::UiSizeUp
                | CoreAction::UiSizeDown
                | CoreAction::ResetSizes
                | CoreAction::LaunchFresh
                | CoreAction::LibraryHub => true,
                CoreAction::ToggleChat
                | CoreAction::ToggleDebrief
                | CoreAction::ToggleRuns
                | CoreAction::Guide
                | CoreAction::GuideChapters => !self.scene.cover_open(),
                CoreAction::ToggleSettings | CoreAction::ToggleStudio | CoreAction::ToggleHealth | CoreAction::TruthRules => {
                    !self.scene.cover_open() && !self.scene.modal_holds_keys()
                }
                // (Not while writing: `![[` is how a file goes into the text.)
                CoreAction::ToggleFiles => !self.scene.cover_open() && !self.scene.modal_holds_keys() && self.scene.edit.is_none(),
                CoreAction::OpenFind
                | CoreAction::OpenReview
                | CoreAction::OpenLens
                | CoreAction::CommandPalette => {
                    !self.scene.cover_open()
                        && !self.scene.side_pane_is_open(SidePane::Studio)
                        && !self.scene.side_pane_is_open(SidePane::Settings)
                        && !self.scene.modal_is_open(Modal::Picker)
                        && !self.scene.modal_is_open(Modal::RunLog)
                }
                CoreAction::Ask
                | CoreAction::Agent
                | CoreAction::Delete
                | CoreAction::Rename
                | CoreAction::Accept
                | CoreAction::PutBack
                | CoreAction::Expand
                | CoreAction::Label
                | CoreAction::Write
                | CoreAction::Stance
                | CoreAction::Question
                | CoreAction::Hold
                | CoreAction::DropHeld
                | CoreAction::Add
                | CoreAction::AddParent
                | CoreAction::AddChild
                | CoreAction::AddJump
                | CoreAction::Undo
                | CoreAction::Notes
                | CoreAction::Back
                | CoreAction::Forward
                | CoreAction::LevelUp
                | CoreAction::LevelDown
                | CoreAction::Home
                | CoreAction::SetAsHome
                | CoreAction::ImportReferences
                | CoreAction::LookUpWork
                | CoreAction::TogglePin
                | CoreAction::ToggleIdlePulse
                | CoreAction::ToggleAgentPages
                | CoreAction::ToggleLineage
                | CoreAction::ToggleTimeline
                | CoreAction::ToggleSides
                | CoreAction::TogglePdfCover
                | CoreAction::OpenLink
                | CoreAction::OpenLinkBrowser
                | CoreAction::OpenFile
                | CoreAction::ToggleProperties
                | CoreAction::ToggleLikeThis => {
                    !self.scene.cover_open()
                        && !self.scene.side_pane_is_open(SidePane::Studio)
                        && !self.scene.side_pane_is_open(SidePane::Settings)
                        && !self.scene.modal_is_open(Modal::Picker)
                        && !self.scene.modal_is_open(Modal::RunLog)
                        && !self.scene.modal_is_open(Modal::Find)
                        && self.scene.edit.is_none()
                        && !self.scene.side_pane_is_open(SidePane::Health)
                        && !self.scene.side_pane_is_open(SidePane::Player)
                }
            };
        }
        let scope = self.scene.actions.action(action_id).map(|a| a.scope).unwrap_or(ActionScope::Map);
        if self.scene.cover_open() || self.scene.modal_holds_keys() || self.scene.edit.is_some() {
            return false;
        }
        match scope {
            ActionScope::Global => true,
            ActionScope::Map => {
                !self.scene.side_pane_is_open(SidePane::Studio)
                    && !self.scene.side_pane_is_open(SidePane::Settings)
                    && !self.scene.modal_is_open(Modal::RunLog)
                    && !self.scene.side_pane_is_open(SidePane::Health)
                    && !self.scene.side_pane_is_open(SidePane::Player)
            }
        }
    }

    /// A cap on a bar clicked (`scene/caps.rs`): dispatches its named action ID
    /// directly when present (including unbound `[bar.banks]` buttons), or routes
    /// mode-internal caps by their chord. True: quit.
    pub(super) fn press_cap(&mut self, fire: &scene::caps::CapFire) -> bool {
        if let Some(action_id) = fire.action.as_deref() {
            if !self.action_allowed_now(action_id) {
                return false;
            }
            let now = Instant::now();
            let refused = self.scene.refused_action(action_id);
            let pressed = if refused.is_none() { self.scene.bar_press_of_action(action_id) } else { None };
            let map = self.scene.bar_is_map();
            let said = self.scene.said_stamp();
            self.scene.settle_keys();
            if action_id != "core.delete" {
                self.scene.armed = None;
            }
            let quit = self.dispatch_action(action_id, now);
            if action_id == "core.hold" && self.scene.hold.is_some() {
                self.take_copied();
            }
            self.scene.say_refused(refused, said);
            match pressed {
                Some((label, rect)) => self.scene.start_pulse(&label, rect, map, now),
                None => self.scene.repeek(now),
            }
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return quit;
        }
        if let Some(chord) = &fire.chord {
            let held = self.modifiers;
            self.modifiers = chord.modifiers();
            let quit = self.key_in(&chord.key, chord.text().as_deref());
            self.modifiers = held;
            return quit;
        }
        false
    }

    /// Executes an action chosen from the Command Palette (after the palette has closed).
    /// Reports refusals on `Just changed` via the shared `Scene::command_refusal` helper.
    /// Returns `true` only when `core.quit` was chosen.
    pub(super) fn run_palette_action(&mut self, action_id: &str, now: Instant) -> bool {
        let refused = self.scene.command_refusal(action_id);
        let said = self.scene.said_stamp();
        self.scene.settle_keys_for_row();
        if action_id != "core.delete" {
            self.scene.armed = None;
        }
        let quit = if self.action_allowed_now(action_id) {
            self.dispatch_action(action_id, now)
        } else {
            false
        };
        self.scene.web_row_ran();
        self.scene.say_refused(refused, said);
        self.take_copied();
        self.scene.point_at(self.cursor.0, self.cursor.1);
        self.update_cursor();
        self.redraw();
        quit
    }

    /// One key, from the keyboard or a mode cap. True when it means quit.
    pub(crate) fn key_in(&mut self, key: &Key, text: Option<&str>) -> bool {
        // The guide's first walk sees what the key changed (`walk.rs`).
        self.scene.guide_walk_arm();
        let quit = self.key_in_routed(key, text);
        self.walk_watch();
        quit
    }

    fn key_in_routed(&mut self, key: &Key, text: Option<&str>) -> bool {
        // The chat's close ask lasts one key: any other key calls it off
        // before a box, the debrief or the map can take it.
        if !matches!(key, Key::Named(NamedKey::Escape)) {
            self.scene.chat_call_off_close_ask();
        }
        let ctrl = primary_modifier(self.modifiers);
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if !self.scene.studio_is_recording()
            && self.resolve_action(ActionScope::Global, key, ctrl, shift, alt).as_deref() == Some("core.quit")
        {
            return true;
        }
        // A dim button's key (or its click) still runs, so its own refusal
        // shows; where it would say nothing, the button's why does.
        let refused = self.scene.refused_cap(key, ctrl, shift, alt);
        // A lit button's key (from the keyboard or a click) sends its signal.
        let pressed = if refused.is_none() { self.scene.bar_press_of(key, ctrl, shift, alt) } else { None };
        let map = self.scene.bar_is_map();
        let said = self.scene.said_stamp();
        if self.key_on(key, text) {
            return true;
        }
        self.scene.say_refused(refused, said);
        match pressed {
            Some((label, rect)) => self.scene.start_pulse(&label, rect, map, Instant::now()),
            None => self.scene.repeek(Instant::now()),
        }
        false
    }

    pub(super) fn route_key(&mut self, key: &Key, text: Option<&str>) -> bool {
        let now = Instant::now();
        let ctrl = primary_modifier(self.modifiers);
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        // A box (or the chat, or writing) that took the keys from the notes
        // gives them to the map when it's done.
        self.scene.settle_keys();
        // HEALTH's paid question (⇧G) has the first say on every key.
        if self.scene.side_pane_first_key(key, ctrl, shift, alt) {
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        // The right-click menu or standalone label picker has every key while open.
        if self.scene.modal_first_key(key, ctrl, shift, alt, now) {
            self.take_copied();
            self.take_opened_url();
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        let global = self.resolve_action(ActionScope::Global, key, ctrl, shift, alt);
        // Pre-cover global actions (work anywhere, even over cover views and while writing).
        if let Some(core) = global.as_deref().and_then(CoreAction::from_id) {
            let pre_cover = match core {
                CoreAction::CycleStyle => crate::looks::Style::ALL.len() > 1,
                CoreAction::ToggleLine
                | CoreAction::TogglePageWindow
                | CoreAction::TogglePalette
                | CoreAction::ReadingSizeUp
                | CoreAction::ReadingSizeDown
                | CoreAction::UiSizeUp
                | CoreAction::UiSizeDown
                | CoreAction::ResetSizes
                | CoreAction::LaunchFresh
                | CoreAction::LibraryHub => true,
                _ => false,
            };
            if pre_cover {
                self.dispatch_core_action(core, now);
                if matches!(
                    core,
                    CoreAction::ReadingSizeUp
                        | CoreAction::ReadingSizeDown
                        | CoreAction::UiSizeUp
                        | CoreAction::UiSizeDown
                        | CoreAction::ResetSizes
                ) {
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                }
                self.redraw();
                return false;
            }
        }
        // Cover views (lineage L, timeline T, sides B, PDF cover V) take every remaining key while open.
        if self.scene.cover_key(key, text, ctrl, shift, alt, now, &paste) {
            self.take_copied();
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        // Post-cover global actions (panes, guide, and global plugin/workflow hotkeys).
        if let Some(id) = global.as_deref() {
            match CoreAction::from_id(id) {
                Some(
                    core @ (CoreAction::ToggleChat
                    | CoreAction::ToggleDebrief
                    | CoreAction::ToggleRuns
                    | CoreAction::Guide
                    | CoreAction::GuideChapters),
                ) => {
                    self.dispatch_core_action(core, now);
                    if !matches!(core, CoreAction::ToggleChat | CoreAction::ToggleDebrief) {
                        self.scene.point_at(self.cursor.0, self.cursor.1);
                    }
                    self.update_cursor();
                    self.redraw();
                    return false;
                }
                // The Files pane: not while writing (the key goes on to the
                // editor, which does nothing with it).
                Some(
                    core @ (CoreAction::ToggleSettings
                    | CoreAction::ToggleStudio
                    | CoreAction::ToggleHealth
                    | CoreAction::ToggleFiles
                    | CoreAction::TruthRules),
                )
                    if !self.scene.modal_holds_keys() && (core != CoreAction::ToggleFiles || self.scene.edit.is_none()) =>
                {
                    self.dispatch_core_action(core, now);
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                    self.redraw();
                    return false;
                }
                None if !self.scene.modal_holds_keys() && self.scene.edit.is_none() => {
                    self.dispatch_action(id, now);
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                    self.redraw();
                    return false;
                }
                _ => {}
            }
        }
        // Side pane stage 1: settings pane holds every other key while open.
        let press = PanePress { key, text, ctrl, shift, alt, now, paste: &paste, add: add_text };
        if let Some(took) = self.scene.side_pane_key(KeyAt::OverBoxes, &press) {
            self.pane_took(took);
            return false;
        }
        // Modal stack: model picker, run log, or Find/Review/Lens/Commands box.
        if let Some(took) = self.scene.modal_key(&press) {
            self.take_copied();
            // Enter on the add box's LOOK UP row.
            self.take_lookup();
            self.take_web_read();
            self.take_web_keep();
            match took {
                Took::Redraw => {}
                Took::Pointer => {
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                }
                Took::Action(action_id) => {
                    return self.run_palette_action(&action_id, now);
                }
            }
            self.redraw();
            return false;
        }
        // Box-opening global actions (save open text edits first).
        if let Some(
            core @ (CoreAction::OpenFind
            | CoreAction::OpenReview
            | CoreAction::OpenLens
            | CoreAction::CommandPalette),
        ) = global.as_deref().and_then(CoreAction::from_id)
        {
            self.dispatch_core_action(core, now);
            self.redraw();
            return false;
        }
        // Body editor takes every remaining key while open (except Ctrl+I outside in-note find).
        if self.scene.edit.is_some() {
            if !self.scene.edit_find_open()
                && self.resolve_action(ActionScope::Map, key, ctrl, shift, alt).as_deref() == Some("core.toggle_properties")
            {
                self.scene.toggle_properties();
            } else {
                self.edit_key(key, text, ctrl);
            }
            self.update_cursor();
            self.redraw();
            return false;
        }
        // Inline Properties drawer takes keyboard focus while actively visible so map shortcuts never leak.
        if self.scene.props_active() {
            match self.resolve_action(ActionScope::Map, key, ctrl, shift, alt).as_deref() {
                Some("core.toggle_properties") => { self.scene.toggle_properties(); }
                Some("core.write") => self.scene.start_edit(),
                Some("core.undo") => self.scene.undo(),
                Some("core.open_file") => self.open_file(),
                _ => {
                    self.scene.props_key(key, text, ctrl, shift, alt, &paste);
                    self.take_copied();
                }
            }
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        // Page mode's middle text keeps its column while HEALTH or the
        // player has the side panel's keys: Ctrl+C copies a selection made
        // there (with none, Ctrl+C goes on to them). Never over a side
        // panel box with the keys (the chat's, F2's, G's), which copies
        // its own.
        let health_or_player = self.scene.side_pane_is_open(scene::SidePane::Health) || self.scene.side_pane_is_open(scene::SidePane::Player);
        if ctrl
            && !shift
            && !alt
            && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("c"))
            && health_or_player
            && !self.scene.side_pane_wants_ime()
            && self.scene.copy_reading_selection()
        {
            self.take_copied();
            self.redraw();
            return false;
        }
        // Side pane stage 2: HEALTH and explainer player.
        if let Some(took) = self.scene.side_pane_key(KeyAt::UnderBoxes, &press) {
            self.pane_took(took);
            return false;
        }
        // Menu key or Shift+F10: right-click menu for the selection.
        if scene::opens_menu(key, shift) {
            self.scene.menu_for_selection(now);
            self.redraw();
            return false;
        }
        // Side pane stage 3: chat typing and guide keys.
        if let Some(took) = self.scene.side_pane_key(KeyAt::Typing, &press) {
            self.pane_took(took);
            return false;
        }
        // Read-pane selection copy (`Ctrl+C`) intercepts before `CoreAction::Hold`;
        // `Esc` clears an active read-pane selection before leaving notes or closing debrief.
        if ctrl && !shift && !alt && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("c")) && self.scene.copy_text_selection() {
            self.take_copied();
            self.redraw();
            return false;
        }
        if !ctrl && !shift && !alt && matches!(key, Key::Named(NamedKey::Escape)) && self.scene.clear_text_selection() {
            self.redraw();
            return false;
        }
        // LIKE THIS (N): ↑↓, Enter, Ctrl+N, N and Esc while the list has
        // the keys (`like_this.rs`); every other key is the map's.
        if self.scene.like_has_keys() && self.scene.like_key(key, ctrl, shift, alt, now) {
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        // Board / notes focus (via Tab).
        if self.scene.board_has_keys() && self.scene.board_key(key, ctrl, alt) {
            self.scene.armed = None;
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        if self.scene.notes_have_keys() && self.scene.reading_key(key, ctrl, alt, now) {
            self.scene.armed = None;
            self.take_opened_url();
            self.take_web_read();
            self.take_web_keep();
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        let map_action = self.resolve_action(ActionScope::Map, key, ctrl, shift, alt);
        // A first Delete on the centre asks; anything else calls it off.
        if map_action.as_deref() != Some("core.delete") {
            self.scene.armed = None;
        }
        // Side pane stage 4: debrief keys (K, D, Q, R, C, arrows, Esc).
        if let Some(took) = self.scene.side_pane_key(KeyAt::AfterNotes, &press) {
            self.pane_took(took);
            return false;
        }
        // An open debrief's own screen: no key reaches the map or the page
        // under it, and only some actions do (`debrief_pane/steer.rs`).
        if self.scene.debrief_screen_on() {
            match map_action.map(|id| (self.scene.debrief_action_refused(&id), id)) {
                Some((None, id)) => {
                    self.dispatch_action(&id, now);
                }
                Some((Some(why), _)) => self.scene.say(why, false),
                None => {}
            }
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.redraw();
            return false;
        }
        if let Some(action_id) = map_action {
            self.dispatch_action(&action_id, now);
            if action_id == "core.hold" && self.scene.hold.is_some() {
                self.take_copied();
            }
        } else if !self.scene.page_mode_key(key, !ctrl && !shift && !alt, now) {
            // (Page mode's hook first: Enter on the centre opens it; in it,
            // ↑ ↓, Enter and Esc work its list. `page_mode.rs`.)
            self.move_keys(key, now);
        }
        self.scene.point_at(self.cursor.0, self.cursor.1);
        self.update_cursor();
        self.redraw();
        false
    }

    /// Unified action dispatcher for `core.*`, `plugin.<p>.<a>`, and `workflow.<id>`.
    /// Returns `true` only when the action quits the app (`core.quit`).
    pub(super) fn dispatch_action(&mut self, action_id: &str, now: Instant) -> bool {
        if let Some(core) = CoreAction::from_id(action_id) {
            let quit = self.dispatch_core_action(core, now);
            // A view opened in page mode's place (T, L) closes page mode.
            self.scene.page_mode_settle();
            return quit;
        }
        if action_id.starts_with("plugin.") {
            self.dispatch_plugin_action(action_id);
            return false;
        }
        if action_id.starts_with("workflow.") {
            self.dispatch_workflow_action(action_id);
            return false;
        }
        false
    }

    /// Exhaustive dispatch for every built-in `CoreAction` (no wildcard fallback).
    fn dispatch_core_action(&mut self, action: CoreAction, now: Instant) -> bool {
        match action {
            CoreAction::Quit => return true,
            CoreAction::CycleStyle => {
                if crate::looks::Style::ALL.len() > 1 {
                    self.scene.cycle_style();
                }
            }
            CoreAction::ToggleLine => self.scene.toggle_line(),
            CoreAction::TogglePageWindow => {
                let on = !self.want_page.unwrap_or(self.scene.page_open());
                self.want_page = Some(on);
                self.scene.keep_page_window(on);
            }
            CoreAction::TogglePalette => self.scene.toggle_palette(),
            CoreAction::ReadingSizeUp => self.scene.step_text_size(scene::Which::Reading, 1),
            CoreAction::ReadingSizeDown => self.scene.step_text_size(scene::Which::Reading, -1),
            CoreAction::UiSizeUp => self.scene.step_text_size(scene::Which::Ui, 1),
            CoreAction::UiSizeDown => self.scene.step_text_size(scene::Which::Ui, -1),
            CoreAction::ResetSizes => self.scene.reset_text_sizes(),
            CoreAction::ToggleChat => {
                self.scene.modal_close(Modal::Picker);
                self.scene.toggle_chat();
            }
            CoreAction::ToggleDebrief => {
                self.scene.modal_close(Modal::Picker);
                self.scene.toggle_debrief(now);
            }
            CoreAction::ToggleRuns => self.scene.toggle_run_log(),
            CoreAction::ToggleSettings => {
                if !self.scene.modal_holds_keys() {
                    self.scene.toggle_settings();
                }
            }
            CoreAction::ToggleStudio => {
                if !self.scene.modal_holds_keys() {
                    self.scene.toggle_studio();
                }
            }
            CoreAction::ToggleHealth => {
                if !self.scene.modal_holds_keys() {
                    self.scene.toggle_health(now);
                }
            }
            CoreAction::ToggleFiles => {
                if !self.scene.modal_holds_keys() && self.scene.edit.is_none() {
                    self.scene.toggle_files(now);
                }
            }
            CoreAction::Guide => self.scene.toggle_guide(now),
            CoreAction::GuideChapters => self.scene.toggle_guide_chapters(now),
            CoreAction::OpenFind => self.scene.toggle_box(scene::Mode::Go),
            CoreAction::OpenReview => self.scene.toggle_box(scene::Mode::Review),
            CoreAction::OpenLens => self.scene.toggle_box(scene::Mode::Lens),
            CoreAction::CommandPalette => self.scene.toggle_box(scene::Mode::Commands { from_find: false }),
            CoreAction::LaunchFresh => {
                #[cfg(test)]
                {
                    self.fresh_launches += 1;
                    self.scene.say("Opened a new-user test window".into(), false);
                }
                #[cfg(not(test))]
                {
                    match super::platform::spawn_fresh() {
                        Ok(()) => self.scene.say("Opened a new-user test window".into(), false),
                        Err(err) => self.scene.say(err, true),
                    }
                }
            }
            CoreAction::LibraryHub => self.open_library_hub(),
            CoreAction::TruthRules => {
                self.scene.toggle_rules();
            }
            CoreAction::Ask => self.scene.start_ask_box(),
            CoreAction::Agent => self.scene.start_agent_box(),
            CoreAction::Delete => self.scene.delete_selected(now),
            CoreAction::Rename => self.scene.start_rename(),
            CoreAction::Accept => self.scene.accept_selected(),
            CoreAction::PutBack => self.scene.put_back(now),
            CoreAction::Expand => self.scene.start_expand(),
            CoreAction::Label => self.scene.toggle_label_picker(now),
            CoreAction::Write => self.scene.start_edit(),
            CoreAction::Stance => self.scene.cycle_stance(),
            CoreAction::Question => self.scene.cycle_question(),
            CoreAction::Hold => self.scene.hold_selected(),
            CoreAction::DropHeld => self.scene.drop_held(),
            CoreAction::Add => self.scene.start_add(None),
            CoreAction::AddParent => self.scene.start_add(Some(Role::Parent)),
            CoreAction::AddChild => self.scene.start_add(Some(Role::Child)),
            CoreAction::AddJump => self.scene.start_add(Some(Role::Jump)),
            CoreAction::Undo => self.scene.undo(),
            CoreAction::Notes => {
                if !self.scene.side_pane_is_open(SidePane::Chat) {
                    self.scene.keys_to_notes();
                }
            }
            CoreAction::Back => self.scene.back(now),
            CoreAction::Forward => self.scene.forward(now),
            CoreAction::LevelUp => self.scene.level_up(now),
            CoreAction::LevelDown => self.scene.level_down(now),
            CoreAction::Home => self.scene.go_home(now, true),
            CoreAction::SetAsHome => {
                let id = self.scene.focus.clone();
                self.scene.set_home(&id, now);
            }
            CoreAction::ImportReferences => self.ask_references(),
            CoreAction::LookUpWork => self.scene.start_lookup_box(),
            CoreAction::TogglePin => self.scene.toggle_pin(),
            CoreAction::ToggleIdlePulse => self.scene.toggle_idle_pulse(),
            CoreAction::ToggleAgentPages => self.scene.toggle_agent_pages(),
            CoreAction::ToggleLineage => self.scene.toggle_lineage(now),
            CoreAction::ToggleTimeline => self.scene.toggle_timeline(now),
            CoreAction::ToggleSides => self.scene.toggle_sides(now),
            CoreAction::TogglePdfCover => self.scene.toggle_pdf_cover(now),
            CoreAction::OpenLink => self.open_link(),
            CoreAction::OpenLinkBrowser => {
                if let Some(link) = self.scene.web_browser_link() {
                    self.open_outside(link);
                }
            }
            CoreAction::OpenFile => self.open_file(),
            CoreAction::ToggleProperties => {
                self.scene.toggle_properties();
            }
            CoreAction::ToggleLikeThis => self.scene.toggle_like(),
        }
        false
    }

    /// Executes an enabled `plugin.<plugin>.<action>` with scope, `LOCAL`, safe-ID,
    /// scheme allowlist, and non-blocking background argv-command guardrails.
    fn dispatch_plugin_action(&mut self, action_id: &str) {
        let Some(pa) = self.scene.actions.plugin_action(action_id).cloned() else {
            self.scene.say(format!("Plugin action '{action_id}' is not enabled"), true);
            return;
        };
        if let Some(why) = self.scene.plugin_action_scope_refusal(&pa.spec) {
            self.scene.say(why, true);
            return;
        }
        let local = self.scene.local() || delve::plugin::is_local_mode();
        if let Some(why) = self.scene.plugin_action_local_refusal(&pa.spec) {
            self.scene.say(why, true);
            return;
        }
        let vars = plugin_action_vars(&self.scene);
        if pa.spec.url.is_some() {
            match pa.spec.resolve_url(&vars) {
                Ok(url) => {
                    self.open_outside(url);
                    self.scene.say(format!("Opened {}", pa.spec.label), false);
                }
                Err(err) => self.scene.say(format!("{}: {err}", pa.spec.label), true),
            }
        } else if pa.spec.command.is_some() {
            if let Err(err) = pa.spec.resolve_command(&vars) {
                self.scene.say(format!("{}: {err}", pa.spec.label), true);
                return;
            }
            self.scene.say(format!("Running {}…", pa.spec.label), false);
            let tx = self.plugin_tx.clone();
            let spec = pa.spec;
            self.plugin_pending += 1;
            std::thread::spawn(move || {
                let result = match spec.run_command_with_local(&vars, local) {
                    Ok(out) if out.success => {
                        let line = out.stdout.lines().map(str::trim).find(|l| !l.is_empty());
                        let msg = match line {
                            Some(first) => format!("{}: {first}", spec.label),
                            None => format!("{} finished", spec.label),
                        };
                        (msg, false)
                    }
                    Ok(out) => {
                        let detail = out
                            .stderr
                            .lines()
                            .map(str::trim)
                            .find(|l| !l.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("exit {}", out.exit_code.unwrap_or(-1)));
                        (format!("{} failed: {detail}", spec.label), true)
                    }
                    Err(err) => (format!("{}: {err}", spec.label), true),
                };
                let _ = tx.send(result);
            });
        }
    }

    /// Placeholder handler for the reserved `workflow.<id>` namespace.
    fn dispatch_workflow_action(&mut self, action_id: &str) {
        let id = action_id.strip_prefix("workflow.").unwrap_or(action_id);
        self.scene.say(format!("Workflow '{id}' is not installed yet"), false);
    }

    /// Fixed navigation and reading primitives (not rebindable via `keymap.toml`).
    fn move_keys(&mut self, key: &Key, now: Instant) {
        match key {
            Key::Named(NamedKey::ArrowUp) if self.modifiers.alt_key() => self.scene.scroll_notes(-60.0),
            Key::Named(NamedKey::ArrowDown) if self.modifiers.alt_key() => self.scene.scroll_notes(60.0),
            Key::Named(NamedKey::ArrowLeft) if self.modifiers.alt_key() => self.scene.back(now),
            Key::Named(NamedKey::ArrowUp) => self.scene.step(Dir::Up),
            Key::Named(NamedKey::ArrowDown) => self.scene.step(Dir::Down),
            Key::Named(NamedKey::ArrowLeft) => self.scene.step(Dir::Left),
            Key::Named(NamedKey::ArrowRight) => self.scene.step(Dir::Right),
            // Enter on a video page's centre plays it.
            Key::Named(NamedKey::Enter) if self.scene.selection == Selection::Center && self.scene.playable_sheet().is_some() => {
                self.scene.open_player(now);
            }
            Key::Named(NamedKey::Enter) => self.scene.open_selected(now),
            Key::Named(NamedKey::Escape) => self.scene.select_centre(),
            k if matches!(k, Key::Named(NamedKey::PageDown)) || scene::caps::is_space(k) => {
                let page = self.scene.text_area().h * 0.8;
                self.scene.scroll_notes(page);
            }
            Key::Named(NamedKey::PageUp) => {
                let page = self.scene.text_area().h * 0.8;
                self.scene.scroll_notes(-page);
            }
            _ => {}
        }
    }

    /// `core.open_link` (Ctrl+Shift+W): a work's link, or the outlined
    /// source's web link, read in the web reader, its read started off the
    /// loop; with the reader open, the
    /// link in the browser (in tests, `opened_urls`).
    fn open_link(&mut self) {
        if let Some(link) = self.scene.web_link() {
            self.open_outside(link);
        }
        self.take_web_read();
        self.take_web_keep();
    }

    /// `target`, a link or a file, in the browser or its usual app
    /// (`open_target`; in tests, `opened_urls`). Every one goes through
    /// here, counted: a held key that opened one is spent (`held.rs`).
    pub(super) fn open_outside(&mut self, target: impl AsRef<OsStr>) {
        self.opens += 1;
        if self.scene.dry.is_some() {
            #[cfg(test)]
            self.opened_urls.push(target.as_ref().to_string_lossy().into_owned());
        } else {
            open_target(target);
        }
    }

    /// Opens the focused thought's file in its usual app (`core.open_file`).
    pub(super) fn open_file(&mut self) {
        if let Some(path) = self.scene.thought().path.clone() {
            self.open_outside(path);
        }
    }
}
