//! Library Hub state, focus, hit rects & helpers for `Welcome` (steps 10.9b-1 / 10.9b-2).
//!
//! Keeps hub-mode state (active library, merged recent/config entries,
//! `config.toml` pin notice, unified keyboard/pointer focus, and hit rects)
//! out of `welcome.rs` so `welcome.rs` stays well below its line cap.

use std::path::{Path, PathBuf};

use delve::libraries::LibraryEntry;
use winit::keyboard::{Key, NamedKey};

use super::{Choice, Msg, Rect, Tone, Welcome, WelcomeDid, Why};

/// Maximum number of library rows shown in "Your libraries" at normal height.
pub(super) const HUB_MAX_ROWS: usize = 5;

/// Keyboard focus target on the Library Hub when no choice sub-box is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubFocus {
    Library(usize),
    Choice(Choice),
}

/// Hit rects for one visible row in "Your libraries" (logical pixels).
#[derive(Debug, Clone, Default)]
pub(super) struct HubRowHit {
    pub index: usize,
    pub row: Rect,
    /// `Return` on the active row, or `Switch` on another existing library row.
    pub primary: Option<Rect>,
    /// `New window` on a non-active existing library row.
    pub new_window: Option<Rect>,
}

/// Hit rects drawn by the Library Hub UI (logical pixels).
#[derive(Debug, Clone, Default)]
pub(super) struct HubHits {
    pub back_to_map: Option<Rect>,
    pub rows: Vec<HubRowHit>,
    /// Secondary "New window" button inside expanded Create/Open box in Hub mode.
    pub box_new_window: Option<Rect>,
    pub pin_note: Option<Rect>,
}

impl HubHits {
    pub fn shift(&mut self, dy: f32) {
        let down = |r: &mut Rect| r.y += dy;
        [&mut self.back_to_map, &mut self.box_new_window, &mut self.pin_note].into_iter().flatten().for_each(down);
        for row in &mut self.rows {
            row.row.y += dy;
            if let Some(r) = &mut row.primary {
                r.y += dy;
            }
            if let Some(r) = &mut row.new_window {
                r.y += dy;
            }
        }
    }
}

/// State attached to `Welcome` when opened as the Library Hub over an active map.
#[derive(Debug, Clone)]
pub(super) struct HubState {
    pub active: PathBuf,
    pub active_canon: PathBuf,
    pub entries: Vec<LibraryEntry>,
    pub pinned_by_config: Option<PathBuf>,
    pub focus: HubFocus,
}

impl Welcome {
    /// Opens the Welcome screen as the Library Hub over an active library:
    /// `Esc` returns to the active map without losing focus or history, and
    /// `entries` carries the merged recent + `[libraries]` list.
    pub fn for_hub(
        active: PathBuf,
        entries: Vec<LibraryEntry>,
        pinned_by_config: Option<PathBuf>,
        default_dir: PathBuf,
        home: PathBuf,
        fresh_sandbox: Option<PathBuf>,
    ) -> Welcome {
        let mut welcome = Welcome::new(active.clone(), Why::Default, default_dir, home);
        welcome.fresh_sandbox = fresh_sandbox;
        let active_canon = std::fs::canonicalize(&active).unwrap_or_else(|_| active.clone());
        let focus = if entries.is_empty() { HubFocus::Choice(Choice::Create) } else { HubFocus::Library(0) };
        welcome.hub = Some(HubState { active, active_canon, entries, pinned_by_config, focus });
        welcome
    }

    /// True when the Hub was opened over an active library and `Esc` returns to it.
    pub fn can_return(&self) -> bool {
        self.hub.is_some()
    }

    /// True when the "Your libraries" list is shown (Hub mode with >= 1 entry).
    pub fn has_hub_list(&self) -> bool {
        self.hub.as_ref().is_some_and(|h| !h.entries.is_empty())
    }

    /// The active library underneath this Hub, if opened from an active map.
    #[allow(dead_code)]
    pub fn active_library(&self) -> Option<&Path> {
        self.hub.as_ref().map(|h| h.active.as_path())
    }

