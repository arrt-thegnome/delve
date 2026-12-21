//! HEALTH (Ctrl+G): the library's health as a page in the
//! side pane, in the notes' place, as Settings takes it. In a window with
//! no side pane (the small sizes) it draws as a box over the map instead
//! (B's box, `health_draw.rs`). Opening it reads `health::health` once;
//! every reload while it's open reads it again.
//!
//! Four screens, each a list of rows that name pages:
//! - **HEALTH**: the counts as tiles (pages, hot buses, dupes, strays,
//!   hunches, the agent pile, orphans, topics, this week), then the biggest
//!   buses, the likely duplicates, the orphans and the pages per topic. Tab
//!   jumps to the next section. S opens the strays, D the duplicates, H the
//!   hunches. ⇧G starts a
//!   gardener run (`RunMode::Garden`) through the window's launch, on the
//!   gardener's own model (Opus 5.5 unless stepped; never Expand's or
//!   Ask's); a model that costs money asks a second time ("Start a gardener
//!   run on Opus 5.5? Enter / Esc", PAID beside it), a free one doesn't. In
//!   the question Ctrl+M steps the model; any click, the wheel, another
//!   row or screen, or a box opening calls it off.
//! - **STRAYS** (S): claims with no question or work above them. Ctrl+N
//!   opens today's add box on the stray, as its parent (the link is the
//!   user's); Del archives it as Del does on the map (it asks first; one
//!   Ctrl+Z); F, "fine here", marks it `stray: fine` so it leaves the list
//!   for good (one Ctrl+Z). There's no other drop key. Space marks rows
//!   (the user's pick, Dec 8 2026): with any marked, F and Del act on every marked
//!   row as one change (Del asks first), and Ctrl+N refuses (one stray at
//!   a time).
//! - **DUPES** (D): `health::dupes`, each pair with its reasons in words.
//!   Proposing a merge stays the gardener's; the user confirms in the review list.
//! - **HUNCHES** (H): the hunch pages, then the ideas runs refused for want
//!   of a source, by sort (`delve::hunches`). Its rows and folds are in
//!   `health_pane/hunches.rs`; H, Del and 1 2 3 in `hunches_act.rs`.
//!
//! On every screen ↑ ↓ choose a row and the map goes to its page as the
//! debrief's stops do (the usual zoom, a cut with motion off); the pane
//! keeps the keys. Enter goes there and closes; Bksp goes back to HEALTH
//! from a list; Esc or Ctrl+G closes. Only a box opened from it (Ctrl+N's,
//! Ctrl+K's, Ctrl+R's) takes the keys while it's open.

use std::collections::BTreeSet;
use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::{Group, Scene, Selection};
use crate::health::{self, Health};
use crate::settings::{Fold, Folded};
use crate::write::{self, Role};

/// How many likely duplicates the HEALTH screen lists (D lists them all),
/// and how many orphans.
pub const DUPES_SHOWN: usize = 3;
pub const ORPHANS_SHOWN: usize = 5;

/// The pane's screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Health,
    Strays,
    Dupes,
    /// H: the hunch pages and the ideas runs refused (`hunches.rs`).
    Hunches,
}

impl Screen {
    pub const ALL: [Screen; 4] = [Screen::Health, Screen::Strays, Screen::Dupes, Screen::Hunches];
}

/// A HEALTH screen section, in order (Tab steps through their titles).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Buses,
    Dupes,
    Orphans,
    Topics,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Buses, Section::Dupes, Section::Orphans, Section::Topics];

    /// Its fold in the settings (`folded:`).
    pub fn fold(self) -> Fold {
        match self {
            Section::Buses => Fold::Buses,
            Section::Dupes => Fold::Dupes,
            Section::Orphans => Fold::Orphans,
            Section::Topics => Fold::Topics,
        }
    }
}

/// A row: a section's title (a click or Space on it
/// folds the section to that line, and opens it again), or one that names
/// a page, by its index in the report's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Head(Section),
    Bus(usize),
    Dupe(usize),
    Orphan(usize),
    Topic(usize),
    Stray(usize),
    /// HUNCHES: a section's title, a hunch page, a refusal (by index in
    /// the pane's `hunches`).
    HunchHead(hunches::Part),
    Hunch(usize),
    Refusal(usize),
}

impl Row {
    pub fn section(self) -> Option<Section> {
        match self {
            Row::Head(section) => Some(section),
            Row::Bus(_) => Some(Section::Buses),
            Row::Dupe(_) => Some(Section::Dupes),
            Row::Orphan(_) => Some(Section::Orphans),
            Row::Topic(_) => Some(Section::Topics),
            Row::Stray(_) | Row::HunchHead(_) | Row::Hunch(_) | Row::Refusal(_) => None,
        }
    }
}

