//! `delve relies ID`'s trace (step 10.11e-1): every page whose for or
//! against evidence leads back to the asked page, each once, with its
//! shortest chain. It reads only the graph it's given (no disk); `report`
//! words it.
//!
//! A child link from P down to X with a for or against says X is evidence
//! on P, so P relies on X. Only those are followed, upward, breadth first:
//! never a jump, a child link with no stance, or an influence, funds,
//! steers, served, authored or contact tie, and a stance is never turned
//! round or read from a page's text. The asked page is never listed.
//!
//! - **Chain**: the shortest; at each hop down, the evidence page with the
//!   smallest id among those one hop nearer the asked page.
//! - **Other routes**: the page's other evidence pages that lead back to
//!   the asked page without passing through the page itself.
//! - **Other support**: its for-lines whose evidence page is neither the
//!   asked page nor listed (so a claim resting on the asked page, even in
//!   a loop, doesn't count as independent).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::graph::{Graph, Link, LinkKind, Stance, Thought};

pub mod report;

/// One hop down a chain: `evidence` is for or against `page`, as these
/// records (each once, in the graph's order) say.
pub struct Hop<'a> {
    pub evidence: &'a str,
    pub page: &'a str,
    pub records: Vec<&'a Link>,
}

/// One page that relies on the asked page.
pub struct Entry<'a> {
    pub page: &'a Thought,
    /// From this page down to the asked page; its length is the hops.
    pub chain: Vec<Hop<'a>>,
    pub other_routes: usize,
    /// For-lines whose evidence doesn't rest on the asked page, and all
    /// its for-lines (evidence pages, each once).
    pub support: usize,
    pub for_lines: usize,
    /// Its for-lines on a pair that's an influence or a tie (evidence
    /// pages, each once): in no chain and not counted as support.
    pub tied_fors: usize,
    /// Its for-lines on a link another line calls against: no single
    /// stance, so not counted as support.
    pub mixed_fors: usize,
}

/// The asked page's own links that no chain follows, each link once.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct NotFollowed {
    pub jumps: usize,
    /// Child links with no stance, either way.
    pub bare: usize,
    /// Influence, funds, steers, served, authored and contact ties.
    pub ties: usize,
    /// For or against links down from it: its own evidence.
    pub down: usize,
}

impl NotFollowed {
    pub fn total(&self) -> usize {
        self.jumps + self.bare + self.ties + self.down
    }
}

pub struct Trace<'a> {
    pub asked: &'a Thought,
    /// By hops, then by id.
    pub entries: Vec<Entry<'a>>,
    pub skipped: NotFollowed,
}

/// A link a chain follows: a child link with a stance and no tie.
fn evidence(link: &Link) -> bool {
    link.kind == LinkKind::Child && link.stance != Stance::None && !is_tie(link) && link.from != link.to
}

fn is_tie(link: &Link) -> bool {
    link.influence || link.funds || link.steers || link.served || link.authored || link.contact.is_some()
}

