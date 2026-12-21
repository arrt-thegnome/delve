//! How deep a page sits: the chain of parent links from Library down to it
//! (the trail and the scale bar draw it), and the way back down after
//! going up it (the scale bar's +). Not click history: Backspace keeps
//! that.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::graph::{Graph, LinkKind};

/// The page's parents, first first: the order the die draws them in
/// (agents' pages last, then by title).
fn parents<'a>(graph: &'a Graph, id: &str) -> Vec<&'a str> {
    let mut list: Vec<&str> = Vec::new();
    for link in &graph.links {
        if link.kind == LinkKind::Child && link.to == id && link.from != id && graph.thoughts.contains_key(&link.from) && !list.contains(&link.from.as_str()) {
            list.push(&link.from);
        }
    }
    list.sort_by_cached_key(|p| {
        let t = &graph.thoughts[*p];
        (t.proposed, t.title.to_lowercase())
    });
    list
}

/// True when `parent` is a parent of `child`.
pub fn is_parent(graph: &Graph, parent: &str, child: &str) -> bool {
    parent != child && graph.links.iter().any(|l| l.kind == LinkKind::Child && l.from == parent && l.to == child) && graph.thoughts.contains_key(parent) && graph.thoughts.contains_key(child)
}

/// True when `path` runs from a top-level page down by parent links, with no page twice.
fn is_chain(graph: &Graph, path: &[String]) -> bool {
    let mut seen = HashSet::new();
    path.first().is_some_and(|p| graph.is_top(p)) && path.iter().all(|p| graph.thoughts.contains_key(p) && seen.insert(p.as_str())) && path.windows(2).all(|w| is_parent(graph, &w[0], &w[1]))
}

/// The chain from Library down to `id`, Library first and `id` last.
/// `prior` is the chain shown before (the page you came from): when it
/// still holds, a parent on it is the way in (you came in through it);
/// otherwise the shortest way up, ties to the first parent. A page with no
/// way up to Library (an orphan) gets just itself: `depth` says None.
pub fn path(graph: &Graph, id: &str, prior: &[String]) -> Vec<String> {
    if graph.is_top(id) || !graph.thoughts.contains_key(id) {
        return vec![id.to_string()];
    }
    if is_chain(graph, prior) {
        // Going up it: the chain cut at that page.
        if let Some(at) = prior.iter().position(|p| p == id) {
            return prior[..=at].to_vec();
        }
        // Came in through a page on it: the deepest one that's a parent.
        if let Some(at) = prior.iter().rposition(|p| is_parent(graph, p, id)) {
            let mut chain = prior[..=at].to_vec();
            chain.push(id.to_string());
            return chain;
        }
    }
    shortest(graph, id).unwrap_or_else(|| vec![id.to_string()])
}

/// The shortest chain up to Library, breadth first from `id`, parents in
/// their order (so a tie goes to the first parent).
fn shortest(graph: &Graph, id: &str) -> Option<Vec<String>> {
    let mut up: HashMap<String, String> = HashMap::new();
    let mut queue = VecDeque::from([id.to_string()]);
    let mut seen = HashSet::from([id.to_string()]);
    while let Some(at) = queue.pop_front() {
        if graph.is_top(&at) {
            let mut chain = vec![at.clone()];
            let mut here = at;
            while let Some(child) = up.get(&here) {
                chain.push(child.clone());
                here = child.clone();
            }
            return Some(chain);
        }
        for parent in parents(graph, &at) {
            if seen.insert(parent.to_string()) {
                up.insert(parent.to_string(), at.clone());
                queue.push_back(parent.to_string());
            }
        }
    }
    None
}

/// Levels in: top-level page 0, a topic 1. None for an orphan.
pub fn depth(graph: &Graph, path: &[String]) -> Option<usize> {
    path.first().filter(|p| graph.is_top(p)).map(|_| path.len() - 1)
}

/// The way back down after going up the chain (the scale bar's +): the
/// pages left behind, the nearest on top. Going anywhere else empties it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Down(Vec<String>);

impl Down {
    /// Going up `path` to its page at `at`: the pages below it go on, the
    /// deepest first, so the next one down is on top. What was there stays
    /// under them (up, up again, then down, down).
    pub fn up_to(&mut self, path: &[String], at: usize) {
        for id in path.iter().skip(at + 1).rev() {
            self.0.push(id.clone());
        }
    }

