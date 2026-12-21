//! The review list's Polish 9.5a keys (Dec 8 2026): the map following
//! ↑↓, RUN (G), OLDER RUNS (Space), ⇧Enter and ⇧Delete on a run's set,
//! and the shot's made-up runs. The list itself is `review_list.rs`, which
//! declares this module (so `scene.rs` stays at its line cap); the
//! grouping is `review_sets.rs`.

use std::time::Instant;

use super::review_sets::{self, Heading, Line};
use crate::agents::Record;
use crate::plex::{Group, Selection};
use crate::scene::{Mode, ReviewRow, Scene};

impl Scene {

    /// The list is open and grouped by run.
    pub(in crate::scene) fn review_by_run(&self) -> bool {
        self.review.by_run && self.find.as_ref().is_some_and(|f| f.mode == Mode::Review)
    }

    /// The list's rows and the lines drawn for them: RISK's groups, or
    /// RUN's runs (folded rows left out).
    pub(in crate::scene) fn review_lines(&self) -> (Vec<ReviewRow>, Vec<Line>) {
        let rows = self.review_rows_risk();
        if !self.review_by_run() {
            let lines = review_sets::by_risk(&rows);
            return (rows, lines);
        }
        let (rows, _, lines) = review_sets::by_run(&rows, &self.review.runs, &self.review.index, crate::clock::wall(), self.review.older_open);
        (rows, lines)
    }

    /// RUN: the chosen row's run (`Some(None)`: no run claims it). None
    /// with no row chosen (the OLDER RUNS heading, an empty list).
    fn review_chosen_run(&self) -> Option<Option<Record>> {
        let find = self.find.as_ref().filter(|f| f.mode == Mode::Review)?;
        if self.review.on_older {
            return None;
        }
        let (rows, sets, _) = review_sets::by_run(&self.review_rows_risk(), &self.review.runs, &self.review.index, crate::clock::wall(), self.review.older_open);
        let at = find.chosen.min(rows.len().checked_sub(1)?);
        Some(sets[at].map(|i| self.review.runs[i].clone()))
    }

    /// Every run's record, newest first, and which run claims what (read
    /// again after a write, and after the library reloads: `review_fresh`).
    fn review_reread(&mut self) {
        if self.review.by_run && !self.review.made_up {
            let mut runs = self.board.agents.records();
            runs.sort_by_key(|a| std::cmp::Reverse(a.started));
            self.review.index = review_sets::RunIndex::of(&runs);
            self.review.runs = runs;
            self.review.seen = Some(self.stamp);
        }
    }

    /// In RUN, the runs read again when the library has reloaded since
    /// they were read: a run that ended while the list was open claims its
    /// rows (review round 1, Dec 8 2026). Called before the list's keys
    /// act and before it draws; a no-op otherwise.
    pub(in crate::scene) fn review_fresh(&mut self) {
        if self.review_by_run() && !self.review.made_up && self.review.seen != Some(self.stamp) {
            self.review_reread();
            self.review_clamp();
        }
    }

    /// A first ⇧Delete asked about a run and waits for the second
    /// (`Scene::asks`): the run it asked about.
    pub(in crate::scene) fn review_asks(&self) -> Option<String> {
        self.review.asked.clone()
    }

    /// Why ⇧Enter or ⇧Delete won't act on `record`'s set, as its card
    /// wouldn't offer KEEP ALL or PUT BACK ALL: a `/` agent run, or one
    /// still running.
    fn review_set_refusal(record: &Record, keys: &str) -> Option<String> {
        if record.running {
            return Some(format!("That run is still running: {keys} waits until it ends"));
        }
        matches!(record.mode, crate::agents::RunMode::Free).then(|| format!("A / agent run has no Keep all or Put back all, so {keys} leaves it: Enter and Delete act on its rows one at a time"))
    }

    /// After a write from the list (Enter, Delete, ⇧Enter, ⇧Delete, Ctrl+Z):
    /// the runs read again, the chosen row on a real row, and the map on it.
    pub(in crate::scene) fn review_written(&mut self) {
        self.review_reread();
        self.review_clamp();
        self.sync_props_from_graph();
        self.review_follow(crate::clock::now());
    }

