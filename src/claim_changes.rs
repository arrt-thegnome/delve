//! Claim changes in a finished run (`delve runs RUN --debrief
//! --claim-changes`): for each claim the run edited, its first saved copy
//! (`before/`) beside its last (`after/`), with the changed words quoted
//! from both. Reads only that run's copies of pages its `written.log`
//! names, through the counterevidence report's guarded snapshot. An edit
//! is shown, never judged: no verdict on which copy is right.

mod diff;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::counterevidence::snapshot::{load_before, load_snapshot, validate_finished_run, Before, FileStatus, Snapshot};
use crate::counterevidence::{sanitize_inline, sanitize_text};
use crate::graph::{self, Thought, What};
use diff::Hunk;

/// Shared words shown on each side of a change.
const CONTEXT_WORDS: usize = 12;
/// Characters of context kept on each side.
const CONTEXT_CHARS: usize = 160;
/// Characters of one quoted copy kept (its start and its end).
const QUOTE_HEAD: usize = 160;
const QUOTE_TAIL: usize = 140;
/// Changes shown per page, and sources per copy.
const MAX_CHANGES: usize = 20;
const MAX_SOURCES: usize = 20;

/// What one page the run wrote came to.
enum Outcome {
    Changed { before: Box<Thought>, after: Box<Thought> },
    Unchanged,
    Spacing,
    Filtered,
    New,
    Gap,
    Other,
    Unavailable(String),
}

/// Builds the plain-text claim changes report for one finished run.
pub fn report_for_run(agents_root: &Path, library: &Path, run: &str) -> Result<String, String> {
    let snap = load_snapshot(validate_finished_run(agents_root, library, run)?);
    let (before_dir, firsts) = load_before(&snap.run.dir, &snap.recorded_ids);
    let copies: Vec<(String, String)> = firsts.iter().filter_map(|(id, b)| match b {
        Before::Copy(text) => Some((id.clone(), text.clone())),
        _ => None,
    }).collect();
    let before_graph = graph::load_pages(&copies);
    let outcomes = firsts.into_iter().map(|(id, first)| {
        let outcome = outcome(&snap, &before_graph, &id, first);
        (id, outcome)
    }).collect();
    Ok(format_report(&snap, &before_dir, &outcomes))
}

fn outcome(snap: &Snapshot, before_graph: &graph::Graph, id: &str, first: Before) -> Outcome {
    let after_issue = if snap.missing_copies.iter().any(|m| m == id) {
        Some("after copy missing".to_string())
    } else if let Some((_, why)) = snap.skipped_copies.iter().find(|(k, _)| k == id) {
        Some(format!("after copy unsafe: {why}"))
    } else {
        snap.malformed_copies.iter().any(|(k, _)| k == id).then(|| "after copy malformed or unreadable".to_string())
    };
    let before_issue = match first {
        Before::Gap => return Outcome::Gap,
        Before::New => return Outcome::New,
        Before::Unavailable(why) => Some(why),
        Before::Copy(_) => (!before_graph.thoughts.contains_key(id)).then(|| "before copy malformed (could not parse page frontmatter)".to_string()),
    };
    let issues: Vec<String> = before_issue.into_iter().chain(after_issue).collect();
    if !issues.is_empty() {
        return Outcome::Unavailable(issues.join("; "));
    }
    let (Some(before), Some(after)) = (before_graph.get(id), snap.graph.get(id)) else {
        return Outcome::Unavailable("no readable copy".into());
    };
    if before.what != What::Claim || after.what != What::Claim {
        return Outcome::Other;
    }
    if before.body == after.body {
        return Outcome::Unchanged;
    }
    if before.body.split_whitespace().eq(after.body.split_whitespace()) {
        return Outcome::Spacing;
    }
    if clean(&before.body).split_whitespace().eq(clean(&after.body).split_whitespace()) {
        return Outcome::Filtered;
    }
    Outcome::Changed { before: Box::new(before.clone()), after: Box::new(after.clone()) }
}

fn clean(body: &str) -> String { sanitize_text(body, false) }

fn words(text: &str) -> Vec<&str> { text.split_whitespace().collect() }

fn ids_line(out: &mut String, what: &str, ids: &[&str]) {
    if !ids.is_empty() {
        let _ = writeln!(out, "  {what}: {}", ids.iter().map(|id| sanitize_inline(id)).collect::<Vec<_>>().join(", "));
    }
}

fn gap_line(out: &mut String, what: &str, status: &FileStatus, missing: &str) {
    match status {
        FileStatus::Ok => {}
        FileStatus::Missing => { let _ = writeln!(out, "  Gap: {what} is missing; {missing}"); }
        FileStatus::Unsafe(why) | FileStatus::Unreadable(why) => { let _ = writeln!(out, "  Gap: {what} is unusable ({}); no comparisons possible.", sanitize_inline(why)); }
    }
}