/// The pane while it's open.
#[derive(Debug, Clone)]
pub struct Pane {
    pub screen: Screen,
    /// Read in full on opening (growth from git's dates then); a reload
    /// refreshes it in part (`health_refresh`).
    pub report: Health,
    /// The chosen row on each screen (HEALTH, STRAYS, DUPES, HUNCHES).
    pub rows: [usize; 4],
    /// HUNCHES' list and its folds, read with the report.
    pub hunches: hunches::List,
    /// Logical pixels scrolled down, as Settings scrolls.
    pub scroll: f32,
    pub scroll_max: f32,
    /// The chosen row changed: the next frame scrolls it into view.
    pub follow: bool,
    /// ⇧G on a paid model: asked, waiting for Enter (start) or Esc.
    pub asking: bool,
    /// As last drawn: the foot's height (the garden line, one line until
    /// it asks), and where the list shows to (MORE BELOW's top while it
    /// shows, else the list's foot).
    pub foot_h: f32,
    pub shown_to: f32,
    /// The strays marked with Space (by page id): F and Del act on them
    /// all at once. Cleared when the screen changes, after a batch acts,
    /// and with the pane when HEALTH closes.
    pub marks: BTreeSet<String>,
    /// Del on the marks asked once, until this moment (`SAID_FOR`, as a
    /// single row's ask): a Del before it archives them; any other key (or
    /// a click, the wheel, a reload) calls it off, and a later Del asks again.
    pub del_asked: Option<Instant>,
}

/// "1 stray", "3 strays", with a verb after for each ("1 stray is").
fn strays_count(n: usize, one: &str, many: &str) -> String {
    let (noun, verb) = if n == 1 { ("stray", one) } else { ("strays", many) };
    if verb.is_empty() { format!("{n} {noun}") } else { format!("{n} {noun} {verb}") }
}

impl Pane {
    fn at(&self) -> usize {
        self.rows[self.screen as usize]
    }
}

/// The rows of `screen`, from `report`: on HEALTH each section's title,
/// then its rows unless it's `folded` (a folded section's rows aren't
/// walked by ↑ ↓, and the rows below move up into the room).
pub fn rows_of(report: &Health, screen: Screen, folded: Folded) -> Vec<Row> {
    match screen {
        Screen::Health => {
            let mut rows = Vec::new();
            for section in Section::ALL {
                rows.push(Row::Head(section));
                if folded.is(section.fold()) {
                    continue;
                }
                match section {
                    Section::Buses => rows.extend((0..report.biggest.len()).map(Row::Bus)),
                    Section::Dupes => rows.extend((0..report.dupes.len().min(DUPES_SHOWN)).map(Row::Dupe)),
                    Section::Orphans => rows.extend((0..report.orphans.len().min(ORPHANS_SHOWN)).map(Row::Orphan)),
                    Section::Topics => rows.extend((0..report.topics.len()).map(Row::Topic)),
                }
            }
            rows
        }
        Screen::Strays => (0..report.strays.len()).map(Row::Stray).collect(),
        Screen::Dupes => (0..report.dupes.len()).map(Row::Dupe).collect(),
        // (Not from the report: the pane's own list, `screen_rows`.)
        Screen::Hunches => Vec::new(),
    }
}

/// The rows of `screen` on `pane`: the report's, or HUNCHES' list's.
pub fn screen_rows(pane: &Pane, screen: Screen, folded: Folded) -> Vec<Row> {
    match screen {
        Screen::Hunches => hunches::rows(&pane.hunches),
        _ => rows_of(&pane.report, screen, folded),
    }
}

/// The page a row names, and the page to select beside it (a duplicate's
/// KEEP, when the map is on its DROP).
pub fn page_of(report: &Health, row: Row) -> Option<(String, Option<String>)> {
    match row {
        Row::Head(_) => None,
        Row::Bus(i) => report.biggest.get(i).map(|b| (b.page.id.clone(), None)),
        Row::Dupe(i) => report.dupes.get(i).map(|d| (d.drop.id.clone(), Some(d.keep.id.clone()))),
        Row::Orphan(i) => report.orphans.get(i).map(|n| (n.id.clone(), None)),
        Row::Topic(i) => report.topics.get(i).map(|t| (t.page.id.clone(), None)),
        Row::Stray(i) => report.strays.get(i).map(|n| (n.id.clone(), None)),
        // (HUNCHES' map follows its own way: `hunches_follow`.)
        Row::HunchHead(_) | Row::Hunch(_) | Row::Refusal(_) => None,
    }
}