    /// ↑ or ↓: the next row (in RUN, the OLDER RUNS heading is a stop too),
    /// and the map with it.
    pub(in crate::scene) fn review_step(&mut self, down: bool, now: Instant) {
        let (rows, lines) = self.review_lines();
        let stops: Vec<Option<usize>> = lines
            .iter()
            .filter_map(|l| match l {
                Line::Row(i) => Some(Some(*i)),
                Line::Head(Heading::Older(_)) => Some(None),
                Line::Head(_) => None,
            })
            .collect();
        let on_older = self.review_by_run() && self.review.on_older;
        let Some(find) = self.find.as_mut() else { return };
        if stops.is_empty() {
            return;
        }
        let chosen = find.chosen.min(rows.len().saturating_sub(1));
        let here = stops.iter().position(|s| if on_older { s.is_none() } else { *s == Some(chosen) }).unwrap_or(0);
        let to = if down { (here + 1).min(stops.len() - 1) } else { here.saturating_sub(1) };
        match stops[to] {
            None => self.review.on_older = true,
            Some(i) => {
                find.chosen = i;
                self.review.on_older = false;
            }
        }
        // A one-row list still shows its row on the first arrow.
        if to != here || find.chosen != chosen || !self.review.followed {
            self.review_follow(now);
        }
    }

    /// The map goes to the chosen row's page, as HEALTH's rows do (a
    /// link's other end selected; a merge's DROP). Only the first move
    /// since the list opened is remembered, so one Back returns there.
    pub(in crate::scene) fn review_follow(&mut self, now: Instant) {
        let Some(row) = self.review_chosen() else { return };
        if self.graph.get(&row.page).is_none() {
            return;
        }
        if row.page != self.focus {
            self.go(&row.page, now, !self.review.followed);
            self.review.followed |= self.focus == row.page;
        }
        self.selection = Selection::Center;
        if let Some(other) = &row.other {
            for group in [Group::Parents, Group::Children, Group::Jumps, Group::Siblings] {
                if self.select(group, other) {
                    break;
                }
            }
        }
    }

    /// G: RISK to RUN and back, on the same row where it shows.
    pub(in crate::scene) fn review_toggle_runs(&mut self) {
        let row = self.review_chosen();
        self.review.by_run = !self.review.by_run;
        self.review.on_older = false;
        self.review.made_up = false;
        self.review_reread();
        let (rows, lines) = self.review_lines();
        let at = row.and_then(|r| rows.iter().position(|x| *x == r));
        if let Some(find) = self.find.as_mut() {
            find.chosen = at.unwrap_or(0);
        }
        // Every run folded: the heading is the one place to stand.
        self.review.on_older = rows.is_empty() && lines.iter().any(|l| matches!(l, Line::Head(Heading::Older(_))));
    }

    /// Space: on the OLDER RUNS heading, opens or folds it.
    pub(in crate::scene) fn review_space(&mut self) {
        if self.review_by_run() && self.review.on_older {
            self.review.older_open = !self.review.older_open;
        } else if self.review_by_run() {
            self.say("Space opens or folds OLDER RUNS: ↓ to its heading first".into(), false);
        }
    }

    /// ⇧Enter: in RUN, the chosen row's run's KEEP ALL (`Scene::keep_run`).
    pub(in crate::scene) fn review_keep_set(&mut self) {
        if !self.review_by_run() {
            return self.say("⇧Enter keeps a run's whole set: G groups the list by run first".into(), false);
        }
        match self.review_chosen_run() {
            None => self.say("⇧Enter keeps a run's whole set: choose a row of a run first".into(), false),
            Some(None) => self.say("No run made this row, so ⇧Enter has no set to keep (Enter confirms it alone)".into(), false),
            Some(Some(record)) => {
                // Read fresh: a run that ended since G read it can be kept.
                let record = self.board.agents.record(&record.run).unwrap_or(record);
                if let Some(why) = Self::review_set_refusal(&record, "⇧Enter") {
                    return self.say(why, false);
                }
                self.keep_run(&record.run);
                self.review_written();
            }
        }
    }