fn format_report(snap: &Snapshot, before_dir: &FileStatus, outcomes: &BTreeMap<String, Outcome>) -> String {
    let mut out = String::new();
    let pick = |want: fn(&Outcome) -> bool| outcomes.iter().filter(|(_, o)| want(o)).map(|(id, _)| id.as_str()).collect::<Vec<_>>();
    let changed = pick(|o| matches!(o, Outcome::Changed { .. }));
    let _ = writeln!(out, "Claim changes for finished run {} ({}, {}): {}", sanitize_inline(&snap.run.id), snap.run.mode.name().to_lowercase(), snap.run.status, sanitize_inline(&snap.run.request));
    let _ = writeln!(out, "Scope: pages named in this run's written.log, each one's first saved copy (before/) beside its last (after/), claims at both ends only. Live library pages, other runs and original sources were not consulted. Quotes join words with single spaces.");
    let unavailable: Vec<(&str, &str)> = outcomes.iter().filter_map(|(id, o)| match o { Outcome::Unavailable(why) => Some((id.as_str(), why.as_str())), _ => None }).collect();
    let spacing = pick(|o| matches!(o, Outcome::Spacing));
    let filtered = pick(|o| matches!(o, Outcome::Filtered));
    let _ = writeln!(out, "Coverage: {} recorded in written.log; {} changed claim page(s); {} unchanged claim bodies; {} spacing-only; {} hidden by terminal cleaning; {} new; {} marked concurrent edit; {} unavailable; {} not a claim at both ends.",
        snap.recorded_ids.len(), changed.len(), pick(|o| matches!(o, Outcome::Unchanged)).len(), spacing.len(), filtered.len(), pick(|o| matches!(o, Outcome::New)).len(),
        pick(|o| matches!(o, Outcome::Gap)).len(), unavailable.len(), pick(|o| matches!(o, Outcome::Other)).len());
    gap_line(&mut out, "written.log", &snap.written_log, "no recorded pages to compare.");
    gap_line(&mut out, "after/ folder", &snap.after_dir, "no last copies to compare.");
    gap_line(&mut out, "before/ folder", before_dir, "no first copies to compare.");
    if !snap.malformed_log_entries.is_empty() { let _ = writeln!(out, "  Skipped malformed written.log entries: {}", snap.malformed_log_entries.len()); }
    ids_line(&mut out, "Unchanged claim bodies (title, date, label or source edits only, or none)", &pick(|o| matches!(o, Outcome::Unchanged)));
    ids_line(&mut out, "Spacing-only body changes (no word changed)", &spacing);
    ids_line(&mut out, "Body changes hidden by terminal cleaning (no visible word difference)", &filtered);
    ids_line(&mut out, "New pages (before/NAME.new; nothing to compare)", &pick(|o| matches!(o, Outcome::New)));
    ids_line(&mut out, "Concurrent edit marked (before/NAME.gap; other edits may intervene, not compared)", &pick(|o| matches!(o, Outcome::Gap)));
    ids_line(&mut out, "Not a claim at both ends (not compared)", &pick(|o| matches!(o, Outcome::Other)));
    for (id, why) in &unavailable { let _ = writeln!(out, "  Unavailable [{}]: {} (not compared)", sanitize_inline(id), sanitize_inline(why)); }
    if changed.is_empty() {
        let _ = writeln!(out, "\nNo changed claim passages in this run's saved copies. That does not show no claim changed: see what coverage left out above.");
    }
    for (id, o) in outcomes {
        if let Outcome::Changed { before, after } = o { write_page(&mut out, id, before, after); }
    }
    let _ = writeln!(out, "\nLimits: Passages are this run's saved copies, not original sources: a before copy is the page as it was when the run first wrote it, an after copy as the run last wrote it.");
    let _ = writeln!(out, "An edit alone is not a conflict: this report does not say which version is right, whether the two disagree, or who made each edit.");
    out
}

fn pair_line(out: &mut String, what: &str, old: &str, new: &str) {
    let show = |s: &str| if s.trim().is_empty() { "(not recorded)".to_string() } else { sanitize_inline(s) };
    let _ = writeln!(out, "  {what} before: {} | {what} after: {}", show(old), show(new));
}

fn sources(out: &mut String, side: &str, list: &[String]) {
    if list.is_empty() {
        let _ = writeln!(out, "  Sources {side}: none recorded");
        return;
    }
    let _ = writeln!(out, "  Sources {side} ({}):", list.len());
    for (n, src) in list.iter().enumerate().take(MAX_SOURCES) { let _ = writeln!(out, "    {}. {}", n + 1, sanitize_inline(src)); }
    if list.len() > MAX_SOURCES { let _ = writeln!(out, "    [... {} more sources omitted]", list.len() - MAX_SOURCES); }
}