    /// True when `entry` points to the currently active library.
    pub(super) fn is_active_entry(&self, entry: &LibraryEntry) -> bool {
        let Some(hub) = &self.hub else { return false };
        if entry.path == hub.active || entry.path == hub.active_canon {
            return true;
        }
        std::fs::canonicalize(&entry.path).is_ok_and(|c| c == hub.active_canon)
    }

    /// Merged known libraries (active, recent, and `[libraries]` from `config.toml`).
    pub fn hub_entries(&self) -> &[LibraryEntry] {
        self.hub.as_ref().map_or(&[], |h| h.entries.as_slice())
    }

    /// `library_dir` from `config.toml`, if pinned (shown as a read-only note).
    pub fn pinned_by_config(&self) -> Option<&Path> {
        self.hub.as_ref().and_then(|h| h.pinned_by_config.as_deref())
    }

    /// Current unified focus target when in Hub mode with library entries.
    pub(super) fn current_hub_focus(&self) -> Option<HubFocus> {
        self.hub.as_ref().filter(|h| !h.entries.is_empty()).map(|h| h.focus)
    }

    /// Whether a Welcome choice row should draw its focused border & cap.
    pub(super) fn choice_is_focused(&self, choice: Choice) -> bool {
        if !self.has_hub_list() {
            return choice == self.picked;
        }
        if self.open {
            return choice == self.picked;
        }
        matches!(self.current_hub_focus(), Some(HubFocus::Choice(c)) if c == choice)
    }

    /// Syncs unified Hub focus to a Welcome choice (used on click/drop).
    pub(super) fn set_hub_choice(&mut self, choice: Choice) {
        if let Some(hub) = self.hub.as_mut() {
            hub.focus = HubFocus::Choice(choice);
        }
    }

    /// Unified keyboard navigation when the Hub list is visible and no box is open.
    pub(super) fn hub_key(&mut self, key: &Key, ctrl: bool, shift: bool) -> WelcomeDid {
        let Some(hub) = self.hub.as_ref() else { return WelcomeDid::Nothing };
        let count = hub.entries.len();
        let focus = hub.focus;
        match key {
            Key::Named(NamedKey::Escape) if self.importing.is_none() => WelcomeDid::Cancel,
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => match focus {
                HubFocus::Library(0) => WelcomeDid::Nothing,
                HubFocus::Library(i) => self.set_hub_focus(HubFocus::Library(i - 1)),
                HubFocus::Choice(Choice::Create) => self.set_hub_focus(HubFocus::Library(count - 1)),
                HubFocus::Choice(c) => self.set_hub_focus(HubFocus::Choice(Choice::ALL[c.index() - 1])),
            },
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => match focus {
                HubFocus::Library(i) if i + 1 < count => self.set_hub_focus(HubFocus::Library(i + 1)),
                HubFocus::Library(_) => self.set_hub_focus(HubFocus::Choice(Choice::Create)),
                HubFocus::Choice(c) if c.index() < 3 => self.set_hub_focus(HubFocus::Choice(Choice::ALL[c.index() + 1])),
                HubFocus::Choice(_) => WelcomeDid::Nothing,
            },
            Key::Named(NamedKey::Enter) => match focus {
                HubFocus::Library(i) => self.hub_activate_library(i, shift),
                HubFocus::Choice(c) => {
                    self.picked = c;
                    self.open_box()
                }
            },
            Key::Character(c) if !ctrl => match c.as_str() {
                "1" | "2" | "3" | "4" => {
                    let choice = Choice::ALL[c.as_bytes()[0] as usize - b'1' as usize];
                    self.set_hub_focus(HubFocus::Choice(choice))
                }
                _ => WelcomeDid::Nothing,
            },
            _ => WelcomeDid::Nothing,
        }
    }

    fn set_hub_focus(&mut self, target: HubFocus) -> WelcomeDid {
        let Some(hub) = self.hub.as_mut() else { return WelcomeDid::Nothing };
        if hub.focus == target {
            return WelcomeDid::Nothing;
        }
        hub.focus = target;
        if let HubFocus::Choice(choice) = target {
            self.picked = choice;
        }
        self.message = None;
        WelcomeDid::Redraw
    }

