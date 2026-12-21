//! HEALTH › HUNCHES' keys that change things (step 7.7b, part 3a), on the
//! chosen row (`health_key` dispatches them):
//!
//! - **H** on a refused idea makes it a hunch page, the user's, under the
//!   page it was about (its own, else its run's): titled with the idea as
//!   the list draws it, `settles:` from the line (else its reason), its
//!   text saying where it came from. The refusal's drop line is saved in
//!   the same change, so the row leaves the list; the new page's row is
//!   chosen (ON THE MAP opened if it was folded) and the map goes there.
//!   It refuses, writing nothing, when the row names no page, its page
//!   isn't in the library, or a hunch page with that title is already
//!   under that page.
//! - **Del** on a refused idea drops it at once (nothing to ask: it isn't
//!   a page); on a hunch page it archives it as Del on a stray does (the
//!   first press asks).
//! - **1 2 3** fix a refused idea's sort: could be true, no record found,
//!   ruled out. The sort it has already writes nothing.
//!
//! Each is one change, one Ctrl+Z. The saved file (`delve::hunches::file`,
//! on this machine) is written as a `write::Change`, so undo puts it back
//! byte for byte, and it's never handed to sync (`synced_paths`). After a
//! drop or a sort fix the row that came after the chosen one is chosen.

use std::path::PathBuf;
use std::time::Instant;

use delve::hunches::{self, Refusal};
use delve::report::Sort;

use super::hunches::{rows, List, Part};
use super::{Row, Scene, Screen};
use crate::graph::What;
use crate::write::{self, Change, Role};

/// A row by what it shows, not its place: kept across the list's read
/// after a write, which moves every index.
#[derive(Debug, Clone, PartialEq)]
enum Mark {
    Head(Part),
    Page(String),
    Refused(String),
}

fn mark_of(list: &List, row: Row) -> Option<Mark> {
    match row {
        Row::HunchHead(part) => Some(Mark::Head(part)),
        Row::Hunch(i) => list.data.pages.get(i).map(|p| Mark::Page(p.id.clone())),
        Row::Refusal(i) => list.data.refusals.get(i).map(|r| Mark::Refused(r.key.clone())),
        _ => None,
    }
}

/// Where a marked row is in the list's rows now.
fn place_of(list: &List, mark: &Mark) -> Option<usize> {
    rows(list).iter().position(|row| mark_of(list, *row).as_ref() == Some(mark))
}

/// The sort a digit key fixes: 1 could be true, 2 no record found, 3
/// ruled out (in the list's order).
pub(super) fn sort_key(c: &str) -> Option<Sort> {
    match c {
        "1" => Some(Sort::CouldBe),
        "2" => Some(Sort::NoRecord),
        "3" => Some(Sort::RuledOut),
        _ => None,
    }
}

/// What the chosen row is, for a key.
enum Chosen {
    /// A section's title, or nothing (the list empty).
    Head,
    Page(String, String),
    Refused(Refusal),
}

/// Undoes `changes`, last first: the names of the files of any that
/// couldn't be put back (changed since, or gone).
pub(super) fn put_back(changes: &[Change]) -> Vec<String> {
    let mut stuck = Vec::new();
    for change in changes.iter().rev() {
        if change.undo().is_err() {
            stuck.extend(change.paths().iter().map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())));
        }
    }
    stuck
}

/// The line after a rollback: "nothing was changed" only when nothing
/// stayed changed; else the files that did, named (as STRAYS' batch says).
pub(super) fn rollback_said(why: &str, stuck: &[String]) -> String {
    if stuck.is_empty() {
        format!("{why} · nothing was changed")
    } else {
        format!("{why} · these couldn't be put back and stay changed (Ctrl+Alt+O to check): {}", stuck.join(", "))
    }
}

/// Two titles the same, spaces collapsed and case ignored.
fn same_title(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    norm(a) == norm(b)
}

