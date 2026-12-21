//! Pure types and `pane_shows_for` table for the side-pane seam
//! (`src/scene/side_pane.rs`), extracted to keep `side_pane.rs` under cap.

use std::time::Instant;

use winit::keyboard::Key;

use super::super::debrief_pane::Stop;
use super::PaneShows;

/// What decides the side pane, read off the scene by `Scene::pane_shows`.
/// Kept apart so the test `the_pane_table` can list every case.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PaneState {
    pub studio: bool,
    pub settings: bool,
    /// The merge screen, with a side column to show it in.
    pub merge: bool,
    /// HEALTH, with a side column to show it in.
    pub health: bool,
    /// The Files pane, with a side column to show it in.
    pub files: bool,
    /// The guide is open in the pane (`guide_covers_pane`).
    pub guide: bool,
    /// Truth rules (`README.md`), with a side column to show it in.
    pub rules: bool,
    /// The web reader (a work's link), with a side column to show it in.
    pub web: bool,
    pub chat: bool,
    /// None: no debrief is open.
    pub debrief: Option<DebriefState>,
    /// The PDF reader, with a side column to show it in.
    pub pdf: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DebriefState {
    pub stop: Stop,
    /// The chat has the keys, not the stop (R; Esc gives them back).
    pub chat_keys: bool,
    /// The pane is tall enough to split between the debrief and the chat.
    pub split_room: bool,
    /// The chat has a column of its own beside the stop.
    pub beside: bool,
}

/// What the side pane shows. Settings, then the merge screen, then
/// HEALTH, then the guide cover everything under them. With no debrief,
/// the chat if open, else the notes. With one, the debrief; with the chat
/// open too, both where the chat has a column beside the stop, or where
/// the pane is tall enough to split (the answer and stops about no page
/// only), else whichever has the keys.
pub(crate) fn pane_shows_for(s: PaneState) -> PaneShows {
    if s.studio {
        return PaneShows::Studio;
    }
    if s.settings {
        return PaneShows::Settings;
    }
    // HEALTH and the merge screen have the keys, so they show; a guide in
    // the pane waits under them, as it does under settings.
    if s.merge {
        return PaneShows::Merge;
    }
    if s.health {
        return PaneShows::Health;
    }
    if s.files {
        return PaneShows::Files;
    }
    if s.guide {
        return PaneShows::Guide;
    }
    if s.rules {
        return PaneShows::Rules;
    }
    if s.web {
        return PaneShows::Web;
    }
    if s.pdf {
        return PaneShows::Pdf;
    }
    let Some(d) = s.debrief else {
        return if s.chat { PaneShows::Chat } else { PaneShows::Notes };
    };
    let page_stop = matches!(d.stop, Stop::Page(_) | Stop::Fix(_));
    match (s.chat, d.chat_keys) {
        (false, _) => PaneShows::Debrief,
        (true, _) if d.beside => PaneShows::Split,
        (true, _) if !page_stop && d.split_room => PaneShows::Split,
        (true, true) => PaneShows::Chat,
        (true, false) => PaneShows::Debrief,
    }
}

/// Where in `key_on` a key asks the panes (`side_pane_key`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAt {
    /// After the anywhere keys and the keys that open panes, before the
    /// overlays' (`modal_key`): the settings have every key.
    OverBoxes,
    /// After the overlays and writing: HEALTH has every key, the player
    /// all but Ctrl and Alt keys, Backspace and Home.
    UnderBoxes,
    /// After the Menu key: the chat's typing keys, then the guide's.
    Typing,
    /// After the notes and What's running's title: the debrief's.
    AfterNotes,
}

/// What the window does after a pane took a key (`key_on`): asks what's
/// under the pointer again, then draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneTook {
    Pointer,
    /// And first puts what HEALTH copied (a stray's path) on the clipboard.
    Copied,
}

/// One key press as `key_on` passes it to the panes. `paste` reads the
/// clipboard (Ctrl+V in the chat's box); `add` puts text in a one-line box.
pub struct PanePress<'a> {
    pub key: &'a Key,
    pub text: Option<&'a str>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub now: Instant,
    pub paste: &'a dyn Fn() -> Option<String>,
    pub add: fn(&mut String, &str),
}

/// What a pane does to a box, the menu or writing opening behind it
/// (`side_pane_refuses`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::scene) enum Behind {
    /// The right-click menu (`open_menu`).
    Menu,
    /// The lens list, the review list or the run log from the bar's
    /// buttons (`press`).
    Box,
    /// The run log (Ctrl+H, `open_run_log`).
    RunLog,
    /// Writing the centre's text (Ctrl+E, `start_edit`).
    Writing,
}

/// The side panel's room for what has the notes' place (`relayout`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::scene) struct Room {
    /// The least height the notes' place gets.
    pub notes_min: f32,
    /// This link's place goes to the notes' too.
    pub desk: bool,
    /// The player lays the side panel out for its frame, in the main
    /// window (`plex::layout_player`).
    pub player: bool,
    /// A debrief has the whole main window (`debrief_pane/screen.rs`).
    pub debrief: bool,
}

impl Room {
    /// The side panel stays in the main window with the page window open
    /// (the player and a debrief; the PDF reader moves there since 10.2c-3).
    pub fn in_main(&self) -> bool {
        self.player || self.debrief
    }
}

/// What's running in the side panel (`board_folded`, `board_collapsed`,
/// `board_title_shown`, `side_quads`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::scene) enum Board {
    /// As the user left it.
    Shown,
    /// Folded to one line at the column's foot: HEALTH has the column.
    Folded,
    /// Not drawn: the player's frame has the side panel's height.
    Gone,
}

/// Which window a frame of the side pane is for (`side_pane_quads`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::scene) enum Window {
    Main,
    /// The page window (Ctrl+Shift+P): the side panel at its size.
    Page,
}

/// Where the wheel is asked (`scroll_at`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::scene) enum Wheel {
    /// First: HEALTH's rows (in the pane, or its box over the map), before
    /// the merge screen's.
    Rows,
    /// Before the map's columns: the guide's text, a debrief's left side.
    OverMap,
    /// After them, in the notes' place: the chat, the settings' rows.
    Pane,
}
