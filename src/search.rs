//! Full-text, `sources:`, and structured-filter search for `Ctrl+K` (`Mode::Go`).
//!
//! Keeps `Graph::find` and `Graph::find_hits` (title/ID/subject-only) untouched
//! for `Ctrl+N` duplicate detection while upgrading `Ctrl+K` with structured
//! AND filters (`kind:`, `label:`, `from:`, `weak:`, `sources:`), ranked
//! title > sources > body matching, and 1-line match snippets.

use std::collections::HashMap;

use crate::graph::{Graph, Kind, Label, Thought, What};
use crate::matching::{self, Query as TitleQuery};
use crate::reads;

#[path = "search_snippet.rs"]
mod snippet;
use snippet::{body_snippet, clean_single_line, metadata_summary, strip_markdown};

struct FoldedEntry {
    sources_folded: Vec<String>,
    body_folded: String,
}

/// Pre-folded sources and Markdown-stripped body text for fast repeated `Ctrl+K` searches.
pub struct SearchIndex {
    entries: HashMap<String, FoldedEntry>,
}

impl SearchIndex {
    /// Builds a folded search index for all thoughts currently in `graph` once per load/reload.
    pub fn build(graph: &Graph) -> Self {
        let mut entries = HashMap::with_capacity(graph.thoughts.len());
        for (id, t) in &graph.thoughts {
            let sources_folded = t.sources.iter().map(|s| matching::fold(s)).collect();
            let body_folded = if t.body.trim().is_empty() {
                String::new()
            } else {
                matching::fold(&strip_markdown(&t.body))
            };
            entries.insert(id.clone(), FoldedEntry { sources_folded, body_folded });
        }
        SearchIndex { entries }
    }
}

/// Where a search hit matched (controls badge and 1-line vs 2-line row layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchWhere { Title, Source, Body, Filter }

/// One ranked search hit returned by [`search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub where_matched: MatchWhere,
    pub snippet: Option<String>,
    pub bucket: u8,
    pub rank: usize,
}

