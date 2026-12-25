//! Pages by recorded place (step 7.4a-1): `delve scan --places` lists them,
//! and the place map is to draw from the same groups. A group is one whole
//! `where:` value as the page writes it, with two known places written two
//! ways put together: `Washington, D.C.` with `Washington, DC`, and `UK`
//! with `United Kingdom`. Nothing else is merged, split, folded to one case
//! or guessed, and no page's own `where:` changes.

use std::collections::BTreeMap;

use crate::graph::{Graph, Thought};

/// The second spellings, each with the group it goes in.
pub const SPELLINGS: [(&str, &str); 2] = [("Washington, D.C.", "Washington, DC"), ("UK", "United Kingdom")];

/// One place and the pages that record it, by id.
#[derive(Debug)]
pub struct PlaceGroup<'a> {
    /// The group's name: the place as written, or the long spelling.
    pub name: &'a str,
    /// Its pages, sorted by id; each keeps its own `place`.
    pub pages: Vec<&'a Thought>,
}

/// The group a `where:` value goes in (None: blank, no group).
pub fn group_name(place: &str) -> Option<&str> {
    if place.trim().is_empty() {
        return None;
    }
    Some(SPELLINGS.iter().find(|(spelling, _)| *spelling == place).map_or(place, |(_, name)| name))
}

/// Every page with a place, once each, in groups sorted by name.
pub fn groups(graph: &Graph) -> Vec<PlaceGroup<'_>> {
    let mut by_name: BTreeMap<&str, Vec<&Thought>> = BTreeMap::new();
    for thought in graph.thoughts.values() {
        if let Some(name) = group_name(&thought.place) {
            by_name.entry(name).or_default().push(thought);
        }
    }
    by_name
        .into_iter()
        .map(|(name, mut pages)| {
            pages.sort_by(|a, b| a.id.cmp(&b.id));
            PlaceGroup { name, pages }
        })
        .collect()
}

#[cfg(test)]
mod tests;
