//! The hunches: the library's hunch pages, then the ideas Delve's research
//! runs refused for want of a source (step 7.7b). `delve hunches` prints
//! them (`src/cli/hunches.rs`); HEALTH's HUNCHES list draws them.
//!
//! Refusals come from every run's `report.jsonl` on this machine (the runs
//! folder, `agents::default_root`): the sorted `refused` lines
//! (`report::Line::Refused`), and the older free-text follow-ups that start
//! `Refused link:` or `Refused tie:`, sorted by a keyword rule
//! (`keyword_sort`). They enter the library only through HUNCHES' `H`,
//! as a hunch page (`src/scene/health_pane/hunches_act.rs`), which also
//! writes this file through `change`, so Ctrl+Z can put it back.
//!
//! The user's sort fixes and drops are kept in one plain text file on this
//! machine, `$XDG_STATE_HOME/delve/hunches` (`file`), one line per key:
//!
//! ```text
//! 1795480127:12 sort could-be
//! 1795480127:14 drop
//! ```
//!
//! A key is the run folder's name and the line's number in its
//! `report.jsonl` (1 is the first), so lines appended later leave it alone.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::graph::{Graph, What};
use crate::report::{self, Line, Sort};

/// A hunch page's state, as the list says it. Hunt runs add HUNTING,
/// FOUND and NOT FOUND.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It has a `settles:` line and no run has hunted it.
    NotHunted,
    /// Nothing says what would settle it.
    NoSettles,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::NotHunted => "NOT HUNTED",
            State::NoSettles => "NO SETTLES",
        }
    }
}

/// Where a refusal's sort came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortedBy {
    /// The run's own `refused` line.
    Run,
    /// The keyword rule, on an old `Refused link:` follow-up.
    Keyword,
    /// The user's fix, in the saved file.
    You,
}

impl SortedBy {
    pub fn word(self) -> &'static str {
        match self {
            SortedBy::Run => "the run",
            SortedBy::Keyword => "the keyword rule",
            SortedBy::You => "you",
        }
    }
}

/// One hunch page.
#[derive(Debug, Clone, PartialEq)]
pub struct HunchPage {
    pub id: String,
    pub title: String,
    /// Its `settles:` line (None: none written).
    pub settles: Option<String>,
    pub state: State,
}

/// One refused idea from a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    /// `RUN:LINE`, as the saved file names it.
    pub key: String,
    /// The run folder's name.
    pub run: String,
    /// Its line in the run's `report.jsonl`, 1 for the first.
    pub line: usize,
    /// The idea as the run wrote it (an old follow-up's whole text).
    pub text: String,
    /// An old follow-up's reason: the text after `Rule:`, else after the
    /// arrow. None on a `refused` line.
    pub reason: Option<String>,
    pub sort: Sort,
    pub sorted_by: SortedBy,
    /// The page it's about: its own, else the run's focus.
    pub page: Option<String>,
    /// True when `page` is the run's focus, not the line's own.
    pub page_is_runs: bool,
    /// What would settle it, if the run said.
    pub settles: Option<String>,
    /// When the run started, seconds since 1970 (0: not known).
    pub date: u64,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl Refusal {
    /// The idea, as HUNCHES draws it and `H` titles its hunch page: a
    /// `refused` line's text; an old follow-up's text after its start
    /// (`Refused link:`), up to where its reason begins: before `Rule:`
    /// where it has one (the arrow before it is the link refused), else
    /// before its first arrow, as `old_refusal` reads the reason.
    pub fn idea(&self) -> &str {
        let Some(rest) = OLD_STARTS.iter().find_map(|start| self.text.strip_prefix(start)) else { return self.text.trim() };
        let cut = match rest.find("Rule:") {
            Some(at) => &rest[..at],
            None => ["<->", "->", "→"].iter().filter_map(|arrow| rest.find(arrow)).min().map_or(rest, |at| &rest[..at]),
        };
        let cut = cut.trim().trim_end_matches('.').trim();
        if cut.is_empty() { rest.trim() } else { cut }
    }

    /// "Dec 6": the day its run started, here. None when it isn't known.
    pub fn day(&self) -> Option<String> {
        (self.date > 0).then(|| {
            let (_, m, d) = crate::clock::civil((self.date as i64 + crate::clock::local_offset()).div_euclid(86_400));
            format!("{} {d}", MONTHS[(m as usize).clamp(1, 12) - 1])
        })
    }
}

