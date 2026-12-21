//! Overlays over the window (refactor 3b): Find's boxes, the run log, the
//! model list and the right-click menu. Their state stays in its own
//! fields (`Scene::find`, `run_log`, `picker`, `menu`) and their own files
//! (`find.rs` for Find since refactor 3d, `runlog.rs`, `chat.rs`'s
//! `Picker`, `menu.rs`); every other part of Delve that has to know one is
//! open asks here, through one `modal_` method per spot, each walking the
//! open overlays top first with an exhaustive `match` on `Modal` and no
//! wildcard arm: a new overlay is a compile error at every spot until
//! each one decides.
//!
//! The stack, top first (`STACK`): the menu, the model list, the run log,
//! Find. What really opens together: the model list over the Expand or
//! `?` box (its chip) or the chat; the menu over the map, a pane or the
//! run log. The menu and the model list never both open (a right-click
//! closes the list; the menu has every key and click, so no list opens
//! under it), nor does the run log with either (opening it closes them).
//! Find and the run log are one at a time too, but for a chat reply's
//! FIND landing while the log is open: the log then stays on top.

use std::time::Instant;

use winit::keyboard::Key;

use super::{Mode, Scene};
use crate::gpu::{Gpu, Quad};

/// One overlay over the window (`Scene::modals`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    /// The right-click menu (`menu.rs`): over everything, a view in the
    /// map's place too. Closing it gives the keys back to what had them.
    Menu,
    /// The model list (`chat.rs`'s `Picker`): over the Expand or `?` box
    /// whose chip opened it, or over the chat; in the page window too.
    Picker,
    /// The upward status popover (`status_popover.rs`): anchored above the
    /// bottom panel's status screen, over the map or a cover view.
    Status,
    /// The run log (Ctrl+H, `runlog.rs`): a box over the map.
    RunLog,
    /// Find's boxes (`find.rs`): Find, Add, Rename, `/`, `?`, Expand,
    /// the lens list and the review list, over the map.
    Find,
}

/// The overlays, top first: the order a key, a click or the bar's hints
/// ask them in.
const STACK: [Modal; 5] = [Modal::Menu, Modal::Picker, Modal::Status, Modal::RunLog, Modal::Find];

/// What the window does after an overlay took a key (`key_on`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Took {
    /// Draws again.
    Redraw,
    /// Asks what's under the pointer again first (the run log's rows
    /// moved), then draws.
    Pointer,
    /// Command Palette closed and requested running this `ActionRegistry` ID.
    Action(String),
}

/// Where the input method's text goes after the overlays (`Ime::Commit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImeTo {
    /// A box took it.
    Taken,
    /// A list box (Expand, the lens or review list) is open: only the
    /// text being written may take it, never the chat behind the box.
    Writing,
    /// No box: writing, then the chat, as before.
    Anywhere,
}

/// Which overlays a `modal_quads` call draws, at its place in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Depth {
    /// Over the map, under the writing box's pick list and the tooltip:
    /// Find's box, then the run log.
    Boxes,
    /// Over everything: the model list, then the menu.
    Lists,
    /// Over a view in the map's place: the menu alone (the boxes and the
    /// list wait for the map).
    OverCover,
    /// The page window: the chat's model list, which points into its pane.
    PageWindow,
}

impl Scene {
    /// The open overlays, top first.
    pub fn modals(&self) -> Vec<Modal> {
        STACK.into_iter().filter(|m| self.modal_is_open(*m)).collect()
    }

    /// Whether this overlay is open.
    pub fn modal_is_open(&self, m: Modal) -> bool {
        match m {
            Modal::Menu => self.menu.is_some(),
            Modal::Picker => self.picker.is_some(),
            Modal::Status => self.status_popover.is_some(),
            Modal::RunLog => self.run_log.is_some(),
            Modal::Find => self.find.is_some(),
        }
    }