impl Scene {
    pub fn health_open(&self) -> bool {
        self.health.is_some()
    }

    /// Ctrl+G: opens HEALTH, or closes it. False when it couldn't open.
    pub fn toggle_health(&mut self, now: Instant) -> bool {
        if self.health.is_some() {
            self.close_health();
            return true;
        }
        self.open_health(now)
    }

    /// Opens HEALTH in the notes' place, as Settings opens (not over a box,
    /// a model list or the menu; the chat goes if nothing was said in it;
    /// text being written is saved first; Settings and a debrief close).
    /// The first row is chosen and the map goes to it. The window's way:
    /// the library scanned now, every time (`health_scan`).
    pub fn open_health(&mut self, now: Instant) -> bool {
        self.open_health_with(now, Scene::health_scan)
    }

    /// The whole scan HEALTH shows: duplicates, strays, topics, and the
    /// week's growth from git on the library folder.
    pub fn health_scan(&self) -> Health {
        let wall = crate::clock::wall_time();
        let added = crate::sync::pages_added(&self.dir, wall - health::WEEK).map(health::first_added);
        health::health(&self.graph, wall, added.as_deref())
    }

    /// `open_health` with the report from `report`, asked once the panes
    /// it closes have closed (text being written saved first), so it sees
    /// the pages as HEALTH will. Shots hand in a stored scan
    /// (`shot::health_scans`); the window always scans.
    pub fn open_health_with(&mut self, now: Instant, report: impl FnOnce(&Scene) -> Health) -> bool {
        if self.modal_refuses_panes() {
            return false;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then open the health".into(), true);
            return false;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then open the health".into(), true);
            return false;
        }
        if !self.end_edit() {
            return false;
        }
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_properties_under_pane();
        self.close_debrief();
        self.close_settings();
        self.close_studio();
        self.close_files();
        self.close_doc_panes();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.player_gives_way();
        self.keys_to_map();
        let report = report(self);
        let hunches = hunches::List::new(self.hunches_read());
        // The first row that names a page is chosen (not a section's title).
        let first = rows_of(&report, Screen::Health, self.settings.folded).iter().position(|r| !matches!(r, Row::Head(_))).unwrap_or(0);
        let rows = [first, 0, 0, hunches::first_row(&hunches)];
        self.health = Some(Pane { screen: Screen::Health, report, rows, hunches, scroll: 0.0, scroll_max: 0.0, follow: true, asking: false, foot_h: 0.0, shown_to: 0.0, marks: BTreeSet::new(), del_asked: None });
        self.ripples.clear();
        self.relayout();
        self.say("Opened the health · ↑↓ walks the rows; the map follows".into(), false);
        self.health_follow(now);
        true
    }