impl SearchHit {
    fn new(t: &Thought, where_matched: MatchWhere, snippet: Option<String>, bucket: u8, rank: usize) -> Self {
        SearchHit { id: t.id.clone(), title: t.title.clone(), where_matched, snippet, bucket, rank }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KindFilter { Work, Group, Person, Claim, Question, Position, Hunch, Thing, Note }

impl KindFilter {
    fn parse(val: &str) -> Option<Self> {
        match val.to_ascii_lowercase().as_str() {
            "work" => Some(Self::Work),
            "group" => Some(Self::Group),
            "person" => Some(Self::Person),
            "claim" => Some(Self::Claim),
            "question" => Some(Self::Question),
            "position" => Some(Self::Position),
            "hunch" => Some(Self::Hunch),
            "thing" => Some(Self::Thing),
            "note" => Some(Self::Note),
            _ => None,
        }
    }

    fn matches(self, t: &Thought) -> bool {
        match self {
            Self::Work => t.what == What::Work,
            Self::Group => t.what == What::Group,
            Self::Person => t.what == What::Person,
            Self::Claim => t.what == What::Claim,
            Self::Question => t.what == What::Question,
            Self::Position => t.what == What::Position,
            Self::Hunch => t.what == What::Hunch,
            Self::Note => t.long || t.kind == Kind::Note,
            Self::Thing => t.kind == Kind::Thought && t.what == What::Thing && !t.long,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FromFilter { Agent, You, Model(String) }

impl FromFilter {
    fn parse(val: &str) -> Option<Self> {
        let lower = val.to_ascii_lowercase();
        match lower.as_str() {
            "" => None,
            "agent" => Some(Self::Agent),
            "you" | "user" => Some(Self::You),
            _ => Some(Self::Model(lower)),
        }
    }

    fn matches(&self, t: &Thought) -> bool {
        let is_agent = t.proposed || t.label_by_agent || t.model.is_some() || t.label_model.is_some();
        match self {
            Self::Agent => is_agent,
            Self::You => !is_agent,
            Self::Model(sub) => {
                t.model.as_deref().is_some_and(|m| m.to_ascii_lowercase().contains(sub.as_str()))
                    || t.label_model.as_deref().is_some_and(|m| m.to_ascii_lowercase().contains(sub.as_str()))
            }
        }
    }
}

#[derive(Debug, Default)]
struct ParsedQuery {
    kinds: Vec<KindFilter>,
    labels: Vec<Label>,
    froms: Vec<FromFilter>,
    weak: Option<bool>,
    sources_terms: Vec<String>,
    free_text: String,
    invalid: bool,
}

fn is_filter_key(key: &str) -> bool {
    matches!(key.to_ascii_lowercase().as_str(), "kind" | "label" | "from" | "weak" | "sources")
}

impl ParsedQuery {
    fn parse(raw: &str) -> Self {
        let mut out = ParsedQuery::default();
        let mut free_tokens: Vec<&str> = Vec::new();
        let mut iter = raw.split_whitespace().peekable();
        while let Some(tok) = iter.next() {
            if let Some((key, raw_val)) = tok.split_once(':') {
                if is_filter_key(key) {
                    // Dictation through the input method often adds a space after `:` and trailing punctuation.
                    let joined = if raw_val.is_empty() {
                        match iter.peek() {
                            Some(next) if next.split_once(':').is_none_or(|(k, _)| !is_filter_key(k)) => iter.next().unwrap_or(""),
                            _ => "",
                        }
                    } else {
                        raw_val
                    };
                    let val = joined.trim_end_matches(['.', ',', ';', '!', '?']);
                    match key.to_ascii_lowercase().as_str() {
                        "kind" => match KindFilter::parse(val) {
                            Some(k) => out.kinds.push(k),
                            None => out.invalid = true,
                        },
                        "label" => match parse_label_filter(val) {
                            Some(l) => out.labels.push(l),
                            None => out.invalid = true,
                        },
                        "from" => match FromFilter::parse(val) {
                            Some(f) => out.froms.push(f),
                            None => out.invalid = true,
                        },
                        "weak" => match parse_bool_filter(val) {
                            Some(w) if out.weak.is_none_or(|prev| prev == w) => out.weak = Some(w),
                            _ => out.invalid = true,
                        },
                        "sources" => {
                            let folded = matching::fold(val).trim().to_string();
                            if folded.is_empty() {
                                out.invalid = true;
                            } else {
                                out.sources_terms.push(folded);
                            }
                        }
                        _ => unreachable!(),
                    }
                    continue;
                }
            }
            free_tokens.push(tok);
        }
        out.free_text = free_tokens.join(" ");
        out
    }

    fn has_structured_filters(&self) -> bool {
        !self.kinds.is_empty() || !self.labels.is_empty() || !self.froms.is_empty() || self.weak.is_some()
    }

    fn matches_filters(&self, t: &Thought) -> bool {
        self.kinds.iter().all(|k| k.matches(t))
            && self.labels.iter().all(|l| t.label == *l)
            && self.froms.iter().all(|f| f.matches(t))
            && self.weak.is_none_or(|want| reads::is_weak(t) == want)
    }
}

fn parse_label_filter(val: &str) -> Option<Label> {
    match val.to_ascii_lowercase().as_str() {
        "documented" => Some(Label::Documented),
        "disputed" => Some(Label::Disputed),
        "false" => Some(Label::False),
        "none" => Some(Label::None),
        _ => None,
    }
}

fn parse_bool_filter(val: &str) -> Option<bool> {
    match val.to_ascii_lowercase().as_str() {
        "yes" | "true" | "1" => Some(true),
        "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// Searches `graph` for `query`, returning up to `limit` hits ranked by
/// title/id/subject (0) > sources (1) > body (2), or by title for filter-only queries.
pub fn search(graph: &Graph, query: &str, limit: usize) -> Vec<SearchHit> {
    let index = SearchIndex::build(graph);
    search_with_index(graph, &index, query, limit)
}

/// Searches `graph` using a pre-folded [`SearchIndex`].
pub fn search_with_index(graph: &Graph, index: &SearchIndex, query: &str, limit: usize) -> Vec<SearchHit> {
    search_with_total(graph, index, query, limit, |_| true).0
}

/// Searches `graph` using `index`, returning `(top_hits, all_matching_ids)` with `in_lens`
/// hits ranked first. Body snippets are built only for the surviving `top_hits` after truncation.
pub fn search_with_total(
    graph: &Graph,
    index: &SearchIndex,
    query: &str,
    limit: usize,
    in_lens: impl Fn(&Thought) -> bool,
) -> (Vec<SearchHit>, Vec<String>) {
    let parsed = ParsedQuery::parse(query);
    if limit == 0 || parsed.invalid {
        return (Vec::new(), Vec::new());
    }
    let title_query = TitleQuery::new(&parsed.free_text);
    let free_words: Vec<String> = matching::fold(&parsed.free_text).split_whitespace().map(str::to_string).collect();
    let has_free = !free_words.is_empty() || !title_query.is_empty();
    let has_sources_filter = !parsed.sources_terms.is_empty();
    if !has_free && !has_sources_filter && !parsed.has_structured_filters() {
        return (Vec::new(), Vec::new());
    }

    let mut hits: Vec<SearchHit> = Vec::new();
    for t in graph.thoughts.values() {
        if !parsed.matches_filters(t) {
            continue;
        }
        let Some(entry) = index.entries.get(&t.id) else { continue };
        if has_sources_filter {
            let Some(src_line) = match_sources(&t.sources, &entry.sources_folded, &parsed.sources_terms) else { continue };
            let hit = if !has_free {
                Some(SearchHit::new(t, MatchWhere::Source, Some(clean_single_line(src_line, 160)), 1, t.title.len()))
            } else if let Some(rank) = title_query.score(&t.title, &t.id, &t.subjects).map(|th| th.rank).or_else(|| aka_hit(&title_query, t).map(|(_, rank)| rank)) {
                Some(SearchHit::new(t, MatchWhere::Source, Some(clean_single_line(src_line, 160)), 0, rank))
            } else if let Some(line) = match_sources(&t.sources, &entry.sources_folded, &free_words) {
                Some(SearchHit::new(t, MatchWhere::Source, Some(clean_single_line(line, 160)), 1, t.title.len()))
            } else if body_matches(&entry.body_folded, &free_words) {
                Some(SearchHit::new(t, MatchWhere::Source, Some(clean_single_line(src_line, 160)), 2, t.title.len()))
            } else {
                None
            };
            if let Some(h) = hit {
                hits.push(h);
            }
        } else if has_free {
            if let Some(th) = title_query.score(&t.title, &t.id, &t.subjects) {
                hits.push(SearchHit::new(t, MatchWhere::Title, None, 0, th.rank));
            } else if let Some((name, rank)) = aka_hit(&title_query, t) {
                hits.push(SearchHit::new(t, MatchWhere::Title, Some(format!("aka: {name}")), 0, rank));
            } else if let Some(line) = match_sources(&t.sources, &entry.sources_folded, &free_words) {
                hits.push(SearchHit::new(t, MatchWhere::Source, Some(clean_single_line(line, 160)), 1, t.title.len()));
            } else if body_matches(&entry.body_folded, &free_words) {
                hits.push(SearchHit::new(t, MatchWhere::Body, None, 2, t.title.len()));
            }
        } else {
            hits.push(SearchHit::new(t, MatchWhere::Filter, Some(metadata_summary(t)), 0, 0));
        }
    }

    let all_ids: Vec<String> = hits.iter().map(|h| h.id.clone()).collect();
    if !has_free && !has_sources_filter {
        hits.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    } else {
        hits.sort_by(|a, b| (a.bucket, a.rank, &a.title, &a.id).cmp(&(b.bucket, b.rank, &b.title, &b.id)));
    }
    hits.sort_by_key(|h| graph.get(&h.id).is_some_and(|t| !in_lens(t)));
    hits.truncate(limit);
    for h in &mut hits {
        if h.where_matched == MatchWhere::Body && h.snippet.is_none() {
            if let Some(t) = graph.get(&h.id) {
                // A `[name.md](name.md)` page link reads as its page's title.
                h.snippet = body_snippet(&crate::wiki::page_links_as_words(graph, &t.body), &free_words);
            }
        }
    }
    (hits, all_ids)
}

/// The page's `aka:` name (other names, comma-separated, step 7.5a) the
/// query matches as it matches a title, the best-ranked first: the name
/// and its rank. None when it has no `aka:` or no name matches.
fn aka_hit(query: &TitleQuery, t: &Thought) -> Option<(String, usize)> {
    t.aka_names().into_iter().filter_map(|name| query.score(name, "", &[]).map(|hit| (name.to_string(), hit.rank))).min_by_key(|(_, rank)| *rank)
}

fn match_sources<'a>(sources: &'a [String], folded_lines: &[String], terms: &[String]) -> Option<&'a str> {
    if sources.is_empty() || terms.is_empty() || folded_lines.len() != sources.len() {
        return None;
    }
    if let Some(idx) = folded_lines.iter().position(|line| terms.iter().all(|w| line.contains(w.as_str()))) {
        return Some(sources[idx].as_str());
    }
    if !terms.iter().all(|w| folded_lines.iter().any(|line| line.contains(w.as_str()))) {
        return None;
    }
    let idx = folded_lines.iter().position(|line| line.contains(terms[0].as_str())).unwrap_or(0);
    Some(sources[idx].as_str())
}

fn body_matches(folded: &str, words: &[String]) -> bool {
    !words.is_empty() && !folded.is_empty() && words.iter().all(|w| folded.contains(w.as_str()))
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
