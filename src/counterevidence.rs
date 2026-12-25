//! Offline opposing-passage report for a finished run
//! (`delve runs RUN --debrief --counterevidence`).
//! Inspects only that run's saved regular copies under `after/` bounded by
//! `written.log` and recorded read levels in `report.jsonl`.

pub(crate) mod snapshot;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::debrief;
use crate::graph::{Graph, Label, LinkKind, Stance, Thought, What};
use crate::reads::How;
use crate::sides::Sides;
use snapshot::{load_snapshot, validate_finished_run, FileStatus, ReportStatus, Snapshot};

const EXCERPT_MAX_CHARS: usize = 600;
const EXCERPT_MAX_LINES: usize = 8;
const INLINE_MAX_CHARS: usize = 400;

struct OpposingEntry { id: String, cruxes: Vec<(usize, String, String)> }

/// Builds the plain-text counterevidence report for one finished run.
pub fn report_for_run(agents_root: &Path, library: &Path, run: &str) -> Result<String, String> {
    let validated = validate_finished_run(agents_root, library, run)?;
    Ok(format_report(&load_snapshot(validated)))
}

fn is_unsafe_format_char(c: char) -> bool {
    matches!(c, '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{FEFF}')
}

/// Strips ANSI CSI/OSC/ESC sequences, C1 CSI, control characters and bidi controls.
pub(crate) fn sanitize_text(input: &str, keep_newlines: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek().copied() {
                Some('[') => { chars.next(); for ch in chars.by_ref() { if ('@'..='~').contains(&ch) { break; } } }
                Some(']') => { chars.next(); while let Some(ch) = chars.next() { if ch == '\x07' || (ch == '\x1b' && chars.next_if_eq(&'\\').is_some()) { break; } } }
                Some(_) => { chars.next(); }
                None => {}
            }
        } else if c == '\u{009b}' {
            for ch in chars.by_ref() { if ('@'..='~').contains(&ch) { break; } }
        } else if c == '\n' && keep_newlines {
            out.push('\n');
        } else if c == '\t' || c == '\n' {
            out.push(' ');
        } else if !c.is_control() && !is_unsafe_format_char(c) {
            out.push(c);
        }
    }
    out
}

pub(crate) fn sanitize_inline(input: &str) -> String {
    let clean = sanitize_text(input, false).split_whitespace().collect::<Vec<_>>().join(" ");
    let count = clean.chars().count();
    if count <= INLINE_MAX_CHARS { return clean; }
    let kept: String = clean.chars().take(INLINE_MAX_CHARS).collect();
    format!("{kept} [... omitted {} chars]", count - INLINE_MAX_CHARS)
}

/// Formats a saved note body as deterministic, quoted, char-safe lines.
pub(crate) fn format_excerpt(body: &str) -> Vec<String> {
    let (mut raw_lines, mut prev_blank) = (Vec::new(), false);
    for line in sanitize_text(body, true).lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            if !raw_lines.is_empty() && !prev_blank { raw_lines.push(String::new()); prev_blank = true; }
        } else {
            raw_lines.push(trimmed.to_string());
            prev_blank = false;
        }
    }
    while raw_lines.last().is_some_and(String::is_empty) { raw_lines.pop(); }
    if raw_lines.is_empty() { return vec!["      (no saved note text)".into()]; }

    let total_chars: usize = raw_lines.iter().map(|l| l.chars().count()).sum();
    let (mut kept_lines, mut kept_chars, mut truncated) = (Vec::new(), 0usize, false);
    for (idx, line) in raw_lines.iter().enumerate() {
        if idx >= EXCERPT_MAX_LINES { truncated = true; break; }
        let line_chars = line.chars().count();
        if kept_chars + line_chars <= EXCERPT_MAX_CHARS {
            kept_lines.push(line.clone());
            kept_chars += line_chars;
            continue;
        }
        let room = EXCERPT_MAX_CHARS.saturating_sub(kept_chars);
        if room > 0 {
            let prefix: String = line.chars().take(room).collect();
            let cut = prefix.rfind(char::is_whitespace).filter(|&at| prefix[..at].chars().count() >= room.saturating_sub(80)).map_or(prefix.as_str(), |at| prefix[..at].trim_end());
            let piece = if cut.is_empty() { prefix.as_str() } else { cut };
            kept_chars += piece.chars().count();
            kept_lines.push(piece.to_string());
        }
        truncated = true;
        break;
    }
    let mut out: Vec<String> = kept_lines.into_iter().map(|l| format!("      | {l}")).collect();
    if truncated {
        out.push(format!("      [... omitted {} chars ({} more lines) from saved note ...]", total_chars.saturating_sub(kept_chars), raw_lines.len().saturating_sub(out.len())));
    }
    out
}