/// Everything the list shows, in its order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hunches {
    /// By title.
    pub pages: Vec<HunchPage>,
    /// By sort (could be true, no record found, ruled out), each newest run
    /// first; dropped ones left out.
    pub refusals: Vec<Refusal>,
}

impl Hunches {
    /// The refusals of one sort, in order.
    pub fn of(&self, sort: Sort) -> impl Iterator<Item = &Refusal> {
        self.refusals.iter().filter(move |r| r.sort == sort)
    }

    pub fn count(&self, sort: Sort) -> usize {
        self.of(sort).count()
    }
}

/// What the saved file says of one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Sort(Sort),
    Drop,
}

/// Where the sort fixes and drops are kept: beside the settings.
pub fn file() -> PathBuf {
    crate::state::home().join("delve/hunches")
}

/// Words in an old refusal's reason that say a source exists but wasn't
/// read (or only second-hand): could be true. They win over "no record".
pub const COULD_BE_WORDS: [&str; 7] = ["unread", "snippet", "wikipedia", "secondary", "to-read", "not read", "no primary"];

/// The words that make a reason "no record found", when none of
/// `COULD_BE_WORDS` is there.
pub const NO_RECORD_WORDS: &str = "no record";

/// The starts of the old free-text follow-ups that are refusals.
pub const OLD_STARTS: [&str; 2] = ["Refused link:", "Refused tie:"];

/// The keyword rule, on an old refusal's reason (case ignored): any of
/// `COULD_BE_WORDS` is could be true, else "no record" is no record found,
/// else ruled out.
pub fn keyword_sort(reason: &str) -> Sort {
    let reason = reason.to_lowercase();
    if COULD_BE_WORDS.iter().any(|w| reason.contains(w)) {
        Sort::CouldBe
    } else if reason.contains(NO_RECORD_WORDS) {
        Sort::NoRecord
    } else {
        Sort::RuledOut
    }
}

/// An old follow-up's reason, when it's a refusal (`Refused link:` or
/// `Refused tie:`); None for any other follow-up. The reason is the text
/// after the first `Rule:`, else the text after the first arrow (`->`,
/// `<->` or `→`), else all of it after the start.
pub fn old_refusal(text: &str) -> Option<String> {
    let rest = OLD_STARTS.iter().find_map(|start| text.strip_prefix(start))?;
    let reason = match rest.split_once("Rule:") {
        Some((_, after)) => after,
        None => ["<->", "->", "→"].iter().filter_map(|arrow| rest.find(arrow).map(|at| (at, arrow.len()))).min().map_or(rest, |(at, len)| &rest[at + len..]),
    };
    Some(reason.trim().to_string())
}

/// One line of the saved file: its key and what it says. None for a blank
/// line, a line with no key, or a word it doesn't know.
fn saved_line(line: &str) -> Option<(&str, Saved)> {
    let mut words = line.split_whitespace();
    let key = words.next().filter(|k| k.contains(':'))?;
    let saved = match (words.next()?, words.next(), words.next()) {
        ("drop", None, _) => Saved::Drop,
        ("sort", Some(word), None) => Saved::Sort(Sort::parse(word)?),
        _ => return None,
    };
    Some((key, saved))
}

/// The saved file's fixes and drops, by key; a later line for a key wins.
/// Missing: none. Lines that don't read (a stray byte, an odd word) are
/// skipped; the rest still count.
pub fn saved(path: &Path) -> HashMap<String, Saved> {
    let bytes = fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    text.lines().filter_map(saved_line).map(|(key, saved)| (key.to_string(), saved)).collect()
}