impl Scene {
    /// The paths sync commits for `change`: every one it wrote but the
    /// hunches file, which lives on this machine, outside the library
    /// (git can't take it, and an entry with no paths would commit every
    /// changed file). None when that file was all it wrote.
    pub(in crate::scene) fn synced_paths(&self, change: &Change) -> Option<Vec<PathBuf>> {
        let paths = change.paths();
        let kept: Vec<PathBuf> = paths.iter().filter(|p| **p != self.hunches.source.saved).cloned().collect();
        (kept.len() == paths.len() || !kept.is_empty()).then_some(kept)
    }

    fn hunches_chosen(&self) -> Chosen {
        let Some(pane) = self.health.as_ref() else { return Chosen::Head };
        match self.health_row() {
            Some(Row::Hunch(i)) => pane.hunches.data.pages.get(i).map_or(Chosen::Head, |p| Chosen::Page(p.id.clone(), p.title.clone())),
            Some(Row::Refusal(i)) => pane.hunches.data.refusals.get(i).cloned().map_or(Chosen::Head, Chosen::Refused),
            _ => Chosen::Head,
        }
    }

    /// The row after the chosen one, by what it shows.
    fn hunches_next(&self) -> Option<Mark> {
        let pane = self.health.as_ref()?;
        let at = pane.rows[Screen::Hunches as usize];
        let row = *rows(&pane.hunches).get(at + 1)?;
        mark_of(&pane.hunches, row)
    }

    /// After a write: `mark`'s row chosen where it still shows (else the
    /// row at the same place, kept in range by the reload), the map on it.
    fn hunches_choose(&mut self, mark: Option<Mark>, now: Instant) {
        let Some(pane) = self.health.as_mut() else { return };
        if let Some(at) = mark.and_then(|m| place_of(&pane.hunches, &m)) {
            pane.rows[Screen::Hunches as usize] = at;
        }
        pane.follow = true;
        self.follow_after_change(now);
    }

    /// The map follows the chosen row after a change or an undo, and the
    /// change's own line stays: the next row's "No page for this one"
    /// never covers "Dropped … · Ctrl+Z undoes" or "Undid: …".
    pub(super) fn follow_after_change(&mut self, now: Instant) {
        let said = self.said.take();
        self.health_follow(now);
        if said.is_some() {
            self.said = said;
        }
    }

    /// The saved file's change for `key`'s new line, said as `what`; the
    /// next row is chosen after it.
    fn hunches_save(&mut self, key: &str, line: String, what: String, now: Instant) {
        let path = self.hunches.source.saved.clone();
        let next = self.hunches_next();
        let result = hunches::change(&path, key, Some(line)).and_then(|(before, after)| write::write_file(&path, before, after, what));
        if self.done(result) {
            self.hunches_choose(next, now);
        }
    }