fn saved_questions(graph: &Graph) -> Vec<&Thought> {
    let crux_targets: BTreeSet<&str> = graph.links.iter()
        .filter(|l| l.kind == LinkKind::Child && l.crux && graph.thoughts.contains_key(&l.from) && graph.thoughts.contains_key(&l.to))
        .map(|l| l.to.as_str()).collect();
    graph.thoughts.values()
        .filter(|t| t.what == What::Question && (!crux_targets.contains(t.id.as_str()) || graph.neighbours(&t.id).children.iter().any(|n| n.crux || n.stance != Stance::None)))
        .collect()
}

fn label_summary(label: Label, by_agent: bool) -> String {
    match (label, by_agent) {
        (Label::None, _) => "none".into(),
        (l, true) => format!("agent: {} (proposed)", l.word()),
        (l, false) => l.word().into(),
    }
}

fn read_level_tag(how: Option<How>) -> &'static str {
    match how {
        Some(How::Full) => "full",
        Some(How::Excerpts) => "excerpts",
        Some(How::Abstract) => "abstract — thin read: abstract only",
        Some(How::Summary) => "summary — thin read: summary only",
        Some(How::Refused) => "refused — access gap: source refused/blocked",
        Some(How::Wanted) => "wanted — access gap: source not read yet",
        None => "unknown — uncertainty: read level not recorded",
    }
}

fn read_counts_line(levels: &[Option<How>]) -> String {
    How::COUNTED.iter().filter_map(|level| {
        let n = levels.iter().filter(|h| *h == level).count();
        (n > 0).then(|| format!("{n} {}", level.map_or("unknown", How::word)))
    }).collect::<Vec<_>>().join(", ")
}

fn write_scope(out: &mut String, snap: &Snapshot, question_count: usize) {
    let _ = writeln!(out, "Counterevidence check for finished run {} ({}, {}): {}", sanitize_inline(&snap.run.id), snap.run.mode.name().to_lowercase(), snap.run.status, sanitize_inline(&snap.run.request));
    let _ = writeln!(out, "Scope: saved regular copies in this run's after/ folder bounded by written.log (plus recorded reads in report.jsonl). Live library pages, other runs, original sources and current search results were not consulted.");
    let _ = writeln!(out, "Coverage: {} recorded in written.log, {} loaded from after/, {} saved question(s) checked.", snap.recorded_ids.len(), snap.loaded_ids.len(), question_count);
    match &snap.written_log {
        FileStatus::Ok => {}
        FileStatus::Missing => { let _ = writeln!(out, "  Gap: written.log is missing; no recorded page copies could be loaded."); }
        FileStatus::Unsafe(why) | FileStatus::Unreadable(why) => { let _ = writeln!(out, "  Gap: written.log could not be read safely ({}); no copies loaded.", sanitize_inline(why)); }
    }
    match &snap.after_dir {
        FileStatus::Ok => {}
        FileStatus::Missing => { let _ = writeln!(out, "  Gap: after/ folder is missing; saved page copies are unavailable."); }
        FileStatus::Unsafe(why) | FileStatus::Unreadable(why) => { let _ = writeln!(out, "  Gap: after/ folder is unusable ({}); no copies loaded.", sanitize_inline(why)); }
    }
    match &snap.report_status {
        ReportStatus::Present { read_lines, skipped_lines } if *skipped_lines > 0 => { let _ = writeln!(out, "  Report reads (report.jsonl): {read_lines} recorded read line(s); {skipped_lines} malformed or unsupported line(s) skipped."); }
        ReportStatus::Present { read_lines, .. } => { let _ = writeln!(out, "  Report reads (report.jsonl): {read_lines} recorded read line(s)."); }
        ReportStatus::Missing => { let _ = writeln!(out, "  Report reads: report.jsonl absent; using source lines in saved copies only."); }
        ReportStatus::Unsafe(why) | ReportStatus::Unreadable(why) => { let _ = writeln!(out, "  Gap: report.jsonl could not be read safely ({}); using source lines only.", sanitize_inline(why)); }
    }
    if !snap.missing_copies.is_empty() { let _ = writeln!(out, "  Missing copies in after/: {}", snap.missing_copies.iter().map(|id| sanitize_inline(id)).collect::<Vec<_>>().join(", ")); }
    for (id, why) in &snap.skipped_copies { let _ = writeln!(out, "  Skipped copy [{}]: {}", sanitize_inline(id), sanitize_inline(why)); }
    for (id, why) in &snap.malformed_copies { let _ = writeln!(out, "  Malformed copy [{}]: {}", sanitize_inline(id), sanitize_inline(why)); }
    // Include checks made after all copies load (missing endpoints and
    // contradictory cruxes). Whole-page failures were already reported.
    let reported: BTreeSet<_> = snap.malformed_copies.iter().map(|(_, why)| why).collect();
    for problem in &snap.graph.problems {
        if !reported.contains(problem) {
            let _ = writeln!(out, "  Gap: counts may be incomplete. In these saved copies: {}", sanitize_inline(problem));
        }
    }
    if !snap.malformed_log_entries.is_empty() { let _ = writeln!(out, "  Skipped malformed written.log entries: {}", snap.malformed_log_entries.len()); }
}

