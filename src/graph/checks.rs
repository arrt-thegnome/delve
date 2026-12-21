//! The checks that need every page, run once after loading (`finish`):
//! links to nothing, label clashes, unmatched `[[Name]]`, influence links
//! that run backward, `stops:` off a root, a split DOCUMENTED, the tie,
//! join and authored checks (from `ties.rs`), and the subjects each page
//! inherits. Moved out of `graph.rs` (split 1b).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::ties::{check_authored, check_join_ends, check_tie_ends};
use super::{documented_refusal, Graph, Kind, Label, LinkKind, LinkWords, Thought, Warning};

/// An influence link must run forward in time: the parent can't start
/// after the child (start against start, `dates::When::starts_after`). A
/// link that does is a problem; one with an end undated or unreadable is a
/// warning. Each pair once, however many sides write it.
fn check_influence_dates(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.influence) {
        let (Some(parent), Some(child)) = (graph.thoughts.get(&link.from), graph.thoughts.get(&link.to)) else { continue };
        if !seen.insert((link.from.clone(), link.to.clone())) {
            continue;
        }
        let other = if link.on == link.from { &link.to } else { &link.from };
        let mut read = |t: &Thought| {
            if t.dates.trim().is_empty() {
                graph.warnings.push(Warning { kind: "undated-end", page: link.on.clone(), other: other.clone(), text: format!("{} has no when:", t.id) });
                return None;
            }
            let when = crate::dates::parse(&t.dates);
            if when.is_none() {
                graph.warnings.push(Warning { kind: "unreadable-end", page: link.on.clone(), other: other.clone(), text: format!("{}: when: {}", t.id, t.dates) });
            }
            when
        };
        let (from, to) = (read(parent), read(child));
        if let (Some(from), Some(to)) = (from, to) {
            if from.starts_after(&to) {
                problems.push(format!("'{}' ({}) is an influence on '{}' ({}), but starts after it; an influence runs forward in time", parent.id, parent.dates, child.id, child.dates));
            }
        }
    }
    graph.problems.extend(problems);
}

/// A `stops:` line on a page that isn't a root (step 6.9): it has an
/// earlier influence parent, as the lineage views count one
/// (`lineage::Influence`, a backward link left out), so no view says it.
/// A warning naming the page and its earliest influence parent.
fn check_stops(graph: &mut Graph) {
    if graph.thoughts.values().all(|t| t.stops.is_empty()) {
        return;
    }
    let influence = crate::lineage::Influence::of(graph);
    let found: Vec<Warning> = graph
        .thoughts
        .values()
        .filter(|t| !t.stops.is_empty())
        .filter_map(|t| influence.parents_of(&t.id).first().map(|parent| Warning { kind: "stops-not-root", page: t.id.clone(), other: parent.clone(), text: format!("stops: {}", t.stops) }))
        .collect();
    graph.warnings.extend(found);
}

/// DOCUMENTED on one page's line of a link whose other line says exposure
/// or inference. A line that says both is already a problem at load.
fn check_split_documented(graph: &mut Graph) {
    let mut found = Vec::new();
    for link in graph.links.iter().filter(|l| l.label == Label::Documented && l.known.is_none() && l.kind != LinkKind::Jump) {
        let other = if link.on == link.from { &link.to } else { &link.from };
        let words = LinkWords { label: Label::Documented, known: graph.known_between(&link.from, &link.to), ..LinkWords::default() };
        if let Some(why) = documented_refusal(&words) {
            found.push(format!("{} '{other}': {why} (how it's known is on {other}'s line)", link.on));
        }
    }
    graph.problems.extend(found);
}

