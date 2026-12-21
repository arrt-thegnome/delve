//! LIKE THIS (step 10.1c): the pages closest in meaning to the centre, in
//! the side pane, between the page's text and THIS LINK.
//!
//! It reads the saved meaning index only (`local::load` with the model
//! `local::last_model` names, then `local::near`): the window never calls
//! Ollama and never builds or updates the index; `delve index` does. The
//! index is loaded once and kept here, and loaded again only when its
//! file's modified time changes.
//!
//! The section shows whenever the page's text does and an index exists
//! (the panes that take the text's place take it with them). N moves the
//! keys into the list: ↑↓ choose (a row with a card on the map selects
//! it; any other says where it is in THIS LINK), Enter goes there, Ctrl+N
//! opens the add box with the page filled in, N or Esc give the keys back
//! to the map. Every other key is the map's. In a window with no side
//! panel the list opens in the page text's place, under the map strip.

use std::time::{Instant, SystemTime};

use winit::keyboard::{Key, NamedKey};

use super::*;
use delve::local::Index;

mod draw;
mod load;
mod shot;

/// How many pages the list shows.
pub const LIMIT: usize = 10;
/// The state lines (`like_note`).
pub const NO_INDEX: &str = "No meaning index for this library yet: run delve index";
pub const NOT_INDEXED: &str = "This page isn't in the meaning index yet: run delve index";
const A_LIST: &str = "List pages aren't searched by meaning.";
const THE_ROOT: &str = "The library's root isn't searched by meaning.";

/// The feature's state: one field on `Scene`.
#[derive(Debug, Default)]
pub struct LikeThis {
    /// The list has the keys (N).
    pub(super) open: bool,
    /// The saved index as last loaded, its model and its file's time.
    index: Option<(Index, Option<SystemTime>)>,
    /// Why the saved index can't be used, when it can't (not "missing").
    ignored: Option<String>,
    /// The model and file time last read (found or not), so a file that
    /// can't be used isn't read again until it changes.
    seen: Option<(String, Option<SystemTime>)>,
    /// A shot's made-up index: kept as given, never read from a file.
    pinned: bool,
    /// The list for the centre, and what it was made from.
    rows: Vec<Row>,
    made_for: Option<(String, Option<SystemTime>, Option<SystemTime>)>,
    note: Option<String>,
    /// Pages changed since the index was built, and what that was counted for.
    stale: Option<(Option<SystemTime>, Option<SystemTime>, usize)>,
    pub(super) chosen: usize,
    pub(super) scroll: usize,
    /// Where the section is laid out, and how many rows fit there.
    pub(super) rect: Option<Rect>,
    pub(super) fit: usize,
    /// The rows drawn last frame (window coordinates) and their numbers.
    pub(super) hits: Vec<(Rect, usize)>,
}

/// One row: a page close in meaning, its score and where it is on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub score: f32,
    pub at: Where,
}

/// Where a page close in meaning sits on the map, from the centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Parent,
    Child,
    Jump,
    Beside,
    TwoSteps,
    Far,
}

impl Where {
    /// The row's words.
    pub fn word(self) -> &'static str {
        match self {
            Where::Parent => "parent",
            Where::Child => "below",
            Where::Jump => "jump",
            Where::Beside => "beside",
            Where::TwoSteps => "2 steps",
            // (The row's word; THIS LINK says it whole for a chosen row.)
            Where::Far => "far",
        }
    }

    /// The side of the map its card is on, for a linked page.
    fn group(self) -> Option<Group> {
        match self {
            Where::Parent => Some(Group::Parents),
            Where::Child => Some(Group::Children),
            Where::Jump => Some(Group::Jumps),
            Where::Beside => Some(Group::Siblings),
            Where::TwoSteps | Where::Far => None,
        }
    }
}

/// Where `other` sits on the map from `focus`: a parent, child, jump or
/// beside it (as the map draws them), else 2 steps (any path of two
/// links), else far on the map.
pub fn where_on_map(graph: &Graph, focus: &str, other: &str) -> Where {
    let n = graph.neighbours(focus);
    let has = |list: &[Neighbour]| list.iter().any(|x| x.id == other);
    if has(&n.parents) {
        return Where::Parent;
    }
    if has(&n.children) {
        return Where::Child;
    }
    if has(&n.jumps) {
        return Where::Jump;
    }
    if has(&n.siblings) {
        return Where::Beside;
    }
    let mut one: HashSet<&str> = HashSet::new();
    let mut theirs: HashSet<&str> = HashSet::new();
    for l in graph.links.iter().filter(|l| matches!(l.kind, LinkKind::Child | LinkKind::Jump)) {
        for (a, b) in [(&l.from, &l.to), (&l.to, &l.from)] {
            if a == focus {
                one.insert(b.as_str());
            }
            if a == other {
                theirs.insert(b.as_str());
            }
        }
    }
    if !one.is_disjoint(&theirs) {
        Where::TwoSteps
    } else {
        Where::Far
    }
}