/// The saved file's `text` with `key`'s lines taken out and `line` (if
/// any) added at the end. Every other non-blank line stays as it was.
pub fn edited(text: &str, key: &str, line: Option<String>) -> String {
    let mut lines: Vec<String> = text.lines().filter(|l| !l.trim().is_empty() && l.split_whitespace().next() != Some(key)).map(str::to_string).collect();
    lines.extend(line);
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// The saved file at `path` before (None: no file) and after `key`'s line
/// is set to `line` (None: taken out), as the window's change writes it.
/// Only a missing file counts as empty: one that can't be read as text
/// refuses, so a save never wipes the other keys.
pub fn change(path: &Path, key: &str, line: Option<String>) -> Result<(Option<String>, String), String> {
    let before = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read the hunches file {} ({e}); fix or move it, then try again", path.display())),
    };
    let after = edited(before.as_deref().unwrap_or_default(), key, line);
    Ok((before, after))
}

/// A sort fix's line for `key`.
pub fn fix_line(key: &str, sort: Sort) -> String {
    format!("{key} sort {}", sort.word())
}

/// A drop's line for `key`.
pub fn drop_line(key: &str) -> String {
    format!("{key} drop")
}

/// Rewrites the saved file with `key`'s line set to `line` (`change`).
/// It writes a fresh file beside it and renames it over, so a crash can't
/// leave half a file.
fn rewrite(path: &Path, key: &str, line: Option<String>) -> Result<(), String> {
    let (_, text) = change(path, key, line)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("can't save the hunches file: {e}"))?;
    }
    let fresh = path.with_extension("new");
    fs::write(&fresh, text).map_err(|e| format!("can't save the hunches file: {e}"))?;
    fs::rename(&fresh, path).map_err(|e| format!("can't save the hunches file: {e}"))
}

/// Saves a sort fix for `key`, in place of any line it had.
pub fn save_fix(path: &Path, key: &str, sort: Sort) -> Result<(), String> {
    rewrite(path, key, Some(fix_line(key, sort)))
}

/// Saves a drop for `key`, in place of any line it had (a sort fix too).
pub fn save_drop(path: &Path, key: &str) -> Result<(), String> {
    rewrite(path, key, Some(drop_line(key)))
}

/// Removes `key`'s line (an undo of a drop, or of a fix).
pub fn forget(path: &Path, key: &str) -> Result<(), String> {
    rewrite(path, key, None)
}

/// A run folder's start (seconds since 1970): `request.json`'s `started`,
/// else the number its name starts with, else 0.
fn run_date(request: &Value, name: &str) -> u64 {
    request.get("started").and_then(Value::as_u64).unwrap_or_else(|| name.split('-').next().and_then(|n| n.parse().ok()).unwrap_or(0))
}

/// Every refusal in one run folder, before fixes and drops.
fn run_refusals(dir: &Path, name: &str) -> Vec<Refusal> {
    let Ok(text) = fs::read_to_string(dir.join(report::FILE)) else { return Vec::new() };
    let request = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
    let focus = request.get("focus").and_then(Value::as_str).filter(|f| !f.is_empty()).map(str::to_string);
    let date = run_date(&request, name);
    let mut out = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let Some(line) = serde_json::from_str::<Value>(raw).ok().as_ref().and_then(Line::from_json) else { continue };
        let (text, reason, sort, sorted_by, id, settles) = match line {
            Line::Refused { text, sort, id, settles } => (text, None, sort, SortedBy::Run, id, settles),
            Line::FollowUp { text, id } => match old_refusal(&text) {
                Some(reason) => (text, Some(reason.clone()), keyword_sort(&reason), SortedBy::Keyword, id, None),
                None => continue,
            },
            _ => continue,
        };
        let page_is_runs = id.is_none() && focus.is_some();
        let line = index + 1;
        out.push(Refusal { key: format!("{name}:{line}"), run: name.to_string(), line, text, reason, sort, sorted_by, page: id.or_else(|| focus.clone()), page_is_runs, settles, date });
    }
    out
}