    /// Closes this overlay (Ctrl+J and Ctrl+Shift+A close the model list).
    pub fn modal_close(&mut self, m: Modal) {
        match m {
            Modal::Menu => self.menu = None,
            Modal::Picker => self.picker = None,
            Modal::Status => self.status_popover = None,
            Modal::RunLog => self.run_log = None,
            Modal::Find => self.close_find(),
        }
    }

    // ---- keys ----

    /// `key_on`, before the anywhere keys: the menu has every key while
    /// it's open (true: it took this one). The status popover takes its own
    /// navigation/dismissal keys (Esc, arrows, Enter, Page Up/Down) even
    /// over cover views, letting other shortcuts pass through.
    pub fn modal_first_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool, now: Instant) -> bool {
        for m in self.modals() {
            match m {
                Modal::Menu => {
                    self.menu_key(key, ctrl, shift, alt, now);
                    return true;
                }
                Modal::Status => {
                    if self.status_popover_key(key, now) {
                        return true;
                    }
                }
                // They have the keys the anywhere keys, a view in the
                // map's place and the panes leave (`modal_key`).
                Modal::Picker | Modal::RunLog | Modal::Find => {}
            }
        }
        false
    }

    /// `key_on`, after the settings pane: the model list, the run log or
    /// Find's box has every key left while open (None: none is open, the
    /// key goes on). `press.paste` reads the clipboard (Ctrl+V in a box).
    pub fn modal_key(&mut self, press: &super::PanePress<'_>) -> Option<Took> {
        for m in self.modals() {
            match m {
                // (They had their keys first, `modal_first_key`.)
                Modal::Menu | Modal::Status => {}
                Modal::Picker => {
                    self.picker_key(press.key, press.ctrl);
                    return Some(Took::Redraw);
                }
                Modal::RunLog => {
                    self.run_log_key(press.key, press.now);
                    return Some(Took::Pointer);
                }
                // Find/Review/Lens/CommandPalette hotkeys close or swap the box first; the rest are the box's.
                Modal::Find => {
                    if !self.box_key(press.key, press.ctrl, press.shift, press.alt) {
                        if let Some(action_id) = self.find_key(press.key, press.text, press.ctrl, press.shift, press.alt, press.now, press.paste) {
                            return Some(Took::Action(action_id));
                        }
                    }
                    return Some(Took::Redraw);
                }
            }
        }
        None
    }

    /// Ctrl+, and Ctrl+G (and a chat reply's map moves): a box or a model
    /// list keeps the keys until it closes (true: one is open).
    pub fn modal_holds_keys(&self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Picker | Modal::Find => return true,
                // (The menu had the key first; the run log and status popover
                // give way to settings, HEALTH and other modals.)
                Modal::Menu | Modal::Status | Modal::RunLog => {}
            }
        }
        false
    }

    /// Opening the settings, HEALTH or the player: not over a box, a model
    /// list or the menu (true: one is open, nothing opens). The run log and
    /// status popover give way.
    pub(super) fn modal_refuses_panes(&self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Menu | Modal::Picker | Modal::Find => return true,
                Modal::Status | Modal::RunLog => {}
            }
        }
        false
    }

    /// HEALTH's paid question waits only while nothing is over it: any
    /// overlay calls it off (true: one is open).
    pub(super) fn modal_open(&self) -> bool {
        match self.modals().first() {
            Some(Modal::Menu | Modal::Picker | Modal::Status | Modal::RunLog | Modal::Find) => true,
            None => false,
        }
    }

    /// `notes_have_keys`, `board_has_keys`: an overlay has the keys, so
    /// the notes and What's running's title don't (true: one is open).
    pub(super) fn modal_blocks_keys(&self) -> bool {
        match self.modals().first() {
            Some(Modal::Menu | Modal::Picker | Modal::Status | Modal::RunLog | Modal::Find) => true,
            None => false,
        }
    }

    /// `settle_keys`, the notes' focus edge and Tab to the notes: an
    /// overlay that took the keys from the notes for good, so they're the
    /// map's when it closes (true). The menu and status popover give them back to the notes.
    pub(super) fn modal_settles_keys(&self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Picker | Modal::RunLog | Modal::Find => return true,
                Modal::Menu | Modal::Status => {}
            }
        }
        false
    }

    /// `sync_ime`: the input method is on while a box takes text.
    pub fn modal_wants_ime(&self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Find => return true,
                Modal::Menu | Modal::Picker | Modal::Status | Modal::RunLog => {}
            }
        }
        false
    }

    /// `Ime::Commit`: dictation goes into an open box that takes text
    /// (even with its model list over it); a list box takes none and keeps
    /// it from the chat. `add` puts the text in the box's line.
    pub fn modal_ime(&mut self, text: &str, add: fn(&mut String, &str)) -> ImeTo {
        for m in self.modals() {
            match m {
                // No text box of their own: it goes under them.
                Modal::Menu | Modal::Picker | Modal::Status | Modal::RunLog => {}
                Modal::Find => {
                    let Some(find) = self.find.as_mut().filter(|f| !matches!(f.mode, Mode::Lens | Mode::Review | Mode::Expand)) else { return ImeTo::Writing };
                    let _ = add;
                    if find.mode == Mode::Go && find.input.is_empty() {
                        if let Some(rest) = text.trim_start().strip_prefix('>') {
                            find.mode = Mode::Commands { from_find: true };
                            find.chosen = 0;
                            find.scroll = 0;
                            find.wheel = 0.0;
                            let _ = find.input.insert_single_line(rest);
                            return ImeTo::Taken;
                        }
                    }
                    if find.input.insert_single_line(text) {
                        find.chosen = 0;
                        find.scroll = 0;
                    }
                    return ImeTo::Taken;
                }
            }
        }
        ImeTo::Anywhere
    }

    // ---- the pointer ----

    /// `click` (logical), before a view in the map's place: a list on top
    /// has the click (true). The model list: a row picks, anywhere else
    /// closes it. The menu: a row does its thing, anywhere else closes it
    /// (and the click does nothing more).
    pub(super) fn modal_click_first(&mut self, x: f32, y: f32, now: Instant) -> bool {
        for m in self.modals() {
            match m {
                Modal::Menu => {
                    self.menu_click(x, y, now);
                    return true;
                }
                Modal::Picker => {
                    self.picker_click(x, y);
                    return true;
                }
                Modal::Status => {
                    self.status_popover_click(x, y, now);
                    return true;
                }
                // Under a view in the map's place (`modal_click`).
                Modal::RunLog | Modal::Find => {}
            }
        }
        false
    }

    /// `click` (logical), after a view in the map's place: the run log's
    /// row opens its debrief, outside it closes (true). Find's
    /// clicks stay in `click` (`pointer.rs`), beside the map's.
    pub(super) fn modal_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        for m in self.modals() {
            match m {
                Modal::RunLog => {
                    self.run_log_click(x, y, now);
                    return true;
                }
                // (They had it first, `modal_click_first`.)
                Modal::Menu | Modal::Picker | Modal::Status => {}
                Modal::Find => {}
            }
        }
        false
    }

    /// `right_click`: a model list or status popover on top closes, as a click
    /// would; a box keeps the map behind it still (true: an overlay took it).
    /// Over the run log, or an open menu, the menu opens on what's under it.
    pub(super) fn modal_right_click(&mut self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Picker => {
                    self.picker = None;
                    return true;
                }
                Modal::Status => {
                    self.status_popover = None;
                    return true;
                }
                Modal::Find => return true,
                Modal::Menu | Modal::RunLog => {}
            }
        }
        false
    }

    /// `pointing` (logical): over the menu, the hand only on its rows and
    /// the caps (None: the pointer goes on to what's under).
    pub(super) fn modal_pointing(&self, x: f32, y: f32) -> Option<bool> {
        for m in self.modals() {
            match m {
                Modal::Menu => return Some(self.over_menu_row(x, y) || self.cap_at(x, y).is_some()),
                Modal::Status => {
                    return Some(
                        self.over_status_popover_link_row(x, y)
                            || self.button_at(x, y) == Some(super::Button::StatusScreen),
                    );
                }
                Modal::Picker | Modal::RunLog | Modal::Find => {}
            }
        }
        None
    }

    /// The key caps: none lifts or is clicked under the open menu or status
    /// popover (true: an overlay covers (x, y), logical).
    pub(super) fn modal_covers(&self, x: f32, y: f32) -> bool {
        for m in self.modals() {
            match m {
                Modal::Menu => return self.over_menu(x, y),
                Modal::Status => return self.over_status_popover(x, y),
                Modal::Picker | Modal::RunLog | Modal::Find => {}
            }
        }
        false
    }

    /// `scroll_at`, first: the cards move under an open menu, so it
    /// closes, as menus do.
    pub(super) fn modal_wheel(&mut self) {
        for m in self.modals() {
            match m {
                Modal::Menu => self.menu = None,
                Modal::Picker | Modal::Status | Modal::RunLog | Modal::Find => {}
            }
        }
    }

    /// `scroll_at`, after a view in the map's place: the status popover or
    /// run log scrolls (true: it had the wheel).
    pub(super) fn modal_scroll(&mut self, lines: f32) -> bool {
        for m in self.modals() {
            match m {
                Modal::Status => {
                    self.status_popover_scroll(lines * 40.0);
                    return true;
                }
                Modal::RunLog => {
                    self.run_log_scroll(lines * 48.0);
                    return true;
                }
                Modal::Find => return self.find_list_scroll(lines),
                Modal::Menu | Modal::Picker => {}
            }
        }
        false
    }

    /// `ripple_on`: no ripple under an overlay (false: one is open).
    pub(super) fn modal_ripples(&self) -> bool {
        match self.modals().first() {
            Some(Modal::Menu | Modal::Picker | Modal::Status | Modal::RunLog | Modal::Find) => false,
            None => true,
        }
    }

    // ---- drawing ----

    /// `frame`: the map's tooltip waits under an open box or status popover (true).
    pub(super) fn modal_hides_tip(&self) -> bool {
        for m in self.modals() {
            match m {
                Modal::Find | Modal::Status => return true,
                Modal::Menu | Modal::Picker | Modal::RunLog => {}
            }
        }
        false
    }

    /// `frame` and the page window: the overlays drawn at this depth,
    /// bottom first. Each one's own drawing runs whether it's open or not,
    /// as before (Find's clears its rows while shut).
    pub(super) fn modal_quads(&mut self, gpu: &Gpu, depth: Depth) -> Vec<Quad> {
        let mut quads = Vec::new();
        for m in STACK.into_iter().rev() {
            let drawn = match m {
                Modal::Find | Modal::RunLog => depth == Depth::Boxes,
                Modal::Picker => matches!(depth, Depth::Lists | Depth::PageWindow),
                Modal::Status | Modal::Menu => matches!(depth, Depth::Lists | Depth::OverCover),
            };
            if drawn {
                quads.extend(match m {
                    Modal::Find => self.find_quads(gpu),
                    Modal::RunLog => self.run_log_quads(gpu),
                    Modal::Status => self.status_popover_quads(gpu),
                    Modal::Picker => self.picker_quads(gpu),
                    Modal::Menu => self.menu_quads(gpu),
                });
            }
        }
        quads
    }

    /// `mode_hints`, before a view in the map's place: the menu's keys.
    pub(super) fn modal_first_hints(&self) -> Option<(&'static str, String)> {
        for m in self.modals() {
            match m {
                Modal::Menu => {
                    if let Some(hints) = self.menu_keys() {
                        return Some(hints);
                    }
                }
                // Under a view in the map's place (`modal_hints`).
                Modal::Picker | Modal::Status | Modal::RunLog | Modal::Find => {}
            }
        }
        None
    }

    /// `mode_hints`, after a view in the map's place: the overlay's tag
    /// and its keys in words.
    pub(super) fn modal_hints(&self) -> Option<(&'static str, String)> {
        for m in self.modals() {
            match m {
                // (`modal_first_hints`.)
                Modal::Menu | Modal::Status => {}
                Modal::Picker => return Some(("MODELS", "↑↓ choose · Enter picks · Esc closes the list · Ctrl+M next".into())),
                Modal::RunLog => return Some(("RUNS", "↑↓ choose · Enter its debrief · Esc closes · wheel, Page Up/Down scroll".into())),
                Modal::Find => return self.find_hints(),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::layer_guard::{self, Layer};
    use super::super::*;
    use std::time::Instant;
    use winit::keyboard::{Key, NamedKey};

    /// The overlays' fields, where each may be read directly, and why
    /// (`layer_guard::scan` runs every check on the rest).
    const MODALS: Layer = Layer {
        seam: "a `modal_` method (src/scene/modal.rs)",
        fields: &["find", "run_log", "picker", "menu", "status_popover"],
        // The seam, and the shots, which set a picture's overlays up by
        // hand (`--find`, `--pick`, `--menu`).
        skipped: &[("src/scene/modal.rs", "the seam itself"), ("src/shot.rs", "shot helpers set overlays up for a picture")],
        own_files: &[],
        // (file, field): the overlay's own file asks its own state.
        own_fields: &[
            // The menu's own file (`Menu`, its keys, rows and drawing).
            ("src/scene/menu.rs", "menu"),
            // The status popover's own file.
            ("src/scene/status_popover.rs", "status_popover"),
            // The run log's own file.
            ("src/scene/runlog.rs", "run_log"),
            // The model list lives with the chat (`Picker`, `open_picker`):
            // picking, drawing it, and the chat closing its own list.
            ("src/scene/chat/picking.rs", "picker"),
            ("src/scene/chat/picker_draw.rs", "picker"),
            ("src/scene/chat/talking.rs", "picker"),
            // Find's own file (its keys, rows and drawing; refactor 3d).
            ("src/scene/find.rs", "find"),
            // Find's clicks stay in `Scene::click`, beside the map's
            // (`pointer.rs` since split 1a).
            ("src/scene/pointer.rs", "find"),
            // Ctrl+V's drop fills the add box's query and chosen row
            // (`drop_held`, `hold.rs` since split 1a).
            ("src/scene/hold.rs", "find"),
            // The review list, one of Find's modes (moved out of
            // `scene.rs` in 9.5a): its rows and chosen row are Find's state.
            ("src/scene/review_list.rs", "find"),
            // Its 9.5a keys (RUN, ↑↓ following the map): the chosen row.
            ("src/scene/review_runs.rs", "find"),
            // (Found by refactor 4a's `match` check.) The model list asks
            // which box it picks for (`box_picking`): Find's mode, not
            // whether an overlay is open.
            ("src/scene/chat/picking.rs", "find"),
            // (Found by refactor 4a's `let Some(` check.) `--motion find`
            // reads Find's query to light the map for a picture, as
            // `shot.rs` sets overlays up.
            ("src/scene/motion_shot.rs", "find"),
        ],
        // Everyone else asks `modal_is_open(Modal::…)`.
        opens: &[("menu_open", &["src/scene/menu.rs"]), ("run_log_open", &["src/scene/runlog.rs"])],
    };

    /// Test 1: outside `modal.rs` and each overlay's own file, nothing asks
    /// whether an overlay is open: every spot goes through a `modal_`
    /// method, so a new overlay is a compile error at each one.
    #[test]
    fn every_overlay_check_goes_through_modal() {
        layer_guard::assert_guarded(&MODALS);
    }

    /// Test 2: `modal.rs` has a `Modal` enum, and its matches name every
    /// variant: no wildcard arm, and each `modal_` method names each
    /// variant, so a new overlay fails to compile at every spot.
    #[test]
    fn every_match_names_every_overlay() {
        let code = layer_guard::file_code("src/scene/modal.rs");
        let variants = layer_guard::enum_variants(&code, "Modal");
        assert_eq!(variants.len(), 5, "Modal's variants: {variants:?}");
        layer_guard::assert_no_wildcard_arms(&code, "modal.rs");
        let hooks = layer_guard::assert_hooks_name_every_variant(&code, "modal_", "Modal", &variants);
        assert!(hooks >= 12, "modal.rs has a `modal_` method per spot: {hooks}");
    }

    /// Test 3 (stacking): while any overlay is open the notes and What's
    /// running's title have no keys; the menu gives them back when it
    /// closes.
    #[test]
    fn no_keys_for_the_notes_or_the_board_under_an_overlay() {
        let now = Instant::now();
        let (mut scene, _dir) = super::super::caps::test_scene("modal-keys", 2560.0, 1400.0);
        type Opens = fn(&mut Scene);
        let open: [(&str, Opens); 5] = [
            ("find", |s| s.find = Some(Find::new(Mode::Go))),
            ("the run log", |s| s.toggle_run_log()),
            ("the status popover", |s| s.toggle_status_popover()),
            ("the model list", |s| s.open_picker(chat::Picking::Chat)),
            ("the menu", |s| s.menu_for_selection(Instant::now())),
        ];
        for (what, opens) in open {
            assert!(scene.keys_to_notes(), "{what}: the notes take the keys");
            assert!(scene.notes_have_keys());
            opens(&mut scene);
            assert!(!scene.notes_have_keys(), "{what}: the notes have no keys under it");
            scene.find = None;
            scene.run_log = None;
            scene.status_popover = None;
            scene.picker = None;
            scene.menu = None;
            scene.keys_to_map();
            // What's running's title (Tab from the notes).
            assert!(scene.keys_to_notes());
            assert!(scene.reading_key(&Key::Named(NamedKey::Tab), false, false, now));
            assert!(scene.board_has_keys(), "{what}: the board's title has the keys");
            opens(&mut scene);
            assert!(!scene.board_has_keys(), "{what}: the board's title has no keys under it");
            scene.find = None;
            scene.run_log = None;
            scene.status_popover = None;
            scene.picker = None;
            scene.menu = None;
            scene.keys_to_map();
        }
        // The menu gives the keys back: closing it, the notes have them.
        assert!(scene.keys_to_notes());
        scene.menu_for_selection(now);
        scene.settle_keys();
        assert!(!scene.notes_have_keys());
        scene.menu_key(&Key::Named(NamedKey::Escape), false, false, false, now);
        scene.settle_keys();
        assert!(scene.notes_have_keys(), "Esc gives the notes the keys back");
    }

    /// Where an overlay sits in `STACK`'s check below: an exhaustive
    /// `match`, so a new `Modal` variant won't compile until it has a
    /// place here, and the next test then makes `STACK` take it.
    fn slot(m: Modal) -> usize {
        match m {
            Modal::Menu => 0,
            Modal::Picker => 1,
            Modal::Status => 2,
            Modal::RunLog => 3,
            Modal::Find => 4,
        }
    }

    /// Test 2b (3c's review): the hooks walk `STACK`, and an overlay
    /// left off it still compiles, its arms never run. `STACK` names
    /// every overlay exactly once.
    #[test]
    fn stack_names_every_overlay_once() {
        let n = layer_guard::enum_variants(&layer_guard::file_code("src/scene/modal.rs"), "Modal").len();
        let slots: Vec<usize> = super::STACK.iter().map(|m| slot(*m)).collect();
        layer_guard::assert_each_once(&slots, n, "STACK");
    }
}
