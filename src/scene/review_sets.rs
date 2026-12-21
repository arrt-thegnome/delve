//! The review list's two orders (Polish 9.5a, Dec 8 2026): RISK, today's
//! groups (FALSE, WEAK READ, DISPUTED, THE REST, MERGES), and RUN (G),
//! one set per run, newest first, with runs older than `OLDER` folded
//! under one OLDER RUNS heading and the rows no run claims last. Pure:
//! rows and records in, lines out; `review_list.rs` keeps the state and
//! declares this module (so `scene.rs` stays at its line cap).

use std::collections::HashMap;

use crate::agents::Record;
use crate::review::{Group, ReviewRow};

/// A run started longer ago than this (14 days) folds under OLDER RUNS
/// (the user, Dec 8 2026: a fixed number, not a setting).
pub(in crate::scene) const OLDER: u64 = 14 * 86_400;

/// A heading in the list, in the slot above its first row.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::scene) enum Heading {
    /// RISK: one of today's groups and its count.
    Group(Group, usize),
    /// RUN: a run's question and its count.
    Run(String, usize),
    /// RUN: the older runs, their rows counted, open or folded.
    Older(usize),
    /// RUN: the rows no run claims, counted.
    NoRun(usize),
}

impl Heading {
    /// Its words, as drawn: "DISPUTED · 20", "Why does it matter? · 3".
    pub(in crate::scene) fn words(&self) -> String {
        let (name, count) = self.parts();
        format!("{name}{count}")
    }

    /// Its name and its count (" · 3"): a long name is cut, never the count.
    pub(in crate::scene) fn parts(&self) -> (String, String) {
        match self {
            Heading::Group(group, n) => (group.heading().to_string(), format!(" · {n}")),
            Heading::Run(question, n) => (question.clone(), format!(" · {n}")),
            Heading::Older(n) => ("OLDER RUNS".into(), format!(" · {n}")),
            Heading::NoRun(n) => ("NOT FROM A RUN".into(), format!(" · {n}")),
        }
    }
}

/// One line of the list: a heading, or row `i` of the rows it was made with.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::scene) enum Line {
    Head(Heading),
    Row(usize),
}

/// RISK: a group's heading above its first row, as the list has drawn
/// since Dec 1 2026.
pub(in crate::scene) fn by_risk(rows: &[ReviewRow]) -> Vec<Line> {
    let counts = crate::review::group_counts(rows);
    let mut lines = Vec::with_capacity(rows.len() + 6);
    for (i, r) in rows.iter().enumerate() {
        if i == 0 || rows[i - 1].group != r.group {
            let n = counts.iter().find(|(g, _)| *g == r.group).map_or(0, |(_, n)| *n);
            lines.push(Line::Head(Heading::Group(r.group, n)));
        }
        lines.push(Line::Row(i));
    }
    lines
}

/// The first `merge:` line of a page's text, if any.
fn merge_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| l.starts_with("merge:"))
}

/// Which run set each label, made each page, or wrote each merge mark:
/// the newest's index into the records (newest first). Built once when the
/// records are read, never per frame (review round 1, Dec 8 2026: walking
/// every run's files several times a frame, 116 runs on the real library).
#[derive(Default)]
pub(in crate::scene) struct RunIndex {
    labels: HashMap<(String, Option<String>), usize>,
    pages: HashMap<String, usize>,
    merges: HashMap<String, usize>,
}

impl RunIndex {
    pub(in crate::scene) fn of(records: &[Record]) -> RunIndex {
        let mut index = RunIndex::default();
        for (at, record) in records.iter().enumerate() {
            for l in &record.labels {
                index.labels.entry((l.page.clone(), l.other.clone())).or_insert(at);
            }
            for p in &record.pages {
                index.pages.entry(p.clone()).or_insert(at);
            }
            for f in record.files.iter().filter(|f| merge_line(&f.after).is_some() && merge_line(&f.after) != f.before.as_deref().and_then(merge_line)) {
                index.merges.entry(f.id.clone()).or_insert(at);
            }
        }
        index
    }

    fn label(&self, page: &str, other: Option<&str>) -> Option<usize> {
        self.labels.get(&(page.to_string(), other.map(str::to_string))).copied()
    }
}

/// Which run each row belongs to (an index into the records, newest
/// first): the newest whose record set its label (`Record.labels`), made
/// its page (`Record.pages`), or wrote its merge mark. None: no run claims it.
pub(in crate::scene) fn runs_of(rows: &[ReviewRow], index: &RunIndex) -> Vec<Option<usize>> {
    rows.iter()
        .map(|r| {
            if r.merge {
                index.merges.get(&r.page).copied()
            } else if r.keep {
                index.pages.get(&r.page).copied()
            } else {
                // A link's label is written in one end; the row may name either.
                let other = r.other.as_deref();
                // Either end's file: the newer run (the lower index) wins.
                [index.label(&r.page, other), other.and_then(|o| index.label(o, Some(&r.page)))].into_iter().flatten().min()
            }
        })
        .collect()
}