/// A side belongs to the parent. Never silently reverse a link to make
/// it fit a question, or treat custom metadata as a link.
fn write_unassigned_sides(out: &mut String, graph: &Graph, questions: &[&Thought]) {
    let checked: BTreeSet<_> = questions.iter().map(|q| q.id.as_str()).collect();
    let mut outside = BTreeSet::new();
    for link in &graph.links {
        if link.kind != LinkKind::Child || link.stance == Stance::None || checked.contains(link.from.as_str()) {
            continue;
        }
        // Missing endpoints are already flagged by the saved graph checks.
        if graph.thoughts.contains_key(&link.from) && graph.thoughts.contains_key(&link.to) {
            outside.insert((&link.from, &link.to, link.stance.word()));
        }
    }
    for (parent, child, side) in outside {
        let _ = writeln!(out, "  Gap: [{side}] was not counted. The parent [{}] is outside the questions checked. The child is [{}]. Check the link direction.", sanitize_inline(parent), sanitize_inline(child));
    }
    for page in graph.thoughts.values() {
        for (key, values) in &page.extra_fields {
            // An unknown key could be a typo or a custom field. Show the
            // page, key and possible side without printing the field value.
            let sides: BTreeSet<_> = values.iter().flat_map(|v| v.split('|').skip(1))
                .filter_map(Stance::parse).filter(|s| *s != Stance::None).map(Stance::word).collect();
            for side in sides {
                let _ = writeln!(out, "  Gap: possible [{side}] link on [{}] was not counted. '{}' is not a link key.", sanitize_inline(&page.id), sanitize_inline(key));
            }
        }
    }
}

fn collect_opposing(sides: &Sides, conflicts: &BTreeSet<&str>) -> Vec<OpposingEntry> {
    let (mut entries, mut index_by_id) = (Vec::<OpposingEntry>::new(), BTreeMap::<String, usize>::new());
    for (i, crux) in sides.cruxes.iter().enumerate() {
        for card in crux.against.iter().filter(|c| !conflicts.contains(c.id.as_str())) {
            if let Some(&pos) = index_by_id.get(&card.id) {
                entries[pos].cruxes.push((i + 1, crux.id.clone(), crux.title.clone()));
            } else {
                index_by_id.insert(card.id.clone(), entries.len());
                entries.push(OpposingEntry { id: card.id.clone(), cruxes: vec![(i + 1, crux.id.clone(), crux.title.clone())] });
            }
        }
    }
    for card in sides.loose.against.iter().filter(|c| !conflicts.contains(c.id.as_str())) {
        entries.push(OpposingEntry { id: card.id.clone(), cruxes: Vec::new() });
    }
    entries
}