fn write_page(out: &mut String, id: &str, before: &Thought, after: &Thought) {
    let _ = writeln!(out, "\nClaim [{}]", sanitize_inline(id));
    if before.title == after.title {
        let _ = writeln!(out, "  Title (both copies): {}", sanitize_inline(&before.title));
    } else {
        let _ = writeln!(out, "  Title before: {}\n  Title after: {}", sanitize_inline(&before.title), sanitize_inline(&after.title));
    }
    pair_line(out, "When", &before.dates, &after.dates);
    pair_line(out, "Where", &before.place, &after.place);
    sources(out, "before", &before.sources);
    sources(out, "after", &after.sources);
    let (old_text, new_text) = (clean(&before.body), clean(&after.body));
    let (old, new) = (words(&old_text), words(&new_text));
    let (hunks, itemized) = diff::diff(&old, &new);
    for (n, hunk) in hunks.iter().enumerate().take(MAX_CHANGES) {
        let prev_end = n.checked_sub(1).map_or(0, |p| hunks[p].old.end);
        let next_start = hunks.get(n + 1).map_or(old.len(), |h| h.old.start);
        write_change(out, (n + 1, hunks.len()), hunk, (&old, &new), (prev_end, next_start), itemized);
    }
    if hunks.len() > MAX_CHANGES {
        let count = hunks.len() - MAX_CHANGES;
        let _ = writeln!(out, "  [... {count} more change{} on this page omitted]", if count == 1 { "" } else { "s" });
    }
}

/// The words of `range`, joined, cut to `head` and `tail` characters with
/// the cut marked.
fn quote(words: &[&str], range: std::ops::Range<usize>, head: usize, tail: usize) -> String {
    let text = words[range].join(" ");
    let count = text.chars().count();
    if count <= head + tail { return text; }
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    let mut cut = String::new();
    if head > 0 { cut.push_str(&start); cut.push(' '); }
    let _ = write!(cut, "[... omitted {} chars ...]", count - head - tail);
    if tail > 0 { cut.push(' '); cut.push_str(&end); }
    cut
}

fn span(range: &std::ops::Range<usize>, len: usize) -> String {
    match (range.start, range.len()) {
        (0, 0) => format!("nothing, at the start of {len} words"),
        (at, 0) => format!("nothing, after word {at} of {len}"),
        (at, 1) => format!("word {} of {len}", at + 1),
        (at, _) => format!("words {}-{} of {len}", at + 1, range.end),
    }
}

fn write_change(out: &mut String, (n, total): (usize, usize), hunk: &Hunk, (old, new): (&[&str], &[&str]), (prev_end, next_start): (usize, usize), itemized: bool) {
    let kind = match (hunk.old.is_empty(), hunk.new.is_empty()) { (true, _) => "inserted", (_, true) => "removed", _ => "replaced" };
    let _ = writeln!(out, "  Change {n} of {total} ({kind}): before {}, after {}", span(&hunk.old, old.len()), span(&hunk.new, new.len()));
    if !itemized {
        let _ = writeln!(out, "    (more than {} word edits: the differences inside this span are not itemized)", diff::MAX_EDITS);
    }
    // Context is shared text: between the neighbouring changes, the same in both copies.
    let from = hunk.old.start.saturating_sub(CONTEXT_WORDS).max(prev_end);
    let to = (hunk.old.end + CONTEXT_WORDS).min(next_start);
    let mut lead = quote(old, from..hunk.old.start, 0, CONTEXT_CHARS);
    if n == 1 && from > 0 { lead = format!("[... {from} earlier word{} omitted] {lead}", if from == 1 { "" } else { "s" }); }
    let _ = writeln!(out, "    context: {}", if lead.is_empty() { "(start of the text)".into() } else { lead });
    let say = |side: &str, words: &[&str], range: &std::ops::Range<usize>, none: &str| {
        if range.is_empty() { format!("    {side}: ({none})") } else { format!("    {side}: \"{}\"", quote(words, range.clone(), QUOTE_HEAD, QUOTE_TAIL)) }
    };
    let _ = writeln!(out, "{}", say("before", old, &hunk.old, "nothing; inserted"));
    let _ = writeln!(out, "{}", say("after", new, &hunk.new, "nothing; removed"));
    let mut trail = quote(old, hunk.old.end..to, CONTEXT_CHARS, 0);
    // The next visible change quotes up to twelve words of this same gap.
    // After the last displayed change there is no further leading context.
    let next_lead = if n < total.min(MAX_CHANGES) { CONTEXT_WORDS } else { 0 };
    let omitted = next_start.saturating_sub(to + next_lead);
    if omitted > 0 {
        trail = format!("{trail} [... {omitted} later word{} omitted]", if omitted == 1 { "" } else { "s" });
    }
    let _ = writeln!(out, "    context: {}", if trail.is_empty() { "(end of the text)".into() } else { trail });
}

#[cfg(test)]
mod tests;