    /// ⇧Delete: in RUN, asks what the chosen row's run's PUT BACK ALL
    /// would do; a second ⇧Delete on it does it (`Scene::put_back_run`).
    pub(in crate::scene) fn review_put_back_set(&mut self, now: Instant) {
        if !self.review_by_run() {
            return self.say("⇧Delete puts back a run's whole set: G groups the list by run first".into(), false);
        }
        let record = match self.review_chosen_run() {
            None => return self.say("⇧Delete puts back a run's whole set: choose a row of a run first".into(), false),
            Some(None) => return self.say("No run made this row, so ⇧Delete has no set to put back (Delete takes it away alone)".into(), false),
            Some(Some(record)) => record,
        };
        // Read fresh, as the card's PUT BACK ALL reads it: a run that ended
        // since G read it is no longer running (review round 2).
        let record = self.board.agents.record(&record.run).unwrap_or(record);
        if let Some(why) = Self::review_set_refusal(&record, "⇧Delete") {
            self.review.asked = None;
            return self.say(why, false);
        }
        if self.review.asked.take().as_deref() == Some(record.run.as_str()) {
            // The card's put back goes Back off a page it took out; from the
            // list the map follows the next row instead, and Back's history
            // keeps the page the list opened on (review round 2).
            let history = self.history.clone();
            self.put_back_run(&record.run, now);
            self.history = history;
            return self.review_written();
        }
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let pages = record.pages.iter().filter(|p| self.graph.thoughts.contains_key(*p)).count();
        let said = format!("⇧Delete again puts back {} and {} from {}", plural(pages, "page"), plural(record.waiting(), "label"), review_sets::question(&record));
        self.review.asked = Some(record.run);
        self.say(said, false);
    }

    /// RUN's line above the rows, as wide as `max` allows: what's left out
    /// first is TAB GOES THERE, then G BY RISK, then the count; the run's
    /// two keys stay, cut with "…" only past that.
    pub(in crate::scene) fn review_run_tag(&mut self, max: f32) -> String {
        // The whole list (as filtered), folded runs too: RISK's count.
        let rows = self.review_rows_risk();
        let head = match &self.review.review_filter {
            Some(pages) => format!("REVIEW · FOCUSED ({} PAGE{}) · BY RUN", pages.len(), if pages.len() == 1 { "" } else { "S" }),
            None => "REVIEW · BY RUN".to_string(),
        };
        let keys = "⇧ENTER KEEPS THE RUN  ·  ⇧DEL PUTS IT BACK";
        let count = Self::review_count(&rows, "  ·  ");
        let look = self.px(crate::scene::LOOK_TAG);
        let fits = |scene: &mut Scene, text: &str| scene.text.measure(text, look) <= max * scene.scale;
        let tries = [
            format!("{head}  ·  {count}  ·  {keys}  ·  G BY RISK  ·  TAB GOES THERE"),
            format!("{head}  ·  {count}  ·  {keys}  ·  G BY RISK"),
            format!("{head}  ·  {count}  ·  {keys}"),
        ];
        tries.into_iter().find(|t| fits(self, t)).unwrap_or_else(|| format!("{head}  ·  {keys}"))
    }

    /// `shot --review-group run` (`--review-older`: OLDER RUNS open, the
    /// last row chosen): RUN on made-up runs over the library's rows.
    /// Nothing is read or written.
    pub fn shot_review_runs(&mut self, older: bool) {
        let rows = self.review_rows_risk();
        let title = self.thought().title.clone();
        self.review.runs = review_sets::made_up_runs(&rows, &self.focus, &title, crate::clock::wall());
        self.review.index = review_sets::RunIndex::of(&self.review.runs);
        self.review.by_run = true;
        self.review.made_up = true;
        self.review.older_open = older;
        let last = self.review_rows().len().saturating_sub(1);
        if let Some(find) = self.find.as_mut() {
            find.chosen = if older { last } else { 0 };
        }
    }
}