/// The hunch pages, by title (then id).
fn hunch_pages(graph: &Graph) -> Vec<HunchPage> {
    let mut pages: Vec<HunchPage> = graph
        .thoughts
        .values()
        .filter(|t| t.what == What::Hunch)
        .map(|t| {
            let settles = Some(t.settles.trim().to_string()).filter(|s| !s.is_empty());
            let state = if settles.is_some() { State::NotHunted } else { State::NoSettles };
            HunchPage { id: t.id.clone(), title: t.title.clone(), settles, state }
        })
        .collect();
    pages.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    pages
}

/// Where a sort comes in the list: could be true first.
fn rank(sort: Sort) -> usize {
    Sort::ALL.iter().position(|s| *s == sort).unwrap_or(Sort::ALL.len())
}

/// Reads it all: the hunch pages from `graph`, the refusals from every run
/// under `runs`, the fixes and drops from `saved_file`. Refusals go by
/// sort, then newest run first (by date, then the run's name, last first),
/// then by line.
pub fn read(graph: &Graph, runs: &Path, saved_file: &Path) -> Hunches {
    let saved = saved(saved_file);
    let mut refusals = Vec::new();
    for entry in fs::read_dir(runs).into_iter().flatten().filter_map(Result::ok) {
        let dir = entry.path();
        let Some(name) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if dir.is_dir() {
            refusals.extend(run_refusals(&dir, &name));
        }
    }
    refusals.retain_mut(|r| match saved.get(&r.key) {
        Some(Saved::Drop) => false,
        Some(Saved::Sort(sort)) => {
            (r.sort, r.sorted_by) = (*sort, SortedBy::You);
            true
        }
        None => true,
    });
    refusals.sort_by(|a, b| rank(a.sort).cmp(&rank(b.sort)).then(b.date.cmp(&a.date)).then_with(|| b.run.cmp(&a.run)).then(a.line.cmp(&b.line)));
    Hunches { pages: hunch_pages(graph), refusals }
}

/// The list as one JSON object: `pages`, `refusals` (in order) and
/// `counts` (by page and by sort word).
pub fn json(h: &Hunches) -> Value {
    let pages: Vec<Value> = h.pages.iter().map(|p| json!({ "id": p.id, "title": p.title, "settles": p.settles, "state": p.state.word() })).collect();
    let refusals: Vec<Value> = h
        .refusals
        .iter()
        .map(|r| {
            json!({
                "key": r.key, "run": r.run, "line": r.line, "text": r.text, "reason": r.reason,
                "sort": r.sort.word(), "sorted_by": r.sorted_by.word(), "page": r.page,
                "page_is_runs": r.page_is_runs, "settles": r.settles, "date": r.date,
            })
        })
        .collect();
    let mut counts = json!({ "pages": h.pages.len() });
    for sort in Sort::ALL {
        counts[sort.word()] = json!(h.count(sort));
    }
    json!({ "pages": pages, "refusals": refusals, "counts": counts })
}

/// The list as `delve hunches` prints it: a heading per section with its
/// count, then one line per row.
pub fn lines(h: &Hunches) -> Vec<String> {
    let mut out = vec![format!("HUNCH PAGES ({})", h.pages.len())];
    out.extend(h.pages.iter().map(|p| format!("{}  {}  [{}]", p.state.word(), p.title, p.id)));
    for sort in Sort::ALL {
        out.push(format!("{} ({})", sort.said().to_uppercase(), h.count(sort)));
        out.extend(h.of(sort).map(|r| {
            let page = match (&r.page, r.page_is_runs) {
                (Some(page), true) => format!("[{page}, the run's]"),
                (Some(page), false) => format!("[{page}]"),
                (None, _) => "[no page]".to_string(),
            };
            format!("{}  {}  {page}  {}  sorted by {}", r.sort.said(), r.text, r.key, r.sorted_by.word())
        }));
    }
    out
}

#[doc(hidden)]
pub mod fixture;
#[cfg(test)]
mod tests;