fn write_question(out: &mut String, snap: &Snapshot, q: &Thought) {
    let _ = writeln!(out, "\nQuestion: {} [{}]", sanitize_inline(&q.title), sanitize_inline(&q.id));
    let sides = Sides::build(&snap.graph, &q.id);
    let (mut for_links, mut against_links, mut missing_against, mut missing_cruxes) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for link in snap.graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == q.id) {
        if link.stance == Stance::For { for_links.insert(link.to.as_str()); } else if link.stance == Stance::Against { against_links.insert(link.to.as_str()); }
        if !snap.graph.thoughts.contains_key(&link.to) {
            if link.stance == Stance::Against { missing_against.insert(link.to.clone()); }
            if link.crux { missing_cruxes.insert(link.to.clone()); }
        }
    }
    let conflicts: BTreeSet<&str> = for_links.intersection(&against_links).copied().collect();
    // Sides normally uses the first stance on a link. Conflicting copies count on neither side.
    let children = snap.graph.neighbours(&q.id).children;
    let counted_for: BTreeSet<_> = children.iter().filter(|n| !n.crux && n.stance == Stance::For && !conflicts.contains(n.id.as_str())).map(|n| n.id.as_str()).collect();
    let for_n = counted_for.len();
    let opposing = sides.as_ref().map_or_else(Vec::new, |s| collect_opposing(s, &conflicts));
    let against_n = opposing.len();
    let (no_stance_n, crux_n) = sides.as_ref().map_or((0, 0), |s| (s.no_stance_count, s.cruxes.len()));
    let _ = writeln!(out, "  Sides (saved copies): {for_n} for, {against_n} against, {no_stance_n} no stance, {crux_n} crux(es)");
    // The map shows a reciprocal child as a parent, and a crux cannot
    // take a side. Account for explicit stances that those rules hide.
    let counted_against = opposing.iter().map(|entry| entry.id.as_str()).collect();
    for (side, recorded, counted) in [("against", &against_links, &counted_against), ("for", &for_links, &counted_for)] {
        for &id in recorded.difference(counted) {
            if !conflicts.contains(id) && snap.graph.thoughts.contains_key(id) {
                let _ = writeln!(out, "  Gap: [{side}] link to [{}] was not counted as evidence. Check the direction and crux of this link.", sanitize_inline(id));
            }
        }
    }
    if let Some(s) = sides.as_ref().filter(|s| !s.cruxes.is_empty()) {
        let _ = writeln!(out, "  Cruxes:");
        for (i, crux) in s.cruxes.iter().enumerate() {
            let _ = writeln!(out, "    crux {}: {} [{}]", i + 1, sanitize_inline(&crux.title), sanitize_inline(&crux.id));
            if !crux.settles.is_empty() { let _ = writeln!(out, "      settles: {}", sanitize_inline(&crux.settles)); }
        }
    }
    if opposing.is_empty() {
        let _ = writeln!(out, "  Opposing saved notes: none counted in these saved copies. The question stays open.");
    } else {
        let _ = writeln!(out, "  Opposing saved notes (explicit Against links only; saved notes, not original sources):");
        let link_map: BTreeMap<String, (Label, bool)> = children.into_iter().map(|n| (n.id, (n.label, n.label_by_agent))).collect();
        for entry in &opposing {
            let Some(page) = snap.graph.get(&entry.id) else { continue };
            let _ = writeln!(out, "    - {} [{}]", sanitize_inline(&page.title), sanitize_inline(&page.id));
            if !entry.cruxes.is_empty() {
                let refs: Vec<String> = entry.cruxes.iter().map(|(n, id, title)| format!("crux {n} ({} [{}])", sanitize_inline(title), sanitize_inline(id))).collect();
                let _ = writeln!(out, "      Cruxes: {}", refs.join("; "));
            } else {
                let _ = writeln!(out, "      Placement: off-crux (on no crux)");
            }
            let (link_label, link_agent) = link_map.get(&page.id).copied().unwrap_or((Label::None, false));
            let _ = writeln!(out, "      Labels (saved copy): page {}, link {}", label_summary(page.label, page.label_by_agent), label_summary(link_label, link_agent));
            let _ = writeln!(out, "      Saved note excerpt (run copy, not an original source):");
            for line in format_excerpt(&page.body) { let _ = writeln!(out, "{line}"); }
            let reads = snap.reads_by_page.get(&page.id).map(Vec::as_slice).unwrap_or(&[]);
            let levels = debrief::source_reads(page, reads);
            if page.sources.is_empty() {
                let _ = writeln!(out, "      Sources: none recorded on this saved note (gap: unsourced).");
            } else {
                let _ = writeln!(out, "      Sources ({} recorded; {}):", page.sources.len(), read_counts_line(&levels));
                for (idx, (src, level)) in page.sources.iter().zip(levels.iter()).enumerate() {
                    let _ = writeln!(out, "        {}. [{}] {}", idx + 1, read_level_tag(*level), sanitize_inline(src));
                }
            }
        }
    }
    let why_of = |id: &str| snap.copy_issue(id).map_or_else(|| "not copied by this run or broken link".into(), |why| sanitize_inline(&why));
    for id in conflicts { let _ = writeln!(out, "  Uncertainty: conflicting stances (both for and against) recorded on [{}], counted on neither side.", sanitize_inline(id)); }
    for id in missing_against { let _ = writeln!(out, "  Missing opposing note [{}]: linked as against, but no readable saved copy ({}).", sanitize_inline(&id), why_of(&id)); }
    for id in missing_cruxes { let _ = writeln!(out, "  Missing crux [{}]: linked as crux, but no readable saved copy ({}).", sanitize_inline(&id), why_of(&id)); }
    if let Some(s) = &sides {
        let missing_under: BTreeSet<(String, String)> = s.cruxes.iter().flat_map(|c| {
            snap.graph.links.iter().filter(move |l| l.kind == LinkKind::Child && l.from == c.id && !snap.graph.thoughts.contains_key(&l.to)).map(move |l| (c.id.clone(), l.to.clone()))
        }).collect();
        for (crux_id, child_id) in missing_under {
            let _ = writeln!(out, "  Missing note under crux [{}]: [{}] has no readable saved copy ({}).", sanitize_inline(&crux_id), sanitize_inline(&child_id), why_of(&child_id));
        }
    }
}

