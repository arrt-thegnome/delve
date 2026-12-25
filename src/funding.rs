//! Funding between groups, one direction at a time (step 7.4a-2), for
//! `delve show` and the place map to come. A direction runs from the
//! group that funds to the group it funds, whichever page wrote the line,
//! and keeps every line that records it as that page wrote it: its page,
//! its valid source numbers, its `when`, its label and an agent's mark and
//! model. Two groups that each fund the other are a reciprocal pair, with
//! the two directions kept apart. Nothing is merged, added up, dated or
//! judged, and `Graph::neighbours` (which lists a page that is both parent
//! and child once, as a parent) is left as it is.

use std::collections::{BTreeMap, BTreeSet};

use crate::graph::{Graph, Link, LinkKind, Stance, What};

/// One direction of funding: `from` funds `to`.
#[derive(Debug, Clone, PartialEq)]
pub struct Direction<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// The lines that record it, as written, sorted by the page that wrote
    /// each, then its source numbers, `when`, label, agent mark, model and
    /// `steers`. Matching funding details on one page are one record.
    /// The same grant written on both pages is two records.
    pub records: Vec<&'a Link>,
}

/// Two groups that each fund the other, seen from one of them: `out` is
/// what it funds, `back` what funds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Reciprocal<'a> {
    pub out: Direction<'a>,
    pub back: Direction<'a>,
}

/// One sourced group-to-group line. The loader has already checked the
/// cited numbers against the recording page. Check the other side below.
fn records_funding(graph: &Graph, link: &Link) -> bool {
    let group = |id: &str| graph.get(id).is_some_and(|t| t.what == What::Group);
    link.kind == LinkKind::Child
        && link.funds
        && link.from != link.to
        && group(&link.from)
        && group(&link.to)
        && !link.cites.is_empty()
        && !link.influence && link.stance == Stance::None
        && !(link.served || link.authored || link.crux || link.contact.is_some())
}

/// Every direction of funding in the library, by funder then funded id.
pub fn directions(graph: &Graph) -> Vec<Direction<'_>> {
    let mut by_pair: BTreeMap<(&str, &str), Vec<&Link>> = BTreeMap::new();
    // Like graph::ties, exclude a tie when the other page describes
    // that same direction as influence or evidence. Index those lines
    // once instead of walking the whole graph for every grant.
    let ideas: BTreeSet<_> = graph.links.iter()
        .filter(|l| l.kind == LinkKind::Child && (l.influence || l.stance != Stance::None))
        .map(|l| (&l.from, &l.to, &l.on))
        .collect();
    for (index, link) in graph.links.iter().enumerate() {
        if !records_funding(graph, link) || graph.funding_with_contact.contains(&index) {
            continue;
        }
        let other = if link.on == link.from { &link.to } else { &link.from };
        if ideas.contains(&(&link.from, &link.to, other)) {
            continue;
        }
        by_pair.entry((link.from.as_str(), link.to.as_str())).or_default().push(link);
    }
    by_pair
        .into_iter()
        .map(|((from, to), mut records)| {
            records.sort_by(|a, b| record_key(a).cmp(&record_key(b)));
            records.dedup_by(|a, b| record_key(a) == record_key(b));
            Direction { from, to, records }
        })
        .collect()
}

/// The order records are listed in.
fn record_key(link: &Link) -> (&str, &[usize], Option<&str>, crate::graph::Label, bool, Option<&str>, bool) {
    (&link.on, &link.cites, link.when.as_deref(), link.label, link.label_by_agent, link.label_model.as_deref(), link.steers)
}

/// The groups that fund `id` and that `id` funds back, by the other
/// group's id. Empty when there are none (one-way funding, a cycle of
/// three, a page that isn't a group).
pub fn reciprocal<'a>(graph: &'a Graph, id: &str) -> Vec<Reciprocal<'a>> {
    if !graph.get(id).is_some_and(|t| t.what == What::Group) {
        return Vec::new();
    }
    let all = directions(graph);
    let mut pairs = Vec::new();
    for out in all.iter().filter(|d| d.from == id) {
        if let Ok(index) = all.binary_search_by_key(&(out.to, id), |d| (d.from, d.to)) {
            pairs.push(Reciprocal { out: out.clone(), back: all[index].clone() });
        }
    }
    pairs
}

#[cfg(test)]
mod tests;
