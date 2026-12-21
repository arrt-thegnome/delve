//! HEALTH › HUNCHES (H; step 7.7b, part 2): the library's hunch pages,
//! then the ideas Delve's research runs refused for want of a source
//! (`delve::hunches`). Drawn by `health_draw/hunches.rs`; the keys that
//! change things (H, Del, 1 2 3) are in `hunches_act.rs`.
//!
//! Four sections, each a title row (Space folds or opens it) and its rows:
//! ON THE MAP (the hunch pages, by title), then REFUSED · COULD BE TRUE,
//! · NO RECORD FOUND and · RULED OUT (each newest run first). The folds
//! live on the pane: ON THE MAP and COULD BE TRUE open and the other two
//! folded each time HEALTH opens, kept while it stays open (Bksp and H
//! again), never written to the settings.
//!
//! The list is read once when HEALTH opens and again after a library
//! reload (`hunches_read`, the one read: about 0.08 s on the real runs),
//! never per frame or per key. ↑ ↓ take the map to the chosen row's page:
//! a hunch page, or a refusal's own page, else its run's (its focus);
//! one with neither leaves the map where it is and says so, and Enter on
//! it says so too, with HEALTH left open.

use std::path::{Path, PathBuf};
use std::time::Instant;

use delve::hunches::{self, Hunches};
use delve::report::Sort;

use super::{Row, Scene, Screen, Selection};

/// A section of the list, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    OnMap,
    CouldBe,
    NoRecord,
    RuledOut,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::OnMap, Part::CouldBe, Part::NoRecord, Part::RuledOut];

    /// Its title, as the list draws it (before its count).
    pub fn name(self) -> &'static str {
        match self {
            Part::OnMap => "ON THE MAP",
            Part::CouldBe => "REFUSED · COULD BE TRUE",
            Part::NoRecord => "REFUSED · NO RECORD FOUND",
            Part::RuledOut => "REFUSED · RULED OUT",
        }
    }

    /// The refusals' sort it lists (None: the hunch pages).
    pub fn sort(self) -> Option<Sort> {
        match self {
            Part::OnMap => None,
            Part::CouldBe => Some(Sort::CouldBe),
            Part::NoRecord => Some(Sort::NoRecord),
            Part::RuledOut => Some(Sort::RuledOut),
        }
    }

    /// Folded each time HEALTH opens: the two that aren't worth a hunt.
    fn folded_at_first(self) -> bool {
        match self {
            Part::OnMap | Part::CouldBe => false,
            Part::NoRecord | Part::RuledOut => true,
        }
    }

    /// How Just changed names its rows.
    fn said(self) -> &'static str {
        match self {
            Part::OnMap => "the hunch pages",
            Part::CouldBe => "the refusals that could be true",
            Part::NoRecord => "the refusals with no record found",
            Part::RuledOut => "the refusals ruled out",
        }
    }
}

/// The list on the pane: what was read, and which sections are folded
/// (by `Part`, in order).
#[derive(Debug, Clone, Default)]
pub struct List {
    pub data: Hunches,
    pub folded: [bool; 4],
}

impl List {
    /// A fresh list: the first folds.
    pub fn new(data: Hunches) -> List {
        List { data, folded: Part::ALL.map(Part::folded_at_first) }
    }

    pub fn is_folded(&self, part: Part) -> bool {
        self.folded[part as usize]
    }

    /// The rows under a section's title, folded or not.
    pub fn count(&self, part: Part) -> usize {
        match part.sort() {
            None => self.data.pages.len(),
            Some(sort) => self.data.count(sort),
        }
    }

    /// The tile's count and the head's: the ideas worth hunting, the
    /// hunch pages and the refusals that could be true.
    pub fn worth_hunting(&self) -> usize {
        self.count(Part::OnMap) + self.count(Part::CouldBe)
    }

    /// Nothing at all to list.
    pub fn is_empty(&self) -> bool {
        self.data.pages.is_empty() && self.data.refusals.is_empty()
    }
}

/// Where the list is read from (the runs folder and the saved fixes), and
/// how many times it was (the tests count them).
#[derive(Debug, Clone)]
pub struct Source {
    pub runs: PathBuf,
    pub saved: PathBuf,
    pub reads: usize,
}

impl Source {
    pub fn new(runs: PathBuf, saved: PathBuf) -> Source {
        Source { runs, saved, reads: 0 }
    }

    /// A shot's source: the committed fixture (`fixtures/hunches-runs`,
    /// `fixtures/hunches-saved`), never this machine's, unless
    /// `DELVE_AGENTS` names a runs folder (a one-off look at real runs;
    /// `bin/shots` never sets it), whose fixes are then the saved file's.
    pub fn for_shots() -> Source {
        Source::for_shots_with(std::env::var_os("DELVE_AGENTS").map(PathBuf::from))
    }