    /// H on HUNCHES.
    pub(super) fn hunches_make(&mut self, now: Instant) {
        let r = match self.hunches_chosen() {
            Chosen::Refused(r) => r,
            Chosen::Page(_, title) => return self.say(format!("\"{title}\" is a hunch page already · H makes a refused idea one"), false),
            Chosen::Head => return self.say("H makes a refused idea a hunch page: ↓ to one under REFUSED first".into(), false),
        };
        let Some(page) = r.page.clone() else {
            return self.say("H files a hunch under the page it's about, and this idea's run named no page".into(), true);
        };
        let Some(parent) = self.graph.get(&page).map(|t| t.title.clone()) else {
            return self.say(format!("H files a hunch under the page it's about, and {page} isn't in the library"), true);
        };
        let title = r.idea().to_string();
        let children = self.graph.neighbours(&page).children;
        if children.iter().any(|c| self.graph.get(&c.id).is_some_and(|t| t.what == What::Hunch && same_title(&t.title, &title))) {
            return self.say(format!("\"{title}\" is a hunch page under \"{parent}\" already · Del drops this row"), true);
        }
        // The saved file first: one that can't be read stops it all.
        let path = self.hunches.source.saved.clone();
        let (before, after) = match hunches::change(&path, &r.key, Some(hunches::drop_line(&r.key))) {
            Ok(texts) => texts,
            Err(why) => return self.say(why, true),
        };
        let (new, added) = match write::add(&self.dir.clone(), &self.graph, &title, Some((&page, Role::Child)), false) {
            Ok(done) => done,
            Err(why) => return self.say(why, true),
        };
        // The new page has to be on the map for the rest.
        self.reload();
        let settles = r.settles.clone().or(r.reason.clone()).filter(|s| !s.trim().is_empty());
        let day = r.day().map(|d| format!(" ({d})")).unwrap_or_default();
        let text = format!("From a research run's refusal{day}: \"{}\"", r.text.trim());
        let what = if r.page_is_runs { format!("Made a hunch page under the run's page \"{parent}\": \"{title}\"") } else { format!("Made a hunch page under \"{parent}\": \"{title}\"") };
        let mut changes = vec![added];
        let rest = (|| {
            changes.push(write::set_what(&self.graph, &new, What::Hunch)?);
            if let Some(settles) = &settles {
                changes.push(write::set_settles(&self.graph, &new, settles)?);
            }
            changes.push(write::set_body(&self.graph, &new, &text)?);
            changes.push(write::write_file(&path, before, after, format!("Dropped {} from the hunches", r.key))?);
            Ok::<(), String>(())
        })();
        if let Err(why) = rest {
            // Not half made: what was written goes again, last first.
            let stuck = put_back(&changes);
            self.reload();
            return self.say(rollback_said(&format!("Couldn't make it a hunch page: {why}"), &stuck), true);
        }
        if self.done(Ok(Change::joined(changes, what))) {
            self.hunches_show_page(&new, now);
        }
    }

    /// The new hunch page's row chosen (ON THE MAP opened if folded) and
    /// the map on it.
    fn hunches_show_page(&mut self, id: &str, now: Instant) {
        let Some(pane) = self.health.as_mut() else { return };
        pane.hunches.folded[Part::OnMap as usize] = false;
        let mark = Some(Mark::Page(id.to_string()));
        self.hunches_choose(mark, now);
    }

    /// Del on HUNCHES.
    pub(super) fn hunches_delete(&mut self, now: Instant) {
        match self.hunches_chosen() {
            Chosen::Refused(r) => {
                let what = format!("Dropped \"{}\" from the hunches (on this machine)", r.idea());
                self.hunches_save(&r.key, hunches::drop_line(&r.key), what, now);
            }
            Chosen::Page(id, _) => {
                // As Del on a stray: the map on it, then the map's Del
                // (the first press asks; the second archives it).
                self.hunches_follow(now);
                if self.focus != id {
                    return;
                }
                self.delete_selected(now);
                if self.graph.get(&id).is_none() {
                    self.follow_after_change(now);
                }
            }
            Chosen::Head => self.say("Del drops a refused idea or archives a hunch page: ↓ to a row first".into(), false),
        }
    }

    /// 1 2 3 on HUNCHES (`digit`): a refused idea's sort fixed.
    pub(super) fn hunches_sort(&mut self, digit: &str, now: Instant) {
        let Some(sort) = sort_key(digit) else { return };
        let r = match self.hunches_chosen() {
            Chosen::Refused(r) => r,
            Chosen::Page(..) => return self.say("1 2 3 sort a refused idea; a hunch page has no sort".into(), false),
            Chosen::Head => return self.say("1 2 3 sort a refused idea: ↓ to one under REFUSED first".into(), false),
        };
        if r.sort == sort {
            return self.say(format!("\"{}\" is under {} already: nothing written", r.idea(), sort.said()), false);
        }
        let what = format!("Sorted \"{}\" as {} (on this machine)", r.idea(), sort.said());
        self.hunches_save(&r.key, hunches::fix_line(&r.key, sort), what, now);
    }
}
