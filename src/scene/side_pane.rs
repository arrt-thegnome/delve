//! What has the side panel's notes place (refactor 3c): the settings
//! (Ctrl+,), HEALTH (Ctrl+G), the Files pane (Ctrl+Shift+F), the explainer
//! player, the chat (Ctrl+J), the guide (F1) and a debrief. Their state
//! stays in their own fields (`Scene::settings_pane`, `health`,
//! `files_pane`, `player`, `chat`, `guide`, `debrief`)
//! and their own files; every other part of Delve that has to know one is
//! open asks here, through one `side_pane_` method per spot, each walking
//! the open panes with an exhaustive `match` on `SidePane` and no wildcard
//! arm: a new side pane is a compile error at every spot until each one
//! decides.
//!
//! Unlike a view in the map's place (`cover.rs`, one at a time), side
//! panes open together: the chat beside a debrief (in a column of its own,
//! or sharing or taking the pane where there's no room for one), the guide
//! with a debrief (on its left side, or over the pane),
//! HEALTH or the settings over a guide in the pane. What the pane draws
//! is decided once, by `pane_shows_for` (`PaneShows`); what a key, click
//! or wheel does by the hooks below, each in the order the panes had
//! before (`KEYS`, `HINTS`, `CLICKS`, `WHEEL`).
//!
//! Writing (Ctrl+E) is the notes' own (`Scene::edit`, `edit_pane.rs`), not a
//! side pane: its callers ask it beside these hooks.

use std::time::Instant;

use winit::keyboard::Key;

use super::bar::{mode_group, BarGroup, Item, Job};
use super::debrief_pane::SPLIT_MIN;
use super::panel::ScreenLine;
use super::{ImeTo, Scene};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;

mod types;
pub use types::{KeyAt, PanePress, PaneTook};
pub(crate) use types::{pane_shows_for, DebriefState, PaneState};
pub(super) use types::{Behind, Board, Room, Wheel, Window};

/// One pane that can have the side panel's notes place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidePane {
    /// Side Pane Studio (Ctrl+Shift+D): live Theme & Layout editor; This link's place too.
    Studio,
    /// The settings (Ctrl+,): every key while open; This link's place too.
    Settings,
    /// HEALTH (Ctrl+G): in the notes' place, or a box over the map in a
    /// window with no side panel. Its paid question has the first key.
    Health,
    /// The explainer player: the whole side panel for its frame, in the
    /// main window (the page window says so).
    Player,
    /// The Navigator chat (Ctrl+J): the typing keys while it has them.
    Chat,
    /// The guide (F1): in the pane, or on a debrief's left side.
    Guide,
    /// A finished run's debrief: a screen of its own, its reading frame
    /// the pane.
    Debrief,
    /// The Files pane (Ctrl+Shift+F): as HEALTH, in the notes' place or a
    /// box over the map; every key while open.
    Files,
    /// The PDF reader (10.2c-2, a `.pdf` chip): as the Files pane, in the
    /// notes' place or a box over the map; all but Ctrl and Alt keys.
    Pdf,
    /// Truth rules (`README.md`, step 10.8b-2): read-only in the notes' place
    /// or as a floating box over the map when `layout.side.is_none()`.
    Rules,
    /// The web reader (a work's link, Ctrl+Shift+W, step 10.10b-1b): as
    /// Truth rules, in the notes' place or a box over the map.
    Web,
}

/// The order keys walk the panes in (each stage of `key_on` asks only
/// some of them, `KeyAt`).
const KEYS: [SidePane; 11] = [SidePane::Studio, SidePane::Settings, SidePane::Health, SidePane::Files, SidePane::Rules, SidePane::Web, SidePane::Pdf, SidePane::Player, SidePane::Chat, SidePane::Guide, SidePane::Debrief];
/// The order the bar's hints ask them in.
const HINTS: [SidePane; 11] = [SidePane::Health, SidePane::Files, SidePane::Rules, SidePane::Web, SidePane::Pdf, SidePane::Studio, SidePane::Settings, SidePane::Debrief, SidePane::Chat, SidePane::Guide, SidePane::Player];
/// The order a click asks them in.
const CLICKS: [SidePane; 11] = [SidePane::Studio, SidePane::Guide, SidePane::Health, SidePane::Files, SidePane::Rules, SidePane::Web, SidePane::Pdf, SidePane::Debrief, SidePane::Settings, SidePane::Chat, SidePane::Player];
/// The order the wheel asks them in.
const WHEEL: [SidePane; 11] = [SidePane::Studio, SidePane::Health, SidePane::Files, SidePane::Rules, SidePane::Web, SidePane::Pdf, SidePane::Guide, SidePane::Debrief, SidePane::Chat, SidePane::Settings, SidePane::Player];

/// What the side pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneShows {
    Studio,
    Settings,
    Debrief,
    /// The debrief above (the answer, or left open), the chat below.
    Split,
    Chat,
    Notes,
    /// HEALTH (Ctrl+G), in the notes' place as Settings.
    Health,
    /// The Files pane (Ctrl+Shift+F), in the notes' place as HEALTH.
    Files,
    /// What a merge does, while the review list is on a merge row.
    Merge,
    /// The guide (F1), when the map has no room for it or no debrief is
    /// open (`guide.rs`).
    Guide,
    /// The PDF reader (10.2c-2), in the notes' place; a guide in the pane
    /// shows over it, and gives it back.
    Pdf,
    /// Truth rules (`README.md`, step 10.8b-2), in the notes' place.
    Rules,
    /// The web reader (step 10.10b-1b), in the notes' place.
    Web,
}