fn format_report(snap: &Snapshot) -> String {
    let mut out = String::new();
    let questions = saved_questions(&snap.graph);
    write_scope(&mut out, snap, questions.len());
    write_unassigned_sides(&mut out, &snap.graph, &questions);
    if questions.is_empty() {
        let _ = writeln!(out, "\nNo saved question pages were found in this run's copies (open; a missing or fruitless search does not show there is no counterevidence).");
    } else {
        for q in &questions { write_question(&mut out, snap, q); }
    }
    let uncopied_parents: BTreeSet<(String, String)> = snap.graph.links.iter()
        .filter(|l| l.kind == LinkKind::Child && l.stance == Stance::Against && !snap.graph.thoughts.contains_key(&l.from) && snap.graph.thoughts.contains_key(&l.to))
        .map(|l| (l.from.clone(), l.to.clone())).collect();
    if !uncopied_parents.is_empty() {
        let _ = writeln!(out, "\nUncopied parent links:");
        for (parent, child) in uncopied_parents {
            let why = snap.copy_issue(&parent).unwrap_or_else(|| "not copied by this run".into());
            let _ = writeln!(out, "  - Saved note [{}] links against [{}], which has no readable saved copy ({}).", sanitize_inline(&child), sanitize_inline(&parent), sanitize_inline(&why));
        }
    }
    let _ = writeln!(out, "\nLimits: Passages above are saved notes from this run's after/ copies, not original sources.");
    let _ = writeln!(out, "An against stance alone does not establish truth, evidential strength, or a changed conclusion.");
    let _ = writeln!(out, "Missing copies, access gaps or an empty result stay open and do not show what the run read, missed or changed beyond recorded evidence.");
    out
}

#[cfg(test)]
mod tests;
