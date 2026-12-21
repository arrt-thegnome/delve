//! Per-scene search index and query cache for `Ctrl+K` (`Mode::Go`) and map `FIND_FADE`.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use delve::search::{self, MatchWhere, SearchIndex};

use super::find_go::{GoRow, MAX_HITS};
use super::nav::CachedGoQuery;
use super::Scene;

impl Scene {
    /// Fast structural fingerprint for `self.graph` so cached search indexes and query
    /// results automatically invalidate after any reload or in-place mutation.
    fn search_graph_sig(&self, gen: u64) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        gen.hash(&mut h);
        self.graph.thoughts.len().hash(&mut h);
        for t in self.graph.thoughts.values() {
            t.id.len().hash(&mut h);
            (t.title.as_ptr() as usize).hash(&mut h);
            t.title.len().hash(&mut h);
            (t.body.as_ptr() as usize).hash(&mut h);
            t.body.len().hash(&mut h);
            (t.sources.as_ptr() as usize).hash(&mut h);
            t.sources.len().hash(&mut h);
            t.subjects.len().hash(&mut h);
            (t.label as u8).hash(&mut h);
            (t.what as u8).hash(&mut h);
            t.proposed.hash(&mut h);
            t.label_by_agent.hash(&mut h);
            t.long.hash(&mut h);
        }
        h.finish()
    }

    /// Populates (or reuses) the per-scene pre-folded search index and cached result for `query`.
    pub(super) fn ensure_go_search_cached(&self, query: &str) {
        let mut cache = self.nav.search.borrow_mut();
        let sig = self.search_graph_sig(cache.gen);
        if cache.last.as_ref().is_some_and(|c| {
            c.sig == sig && c.query == query && c.lens == self.lens && c.pins == self.nav.pins
        }) {
            return;
        }
        if cache.index.as_ref().is_none_or(|(s, _)| *s != sig) {
            cache.index = Some((sig, SearchIndex::build(&self.graph)));
        }
        let (_, index) = cache.index.as_ref().expect("search index built");
        let (hits, all_ids_vec) = search::search_with_total(&self.graph, index, query, MAX_HITS, |t| self.in_lens(t));
        #[cfg(test)]
        {
            cache.evals += 1;
        }
        let all_ids: HashSet<String> = all_ids_vec.into_iter().collect();
        let rows: Vec<GoRow> = hits
            .into_iter()
            .map(|h| {
                let pinned = self.is_pinned(&h.id);
                let (badge, badge_accent) = match h.where_matched {
                    MatchWhere::Source => (Some("SOURCE"), true),
                    MatchWhere::Body => (Some("BODY"), false),
                    MatchWhere::Title | MatchWhere::Filter => {
                        if pinned { (Some("PINNED"), true) } else { (None, false) }
                    }
                };
                GoRow {
                    id: h.id,
                    title: h.title,
                    badge,
                    badge_accent,
                    snippet: h.snippet,
                    section: None,
                }
            })
            .collect();
        cache.last = Some(CachedGoQuery {
            sig,
            query: query.to_string(),
            lens: self.lens.clone(),
            pins: self.nav.pins.clone(),
            rows,
            all_ids,
        });
    }

    /// Cached set of all thought IDs matching `query` (reused by `draw/map.rs` map `FIND_FADE`).
    pub(super) fn find_go_match_ids(&self, query: &str) -> HashSet<String> {
        if query.trim().is_empty() {
            return HashSet::new();
        }
        self.ensure_go_search_cached(query);
        self.nav
            .search
            .borrow()
            .last
            .as_ref()
            .map(|c| c.all_ids.clone())
            .unwrap_or_default()
    }

    /// Cached total number of matching pages for `query` (may exceed `MAX_HITS`).
    pub(super) fn find_go_match_total(&self, query: &str) -> usize {
        if query.trim().is_empty() {
            return 0;
        }
        self.ensure_go_search_cached(query);
        self.nav
            .search
            .borrow()
            .last
            .as_ref()
            .map_or(0, |c| c.all_ids.len())
    }
}