    /// The page + goes to from `focus`: the top, while it's still a child
    /// of `focus`.
    pub fn next<'a>(&'a self, graph: &Graph, focus: &str) -> Option<&'a String> {
        self.0.last().filter(|id| is_parent(graph, focus, id))
    }

    /// Takes the top off, having gone down to it.
    pub fn pop(&mut self) {
        self.0.pop();
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// For this file's tests (private: in the library, a public `len`
    /// wants an `is_empty` too).
    #[cfg(test)]
    fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{self, Kind, Label, Link, Thought, What};

    fn page(id: &str, title: &str) -> Thought {
        Thought {
            id: id.into(),
            title: title.into(),
            kind: if id == graph::ROOT { Kind::Root } else { Kind::Thought },
            label: Label::None,
            question: None,
            proposed: false,
            dates: String::new(),
            body: String::new(),
            sources: Vec::new(),
            path: None,
            what: What::Thing,
            long: false,
            list: false,
            home: false,
            on_lists: Vec::new(),
            label_by_agent: false,
            label_model: None,
            model: None,
            subjects: Vec::new(),
            own_subjects: Vec::new(),
            place: String::new(),
            file: String::new(),
            work: None,
            merge: None,
            stray_fine: false,
            first_subject: None,
            stops: String::new(),
            settles: String::new(),
            custom_kind: None,
            extra_fields: std::collections::BTreeMap::new(),
        }
    }

    /// Pages by id (title = id, capitalised), and `parent > child` links.
    fn graph(links: &[(&str, &str)]) -> Graph {
        let mut g = Graph::default();
        for (a, b) in links {
            for id in [a, b] {
                g.thoughts.entry(id.to_string()).or_insert_with(|| page(id, &id.to_uppercase()));
            }
            g.links.push(Link::plain(a, b, LinkKind::Child));
        }
        g.thoughts.entry(graph::ROOT.into()).or_insert_with(|| page(graph::ROOT, "Library"));
        g
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn library_is_level_none_in() {
        let g = graph(&[("library", "faith")]);
        let p = path(&g, "library", &ids(&["library", "faith"]));
        assert_eq!(p, ids(&["library"]));
        assert_eq!(depth(&g, &p), Some(0));
    }

    #[test]
    fn one_parent_counts_up_to_library() {
        let g = graph(&[("library", "faith"), ("faith", "q"), ("q", "claim")]);
        let p = path(&g, "claim", &[]);
        assert_eq!(p, ids(&["library", "faith", "q", "claim"]));
        assert_eq!(depth(&g, &p), Some(3));
    }

    #[test]
    fn two_parents_take_the_way_you_came_in() {
        // q sits under both faith and method, both one level in; with no
        // way in, the first parent in order (by title) wins.
        let g = graph(&[("library", "faith"), ("library", "method"), ("faith", "q"), ("method", "q")]);
        assert_eq!(path(&g, "q", &[]), ids(&["library", "faith", "q"]), "a tie goes to the first parent (Faith before Method)");
        assert_eq!(path(&g, "q", &ids(&["library", "method"])), ids(&["library", "method", "q"]));
        assert_eq!(path(&g, "q", &ids(&["library", "faith"])), ids(&["library", "faith", "q"]));
        // A jump from somewhere unrelated: the shortest way.
        let g = graph(&[("library", "a"), ("a", "b"), ("b", "q"), ("library", "z"), ("z", "q"), ("library", "x")]);
        assert_eq!(path(&g, "q", &ids(&["library", "x"])), ids(&["library", "z", "q"]));
        // Came in through a deeper page: the longer way is kept.
        assert_eq!(path(&g, "q", &ids(&["library", "a", "b"])), ids(&["library", "a", "b", "q"]));
    }

    #[test]
    fn going_up_cuts_the_chain_and_a_sibling_keeps_it() {
        let g = graph(&[("library", "faith"), ("faith", "q"), ("faith", "r"), ("library", "method"), ("method", "r")]);
        let prior = ids(&["library", "faith", "q"]);
        assert_eq!(path(&g, "faith", &prior), ids(&["library", "faith"]));
        assert_eq!(path(&g, "r", &prior), ids(&["library", "faith", "r"]), "a sibling: in through the shared parent");
    }

    #[test]
    fn a_broken_chain_falls_back_to_the_shortest() {
        let g = graph(&[("library", "faith"), ("faith", "q")]);
        // "method" isn't a page, so the old chain no longer holds.
        assert_eq!(path(&g, "q", &ids(&["library", "method"])), ids(&["library", "faith", "q"]));
    }

    #[test]
    fn an_orphan_is_just_itself() {
        let mut g = graph(&[("library", "faith"), ("lost", "found")]);
        g.links.push(Link::plain("found", "lost", LinkKind::Child));
        let p = path(&g, "found", &ids(&["library", "faith"]));
        assert_eq!(p, ids(&["found"]));
        assert_eq!(depth(&g, &p), None);
    }

    #[test]
    fn down_comes_back_the_way_up_went() {
        let g = graph(&[("library", "faith"), ("faith", "q"), ("q", "claim")]);
        let mut down = Down::default();
        assert_eq!(down.next(&g, "library"), None, "nothing to come down to yet");
        // At claim, up to Library (a tick): q and faith go on.
        down.up_to(&ids(&["library", "faith", "q", "claim"]), 0);
        assert_eq!(down.len(), 3);
        assert_eq!(down.next(&g, "library").map(String::as_str), Some("faith"));
        down.pop();
        assert_eq!(down.next(&g, "faith").map(String::as_str), Some("q"));
        down.pop();
        assert_eq!(down.next(&g, "q").map(String::as_str), Some("claim"));
        down.pop();
        assert_eq!(down.next(&g, "claim"), None);
    }

    #[test]
    fn up_twice_then_down_twice() {
        let g = graph(&[("library", "faith"), ("faith", "q")]);
        let mut down = Down::default();
        down.up_to(&ids(&["library", "faith", "q"]), 1);
        down.up_to(&ids(&["library", "faith"]), 0);
        assert_eq!(down.next(&g, "library").map(String::as_str), Some("faith"));
        down.pop();
        assert_eq!(down.next(&g, "faith").map(String::as_str), Some("q"));
    }

    #[test]
    fn down_needs_the_link_still_there() {
        let mut g = graph(&[("library", "faith"), ("faith", "q")]);
        let mut down = Down::default();
        down.up_to(&ids(&["library", "faith", "q"]), 1);
        // Away somewhere else: the top isn't a child of it.
        assert_eq!(down.next(&g, "library"), None);
        g.links.retain(|l| l.to != "q");
        assert_eq!(down.next(&g, "faith"), None, "unlinked since");
        down.clear();
        assert_eq!(down.len(), 0);
    }
}