    /// Esc or Ctrl+G: the notes come back.
    pub fn close_health(&mut self) {
        if self.health.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// After a reload (a write, an undo, an agent's page): every count read
    /// again but the duplicates, whose pages that are gone drop from the
    /// list; the chosen rows kept in range. The duplicates (0.7 s on 850
    /// pages, most of `health`'s time) and the week's growth (from git) are
    /// read only on opening, so a write from the pane doesn't stall the
    /// window. A question waiting (⇧G) is called off: the page changed.
    pub(super) fn health_refresh(&mut self) {
        self.health_unask();
        let Some(fresh_hunches) = self.health.is_some().then(|| self.hunches_read()) else { return };
        let (graph, folded) = (&self.graph, self.settings.folded);
        let Some(pane) = self.health.as_mut() else { return };
        pane.hunches.data = fresh_hunches;
        let alive = |id: &str| graph.thoughts.contains_key(id);
        let fresh = health::health_but_dupes(graph, crate::clock::wall_time(), None);
        let dupes = pane.report.dupes.drain(..).filter(|d| alive(&d.keep.id) && alive(&d.drop.id)).collect();
        pane.report = Health { growth: pane.report.growth, dupes, ..fresh };
        // A mark stays only on a page still on the list.
        let strays: BTreeSet<&str> = pane.report.strays.iter().map(|n| n.id.as_str()).collect();
        pane.marks.retain(|id| strays.contains(id.as_str()));
        for screen in Screen::ALL {
            let count = screen_rows(pane, screen, folded).len();
            pane.rows[screen as usize] = pane.rows[screen as usize].min(count.saturating_sub(1));
        }
    }

    /// The chosen row on the screen showing.
    pub fn health_row(&self) -> Option<Row> {
        let pane = self.health.as_ref()?;
        self.health_rows().get(pane.at()).copied()
    }

    /// The rows of the screen showing, with the sections folded as kept.
    pub fn health_rows(&self) -> Vec<Row> {
        self.health.as_ref().map(|p| screen_rows(p, p.screen, self.settings.folded)).unwrap_or_default()
    }

    /// Is this HEALTH section folded to its title line?
    pub fn section_folded(&self, section: Section) -> bool {
        self.settings.folded.is(section.fold())
    }

    /// A click on a row: chooses it, as ↑ ↓ do; on a section's title it
    /// also folds or opens the section, as Space does there.
    pub fn health_click_row(&mut self, at: usize, now: Instant) {
        self.health_choose(at, now);
        match self.health_row() {
            Some(Row::Head(section)) => self.health_fold(section),
            Some(Row::HunchHead(part)) => self.hunches_fold(part),
            _ => {}
        }
    }

    /// Folds a HEALTH section to its title line, or opens it again (the user,
    /// Nov 29 2026): a cut, kept in the settings. Its title stays chosen,
    /// and the rows below move up into the room (or back down).
    pub fn health_fold(&mut self, section: Section) {
        let fold = section.fold();
        let now_folded = !self.settings.folded.is(fold);
        self.settings.folded.set(fold, now_folded);
        let at = self.health_rows().iter().position(|r| *r == Row::Head(section)).unwrap_or(0);
        if let Some(pane) = self.health.as_mut() {
            pane.rows[Screen::Health as usize] = at;
            pane.follow = true;
        }
        let name = match section {
            Section::Buses => "the biggest buses",
            Section::Dupes => "the likely duplicates",
            Section::Orphans => "the orphans",
            Section::Topics => "the pages per topic",
        };
        let word = if now_folded { format!("Folded {name} to their title · a click on it or Space opens them") } else { format!("Opened {name} · a click on the title or Space folds them") };
        self.keep_settings_still(&word, true);
    }

    /// The map goes to the chosen row's page (with the other page of a
    /// pair selected), as a debrief stop does. Nothing else moves.
    fn health_follow(&mut self, now: Instant) {
        let Some(pane) = self.health.as_ref() else { return };
        if pane.screen == Screen::Hunches {
            return self.hunches_follow(now);
        }
        let Some((id, other)) = self.health_row().and_then(|row| page_of(&pane.report, row)) else { return };
        if self.graph.get(&id).is_none() {
            return;
        }
        if id != self.focus {
            self.go(&id, now, true);
        }
        self.selection = Selection::Center;
        if let Some(other) = other {
            for group in [Group::Parents, Group::Children, Group::Jumps, Group::Siblings] {
                if self.select(group, &other) {
                    break;
                }
            }
        }
    }

    /// Row `at` on the screen showing, and the map with it.
    pub fn health_choose(&mut self, at: usize, now: Instant) {
        let count = self.health_rows().len();
        let Some(pane) = self.health.as_mut() else { return };
        if count == 0 {
            return;
        }
        let at = at.min(count - 1);
        let moved = at != pane.at();
        pane.rows[pane.screen as usize] = at;
        pane.follow = true;
        if moved {
            self.health_unask();
            self.health_follow(now);
        }
    }

    /// S, D, Bksp: another screen, its chosen row on the map.
    pub fn health_screen(&mut self, screen: Screen, now: Instant) {
        let Some(pane) = self.health.as_ref() else { return };
        if pane.screen == screen {
            return;
        }
        self.health_unask();
        let Some(pane) = self.health.as_mut() else { return };
        pane.screen = screen;
        pane.marks.clear();
        pane.del_asked = None;
        pane.scroll = 0.0;
        pane.follow = true;
        self.health_follow(now);
    }

    /// Tab on HEALTH: the next section's title (round to the first), where
    /// Space folds or opens it.
    fn health_section(&mut self, now: Instant) {
        let Some(pane) = self.health.as_ref().filter(|p| p.screen == Screen::Health) else { return };
        let rows = self.health_rows();
        let here = rows.get(pane.at()).and_then(|r| r.section());
        let next = rows.iter().enumerate().skip(pane.at() + 1).find(|(_, r)| r.section() != here).map_or(0, |(i, _)| i);
        self.health_choose(next, now);
    }

    /// A key while HEALTH is open; it takes them all (a box opened from
    /// it has its own keys while it's open). ⇧G on a paid model asks
    /// first: then Enter starts the run, Ctrl+M steps the model, and any
    /// other key doesn't start it (`health_question_key`).
    pub fn health_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool, now: Instant) {
        if self.health_question_key(key, ctrl, shift, alt) {
            return;
        }
        let Some(pane) = self.health.as_ref() else { return };
        let (screen, at) = (pane.screen, pane.at());
        // A first Delete on a stray (or the marks) asks; anything else
        // calls it off.
        if !matches!(key, Key::Named(NamedKey::Delete)) {
            self.armed = None;
            if let Some(pane) = self.health.as_mut() {
                pane.del_asked = None;
            }
        }
        let marked = self.health.as_ref().is_some_and(|p| screen == Screen::Strays && !p.marks.is_empty());
        let letter = |c: &str| matches!(key, Key::Character(k) if k.eq_ignore_ascii_case(c));
        let space = super::caps::is_space;
        match key {
            Key::Named(NamedKey::Escape) => self.close_health(),
            Key::Named(NamedKey::ArrowUp) => self.health_choose(at.saturating_sub(1), now),
            Key::Named(NamedKey::ArrowDown) => self.health_choose(at + 1, now),
            Key::Named(NamedKey::PageUp) => self.health_scroll(-super::health_draw::PAGE_STEP),
            Key::Named(NamedKey::PageDown) => self.health_scroll(super::health_draw::PAGE_STEP),
            Key::Named(NamedKey::Home) => self.health_choose(0, now),
            Key::Named(NamedKey::Tab) if screen == Screen::Health => self.health_section(now),
            Key::Named(NamedKey::Backspace) if screen != Screen::Health => self.health_screen(Screen::Health, now),
            // On a section's title, Space folds or opens it.
            k if space(k) && !ctrl && !alt && matches!(self.health_row(), Some(Row::Head(_))) => {
                if let Some(Row::Head(section)) = self.health_row() {
                    self.health_fold(section);
                }
            }
            k if space(k) && screen == Screen::Hunches && !ctrl && !alt => self.hunches_space(),
            k if space(k) && screen == Screen::Health && !ctrl && !alt => self.say("Space folds or opens a section: Tab to its title first".into(), false),
            // On a stray, Space marks it (or unmarks it): F and Del act on
            // every marked row at once.
            k if space(k) && screen == Screen::Strays && !ctrl && !alt => self.stray_mark(),
            Key::Named(NamedKey::Enter) => self.health_go(now),
            // ⇧G: a gardener run (asks first on a paid model).
            _ if shift && !ctrl && !alt && letter("g") => self.health_garden(),
            Key::Character(_) if ctrl && letter("z") => {
                self.undo();
                self.follow_after_change(now);
            }
            _ if !ctrl && !alt && letter("s") => self.health_screen(Screen::Strays, now),
            _ if !ctrl && !alt && letter("d") => self.health_screen(Screen::Dupes, now),
            // Plain H: the hunches (⇧H, a hunt, is step 7.7c's).
            _ if !ctrl && !alt && !shift && letter("h") && screen != Screen::Hunches => self.hunches_open(now),
            // HUNCHES' own keys (`hunches_act.rs`): H, Del, 1 2 3.
            _ if screen == Screen::Hunches && !ctrl && !alt && !shift && letter("h") => self.hunches_make(now),
            Key::Named(NamedKey::Delete) if screen == Screen::Hunches && !ctrl && !alt && !shift => self.hunches_delete(now),
            Key::Character(c) if screen == Screen::Hunches && !ctrl && !alt && hunches_act::sort_key(c).is_some() => self.hunches_sort(c, now),
            _ if screen == Screen::Hunches && self.is_props_key(key, ctrl, shift, alt) => self.hunches_settle(now),
            // The strays' own keys: place, archive, fine here; with rows
            // marked, Del and F act on them all and Ctrl+N refuses.
            Key::Character(_) if marked && ctrl && letter("n") => {
                self.say("Ctrl+N places one stray at a time: unmark the rows with Space first".into(), true);
            }
            Key::Named(NamedKey::Delete) if marked && !ctrl && !alt && !shift => self.strays_archive_marked(now),
            _ if marked && !ctrl && !alt && !shift && letter("f") => self.strays_fine_marked(now),
            Key::Character(_) if screen == Screen::Strays && ctrl && letter("n") => self.stray_place(now),
            Key::Named(NamedKey::Delete) if screen == Screen::Strays && !ctrl && !alt && !shift => self.stray_archive(now),
            _ if screen == Screen::Strays && !ctrl && !alt && !shift && letter("f") => self.stray_fine(now),
            _ => {}
        }
    }