    /// Selects a library row by click; clicking a missing library refuses calmly.
    pub(super) fn hub_select_library(&mut self, index: usize) -> WelcomeDid {
        let Some(entry) = self.hub_entries().get(index).cloned() else { return WelcomeDid::Nothing };
        if self.open {
            self.close();
        }
        if let Some(hub) = self.hub.as_mut() {
            hub.focus = HubFocus::Library(index);
        }
        if !entry.exists {
            return self.refuse("Folder not found:", format!("{} doesn't exist.", self.tilde(&entry.path)));
        }
        self.message = None;
        WelcomeDid::Redraw
    }

    /// Executes `Return` / `Switch` / `New window` (or missing refusal) for row `index`.
    pub(super) fn hub_activate_library(&mut self, index: usize, new_window: bool) -> WelcomeDid {
        let Some(entry) = self.hub_entries().get(index).cloned() else { return WelcomeDid::Nothing };
        if self.open {
            self.close();
        }
        if let Some(hub) = self.hub.as_mut() {
            hub.focus = HubFocus::Library(index);
        }
        if !entry.exists {
            return self.refuse("Folder not found:", format!("{} doesn't exist.", self.tilde(&entry.path)));
        }
        if self.is_active_entry(&entry) {
            if new_window {
                return self.refuse("Already open:", "This library is already open in this window.".into());
            }
            return WelcomeDid::Cancel;
        }
        if new_window { WelcomeDid::OpenNewWindow(entry.path) } else { WelcomeDid::Open(entry.path) }
    }

    /// Visible slice `(start, end)` of `hub_entries()` capped at `max_rows`,
    /// always keeping the focused library row inside the window.
    pub(super) fn hub_visible_window(&self, max_rows: usize) -> (usize, usize) {
        let total = self.hub_entries().len();
        let cap = max_rows.clamp(1, HUB_MAX_ROWS).min(total);
        if total == 0 || cap == total {
            return (0, total);
        }
        let focused = match self.current_hub_focus() {
            Some(HubFocus::Library(i)) => i.min(total - 1),
            _ => 0,
        };
        let start = if focused < cap { 0 } else { (focused + 1 - cap).min(total - cap) };
        (start, start + cap)
    }

    /// Metadata suffix for a library row: `"· 1,531 pages"`, `"· 1 page"`, or `"· folder not found"`.
    pub(super) fn format_pages(entry: &LibraryEntry) -> String {
        if !entry.exists {
            return "· folder not found".into();
        }
        match entry.pages {
            Some(1) => "· 1 page".into(),
            Some(n) => format!("· {} pages", super::thousands(n)),
            None => "· 0 pages".into(),
        }
    }

    /// Shows a calm informational note on the Hub (e.g. after spawning a new window).
    pub fn note(&mut self, lead: &str, rest: String) -> WelcomeDid {
        self.message = Some(Msg::new(Tone::Info, lead, rest));
        WelcomeDid::Redraw
    }
}

#[cfg(test)]
impl Welcome {
    pub fn hub_focus(&self) -> Option<HubFocus> {
        self.current_hub_focus()
    }

    pub fn back_to_map_rect(&self) -> Option<Rect> {
        self.hits.hub.back_to_map
    }

    pub fn hub_row_rect(&self, index: usize) -> Option<Rect> {
        self.hits.hub.rows.iter().find(|r| r.index == index).map(|r| r.row)
    }

    pub fn hub_primary_button_rect(&self, index: usize) -> Option<Rect> {
        self.hits.hub.rows.iter().find(|r| r.index == index).and_then(|r| r.primary)
    }

    pub fn hub_new_window_button_rect(&self, index: usize) -> Option<Rect> {
        self.hits.hub.rows.iter().find(|r| r.index == index).and_then(|r| r.new_window)
    }

    pub fn box_new_window_rect(&self) -> Option<Rect> {
        self.hits.hub.box_new_window
    }

    pub fn pin_note_rect(&self) -> Option<Rect> {
        self.hits.hub.pin_note
    }

    pub fn visible_hub_row_rects(&self) -> Vec<(usize, Rect)> {
        self.hits.hub.rows.iter().map(|r| (r.index, r.row)).collect()
    }
}
