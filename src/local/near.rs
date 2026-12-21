//! Reading the index: the pages closest to one, and pairs that say the
//! same thing. Vectors are of length 1, so a dot product is the cosine; a
//! page's score against another is the best of its pieces' against the
//! other's.

use std::collections::{BTreeMap, HashSet};

use super::Index;
use crate::graph::{Graph, Kind, Thought};
use crate::health::{self, Dupe, Keeper, Named};

/// A page close in meaning, and the section that matched (a long note).
#[derive(Debug, Clone, PartialEq)]
pub struct Near {
    pub page: String,
    pub score: f32,
    pub heading: Option<String>,
}

pub(super) fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The `limit` pages closest in meaning to `id`, best first: never `id`
/// itself, a list page, the root, or a page marked to merge into `id`
/// (it's on its way into it). Pages the index has but the library no
/// longer does are left out.
pub fn near(index: &Index, graph: &Graph, id: &str, limit: usize) -> Vec<Near> {
    let mine: Vec<usize> = (0..index.entries.len()).filter(|i| index.entries[*i].page == id).collect();
    let shown = |t: &&Thought| t.id != id && t.kind != Kind::Root && !t.list && t.merge.as_ref().is_none_or(|m| m.keep != id);
    let mut best: BTreeMap<&str, (f32, usize)> = BTreeMap::new();
    for (j, e) in index.entries.iter().enumerate() {
        if graph.thoughts.get(&e.page).filter(shown).is_none() {
            continue;
        }
        let score = mine.iter().map(|i| dot(index.vector(*i), index.vector(j))).fold(f32::MIN, f32::max);
        let slot = best.entry(e.page.as_str()).or_insert((f32::MIN, j));
        if score > slot.0 {
            *slot = (score, j);
        }
    }
    let mut out: Vec<Near> = best
        .into_iter()
        .filter(|_| !mine.is_empty())
        .map(|(page, (score, j))| {
            let heading = Some(index.entries[j].heading.clone()).filter(|h| !h.is_empty() && graph.thoughts.get(page).is_some_and(|t| t.long));
            Near { page: page.to_string(), score, heading }
        })
        .collect();
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.page.cmp(&b.page)));
    out.truncate(limit);
    out
}

/// Pairs of short pages at or over `threshold`, best first, kept and
/// dropped by `delve dupes`' rule: not long, list, root or topic pages (as
/// `merge:` rules them out). A pair `delve dupes` lists too says so.
pub fn meaning_dupes(index: &Index, graph: &Graph, threshold: f32) -> Vec<Dupe> {
    let keeper = Keeper::new(graph);
    let short = |t: &&Thought| t.kind != Kind::Root && !t.long && !t.list && !keeper.is_topic(&t.id);
    let pages: Vec<(usize, &Thought)> = index.entries.iter().enumerate().filter_map(|(i, e)| graph.thoughts.get(&e.page).filter(short).map(|t| (i, t))).collect();
    let mut by_words: HashSet<(String, String)> = HashSet::new();
    for d in health::dupes(graph) {
        by_words.insert((d.drop.id.clone(), d.keep.id.clone()));
        by_words.insert((d.keep.id, d.drop.id));
    }
    let named = |t: &Thought| Named { id: t.id.clone(), title: t.title.clone() };
    let mut out = Vec::new();
    for (n, (i, a)) in pages.iter().enumerate() {
        for (j, b) in &pages[n + 1..] {
            if a.id == b.id {
                continue;
            }
            let score = dot(index.vector(*i), index.vector(*j));
            if score < threshold {
                continue;
            }
            let (keep, drop) = keeper.split(a, b);
            let mut why = vec![format!("meaning {score:.2}")];
            if by_words.contains(&(keep.id.clone(), drop.id.clone())) {
                why.push("also in delve dupes".to_string());
            }
            out.push(Dupe { keep: named(keep), drop: named(drop), why, score });
        }
    }
    out.sort_by(|x, y| y.score.total_cmp(&x.score).then_with(|| (&x.keep.id, &x.drop.id).cmp(&(&y.keep.id, &y.drop.id))));
    // A stale index can hold several pieces of a page now short: keep each
    // pair's best score once.
    let mut seen: HashSet<(String, String)> = HashSet::new();
    out.retain(|d| seen.insert((d.keep.id.clone(), d.drop.id.clone())));
    out
}