/// Checks that need every page: links to nothing, label clashes, unmatched
/// `[[Name]]`, influence links that run backward, and the subjects each
/// page inherits.
pub(super) fn finish(graph: &mut Graph) {
    // Links to thoughts that don't exist are dropped, and said.
    let known: BTreeSet<&String> = graph.thoughts.keys().collect();
    let mut missing = BTreeSet::new();
    for link in &graph.links {
        for end in [&link.from, &link.to] {
            if !known.contains(end) {
                missing.insert(end.clone());
            }
        }
    }
    for (_, page) in &graph.list_entries {
        if !known.contains(page) {
            missing.insert(page.clone());
        }
    }
    for slug in missing {
        graph.problems.push(format!("a link points to '{slug}', which doesn't exist"));
    }
    for t in graph.thoughts.values() {
        if let Some(mark) = t.merge.as_ref().filter(|m| !known.contains(&m.keep)) {
            graph.problems.push(format!("'{}' would merge into '{}', which doesn't exist", t.id, mark.keep));
        }
    }
    // List entries mark the page they name ("on To read").
    for (list, page) in std::mem::take(&mut graph.list_entries) {
        if let Some(thought) = graph.thoughts.get_mut(&page) {
            if !thought.on_lists.contains(&list) {
                thought.on_lists.push(list);
            }
        }
    }

    // A link written on both sides with different labels: the sources disagree.
    let mut said: BTreeMap<(String, String, bool), Label> = BTreeMap::new();
    let mut clashes = BTreeSet::new();
    for link in graph.links.iter().filter(|l| l.label != Label::None) {
        let jump = link.kind == LinkKind::Jump;
        let key = if jump && link.to < link.from { (link.to.clone(), link.from.clone(), jump) } else { (link.from.clone(), link.to.clone(), jump) };
        match said.get(&key) {
            Some(label) if *label != link.label => {
                clashes.insert(key);
            }
            Some(_) => {}
            None => {
                said.insert(key, link.label);
            }
        }
    }
    for (a, b, _) in clashes {
        graph.problems.push(format!("'{a}' and '{b}' give their link different labels; shown as DISPUTED"));
    }
    unmatched_mentions(graph);
    check_influence_dates(graph);
    check_tie_ends(graph);
    check_join_ends(graph);
    check_authored(graph);
    check_split_documented(graph);
    check_stops(graph);
    inherit_subjects(graph);
    graph.agent_labels.sort();
    graph.agent_labels.dedup();
}

/// A page's subjects: its own, plus every subject of the pages above it
/// through plain parent links (not influence links, not ties, not served
/// or authored, not jumps).
fn inherit_subjects(graph: &mut Graph) {
    let mut parents: HashMap<&str, Vec<&str>> = HashMap::new();
    // A pair is an influence or a tie if either side's line says so (a link
    // written on both pages: Gemini's review of 7.1b).
    let not_plain: BTreeSet<(&str, &str)> = graph.links.iter().filter(|l| l.kind == LinkKind::Child && (l.influence || l.tie() || l.joins())).map(|l| (l.from.as_str(), l.to.as_str())).collect();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child && !not_plain.contains(&(l.from.as_str(), l.to.as_str()))) {
        if graph.thoughts.contains_key(&link.from) {
            parents.entry(link.to.as_str()).or_default().push(link.from.as_str());
        }
    }
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for id in graph.thoughts.keys() {
        let mut seen: BTreeSet<&str> = BTreeSet::from([id.as_str()]);
        let mut subjects: BTreeSet<String> = graph.thoughts[id].own_subjects.iter().cloned().collect();
        let mut stack: Vec<&str> = parents.get(id.as_str()).cloned().unwrap_or_default();
        // `seen` stops a loop of parents from going round for ever.
        while let Some(up) = stack.pop() {
            if !seen.insert(up) {
                continue;
            }
            subjects.extend(graph.thoughts[up].own_subjects.iter().cloned());
            stack.extend(parents.get(up).into_iter().flatten().copied());
        }
        all.push((id.clone(), subjects.into_iter().collect()));
    }
    for (id, subjects) in all {
        if let Some(t) = graph.thoughts.get_mut(&id) {
            t.subjects = subjects;
        }
    }
}

/// The file name problems give for a page: `pages/x.md` or `thoughts/x.md`.
pub(crate) fn page_name(thought: &Thought) -> String {
    let folder = thought.path.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{folder}/{}.md", thought.id)
}

/// `[[Name]]` in a page's text that names no thought.
fn unmatched_mentions(graph: &mut Graph) {
    let mut found = Vec::new();
    for thought in graph.thoughts.values().filter(|t| t.kind == Kind::Thought) {
        for mention in crate::wiki::mentions(&thought.body) {
            if crate::wiki::resolve(graph, &mention.name).is_none() {
                found.push(format!("{}: [[{}]] names no thought", page_name(thought), mention.name));
            }
        }
    }
    graph.problems.extend(found);
}
