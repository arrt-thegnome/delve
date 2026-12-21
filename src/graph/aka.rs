//! A page's other names (`aka:`, step 7.5a) and the matching that reads
//! them: `delve find` (step 7.5f), and the add box and the phone through
//! `write::likely_same` and `write::taken_here` (step 7.5g). Moved out of
//! `cli/read.rs` so every caller shares one rule.

use super::{Graph, Thought};

impl Thought {
    /// The page's `aka:` names, trimmed, empty ones left out.
    pub fn aka_names(&self) -> Vec<&str> {
        self.extra_fields.iter().filter(|(key, _)| key.eq_ignore_ascii_case("aka")).flat_map(|(_, lines)| lines.iter()).flat_map(|line| line.split(',')).map(str::trim).filter(|name| !name.is_empty()).collect()
    }
}

/// One match of `find_with_aka`: how (a `matching` word, or "aka" with the
/// name that matched) and whether it's close (a likely duplicate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FindHit<'a> {
    pub why: &'static str,
    pub aka: Option<&'a str>,
    pub close: bool,
}

impl Graph {
    /// The title matches (`find_hits`), then pages matched only by an
    /// `aka:` name (step 7.5f), best first; every close match (title or
    /// aka) goes ahead of the rest, so `limit` never cuts one. Runs call it
    /// (`delve find`) before `delve add`, so a page added under another
    /// name is caught; the add box and the phone read it too (step 7.5g).
    pub fn find_with_aka(&self, text: &str, limit: usize) -> Vec<(&Thought, FindHit<'_>)> {
        let mut hits: Vec<(&Thought, FindHit)> = self.find_hits(text, usize::MAX).into_iter().map(|(t, h)| (t, FindHit { why: h.why.word(), aka: None, close: h.close })).collect();
        let query = crate::matching::Query::new(text);
        // A title match that isn't close, on a page whose aka: name is the
        // whole text: a likely duplicate all the same ("H. P. Blavatsky").
        for (t, hit) in hits.iter_mut().filter(|(_, h)| !h.close) {
            if let Some(name) = t.aka_names().into_iter().find(|name| query.score(name, "", &[]).is_some_and(|h| h.close)) {
                *hit = FindHit { why: "aka", aka: Some(name), close: true };
            }
        }
        let mut by_aka: Vec<(usize, &Thought, FindHit)> = self
            .thoughts
            .values()
            .filter(|t| !hits.iter().any(|(hit, _)| hit.id == t.id))
            .filter_map(|t| t.aka_names().into_iter().filter_map(|name| query.score(name, "", &[]).map(|h| (h.rank, t, FindHit { why: "aka", aka: Some(name), close: h.close }))).min_by_key(|(rank, _, _)| *rank))
            .collect();
        by_aka.sort_by(|(a, x, _), (b, y, _)| (a, &x.title).cmp(&(b, &y.title)));
        hits.extend(by_aka.into_iter().map(|(_, t, h)| (t, h)));
        hits.sort_by_key(|(_, h)| !h.close); // stable: the order kept within each
        hits.truncate(limit);
        hits
    }
}