impl Scene {
    /// Whether this side pane is open.
    pub fn side_pane_is_open(&self, p: SidePane) -> bool {
        match p {
            SidePane::Studio => self.studio_open(),
            SidePane::Settings => self.settings_open(),
            SidePane::Health => self.health_open(),
            SidePane::Files => self.files_open(),
            SidePane::Player => self.player_open(),
            SidePane::Chat => self.chat_open(),
            SidePane::Guide => self.guide_open(),
            SidePane::Debrief => self.debrief_open(),
            SidePane::Pdf => self.pdf_open() && !self.cover_has_pdf(),
            SidePane::Rules => self.rules_open(),
            SidePane::Web => self.web_open(),
        }
    }

    /// The open side panes, in `order`.
    fn side_panes(&self, order: [SidePane; 11]) -> Vec<SidePane> {
        order.into_iter().filter(|p| self.side_pane_is_open(*p)).collect()
    }

    /// What the side pane shows now; the rules are `pane_shows_for`'s.
    pub fn pane_shows(&self) -> PaneShows {
        let side = self.layout.side.is_some();
        pane_shows_for(PaneState {
            studio: self.studio.is_some(),
            settings: self.settings_pane.is_some(),
            merge: side && self.merge_shown().is_some(),
            health: side && self.health.is_some(),
            files: side && self.files_pane.is_some(),
            guide: self.guide_covers_pane(),
            rules: side && self.docs.rules.is_some(),
            web: side && self.docs.web.is_open(),
            chat: self.chat.is_some(),
            debrief: self.debrief.as_ref().map(|pane| DebriefState {
                stop: pane.stop(),
                chat_keys: pane.chat_keys,
                split_room: self.layout.notes.h >= SPLIT_MIN,
                beside: self.debrief_chat_beside().is_some(),
            }),
            pdf: side && self.pdf_open() && !self.cover_has_pdf(),
        })
    }

    /// Where the debrief draws in the pane (None: it isn't there).
    pub(super) fn debrief_pane_rect(&self) -> Option<Rect> {
        match self.pane_shows() {
            PaneShows::Debrief => Some(self.layout.notes),
            PaneShows::Split => Some(self.split_rects().0),
            PaneShows::Studio | PaneShows::Settings | PaneShows::Chat | PaneShows::Notes | PaneShows::Health | PaneShows::Files | PaneShows::Merge | PaneShows::Guide | PaneShows::Pdf | PaneShows::Rules | PaneShows::Web => None,
        }
    }

    /// Where the chat draws in the pane (None: it isn't there).
    pub(super) fn chat_pane_rect(&self) -> Option<Rect> {
        match self.pane_shows() {
            PaneShows::Chat => Some(self.layout.notes),
            PaneShows::Split => Some(self.split_rects().1),
            PaneShows::Studio | PaneShows::Settings | PaneShows::Debrief | PaneShows::Notes | PaneShows::Health | PaneShows::Files | PaneShows::Merge | PaneShows::Guide | PaneShows::Pdf | PaneShows::Rules | PaneShows::Web => None,
        }
    }

    // ---- keys ----