    /// Enter: goes to the chosen row's page and closes.
    fn health_go(&mut self, now: Instant) {
        if self.health.as_ref().is_some_and(|p| p.screen == Screen::Hunches) && !self.hunches_can_go() {
            return self.health_follow(now);
        }
        self.health_follow(now);
        self.close_health();
    }

    /// The map on the chosen stray, as the centre: its id.
    fn stray_on_map(&mut self, now: Instant) -> Option<String> {
        let pane = self.health.as_ref().filter(|p| p.screen == Screen::Strays)?;
        let (id, _) = self.health_row().and_then(|row| page_of(&pane.report, row))?;
        self.graph.get(&id)?;
        if id != self.focus {
            self.go(&id, now, true);
        }
        self.selection = Selection::Center;
        Some(id)
    }

    /// Ctrl+N on a stray: today's add box, as its parent (questions match
    /// as anywhere); the link is the user's.
    fn stray_place(&mut self, now: Instant) {
        if self.stray_on_map(now).is_some() {
            self.start_add(Some(Role::Parent));
        }
    }

    /// Del on a stray: archives it as Del does on the map's centre (the
    /// first press asks, the second archives; one Ctrl+Z puts it back).
    /// The map goes on to the next stray.
    fn stray_archive(&mut self, now: Instant) {
        let Some(id) = self.stray_on_map(now) else { return };
        self.delete_selected(now);
        if self.graph.get(&id).is_none() {
            self.health_follow(now);
        }
    }