impl Scene {
    /// N: the keys into the list, or back to the map.
    pub fn toggle_like(&mut self) {
        if self.like.open {
            self.like.open = false;
            self.relayout();
            return;
        }
        self.like.open = true;
        (self.like.chosen, self.like.scroll) = (0, 0);
        self.notes_keys = false;
        self.board_keys = false;
        self.relayout();
        if self.like.rect.is_none() {
            self.like.open = false;
            self.relayout();
            return self.say("LIKE THIS shows with the page's text: close what has its place first.".into(), false);
        }
        self.like_choose(0);
    }

    /// The list has the keys: open, shown, and nothing over it.
    pub fn like_has_keys(&self) -> bool {
        self.like.open && self.like.rect.is_some() && self.edit.is_none() && !self.notes_keys && !self.board_keys && !self.modal_blocks_keys() && !self.cover_open() && self.pane_shows() == side_pane::PaneShows::Notes
    }

    /// The list's keys (`route_key`, while it has them): ↑↓, Enter,
    /// Ctrl+N, N and Esc. Every other key is the map's (false).
    pub fn like_key(&mut self, key: &Key, ctrl: bool, _shift: bool, alt: bool, now: Instant) -> bool {
        if alt {
            return false;
        }
        match key {
            Key::Character(c) if c.eq_ignore_ascii_case("n") && ctrl => self.like_link(),
            _ if ctrl => return false,
            Key::Character(c) if c.eq_ignore_ascii_case("n") => self.toggle_like(),
            Key::Named(NamedKey::Escape) => self.toggle_like(),
            Key::Named(NamedKey::ArrowDown) => self.like_choose(self.like.chosen as isize + 1),
            Key::Named(NamedKey::ArrowUp) => self.like_choose(self.like.chosen as isize - 1),
            Key::Named(NamedKey::Enter) => {
                if let Some(id) = self.like_chosen() {
                    self.go(&id, now, true);
                    (self.like.chosen, self.like.scroll) = (0, 0);
                    self.like_choose(0);
                }
            }
            _ => return false,
        }
        true
    }

    /// Chooses row `i` (held to the list), scrolls it into view, and
    /// selects its card where it has one on the map (else the centre).
    pub(super) fn like_choose(&mut self, i: isize) {
        let last = self.like.rows.len().saturating_sub(1);
        self.like.chosen = i.clamp(0, last as isize) as usize;
        let fit = self.like.fit.max(1);
        if self.like.chosen < self.like.scroll {
            self.like.scroll = self.like.chosen;
        } else if self.like.chosen >= self.like.scroll + fit {
            self.like.scroll = self.like.chosen + 1 - fit;
        }
        let card = self.like.rows.get(self.like.chosen).and_then(|r| {
            let group = r.at.group()?;
            self.list(group).iter().position(|n| n.id == r.id).map(|i| Selection::Cell(group, i))
        });
        if self.like.open {
            self.selection = card.unwrap_or(Selection::Center);
        }
    }

    /// Ctrl+N on a row: today's add box, its page filled in and chosen as
    /// a LINK row (a jump; Tab changes it). Nothing is written until it's
    /// confirmed there.
    fn like_link(&mut self) {
        let Some(row) = self.like.rows.get(self.like.chosen).cloned() else { return };
        self.start_add(Some(Role::Jump));
        self.find_fill(&row.title, &row.id);
    }

    /// Tests: the rows' pages, best first.
    #[cfg(test)]
    pub fn like_ids(&self) -> Vec<String> {
        self.like.rows.iter().map(|r| r.id.clone()).collect()
    }

    /// The chosen row's page, while the list has the keys.
    pub fn like_chosen(&self) -> Option<String> {
        self.like.rows.get(self.like.chosen).filter(|_| self.like.open).map(|r| r.id.clone())
    }

    /// Tests: the section's state line (no index, not indexed, stale).
    #[cfg(test)]
    pub fn like_note(&self) -> Option<String> {
        self.like.note.clone()
    }

    /// Tests: where the section is laid out, if it shows.
    #[cfg(test)]
    pub fn like_rect(&self) -> Option<Rect> {
        self.like.rect
    }

    /// Tests: the rows drawn last frame, and their row numbers.
    #[cfg(test)]
    pub fn like_hits(&self) -> Vec<(Rect, usize)> {
        self.like.hits.clone()
    }

    /// THIS LINK's words for the chosen row while the list has the keys,
    /// when it has no card selected on the map: the page's title, its
    /// score, and where it is. Drawn as the title cut to a line, the score
    /// on its own line, then the rest (so a long title never hides the score).
    pub fn like_desk_words(&self) -> Option<(String, String, String)> {
        if !self.like_has_keys() || self.selection != Selection::Center {
            return None;
        }
        let r = self.like.rows.get(self.like.chosen)?;
        // Short enough to fit one line after the title in the owner's window.
        let score = format!("Like this {:.2}", r.score);
        let rest = match r.at {
            Where::Far => "· not linked · far on the map (over 2 steps)".to_string(),
            Where::TwoSteps => "· not linked · 2 steps away on the map".to_string(),
            at => format!("· linked here ({}), no card on the map", at.word()),
        };
        Some((r.title.clone(), score, rest))
    }