    /// `key_on`, before everything: HEALTH's paid question (⇧G) has the
    /// first say on every key (true: it took this one).
    pub fn side_pane_first_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Health => {
                    if self.health_question_key(key, ctrl, shift, alt) {
                        return true;
                    }
                }
                SidePane::Studio => {
                    if self.studio_record_key(key, ctrl, shift, alt) {
                        return true;
                    }
                }
                // (Their keys come later, `side_pane_key`.)
                SidePane::Settings | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        false
    }

    /// `key_on`, at `at`: the open pane that takes the key there (None:
    /// none did, the key goes on).
    pub fn side_pane_key(&mut self, at: KeyAt, press: &PanePress) -> Option<PaneTook> {
        let PanePress { key, ctrl, shift, alt, now, .. } = *press;
        for p in self.side_panes(KEYS) {
            match p {
                // Studio takes every other key while open (`Alt+1..3`, `Alt+T`, `Alt+R`, `Ctrl+S`, hex/name input, navigation, `Esc`).
                SidePane::Studio if at == KeyAt::OverBoxes => {
                    self.studio_key(press);
                    return Some(PaneTook::Pointer);
                }
                // Every other key: nothing goes on to the map or opens a
                // box behind them.
                SidePane::Settings if at == KeyAt::OverBoxes => {
                    self.settings_key(key, ctrl, alt);
                    return Some(PaneTook::Pointer);
                }
                // HEALTH has every key left (a box opened from it, like
                // Ctrl+N's on a stray, had them first).
                SidePane::Health if at == KeyAt::UnderBoxes => {
                    self.health_key(key, ctrl, shift, alt, now);
                    return Some(PaneTook::Copied);
                }
                // The Files pane has every key left, as HEALTH.
                // (Copied: F2's box can copy, as HEALTH's rows.)
                SidePane::Files if at == KeyAt::UnderBoxes => {
                    self.files_key(press);
                    return Some(PaneTook::Copied);
                }
                // Truth rules: Esc, scroll, O/Ctrl+Alt+O, Ctrl+E yield, and plain keys consumed.
                SidePane::Rules if at == KeyAt::UnderBoxes && self.rules_key(press) => return Some(PaneTook::Pointer),
                // The web reader: Esc, scroll, and plain keys taken; Ctrl and
                // Alt chords go on (Ctrl+Shift+W to `core.open_link`).
                SidePane::Web if at == KeyAt::UnderBoxes && self.web_key(press) => return Some(PaneTook::Pointer),
                // The PDF reader: all but Ctrl and Alt keys, while it shows.
                SidePane::Pdf if at == KeyAt::UnderBoxes && self.pdf_key(press) => return Some(PaneTook::Copied),
                // The player: all but Ctrl and Alt keys, Backspace and
                // Home (the map's, as from the notes).
                SidePane::Player if at == KeyAt::UnderBoxes => {
                    if self.player_key(key, ctrl, alt, now) {
                        return Some(PaneTook::Pointer);
                    }
                }
                // The chat's typing keys while it has them (unless a
                // debrief beside it has them); arrows and Ctrl keys still
                // work the map, or step the debrief.
                SidePane::Chat if at == KeyAt::Typing => {
                    if self.chat_has_keys() {
                        if let Some(took) = self.chat_typing_key(press) {
                            return Some(took);
                        }
                    }
                }
                // W, [ ], Esc (closes the guide first) and its chapter
                // list's keys; the debrief's keys go on past it.
                SidePane::Guide if at == KeyAt::Typing => {
                    if self.guide_key(key, ctrl, shift, alt, now) {
                        return Some(PaneTook::Pointer);
                    }
                }
                // ← → step the stops (the map moves with them), ↑ ↓ scroll, K, D, Q,
                // R, Shift+K, Ctrl+Z, Esc; the rest still work the map.
                SidePane::Debrief if at == KeyAt::AfterNotes => {
                    if self.debrief_key(key, ctrl, shift, alt, now) {
                        return Some(PaneTook::Pointer);
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        None
    }

    /// `notes_have_keys`, `board_has_keys`, Tab to the notes and a click
    /// in them: a pane in the notes' place has their keys (true). The
    /// player and the guide leave them (the player's keys are its own
    /// before the notes'; the guide's Esc closes it first). Writing is
    /// asked beside this (`Scene::edit`).
    pub(super) fn side_pane_blocks_notes_keys(&self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Debrief | SidePane::Pdf => return true,
                SidePane::Player | SidePane::Guide => {}
            }
        }
        false
    }

    /// Opening a box, the menu or writing behind a pane: refused (true),
    /// saying why where it did before. The settings have the keys:
    /// nothing opens behind them. HEALTH: no menu. The chat: no writing in
    /// the notes' place it has (a debrief gives way, `start_edit`).
    pub(super) fn side_pane_refuses(&mut self, what: Behind) -> bool {
        for p in self.side_panes(KEYS) {
            let refused: Option<(&str, bool)> = match (p, what) {
                (SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files, Behind::Menu) => return true,
                // Writing: the Files pane and the reader give way (no text of their own).
                (SidePane::Files, Behind::Writing) => {
                    self.close_files();
                    None
                }
                (SidePane::Pdf, Behind::Writing) => {
                    self.pdf_gives_way();
                    None
                }
                (SidePane::Rules, Behind::Writing) => {
                    self.close_rules();
                    None
                }
                (SidePane::Web, Behind::Writing) => {
                    self.close_web();
                    None
                }
                (SidePane::Rules | SidePane::Web, Behind::Menu) if self.layout.side.is_none() => return true,
                (SidePane::Files | SidePane::Pdf | SidePane::Rules | SidePane::Web, Behind::Box | Behind::RunLog) | (SidePane::Pdf | SidePane::Rules | SidePane::Web, Behind::Menu) => None,
                (SidePane::Studio, Behind::Box) => Some(("Studio is open: Esc closes it, then open that", false)),
                (SidePane::Studio, Behind::RunLog) => Some(("Studio is open: Esc closes it, then Ctrl+H", false)),
                (SidePane::Settings, Behind::Box) => Some(("The settings are open: Esc closes them, then open that", false)),
                (SidePane::Settings, Behind::RunLog) => Some(("The settings are open: Esc closes them, then Ctrl+H", false)),
                (SidePane::Chat, Behind::Writing) => Some(("The chat has the notes' place: Ctrl+J closes it, then Ctrl+E writes", true)),
                (SidePane::Studio | SidePane::Settings, Behind::Writing) | (SidePane::Health, Behind::Box | Behind::RunLog | Behind::Writing) => None,
                (SidePane::Player | SidePane::Guide | SidePane::Debrief, Behind::Menu | Behind::Box | Behind::RunLog | Behind::Writing) => None,
                (SidePane::Chat, Behind::Menu | Behind::Box | Behind::RunLog) => None,
            };
            if let Some((words, error)) = refused {
                self.say(words.into(), error);
                return true;
            }
        }
        false
    }

    // ---- dictation ----

    /// A click, the wheel or dictation calls HEALTH's paid question off,
    /// so an Enter after it never starts a run (true: one was waiting).
    pub fn side_pane_unask(&mut self) -> bool {
        let mut called_off = false;
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Health => called_off |= self.health_unask(),
                SidePane::Files => called_off |= self.files_unask(),
                SidePane::Studio | SidePane::Settings | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        called_off
    }

    /// `Ime::Commit`, after the overlays and writing: dictation into the
    /// chat's box when no box kept it (`to`), and not while a view in the
    /// map's place hides the chat (true: it took the text).
    pub fn side_pane_ime(&mut self, text: &str, to: ImeTo, add: fn(&mut String, &str)) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio => {
                    if to == ImeTo::Anywhere {
                        return self.studio_ime(text, add);
                    }
                    return false;
                }
                SidePane::Chat => {
                    if to == ImeTo::Anywhere && !self.cover_hides_chat() {
                        if let Some(pane) = self.chat.as_mut() {
                            pane.input.insert_single_line(text);
                        }
                        return true;
                    }
                }
                // F2's box or A's, while one is open.
                SidePane::Files if to == ImeTo::Anywhere && (self.files_renaming() || self.files_attaching()) => return self.files_ime(text),
                SidePane::Pdf if to == ImeTo::Anywhere && self.pdf_wants_ime() => return self.pdf_ime(text),
                // No text box of their own (the Files pane's but for F2's, the reader's but for G's).
                SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        false
    }

    /// `sync_ime`: the input method is on while the chat has the keys.
    pub fn side_pane_wants_ime(&self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio => return self.studio_wants_ime(),
                SidePane::Chat => return self.chat_has_keys(),
                SidePane::Files => return self.files_renaming() || self.files_attaching(),
                SidePane::Pdf if self.pdf_wants_ime() => return true,
                SidePane::Settings | SidePane::Health | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        false
    }

    // ---- the pointer ----

    /// `click` (logical), with no box open: a pane's own targets take the
    /// click and nothing under them is clicked (true). The guide: a tab,
    /// step or chapter does what its key does. HEALTH as a box over the
    /// map (a window with no side panel): a row chooses it; anywhere else
    /// in the box does nothing. The chat or the debrief clicked takes the
    /// keys.
    pub(super) fn side_pane_click(&mut self, x: f32, y: f32, now: Instant) -> bool {
        for p in self.side_panes(CLICKS) {
            match p {
                SidePane::Studio => {
                    if self.studio_click(x, y, now) {
                        return true;
                    }
                }
                SidePane::Guide => {
                    if self.guide_click(x, y, now) {
                        return true;
                    }
                }
                SidePane::Health => {
                    if self.layout.side.is_none() && self.health_rect().is_some_and(|r| r.contains(x, y)) {
                        if let Some(button @ super::Button::HealthRow(_)) = self.button_at(x, y) {
                            self.press(button, now);
                        }
                        return true;
                    }
                }
                // A row chooses; its box over the map takes the rest.
                SidePane::Files => {
                    if self.files_click(x, y, now) {
                        return true;
                    }
                }
                SidePane::Rules => {
                    if self.rules_click(x, y, now) {
                        return true;
                    }
                }
                // Its box takes a click in it; the veil round it closes it.
                SidePane::Web => {
                    if self.web_click(x, y) {
                        return true;
                    }
                }
                // Its box over the map (no side panel) takes a click in it.
                SidePane::Pdf if self.layout.side.is_none() && self.pdf_rect().is_some_and(|r| r.contains(x, y)) => return true,
                // (Its buttons and links are clicked as the notes' are.)
                SidePane::Debrief => self.debrief_clicked(x, y),
                SidePane::Chat => {
                    if self.chat_input_click(x, y) {
                        return true;
                    }
                }
                // Their clicks are buttons (`press`) or the notes'.
                SidePane::Settings | SidePane::Player | SidePane::Pdf => {}
            }
        }
        false
    }

    /// `scroll_at` (logical), at `at`: the pane under the pointer scrolls
    /// its own (true). First HEALTH's rows (in the pane, or its box over
    /// the map); over the map, the guide's text, a debrief's left side;
    /// in the notes' place, the chat, the settings' rows.
    pub(super) fn side_pane_scroll(&mut self, at: Wheel, x: f32, y: f32, lines: f32) -> bool {
        let by = lines * 48.0;
        for p in self.side_panes(WHEEL) {
            match (p, at) {
                (SidePane::Health, Wheel::Rows) => {
                    if self.health_rect().is_some_and(|r| r.contains(x, y)) {
                        self.health_scroll(by);
                        return true;
                    }
                }
                (SidePane::Files, Wheel::Rows) => {
                    if self.files_rect().is_some_and(|r| r.contains(x, y)) {
                        self.files_scroll(by);
                        return true;
                    }
                }
                (SidePane::Rules, Wheel::Rows) => {
                    if self.rules_rect().is_some_and(|r| r.contains(x, y)) {
                        self.rules_scroll(by);
                        return true;
                    }
                    if self.rules_scrim_covers(x, y) {
                        return true;
                    }
                }
                (SidePane::Web, Wheel::Rows) => {
                    if self.web_rect().is_some_and(|r| r.contains(x, y)) {
                        self.web_scroll(by);
                        return true;
                    }
                    if self.web_scrim_covers(x, y) {
                        return true;
                    }
                }
                (SidePane::Pdf, Wheel::Rows) if self.pdf_rect().is_some_and(|r| r.contains(x, y)) => {
                    self.pdf_scroll(by);
                    return true;
                }
                (SidePane::Guide, Wheel::OverMap) => {
                    if self.guide_wheel(x, y, by) {
                        return true;
                    }
                }
                // The run's map or order, then (below) the stop.
                (SidePane::Debrief, Wheel::OverMap) => {
                    if self.nav_wheel(x, y, by) {
                        return true;
                    }
                }
                (SidePane::Chat, Wheel::Pane) => {
                    if self.chat_pane_rect().is_some_and(|r| r.contains(x, y)) {
                        self.chat_scroll(by);
                        return true;
                    }
                }
                (SidePane::Studio, Wheel::OverMap) => {
                    if self.studio_is_expanded() {
                        self.studio_wheel_at(x, y, lines);
                        return true;
                    }
                }
                (SidePane::Studio, Wheel::Pane) => {
                    if !self.studio_is_expanded() && self.layout.notes.contains(x, y) {
                        self.studio_wheel_at(x, y, lines);
                        return true;
                    }
                }
                (SidePane::Settings, Wheel::Pane) => {
                    if self.layout.notes.contains(x, y) {
                        self.settings_wheel(lines);
                        return true;
                    }
                }
                // A debrief in the pane scrolls under the pointer (in page
                // mode the text beside it scrolls itself).
                (SidePane::Debrief, Wheel::Pane) => {
                    if self.debrief_pane_rect().is_some_and(|r| r.contains(x, y)) {
                        self.debrief_scroll(lines * 48.0);
                        return true;
                    }
                }
                // (The player has no wheel.)
                (SidePane::Studio | SidePane::Settings | SidePane::Guide | SidePane::Debrief | SidePane::Chat | SidePane::Player | SidePane::Pdf, Wheel::Rows)
                | (SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Player | SidePane::Pdf, Wheel::OverMap)
                | (SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Guide | SidePane::Player | SidePane::Pdf, Wheel::Pane) => {}
            }
        }
        false
    }

    /// `pointing` (logical): no pane changes the hand yet, so every arm
    /// passes the pointer on (None: what's under decides). A pane that
    /// should (the guide's tabs and steps, HEALTH's box: the map's hand
    /// shows under both today, and their buttons show none) decides here,
    /// in its arm.
    pub(super) fn side_pane_pointing(&self, x: f32, y: f32) -> Option<bool> {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio => {
                    if let Some(on) = self.studio_pointing(x, y) {
                        return Some(on);
                    }
                }
                SidePane::Rules => {
                    if let Some(on) = self.rules_pointing(x, y) {
                        return Some(on);
                    }
                }
                SidePane::Web => {
                    if let Some(on) = self.web_pointing(x, y) {
                        return Some(on);
                    }
                }
                SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        None
    }

    /// True when any floating modal scrim (expanded Command Studio Sheet,
    /// floating Properties drawer, or narrow floating Truth rules box) covers
    /// `(x, y)` in the main window. Single seam gating `point_at`,
    /// `ripple_moved`, `cap_at`, `cap_drawn`, and `right_click` so floating
    /// boxes never leak input to the map or top bar.
    pub(in crate::scene) fn scrim_covers(&self, x: f32, y: f32) -> bool {
        self.studio_scrim_covers(x, y) || self.props_scrim_covers(x, y) || self.rules_scrim_covers(x, y) || self.web_scrim_covers(x, y)
    }

    /// `ripple_on`: no ripple while a pane in the notes' place has the
    /// keys (false). HEALTH, the player and the guide leave it. Writing is
    /// asked beside this.
    pub(super) fn side_pane_ripples(&self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio | SidePane::Settings | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Debrief => return false,
                SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        true
    }

    // ---- the bar ----

    /// `mode_hints`, after the overlays: the pane's tag and its keys in
    /// words. HEALTH's paid question (GARDEN) first, then HEALTH's
    /// screens, the settings, the debrief (unless the chat beside it has
    /// the keys), the chat (asking the loaded debrief, or not).
    pub(super) fn side_pane_hints(&self) -> Option<(&'static str, String)> {
        for p in self.side_panes(HINTS) {
            match p {
                SidePane::Health => {
                    let screen = self.health.as_ref().map(|h| (h.asking, h.screen));
                    return Some(match screen {
                        Some((true, _)) => ("GARDEN", "Keys only: Enter starts it · Esc doesn't · Ctrl+M next model · a click calls it off".into()),
                        Some((false, super::health_pane::Screen::Strays)) => ("STRAYS", "↑↓ choose · Del archive · F fine here · Space mark · Backspace health · Enter go there · Esc closes · Ctrl+N place · Ctrl+Z undo".into()),
                        Some((false, super::health_pane::Screen::Dupes)) => ("DUPES", "↑↓ choose · Enter go there · Backspace health · Esc closes".into()),
                        Some((false, super::health_pane::Screen::Hunches)) => ("HUNCHES", "↑↓ choose · H make it a hunch · Del drop or archive · 1 2 3 sort · Ctrl+I settles · Space folds a title · Enter go there · Backspace health · Esc closes · Ctrl+Z undo".into()),
                        Some((false, super::health_pane::Screen::Health)) | None => ("HEALTH", "↑↓ choose · Shift+G garden · S strays · H hunches · D dupes · Tab a title, Space folds it · Enter go there · Esc closes · Ctrl+G health".into()),
                    });
                }
                SidePane::Files => return Some(self.files_hints()),
                SidePane::Rules => return Some(("RULES", "↑↓ scroll · O open in editor · Esc closes".into())),
                SidePane::Web => return Some(("WEB", super::web_pane::hints(&self.web_copy_cap(), matches!(self.web_again_shows(), Some(None))))),
                SidePane::Pdf if self.pdf_has_keys() => return Some(self.pdf_hints()),
                SidePane::Studio => return Some(("STUDIO", "Alt+1..3 tabs · Alt+P sheet · Alt+T TOML · Alt+E export · Alt+R reset · Ctrl+S save · ↑↓ row · ←→ change · Enter edit · Esc closes".into())),
                SidePane::Settings => return Some(("SETTINGS", "↑↓ choose a row · ←→ change it · Enter next value · Esc closes · A agent pages · click a value".into())),
                SidePane::Debrief => {
                    if !self.chat_has_keys() {
                        return Some(("DEBRIEF", self.debrief_hints()));
                    }
                }
                SidePane::Chat => {
                    return Some(if self.debrief_open() {
                        ("CHAT", "Enter asks · Shift+Enter / run · Esc back to the debrief · ←→ stop · Ctrl+M next model · Ctrl+J closes the chat · Ctrl+Y starts the run".into())
                    } else {
                        ("CHAT", "Enter sends · Esc stops, then closes · Alt+← back · arrows move on the map · Ctrl+M next model · Ctrl+J closes the chat · Ctrl+Y starts the run".into())
                    });
                }
                // The guide's keys are on its own card; the player's are
                // its banks (`side_pane_mode_groups`).
                SidePane::Guide | SidePane::Player | SidePane::Pdf => {}
            }
        }
        None
    }

    /// `bar_groups_lit`: a pane's own groups for the bar's `hints` (None:
    /// the usual group for them, or the map's). The debrief dims reply,
    /// keep strong, label and dismiss when unavailable. HEALTH's paid
    /// question: its keys in words, not caps (any click calls it off, so a
    /// "starts it" cap couldn't do what it says). With no hints, the
    /// player's banks.
    pub(super) fn side_pane_mode_groups(&self, hints: Option<(&str, &str)>) -> Option<Vec<BarGroup>> {
        for p in self.side_panes(HINTS) {
            match (p, hints) {
                (SidePane::Debrief, Some(("DEBRIEF", hints))) => {
                    // K, D and Q have their own buttons under the reader.
                    let mut group = mode_group("DEBRIEF", hints);
                    // (A narrow bar drops its last ones: the label list
                    // stays by the decisions.)
                    if let Some(at) = group.items.iter().position(|i| matches!(i, Item::Btn(b) if b.ctrl())) {
                        let label = group.items.remove(at);
                        group.items.insert(at.min(2), label);
                    }
                    for item in &mut group.items {
                        if let Item::Btn(b) = item {
                            b.why = match b.keys.first().map(String::as_str) {
                                Some("R") => self.reply_refused(),
                                Some("C") => self.clear_refused(),
                                Some("Ctrl+L") => self.debrief_action_refused("core.label"),
                                Some(key @ "Shift+K") => self.decision_refused(key),
                                Some(_) | None => None,
                            };
                            b.dim = b.why.is_some();
                        }
                    }
                    return Some(vec![group]);
                }
                (SidePane::Health, Some(("GARDEN", hints))) => return Some(vec![BarGroup { job: Job::Mode, tag: "GARDEN".to_string(), items: vec![Item::Words(hints.to_string())] }]),
                (SidePane::Player, None) => return self.player_groups(),
                (SidePane::Pdf, Some(("PDF", _))) => return Some(super::pdf_pane::groups()),
                (SidePane::Web, Some(("WEB", _))) => return Some(super::web_pane::groups(self.web_copy_cap(), self.web_again_shows())),
                (SidePane::Debrief | SidePane::Health | SidePane::Player, Some(_)) | (SidePane::Debrief | SidePane::Health, None) => {}
                (SidePane::Studio, Some(("STUDIO", _))) if self.studio_controls_active() => {
                    return Some(self.map_groups());
                }
                // The Files pane's bank: its hints as caps (`mode_group`).
                (SidePane::Studio | SidePane::Settings | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Guide | SidePane::Pdf, Some(_) | None) => {}
            }
        }
        None
    }

    /// `screen_lines` (Just changed), before a view in the map's place:
    /// the player says its own (autoplay, the export, the sound, the map).
    pub(super) fn side_pane_screen_lines(&self, lines: usize) -> Option<Vec<ScreenLine>> {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Player => {
                    let mut said = self.player_screen_lines()?;
                    said.truncate(lines.max(1));
                    return Some(said);
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        None
    }

    // ---- layout and drawing ----

    /// `relayout`: the notes' place's least height (the chat or a debrief
    /// the most, then the settings and HEALTH), whether it takes This
    /// link's place too (the settings and HEALTH have the keys, so its
    /// switches can't be used; Nov 29 2026), and whether the player lays
    /// the side panel out for its frame.
    pub(super) fn side_pane_room(&self) -> Room {
        let (mut chat, mut boxed, mut player) = (false, false, false);
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Chat | SidePane::Debrief => chat = true,
                // (The PDF reader: the whole column, This link's place too.)
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Pdf => boxed = true,
                SidePane::Player => player = true,
                SidePane::Guide => {}
            }
        }
        let notes_min = if chat {
            crate::plex::CHAT_MIN
        } else if boxed {
            super::SETTINGS_MIN
        } else {
            crate::plex::NOTES_MIN
        };
        Room { notes_min, desk: boxed, player, debrief: self.debrief_screen_on() }
    }

    /// What's running in the side panel: gone under the player (its frame
    /// takes the height), folded to one line while HEALTH or the settings
    /// have the column (not in a window with no side panel, where B's box
    /// keeps its board).
    pub(super) fn side_pane_board(&self) -> Board {
        let mut board = Board::Shown;
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Player => return Board::Gone,
                SidePane::Studio | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Settings | SidePane::Pdf => {
                    if self.layout.side.is_some() {
                        board = Board::Folded;
                    }
                }
                SidePane::Chat | SidePane::Guide | SidePane::Debrief => {}
            }
        }
        board
    }

    /// `title_elsewhere`: the settings, the chat or a debrief have the
    /// notes' place, so the centre's whole title isn't at the top of the
    /// notes (true).
    pub(super) fn side_pane_hides_notes(&self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio | SidePane::Settings | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Debrief | SidePane::Pdf => return true,
                SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Guide => {}
            }
        }
        false
    }

    /// True when an open side pane renders inside `layout.notes` and needs
    /// a visible column even if `layout_cfg.side_placement` is `Hidden`.
    pub(super) fn side_pane_needs_column(&self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio | SidePane::Settings | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Debrief | SidePane::Pdf => return true,
                SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Guide => {}
            }
        }
        false
    }

    /// The style changed: each pane's laid-out text goes, to be laid out
    /// again in the new one.
    pub(super) fn side_pane_restyle(&mut self) {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Chat => {
                    if let Some(chat) = self.chat.as_mut() {
                        chat.forget_drawn();
                    }
                }
                SidePane::Debrief => {
                    if let Some(debrief) = self.debrief.as_mut() {
                        debrief.drawn = None;
                    }
                }
                SidePane::Rules => self.rules_drop_cache(),
                SidePane::Web => self.web_drop_cache(),
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
    }

    /// `apply_style()` replaced `self.theme` (via `Ctrl+Shift+T`, `Ctrl+Shift+S`,
    /// or `poll_themes`): sync any pane holding a live theme draft.
    pub(super) fn side_pane_theme_changed(&mut self) {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Studio => self.studio_sync_from_theme(),
                SidePane::Rules => self.rules_drop_cache(),
                SidePane::Web => self.web_drop_cache(),
                SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
    }

    /// The library changed on disk (`reload`): an open debrief's links are
    /// matched to the pages again; the Files pane reads its rows again.
    pub(super) fn side_pane_reload(&mut self) {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Debrief => {
                    if let Some(pane) = self.debrief.as_mut() {
                        pane.drawn = None;
                    }
                }
                SidePane::Files => self.files_reload(),
                SidePane::Rules => self.rules_drop_cache(),
                // (The page read is kept: the library doesn't change it.)
                SidePane::Web => {}
                SidePane::Pdf => self.pdf_reload(),
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Player | SidePane::Chat | SidePane::Guide => {}
            }
        }
    }

    /// The side panel's notes place, for one frame of `window`. The main
    /// window: the player's frame while it's open; else, unless the page
    /// window has the side panel, what the pane shows. The page window:
    /// what the pane shows (`side_pane_page_waits` had the player).
    pub(super) fn side_pane_quads(&mut self, gpu: &Gpu, now: Instant, window: Window) -> Vec<Quad> {
        for p in self.side_panes(KEYS) {
            match (p, window) {
                (SidePane::Player, Window::Main) => return self.player_quads(gpu, now),
                (SidePane::Player, Window::Page) => {}
                // Drawn by what the pane shows (`pane_quads`).
                (SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf, Window::Main | Window::Page) => {}
            }
        }
        match window {
            Window::Main if self.layout.pane_out => Vec::new(),
            Window::Main | Window::Page => self.pane_quads(gpu),
        }
    }

    /// The page window while the player has the side panel in the main
    /// window (`plex::layout_player` lays it out there, so `pane_out` is
    /// off): one line saying so, in place of the side panel.
    pub(super) fn side_pane_page_waits(&mut self, gpu: &Gpu) -> Option<Vec<Quad>> {
        for p in self.side_panes(KEYS) {
            match p {
                // (`apply_sizes` lays out again whenever the page window
                // or the player opens, so with the page window open
                // `pane_out` is off only under the player.)
                SidePane::Player if !self.layout.pane_out => return Some(self.page_waits(gpu, super::page_window::PLAYER_WAITS)),
                SidePane::Debrief if !self.layout.pane_out => return Some(self.page_waits(gpu, super::page_window::DEBRIEF_WAITS)),
                // They draw in the page window (`side_pane_quads`).
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Chat | SidePane::Guide | SidePane::Debrief | SidePane::Pdf => {}
            }
        }
        None
    }

    /// What the notes' place shows: the settings, a debrief or the chat,
    /// while open, else the notes (a debrief at its answer splits it with
    /// the chat).
    fn pane_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let notes = self.layout.notes;
        let shows = self.pane_shows();
        self.clear_hidden_selection_clips();
        if !matches!(shows, PaneShows::Chat | PaneShows::Split) {
            if let Some(pane) = self.chat.as_mut() {
                pane.input_hit = None;
            }
        }
        if notes.h <= 0.0 && matches!(shows, PaneShows::Notes) {
            self.note_links.hits.clear();
            self.source_rows.clear();
            return Vec::new();
        }
        let mut quads = Vec::new();
        match shows {
            PaneShows::Studio => {
                if self.studio_is_expanded() && self.debrief_screen_on() {
                    // The stop stays behind the sheet.
                    quads.extend(self.debrief_quads(gpu, notes));
                } else if self.studio_is_expanded() {
                    // (Page mode: the text is in the middle column already.)
                    quads.extend(self.notes_place_quads(gpu));
                } else {
                    quads.extend(self.studio_quads(gpu));
                }
            }
            PaneShows::Settings => quads.extend(self.settings_quads(gpu)),
            PaneShows::Debrief => quads.extend(self.debrief_quads(gpu, notes)),
            PaneShows::Split => {
                let (top, bottom) = self.split_rects();
                quads.extend(self.debrief_quads(gpu, top));
                let links = std::mem::take(&mut self.note_links.hits);
                quads.extend(self.chat_quads(gpu, bottom));
                self.note_links.hits.extend(links);
                // A rule between the two: the width of the pane, or down
                // the chat's own column.
                let rule = self.theme.rule;
                let line = if self.debrief_chat_beside().is_some() { Rect::new(bottom.x, bottom.y, 1.0, bottom.h) } else { Rect::new(bottom.x, bottom.y, bottom.w, 1.0) };
                self.solid(&mut quads, line, rule, 1.0);
            }
            PaneShows::Chat => quads.extend(self.chat_quads(gpu, notes)),
            // (Page mode: Properties here, the text in the middle column.)
            PaneShows::Notes => quads.extend(self.notes_place_quads(gpu)),
            PaneShows::Health => quads.extend(self.health_quads(gpu)),
            PaneShows::Files => quads.extend(self.files_quads(gpu)),
            PaneShows::Merge => quads.extend(self.merge_quads(gpu)),
            PaneShows::Guide => quads.extend(self.guide_quads(gpu)),
            PaneShows::Pdf => quads.extend(self.pdf_quads(gpu)),
            PaneShows::Rules => quads.extend(self.rules_quads(gpu)),
            PaneShows::Web => quads.extend(self.web_quads(gpu)),
        }
        quads
    }

    /// Mouse press inside a side pane's selectable prose (Debrief or Chat transcript).
    pub(super) fn side_pane_text_mouse_down(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        for p in self.side_panes(CLICKS) {
            match p {
                SidePane::Debrief => {
                    if self.debrief_text_mouse_down(lx, ly, now) {
                        self.chat_clear_selection();
                        return true;
                    }
                }
                SidePane::Pdf if self.pdf_text_mouse_down(lx, ly, now) => return true,
                SidePane::Web => {
                    if self.web_text_mouse_down(lx, ly, now) {
                        self.chat_clear_selection();
                        self.debrief_clear_selection();
                        return true;
                    }
                }
                SidePane::Chat => {
                    if self.chat_text_mouse_down(lx, ly, now) {
                        self.debrief_clear_selection();
                        return true;
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }

    pub(super) fn side_pane_text_mouse_drag(&mut self, lx: f32, ly: f32) -> bool {
        for p in self.side_panes(CLICKS) {
            match p {
                SidePane::Debrief => {
                    if self.debrief_text_dragging() {
                        return self.debrief_text_mouse_drag(lx, ly);
                    }
                }
                SidePane::Pdf if self.pdf_text_dragging() => return self.pdf_text_mouse_drag(lx, ly),
                SidePane::Web if self.web_text_dragging() => return self.web_text_mouse_drag(lx, ly),
                SidePane::Chat => {
                    if self.chat_text_dragging() {
                        return self.chat_text_mouse_drag(lx, ly);
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }

    pub(super) fn side_pane_text_mouse_up(&mut self) -> bool {
        for p in self.side_panes(CLICKS) {
            match p {
                SidePane::Debrief => {
                    if self.debrief_text_mouse_up() {
                        return true;
                    }
                }
                SidePane::Pdf if self.pdf_text_dragging() => return self.pdf_text_mouse_up(),
                SidePane::Web if self.web_text_dragging() => return self.web_text_mouse_up(),
                SidePane::Chat => {
                    if self.chat_text_mouse_up() {
                        return true;
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }

    pub(super) fn side_pane_text_dragging(&self) -> bool {
        for p in self.side_panes(CLICKS) {
            match p {
                SidePane::Debrief => {
                    if self.debrief_text_dragging() {
                        return true;
                    }
                }
                SidePane::Pdf if self.pdf_text_dragging() => return true,
                SidePane::Web if self.web_text_dragging() => return true,
                SidePane::Chat => {
                    if self.chat_text_dragging() {
                        return true;
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }

    pub(super) fn side_pane_copy_selection(&mut self) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Pdf if self.pdf_copy_selection() => return true,
                SidePane::Web if self.web_copy_selection() => return true,
                SidePane::Chat => {
                    if self.chat_copy_selection() {
                        return true;
                    }
                }
                SidePane::Debrief => {
                    if self.debrief_copy_selection() {
                        return true;
                    }
                }
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }

    pub(super) fn side_pane_clear_selection(&mut self) -> bool {
        let mut cleared = false;
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Pdf => cleared |= self.pdf_clear_selection(),
                SidePane::Chat => cleared |= self.chat_clear_selection(),
                SidePane::Debrief => cleared |= self.debrief_clear_selection(),
                SidePane::Web => cleared |= self.web_clear_selection(),
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Player | SidePane::Guide => {}
            }
        }
        cleared
    }

    #[cfg(feature = "shot-harness")]
    pub(super) fn side_pane_shot_select_text(&mut self, pick: &dyn Fn(super::text_select::BlockSlice<'_>, &mut super::text_select::TextSelection) -> bool) -> bool {
        for p in self.side_panes(KEYS) {
            match p {
                SidePane::Chat => {
                    if self.chat_shot_select_text(pick) {
                        return true;
                    }
                }
                SidePane::Debrief => {
                    if self.debrief_shot_select_text(pick) {
                        return true;
                    }
                }
                SidePane::Web if self.web_shot_select_text(pick) => return true,
                SidePane::Studio | SidePane::Settings | SidePane::Health | SidePane::Files | SidePane::Rules | SidePane::Web | SidePane::Player | SidePane::Guide | SidePane::Pdf => {}
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