    /// F on a stray: "fine here" (`stray: fine`), off the list for good;
    /// one Ctrl+Z puts it back. The map goes on to the next stray.
    fn stray_fine(&mut self, now: Instant) {
        let Some(id) = self.stray_on_map(now) else { return };
        let result = write::mark_stray_fine(&self.graph, &id);
        if self.done(result) {
            self.health_follow(now);
        }
    }

    /// Space on a stray: marks it, or unmarks a marked one (the user's
    /// pick, Dec 8 2026: "multi-select"). Nothing is written.
    fn stray_mark(&mut self) {
        let Some(Row::Stray(i)) = self.health_row() else { return };
        let Some(pane) = self.health.as_mut() else { return };
        let Some(id) = pane.report.strays.get(i).map(|n| n.id.clone()) else { return };
        if !pane.marks.remove(&id) {
            pane.marks.insert(id);
        }
        let n = pane.marks.len();
        let text = match n {
            0 => "No stray marked · F and Del act on the chosen row".to_string(),
            1 => "1 stray marked · F: fine here, Del: archive, for every marked row · Space unmarks".to_string(),
            n => format!("{n} strays marked · F: fine here, Del: archive, for every marked row · Space unmarks"),
        };
        self.say(text, false);
    }

    /// HEALTH waits on an answer: ⇧G's paid question, or Del's ask on the
    /// marked strays (`Scene::asks`): whether ⇧G asks, and Del's deadline
    /// (a fresh ask over a spent one has a new one).
    pub(super) fn health_asks(&self) -> (bool, Option<Instant>) {
        self.health.as_ref().map(|p| (p.asking, p.del_asked)).unwrap_or_default()
    }

    /// The marked strays, in the list's order.
    fn marked_strays(&self) -> Vec<String> {
        let Some(pane) = self.health.as_ref() else { return Vec::new() };
        pane.report.strays.iter().filter(|n| pane.marks.contains(&n.id)).map(|n| n.id.clone()).collect()
    }

    /// Runs `each` on every marked stray, joined into one change (one
    /// Ctrl+Z) said as `what(n)`. If one fails, the ones done are put back
    /// and nothing is kept. The marks clear; the map goes on to the chosen
    /// row (or home, where its page went).
    fn strays_batch(&mut self, now: Instant, each: impl Fn(&Scene, &str) -> Result<write::Change, String>, what: impl Fn(usize) -> String) {
        let ids = self.marked_strays();
        let mut changes: Vec<write::Change> = Vec::new();
        for id in &ids {
            match each(self, id) {
                Ok(change) => changes.push(change),
                Err(error) => {
                    // Put back the ones done; any that can't be put back
                    // are named, never hidden behind "nothing was changed".
                    let stuck: Vec<String> = ids
                        .iter()
                        .zip(&changes)
                        .rev()
                        .filter(|(_, change)| change.undo().is_err())
                        .map(|(id, _)| self.graph.get(id).map_or_else(|| id.clone(), |t| t.title.clone()))
                        .collect();
                    self.reload();
                    let text = if stuck.is_empty() {
                        format!("{error} · nothing was changed")
                    } else {
                        format!("{error} · these couldn't be put back and stay changed (Ctrl+Alt+O to check): {}", stuck.join(", "))
                    };
                    self.say(text, true);
                    return;
                }
            }
        }
        if let Some(pane) = self.health.as_mut() {
            pane.marks.clear();
            pane.del_asked = None;
        }
        let what = what(changes.len());
        if self.done(Ok(write::Change::joined(changes, what))) {
            if self.graph.get(&self.focus).is_none() {
                self.go_home(now, false);
            }
            self.health_follow(now);
        }
    }