    pub fn for_shots_with(runs: Option<PathBuf>) -> Source {
        match runs {
            Some(runs) => Source::new(runs, hunches::file()),
            None => {
                let root = Path::new(env!("CARGO_MANIFEST_DIR"));
                Source::new(root.join("fixtures/hunches-runs"), root.join("fixtures/hunches-saved"))
            }
        }
    }
}

/// The rows, in order: each section's title, then its rows unless it's
/// folded (a folded section's rows aren't walked).
pub fn rows(list: &List) -> Vec<Row> {
    let mut rows = Vec::new();
    for part in Part::ALL {
        rows.push(Row::HunchHead(part));
        if list.is_folded(part) {
            continue;
        }
        match part.sort() {
            None => rows.extend((0..list.data.pages.len()).map(Row::Hunch)),
            Some(sort) => rows.extend(list.data.refusals.iter().enumerate().filter(|(_, r)| r.sort == sort).map(|(i, _)| Row::Refusal(i))),
        }
    }
    rows
}

/// The first row that names a page or an idea (else the first title).
pub fn first_row(list: &List) -> usize {
    rows(list).iter().position(|r| !matches!(r, Row::HunchHead(_))).unwrap_or(0)
}

/// Where a row takes the map: its page's id. Err: why it can't.
fn page_of(list: &List, row: Row) -> Option<Result<String, &'static str>> {
    match row {
        Row::Hunch(i) => list.data.pages.get(i).map(|p| Ok(p.id.clone())),
        Row::Refusal(i) => list.data.refusals.get(i).map(|r| r.page.clone().ok_or("No page for this one: its run named none")),
        _ => None,
    }
}

impl Scene {
    /// The one read the pane makes, on opening and after a reload.
    pub(super) fn hunches_read(&mut self) -> Hunches {
        self.hunches.source.reads += 1;
        hunches::read(&self.graph, &self.hunches.source.runs, &self.hunches.source.saved)
    }

    /// H on HEALTH: the list, on the row it had.
    pub(super) fn hunches_open(&mut self, now: Instant) {
        self.health_screen(Screen::Hunches, now);
        self.say("Opened the hunches · ↑↓ walks the rows; the map follows".into(), false);
    }

    /// Space on a title: folds its section to that line, or opens it. Its
    /// title stays chosen; nothing is written.
    pub(super) fn hunches_fold(&mut self, part: Part) {
        let Some(pane) = self.health.as_mut() else { return };
        let folded = !pane.hunches.is_folded(part);
        pane.hunches.folded[part as usize] = folded;
        pane.rows[Screen::Hunches as usize] = rows(&pane.hunches).iter().position(|r| *r == Row::HunchHead(part)).unwrap_or(0);
        pane.follow = true;
        let said = part.said();
        let text = if folded { format!("Folded {said} to their title · Space opens them") } else { format!("Opened {said} · Space on the title folds them") };
        self.say(text, false);
    }

    /// Space: folds or opens the chosen title; on a row, says where it acts.
    pub(super) fn hunches_space(&mut self) {
        match self.health_row() {
            Some(Row::HunchHead(part)) => self.hunches_fold(part),
            _ => self.say("Space folds or opens a section: ↑ to its title first".into(), false),
        }
    }

    /// The map goes to the chosen row's page, as HEALTH's rows do; a
    /// refusal with none (or one no longer in the library) leaves it
    /// where it is and says why.
    pub(super) fn hunches_follow(&mut self, now: Instant) {
        let Some(pane) = self.health.as_ref() else { return };
        let Some(row) = self.health_row() else { return };
        let id = match page_of(&pane.hunches, row) {
            None => return,
            Some(Err(why)) => return self.say(why.into(), false),
            Some(Ok(id)) => id,
        };
        if self.graph.get(&id).is_none() {
            return self.say(format!("No page for this one: {id} isn't in the library"), false);
        }
        if id != self.focus {
            self.go(&id, now, true);
        }
        self.selection = Selection::Center;
    }

    /// Enter can go there: the chosen row isn't a refusal with no page in
    /// the library (Enter then says why and HEALTH stays).
    pub(super) fn hunches_can_go(&self) -> bool {
        let Some(pane) = self.health.as_ref() else { return true };
        match self.health_row().and_then(|row| page_of(&pane.hunches, row)) {
            Some(Ok(id)) => self.graph.get(&id).is_some(),
            Some(Err(_)) => false,
            None => true,
        }
    }
}