    /// A row click: chooses it, and gives the list the keys.
    pub(super) fn like_click(&mut self, x: f32, y: f32) -> bool {
        // Only rows drawn in the window that has the side panel now: rows
        // left from before the page window took it (or gave it back) are
        // where the other window's map is. Nor rows a debrief's screen
        // covers.
        if self.debrief_screen_on() {
            return false;
        }
        let here = |r: &Rect| page_window::in_page(*r) == self.page_open();
        let Some(i) = self.like.hits.iter().find(|(r, _)| here(r) && r.contains(x, y)).map(|(_, i)| *i) else { return false };
        if !self.like.open {
            self.like.open = true;
            self.notes_keys = false;
            self.board_keys = false;
            // Open, it takes the text's whole place, as N gives it.
            self.relayout();
        }
        self.like_choose(i as isize);
        true
    }

    /// `relayout`: the notes' least height, raised while the list is open
    /// (it takes the text's place): in a window with no side panel, room
    /// for five rows; with one, room for a row under any state line.
    pub(super) fn like_notes_min(&self, notes_min: f32) -> f32 {
        if !self.like.open {
            return notes_min;
        }
        let side = notes_min.max(draw::height(1 + usize::from(self.like.note.is_some())));
        if self.layout.side.is_some() { side } else { notes_min.max(draw::NARROW_MIN) }
    }

    /// `relayout`: brings the list up to date with the index and the
    /// centre, then takes the section's room from the bottom of the
    /// notes' place (all of it in a window with no side panel).
    pub(super) fn like_layout(&mut self) {
        self.like.rect = None;
        // Writing (Ctrl+E, a double-click) has the text's place whole: the
        // list closes and gives way, however writing was opened.
        if self.edit.is_some() {
            self.like.open = false;
            return;
        }
        self.like_sync();
        let shows = (self.like.open || self.like.index.is_some()) && self.layout.notes.w > 0.0 && !self.page_mode_on() && self.pane_shows() == side_pane::PaneShows::Notes;
        if !shows {
            return;
        }
        let notes = self.layout.notes;
        let side = self.layout.side.is_some();
        let rows = self.like.rows.len();
        // Open, the list takes the text's whole place (the owner's pick: all
        // ten rows in a busy window). Shut, it sits under the text, which
        // keeps `TEXT_KEEPS` (or 30% of its place, if more) to read in
        // (the owner, Dec 12 2026), and shows at most `SHUT_ROWS`; with no room
        // for a row it folds to its head line, or goes (N still opens it).
        // With no side panel it shows only open.
        let room = match (side, self.like.open) {
            (_, true) => notes.h,
            (true, false) => notes.h - (notes.h * 0.3).max(draw::TEXT_KEEPS),
            (false, false) => 0.0,
        };
        let h = if self.like.open {
            if notes.h < draw::height(1).min(draw::height(self.like_lines())) {
                return;
            }
            notes.h
        } else {
            // (No rows: the state line, two lines' room.)
            let want = if rows == 0 { draw::shut_height(2) } else { draw::shut_height(draw::shut_lines(rows)) };
            let h = want.min(room);
            if h >= draw::shut_height(1).min(want) {
                h
            } else if rows > 0 && room >= draw::FOLDED_H {
                draw::FOLDED_H
            } else {
                return;
            }
        };
        let r = Rect::new(notes.x, notes.bottom() - h, notes.w, h);
        self.layout.notes.h = (r.y - notes.y).max(0.0);
        self.like.rect = Some(r);
        self.like.fit = if self.like.open { draw::fits(h, rows, self.like.note.is_some()) } else { draw::fits_shut(h, rows) };
        // Shut, from the first row: a scroll left from the open list would
        // hide the closest pages with no sign.
        if !self.like.open {
            self.like.scroll = 0;
        }
        let fit = self.like.fit.max(1);
        self.like.scroll = self.like.scroll.min(self.like.rows.len().saturating_sub(fit));
    }

    /// The section's lines: its rows, or its state line, plus a count line.
    fn like_lines(&self) -> usize {
        if self.like.rows.is_empty() {
            return 2;
        }
        self.like.rows.len() + usize::from(self.like.note.is_some())
    }

    /// Shots: a made-up index in place of the saved one (`shot.rs`).
    fn like_pin(&mut self, index: Option<Index>) {
        self.like.pinned = true;
        self.like.index = index.map(|i| (i, None));
        self.like.made_for = None;
        self.relayout();
    }
}

#[cfg(test)]
pub mod testlib;
#[cfg(test)]
mod tests;