    /// F with strays marked: "fine here" for each, as one change.
    fn strays_fine_marked(&mut self, now: Instant) {
        self.strays_batch(now, |scene, id| write::mark_stray_fine(&scene.graph, id), |n| format!("{} fine here: off the strays list", strays_count(n, "is", "are")));
    }

    /// Del with strays marked: the first press asks (writing nothing), the
    /// second archives each as Delete twice does on the map (links to
    /// them taken out of other pages), as one change.
    fn strays_archive_marked(&mut self, now: Instant) {
        let n = self.marked_strays().len();
        let Some(pane) = self.health.as_mut() else { return };
        if pane.del_asked.is_none_or(|until| now > until) {
            pane.del_asked = Some(now + super::SAID_FOR);
            self.say(format!("Del again archives {} (they move to the archive; one Ctrl+Z puts them back) · any other key calls it off", strays_count(n, "", "")), false);
            return;
        }
        let dir = self.dir.clone();
        self.strays_batch(now, |scene, id| write::archive(&dir, &scene.graph, id), |n| format!("Archived {} (links to them taken out)", strays_count(n, "", "")));
    }

    /// The model a gardener run uses: its own (`gardener_model`, Opus 5.5
    /// unless Ctrl+M in the question stepped it), never Expand's or Ask's.
    pub fn garden_model(&self) -> crate::models::ModelId {
        self.gardener_model.clone()
    }

    /// ⇧G: a gardener run. A paid model asks a second time first.
    pub fn health_garden(&mut self) {
        let model = self.garden_model();
        if let Some(why) = self.local_refusal(super::line::Spend::Garden, &model) {
            return self.say(why, true);
        }
        if model.paid() {
            if let Some(pane) = self.health.as_mut() {
                pane.asking = true;
            }
            self.say(self.garden_question(), false);
            return;
        }
        self.health_start_garden();
    }

    /// The paid question, naming the gardener's model as it's said.
    pub fn garden_question(&self) -> String {
        format!("Start a gardener run on {}? Enter / Esc", super::chat::spoken(&self.garden_model()))
    }

    /// Is ⇧G's question waiting for Enter?
    pub fn health_asking(&self) -> bool {
        self.health.as_ref().is_some_and(|p| p.asking)
    }

    /// Calls the question off (a click, the wheel, another row or screen, a
    /// box opening, a reload): nothing starts, and Enter after it never
    /// does. True when one was waiting.
    pub fn health_unask(&mut self) -> bool {
        // Del's ask on the marks dies the same way.
        if let Some(pane) = self.health.as_mut() {
            pane.del_asked = None;
        }
        match self.health.as_mut().filter(|p| p.asking) {
            Some(pane) => {
                pane.asking = false;
                self.say("Not started: nothing was spent".into(), false);
                true
            }
            None => false,
        }
    }

    /// A press on a bar cap: as `health_unask`, but a plain Del cap keeps
    /// Del's ask on the marked strays, so a second click archives them as a
    /// second Del would (Gemini's 9.5b review).
    pub(super) fn health_unask_for_cap(&mut self, del_cap: bool) -> bool {
        let del_asked = self.health.as_ref().and_then(|p| p.del_asked);
        let was_asking = self.health_unask();
        if del_cap {
            if let Some(pane) = self.health.as_mut() {
                pane.del_asked = del_asked;
            }
        }
        was_asking
    }

    /// The question waits only while nothing else is open: a box, a model
    /// list, the menu or the run log over it calls it off. Each frame and
    /// before each key.
    pub fn health_settle(&mut self) {
        if self.health_asking() && (self.modal_open() || self.health.as_ref().is_some_and(|p| p.screen != Screen::Health)) {
            self.health_unask();
        }
    }