/// What relies on `asked`; None when there's no such page.
pub fn trace<'a>(graph: &'a Graph, asked: &str) -> Option<Trace<'a>> {
    let asked_page = graph.get(asked)?;
    // rests[P][X]: the records saying X is evidence on P.
    let mut rests: BTreeMap<&str, BTreeMap<&str, Vec<&Link>>> = BTreeMap::new();
    let mut leaned: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let tied = tied_pairs(graph);
    for link in graph.links.iter().filter(|l| evidence(l) && !tied.contains(&(l.from.as_str(), l.to.as_str())) && graph.get(&l.from).is_some() && graph.get(&l.to).is_some()) {
        let records = rests.entry(&link.from).or_default().entry(&link.to).or_default();
        if !records.contains(&link) {
            records.push(link);
        }
        leaned.entry(&link.to).or_default().insert(&link.from);
    }
    let asked = asked_page.id.as_str();
    let mut hops: BTreeMap<&str, usize> = BTreeMap::from([(asked, 0)]);
    let mut queue = VecDeque::from([asked]);
    while let Some(at) = queue.pop_front() {
        for &above in leaned.get(at).into_iter().flatten() {
            if !hops.contains_key(above) {
                hops.insert(above, hops[at] + 1);
                queue.push_back(above);
            }
        }
    }
    let leads_back = |from: &str, avoid: &str| {
        let (mut seen, mut stack) = (BTreeSet::from([from]), vec![from]);
        while let Some(at) = stack.pop() {
            if at == asked {
                return true;
            }
            for &below in rests.get(at).into_iter().flat_map(|m| m.keys()) {
                if below != avoid && seen.insert(below) {
                    stack.push(below);
                }
            }
        }
        false
    };
    let mut entries = Vec::new();
    for (&id, &n) in hops.iter().filter(|(id, _)| **id != asked) {
        let mut chain = Vec::new();
        let mut at = id;
        while at != asked {
            let (&next, records) = rests[at].iter().find(|(x, _)| hops.get(**x) == Some(&(hops[at] - 1))).expect("a page one hop nearer");
            chain.push(Hop { evidence: next, page: at, records: records.clone() });
            at = next;
        }
        debug_assert_eq!(chain.len(), n);
        let below = &rests[id];
        let routes = below.keys().filter(|x| leads_back(x, id)).count();
        // A for-line is a link every stance line calls for; one that
        // another line calls against is no single stance.
        let fors: Vec<&str> = below.iter().filter(|(_, r)| r.iter().all(|l| l.stance == Stance::For)).map(|(x, _)| *x).collect();
        let mixed_fors = below.values().filter(|r| r.iter().any(|l| l.stance == Stance::For) && r.iter().any(|l| l.stance != Stance::For)).count();
        let support = fors.iter().filter(|x| !hops.contains_key(**x)).count();
        let tied_fors: BTreeSet<&str> = graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == id && l.stance == Stance::For && tied.contains(&(id, l.to.as_str()))).map(|l| l.to.as_str()).collect();
        entries.push(Entry { page: graph.get(id)?, chain, other_routes: routes.saturating_sub(1), support, for_lines: fors.len(), tied_fors: tied_fors.len(), mixed_fors });
    }
    entries.sort_by(|a, b| (a.chain.len(), &a.page.id).cmp(&(b.chain.len(), &b.page.id)));
    Some(Trace { asked: asked_page, entries, skipped: not_followed(graph, asked) })
}

/// The child pairs (from, to) that either page's line calls an influence
/// or a tie: such a pair is never evidence, whatever the other line says.
fn tied_pairs(graph: &Graph) -> BTreeSet<(&str, &str)> {
    graph.links.iter().filter(|l| l.kind == LinkKind::Child && is_tie(l)).map(|l| (l.from.as_str(), l.to.as_str())).collect()
}

/// The asked page's links that aren't evidence on a page above it. A link
/// written on both pages is one link: a jump by its two pages, a child
/// link by its parent and child, a tie if either line says so, and
/// otherwise with a stance if either line has one.
fn not_followed(graph: &Graph, asked: &str) -> NotFollowed {
    // The other page of a jump, and whether a line calls it a tie.
    let mut jumps: BTreeMap<&str, bool> = BTreeMap::new();
    // (parent, child): a tie, a stance.
    let mut children: BTreeMap<(&str, &str), (bool, bool)> = BTreeMap::new();
    for link in graph.links.iter().filter(|l| (l.from == asked) != (l.to == asked)) {
        match link.kind {
            LinkKind::Jump => *jumps.entry(if link.from == asked { &link.to } else { &link.from }).or_default() |= is_tie(link),
            LinkKind::Child => {
                let pair = children.entry((&link.from, &link.to)).or_default();
                (pair.0, pair.1) = (pair.0 || is_tie(link), pair.1 || link.stance != Stance::None);
            }
        }
    }
    let mut n = NotFollowed::default();
    for tie in jumps.into_values() {
        *(if tie { &mut n.ties } else { &mut n.jumps }) += 1;
    }
    for ((_, child), (tie, stance)) in children {
        match (tie, stance) {
            (true, _) => n.ties += 1,
            (false, false) => n.bare += 1,
            // A for or against down to the asked page is a chain's link.
            (false, true) if child == asked => {}
            (false, true) => n.down += 1,
        }
    }
    n
}

#[cfg(test)]
mod tests;