/// A run's question, on one line: an Ask's question, else what was asked.
pub(in crate::scene) fn question(record: &Record) -> String {
    let words = match &record.mode {
        crate::agents::RunMode::Ask { question } if !question.trim().is_empty() => question.clone(),
        crate::agents::RunMode::Free | crate::agents::RunMode::Expand | crate::agents::RunMode::Ask { .. } | crate::agents::RunMode::Garden | crate::agents::RunMode::Hunt => record.request.clone(),
    };
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() { format!("Run {}", record.run) } else { words }
}

/// `shot --review-group run`: seven made-up runs (two hours to 60 days
/// old, the newest asking a 300-character question) over `rows`, which
/// they claim in turn, every eighth row left to no run. Like `--card`'s
/// record, nothing is read or written.
pub(in crate::scene) fn made_up_runs(rows: &[ReviewRow], focus: &str, focus_title: &str, now: u64) -> Vec<Record> {
    use crate::agents::{FileNow, RunFile, RunLabel, RunMode};
    let long: String = "Which of these claims about the early councils hold up against the primary sources, which rest on one secondary reading, and where do the accounts of who argued what, and when, disagree enough that the map should say so plainly instead of picking one story and moving straight on to the next one in the list".chars().take(300).collect();
    let asked: [(String, u64); 7] = [
        (long, 2 * 3600),
        ("Did the early church read this as one God?".into(), 86_400),
        (format!("Expand \"{focus_title}\""), 3 * 86_400),
        ("Who first argued this, and where?".into(), 13 * 86_400),
        ("Find the primary sources for the council".into(), 15 * 86_400),
        (format!("Expand \"{focus_title}\" again"), 30 * 86_400),
        ("What did the critics say at the time?".into(), 60 * 86_400),
    ];
    let mut runs: Vec<Record> = asked
        .iter()
        .enumerate()
        .map(|(k, (question, age))| Record {
            run: format!("shot-run-{k}"),
            mode: RunMode::Ask { question: question.clone() },
            model: None,
            request: question.clone(),
            focus: focus.to_string(),
            focus_title: focus_title.to_string(),
            started: now.saturating_sub(*age),
            ended: Some(now.saturating_sub(age.saturating_sub(600))),
            running: false,
            pages: Vec::new(),
            changed: Vec::new(),
            labels: Vec::new(),
            links: Vec::new(),
            files: Vec::new(),
        })
        .collect();
    let n = runs.len();
    for (i, row) in rows.iter().enumerate().filter(|(i, _)| i % 8 != 7) {
        let run = &mut runs[i % n];
        if row.keep {
            run.pages.push(row.page.clone());
        } else if row.merge {
            let after = format!("merge: agent: {}\n", row.other.clone().unwrap_or_default());
            run.files.push(RunFile { id: row.page.clone(), path: Default::default(), before: None, after, now: FileNow::Stands, only_kept: false });
        } else {
            run.labels.push(RunLabel { page: row.page.clone(), other: row.other.clone(), label: row.label, waiting: true });
        }
    }
    runs
}

/// Is `record` older than `OLDER` at `now` (seconds since 1970)?
pub(in crate::scene) fn is_older(record: &Record, now: u64) -> bool {
    now.saturating_sub(record.started) > OLDER
}

/// RUN: the rows in RUN order (the folded ones left out), each one's run
/// (an index into `records`), and the lines to draw. Runs newest first,
/// rows inside a run in the order given (today's risk order); runs older
/// than `OLDER` under one OLDER RUNS heading, their rows only when
/// `older_open`; the rows no run claims last.
pub(in crate::scene) fn by_run(rows: &[ReviewRow], records: &[Record], index: &RunIndex, now: u64, older_open: bool) -> (Vec<ReviewRow>, Vec<Option<usize>>, Vec<Line>) {
    let runs = runs_of(rows, index);
    let (mut out, mut sets, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    let set = |at: Option<usize>, out: &mut Vec<ReviewRow>, sets: &mut Vec<Option<usize>>, lines: &mut Vec<Line>| {
        for (row, _) in rows.iter().zip(&runs).filter(|(_, r)| **r == at) {
            lines.push(Line::Row(out.len()));
            out.push(row.clone());
            sets.push(at);
        }
    };
    let count = |at: Option<usize>| runs.iter().filter(|r| **r == at).count();
    let (newer, older): (Vec<usize>, Vec<usize>) = (0..records.len()).filter(|at| count(Some(*at)) > 0).partition(|at| !is_older(&records[*at], now));
    for at in newer {
        lines.push(Line::Head(Heading::Run(question(&records[at]), count(Some(at)))));
        set(Some(at), &mut out, &mut sets, &mut lines);
    }
    if !older.is_empty() {
        lines.push(Line::Head(Heading::Older(older.iter().map(|at| count(Some(*at))).sum())));
        if older_open {
            for at in older {
                lines.push(Line::Head(Heading::Run(question(&records[at]), count(Some(at)))));
                set(Some(at), &mut out, &mut sets, &mut lines);
            }
        }
    }
    if count(None) > 0 {
        lines.push(Line::Head(Heading::NoRun(count(None))));
        set(None, &mut out, &mut sets, &mut lines);
    }
    (out, sets, lines)
}