    /// A key while the question waits (the window sends every key here
    /// first): Enter starts the run, Ctrl+M steps the gardener's model to
    /// the next one that can be held to its limits (the question stays,
    /// naming it), a modifier alone waits, and any other key calls it off.
    /// False when no question waits (the key goes on as usual).
    pub fn health_question_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        self.health_settle();
        if !self.health_asking() {
            return false;
        }
        match key {
            Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::AltGraph | NamedKey::Meta) => {}
            Key::Named(NamedKey::Enter) if !ctrl && !shift && !alt => {
                if let Some(pane) = self.health.as_mut() {
                    pane.asking = false;
                }
                self.health_start_garden();
            }
            Key::Character(c) if ctrl && !alt && c.eq_ignore_ascii_case("m") => {
                self.next_model(super::Picking::Garden);
                self.say(self.garden_question(), false);
            }
            _ => {
                self.health_unask();
            }
        }
        true
    }

    /// Starts `RunMode::Garden` through the window's launch, with the
    /// health report's lines in its message (as `delve garden --start`).
    /// Tests and shots go through `dry`: nothing runs.
    fn health_start_garden(&mut self) {
        let Some(brief) = self.health.as_ref().map(|p| p.report.garden_lines().join("\n")) else { return };
        let model = self.garden_model();
        // (Asked on LINE, then LOCAL before Enter: refused here too.)
        if let Some(why) = self.local_refusal(super::line::Spend::Garden, &model) {
            return self.say(why, true);
        }
        let started = match self.dry.as_mut() {
            Some(dry) => {
                dry.runs.push(("garden".into(), model.clone()));
                Ok(String::new())
            }
            None => self.board.agents.start_garden_on(&model, &brief),
        };
        match started {
            Ok(run) => {
                if !run.is_empty() {
                    self.board.running_seen.insert(run);
                }
                let name = super::chat::short_model(&model.name());
                self.say(format!("Gardener started ({name}): it proposes merges, sub-groups and parents for strays; nothing changes until you review. It's on the board"), false);
            }
            Err(error) => self.say(format!("Couldn't start the gardener: {error}"), true),
        }
    }

    /// The wheel or Page Up/Down over the pane: down is > 0.
    pub fn health_scroll(&mut self, by: f32) {
        if let Some(pane) = self.health.as_mut() {
            pane.follow = false;
            pane.scroll = (pane.scroll + by).clamp(0.0, pane.scroll_max);
        }
    }

    /// `shot --health SCREEN[:ROW][:ask]`: HEALTH open on a screen, with a
    /// row chosen (the map on it) and, with `ask`, the paid start asked.
    /// `report` is the shot's: a stored scan when the pages are the
    /// library's as read.
    pub fn shot_health(&mut self, what: &str, now: Instant, report: impl FnOnce(&Scene) -> Health) -> Result<(), String> {
        let mut parts = what.split(':');
        let screen = match parts.next().unwrap_or("") {
            "health" => Screen::Health,
            "strays" => Screen::Strays,
            "dupes" => Screen::Dupes,
            "hunches" => Screen::Hunches,
            other => return Err(format!("--health takes health, strays, dupes or hunches (then :ROW, :ask, :last), not '{other}'")),
        };
        // Never this machine's runs or fixes: the committed fixture's.
        self.hunches.source = hunches::Source::for_shots();
        if !self.open_health_with(now, report) {
            return Err("--health: it doesn't open over a box, a model list or the menu".into());
        }
        if screen == Screen::Hunches {
            self.hunches_open(now);
        }
        self.health_screen(screen, now);
        for part in parts {
            match part {
                // Only the question: a shot never starts a run.
                "ask" if self.garden_model().paid() => self.health_garden(),
                "ask" => return Err("--health ...:ask draws a paid model's question; the gardener's model is free".into()),
                "last" => {
                    let count = self.health_rows().len();
                    self.health_choose(count.saturating_sub(1), now);
                }
                n => {
                    let row: usize = n.parse().map_err(|_| format!("--health: '{n}' isn't a row number, ask or last"))?;
                    self.health_choose(row, now);
                }
            }
        }
        // The shot shows where the map landed, not mid-zoom.
        self.zoom = None;
        Ok(())
    }

    /// `shot --health strays[:N] --health-marks 1,2,3`: those stray rows
    /// marked, as Space marks them (the chosen row stays).
    pub fn shot_health_marks(&mut self, rows: &str) -> Result<(), String> {
        let Some(pane) = self.health.as_mut().filter(|p| p.screen == Screen::Strays) else {
            return Err("--health-marks marks stray rows: give --health strays[:N] with it".into());
        };
        for n in rows.split(',') {
            let at: usize = n.trim().parse().map_err(|_| format!("--health-marks: '{n}' isn't a row number"))?;
            let id = pane.report.strays.get(at).map(|s| s.id.clone()).ok_or_else(|| format!("--health-marks: no stray row {at} ({} strays)", pane.report.strays.len()))?;
            pane.marks.insert(id);
        }
        Ok(())
    }
}

pub mod hunches;
mod hunches_act;
pub mod hunches_props;
#[cfg(test)]
mod hunches_act_tests;
#[cfg(test)]
mod hunches_fixture;
#[cfg(test)]
mod hunches_tests;
#[cfg(test)]
mod tests;
