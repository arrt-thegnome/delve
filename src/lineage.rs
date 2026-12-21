//! The lineage view's data (Strands): from a page, every chain of influence
//! links back to a page with no influence parent (a root), oldest first.
//! No drawing here; `scene/lineage/` draws it.
//!
//! - **Strands:** one per chain. A page with two influence parents gives
//!   two strands (every parent shown). Read left to right, the oldest page
//!   first and the page last; a page's start date (`dates.rs`) is never
//!   later than the next one's along a strand.
//! - **The tree under them:** the strands of one page share their later
//!   steps, so they are built as a tree (the page at its root, its parents
//!   under it, in date order); each leaf is a strand's left end. The view
//!   merges a shared step into one tall cell.
//! - **Repeats:** a page already drawn in an earlier strand shows again
//!   (dimmed in the view) and its strand stops there: no endless repeat,
//!   and no loop on a cycle.
//! - **Hubs:** a page with no influence link of its own whose children
//!   carry a cluster (the lineage runs' "where the ideas came from"
//!   pages). Its view is the whole cluster: the strands of every action
//!   linked to it (a page with influence parents and no influence
//!   children), actions in date order.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::graph::{Graph, Known, Label, LinkKind, Push, CARRIERS};

/// The words a step says for a missing word.
pub const KNOWN_UNSAID: &str = "how known unsaid";
pub const CARRIER_UNSAID: &str = "carrier unsaid";
pub const PUSH_UNSAID: &str = "push/pull unsaid";
pub const NO_LABEL: &str = "no label";
/// What a root's strand end says where the page has no `stops:` line of
/// its own. Every view asks `stop_words`, never this (a test holds it).
pub const ROOT_STOP: &str = "no earlier influence link in the library";

/// Why a root's line stops (step 6.9): the page's own `stops:` line, or
/// `ROOT_STOP` where it has none (or there's no such page: `""` asks for
/// the general sentence).
pub fn stop_words<'a>(graph: &'a Graph, id: &str) -> &'a str {
    graph.get(id).map(|t| t.stops.as_str()).filter(|s| !s.is_empty()).unwrap_or(ROOT_STOP)
}
/// What a repeat says: a page whose lines are drawn above, or a root
/// already drawn above.
pub const REPEAT_STOP: &str = "its own lines are drawn above";
pub const SEEN_ROOT_STOP: &str = "also a root above";
/// Why L does nothing on a page with no influence link and no cluster.
pub const NO_LINKS: &str = "No influence links here";

/// One influence link as the view says it: its four words.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct Step {
    pub known: Option<Known>,
    pub via: Vec<String>,
    pub push: Option<Push>,
    pub label: Label,
    pub by_agent: bool,
}

impl Step {
    /// The four words, in order: how it's known, the carriers, pushed or
    /// pulled, the label ("AGENT SAYS …" while it's an agent's). Each says
    /// so when it's missing.
    pub fn words(&self) -> [String; 4] {
        let known = self.known.map_or(KNOWN_UNSAID, Known::word).to_string();
        let via = if self.via.is_empty() { CARRIER_UNSAID.to_string() } else { self.via.iter().map(|v| format!("via {v}")).collect::<Vec<_>>().join(" · ") };
        let push = self.push.map_or(PUSH_UNSAID, Push::word).to_string();
        let label = match self.label {
            Label::None => NO_LABEL.to_string(),
            label if self.by_agent => format!("AGENT SAYS {}", label.word()),
            label => label.word().to_string(),
        };
        [known, via, push, label]
    }

    /// The step as one sentence, for Just changed and a pointed-at line.
    pub fn sentence(&self) -> String {
        self.words().join(", ")
    }

    /// Joins another side's writing of the same link, as the map does
    /// (`Graph::neighbours`): two different labels are DISPUTED.
    fn merge(&mut self, link: &crate::graph::Link) {
        if self.label == Label::None {
            self.label = link.label;
            self.by_agent = link.label_by_agent;
        } else if link.label != Label::None && link.label != self.label {
            self.label = Label::Disputed;
            self.by_agent |= link.label_by_agent;
        } else {
            self.by_agent |= link.label_by_agent && link.label != Label::None;
        }
        if self.known.is_none() {
            self.known = link.known;
        }
        for carrier in &link.via {
            if !self.via.contains(carrier) {
                self.via.push(carrier.clone());
            }
        }
        if link.push.contains(&Push::Pushed) {
            self.push = Some(Push::Pushed);
        } else if link.push.contains(&Push::Pulled) && self.push.is_none() {
            self.push = Some(Push::Pulled);
        }
    }
}

/// Why a strand stops at its left end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum End {
    /// A page with no influence parent.
    Root,
    /// A page already drawn above, with its own lines there.
    Repeat,
    /// A root already drawn above.
    SeenRoot,
}

impl End {
    pub fn words(self) -> &'static str {
        match self {
            End::Root => ROOT_STOP,
            End::Repeat => REPEAT_STOP,
            End::SeenRoot => SEEN_ROOT_STOP,
        }
    }
}

/// A page in the tree: the step from it to the later page it leads to
/// (None for the tree's own page), the earlier pages behind it (date
/// order), and, on a leaf, why its strand stops.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Node {
    pub id: String,
    pub step: Option<Step>,
    pub kids: Vec<Node>,
    pub end: Option<End>,
}

impl Node {
    /// How many strands run through it (its leaves).
    pub fn rows(&self) -> usize {
        if self.kids.is_empty() {
            1
        } else {
            self.kids.iter().map(Node::rows).sum()
        }
    }

    /// How many steps deep it goes.
    pub fn depth(&self) -> usize {
        self.kids.iter().map(|k| 1 + k.depth()).max().unwrap_or(0)
    }

    /// Its strands, top to bottom, as (pages oldest first, steps, end).
    fn strands(&self, out: &mut Vec<(Vec<String>, Vec<Step>, End)>) {
        if let Some(end) = self.end {
            out.push((vec![self.id.clone()], Vec::new(), end));
            return;
        }
        for kid in &self.kids {
            let mut mine = Vec::new();
            kid.strands(&mut mine);
            for (mut pages, mut steps, end) in mine {
                pages.push(self.id.clone());
                steps.push(kid.step.clone().unwrap_or_default());
                out.push((pages, steps, end));
            }
        }
    }

    /// Every step in it once, in the order drawn: (earlier, later, step).
    fn links(&self, seen: &mut BTreeSet<(String, String)>, out: &mut Vec<(String, String, Step)>) {
        for kid in &self.kids {
            if seen.insert((kid.id.clone(), self.id.clone())) {
                out.push((kid.id.clone(), self.id.clone(), kid.step.clone().unwrap_or_default()));
            }
            kid.links(seen, out);
        }
    }

    fn ids(&self, out: &mut BTreeSet<String>) {
        out.insert(self.id.clone());
        for kid in &self.kids {
            kid.ids(out);
        }
    }
}

/// One strand: pages oldest first (the action last), the step between
/// each two, why it stops, and which action's it is.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Strand {
    pub pages: Vec<String>,
    pub steps: Vec<Step>,
    pub end: End,
    pub action: usize,
}

/// A page in the small window's list: its id and the steps into it, each
/// from its earlier page (date order).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ListPage {
    pub id: String,
    pub lines: Vec<(String, Step)>,
}

/// The counts the top bar and Just changed say.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Tally {
    pub pushed: usize,
    pub pulled: usize,
    pub unsaid: usize,
    pub own_words: usize,
    pub exposure: usize,
    pub inference: usize,
    pub known_unsaid: usize,
    /// Each carrier and its count, in `CARRIERS` order (others after, as
    /// written), only those that occur.
    pub carriers: Vec<(String, usize)>,
    pub carrier_unsaid: usize,
}

/// The lineage of one page, or one hub's cluster.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Lineage {
    pub centre: String,
    /// The centre is a hub: `trees` are its actions'.
    pub hub: bool,
    pub trees: Vec<Node>,
    /// Every influence link in the view once: (earlier, later, step).
    pub links: Vec<(String, String, Step)>,
    /// The pages with no influence parent, date order.
    pub roots: Vec<String>,
    /// Every page in the view, date order.
    pub pages: Vec<String>,
    /// Each page's start (`start_of`), read once.
    #[serde(skip)]
    starts: BTreeMap<String, (i32, u8)>,
    /// Influence links to or from a page in the view that run backward
    /// in time (a later page as the earlier one's influence: scan's
    /// problem). Not drawn; said in words.
    pub backward: usize,
}

/// The graph's influence links, read once.
#[derive(Debug, Default)]
pub struct Influence {
    /// Each page's influence parents, and children, in date order.
    parents: BTreeMap<String, Vec<String>>,
    children: BTreeMap<String, Vec<String>>,
    /// (earlier, later): the link's words, both sides' writing joined.
    steps: BTreeMap<(String, String), Step>,
    /// (influence, influenced) pairs whose influence starts after the page
    /// it influenced (scan's problem): left out of the strands.
    backward: Vec<(String, String)>,
}

impl Influence {
    pub fn of(graph: &Graph) -> Influence {
        let exists = |id: &str| graph.thoughts.contains_key(id);
        let all: BTreeSet<(String, String)> = graph
            .links
            .iter()
            .filter(|l| l.kind == LinkKind::Child && l.influence && l.from != l.to && exists(&l.from) && exists(&l.to))
            .map(|l| (l.from.clone(), l.to.clone()))
            .collect();
        // A link that runs backward in time (scan's own test,
        // `When::starts_after`) can't be drawn oldest first: left out.
        let when = |id: &str| graph.get(id).and_then(|t| crate::dates::parse(&t.dates));
        let runs_backward = |(from, to): &(String, String)| matches!((when(from), when(to)), (Some(a), Some(b)) if a.starts_after(&b));
        type Pairs = BTreeSet<(String, String)>;
        let (backward, pairs): (Pairs, Pairs) = all.into_iter().partition(runs_backward);
        let backward: Vec<(String, String)> = backward.into_iter().collect();
        let mut steps: BTreeMap<(String, String), Step> = BTreeMap::new();
        for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child) {
            let key = (link.from.clone(), link.to.clone());
            if pairs.contains(&key) {
                steps.entry(key).or_default().merge(link);
            }
        }
        let mut parents: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (from, to) in &pairs {
            parents.entry(to.clone()).or_default().push(from.clone());
            children.entry(from.clone()).or_default().push(to.clone());
        }
        for list in parents.values_mut().chain(children.values_mut()) {
            list.sort_by_cached_key(|id| (start_of(graph, id), id.clone()));
        }
        Influence { parents, children, steps, backward }
    }

    /// True when `id` has an influence link to or from it.
    pub fn linked(&self, id: &str) -> bool {
        self.parents.contains_key(id) || self.children.contains_key(id)
    }

    /// A page's influence parents, oldest first (a backward link left out):
    /// empty on a root.
    pub fn parents_of(&self, id: &str) -> &[String] {
        self.parents.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// An action: a page with influence parents and no influence children.
    fn action(&self, id: &str) -> bool {
        self.parents.contains_key(id) && !self.children.contains_key(id)
    }

    /// The actions linked to `id` by any link (parent, child or jump,
    /// either way), date order.
    fn actions_near(&self, graph: &Graph, id: &str) -> Vec<String> {
        let mut near = BTreeSet::new();
        for link in &graph.links {
            let other = if link.from == id {
                &link.to
            } else if link.to == id {
                &link.from
            } else {
                continue;
            };
            if other != id && graph.thoughts.contains_key(other) && self.action(other) {
                near.insert(other.clone());
            }
        }
        let mut near: Vec<String> = near.into_iter().collect();
        near.sort_by_cached_key(|n| (start_of(graph, n), n.clone()));
        near
    }

    /// A hub: no influence link of its own, and its children carry its
    /// cluster (the strands of the actions linked to it): most of the
    /// cluster's root pages, and at least two, are pages under it (plain
    /// children). Measured on the library, Dec 2 2026: the three lineage
    /// hubs have 6 of 8, 3 of 3 and 4 of 5; the next pages have 2 of 4 and
    /// 1 of 1.
    fn is_hub(&self, graph: &Graph, id: &str) -> bool {
        if self.linked(id) {
            return false;
        }
        let actions = self.actions_near(graph, id);
        if actions.is_empty() {
            return false;
        }
        let mut seen = HashSet::new();
        let mut ids = BTreeSet::new();
        for action in &actions {
            self.grow(action, None, &mut seen).ids(&mut ids);
        }
        let roots: Vec<&String> = ids.iter().filter(|p| !self.parents.contains_key(p.as_str())).collect();
        let under: BTreeSet<&String> = graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == id).map(|l| &l.to).collect();
        let carried = roots.iter().filter(|r| under.contains(*r)).count();
        carried >= 2 && carried * 2 > roots.len()
    }

    /// The hubs in the library: pages with no influence link whose
    /// children carry a cluster, by id.
    pub fn hubs(&self, graph: &Graph) -> Vec<String> {
        let candidates: BTreeSet<&String> = graph.links.iter().filter(|l| l.kind == LinkKind::Child && self.linked(&l.to) && !self.linked(&l.from) && graph.thoughts.contains_key(&l.from)).map(|l| &l.from).collect();
        candidates.into_iter().filter(|id| self.is_hub(graph, id)).cloned().collect()
    }

    /// The tree from `id` back to its roots; `seen` holds the pages drawn
    /// so far (a page seen again stops there).
    fn grow(&self, id: &str, step: Option<Step>, seen: &mut HashSet<String>) -> Node {
        let parents = self.parents.get(id).map(Vec::as_slice).unwrap_or(&[]);
        let first = seen.insert(id.to_string());
        let end = match (first, parents.is_empty()) {
            (false, true) => Some(End::SeenRoot),
            (false, false) => Some(End::Repeat),
            (true, true) => Some(End::Root),
            (true, false) => None,
        };
        let kids = if end.is_none() {
            parents.iter().map(|p| self.grow(p, Some(self.steps.get(&(p.clone(), id.to_string())).cloned().unwrap_or_default()), seen)).collect()
        } else {
            Vec::new()
        };
        Node { id: id.to_string(), step, kids, end }
    }
}

/// Why L can't open the view on `id`, or None when it can.
pub fn refusal(graph: &Graph, influence: &Influence, id: &str) -> Option<&'static str> {
    if influence.linked(id) || influence.is_hub(graph, id) {
        None
    } else {
        Some(NO_LINKS)
    }
}

/// A title's short form, as the mock-up's top bar and list say it: the
/// part before its first colon, when that's under 64 characters.
pub fn short(title: &str) -> &str {
    match title.find(':') {
        Some(at) if at > 0 && at < 64 => &title[..at],
        _ => title,
    }
}

impl Lineage {
    /// The view from `id`: its strands, or a hub's cluster. None when it
    /// has neither (`refusal`).
    pub fn build(graph: &Graph, influence: &Influence, id: &str) -> Option<Lineage> {
        graph.thoughts.get(id)?;
        let (hub, targets) = if influence.linked(id) {
            (false, vec![id.to_string()])
        } else if influence.is_hub(graph, id) {
            (true, influence.actions_near(graph, id))
        } else {
            return None;
        };
        let mut seen = HashSet::new();
        let trees: Vec<Node> = targets.iter().map(|t| influence.grow(t, None, &mut seen)).collect();
        let mut links = Vec::new();
        let mut pairs = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for tree in &trees {
            tree.links(&mut pairs, &mut links);
            tree.ids(&mut ids);
        }
        let mut pages: Vec<String> = ids.into_iter().collect();
        pages.sort_by_cached_key(|p| (start_of(graph, p), p.clone()));
        let roots = pages.iter().filter(|p| !influence.parents.contains_key(p.as_str())).cloned().collect();
        let starts: BTreeMap<String, (i32, u8)> = pages.iter().map(|p| (p.clone(), start_of(graph, p))).collect();
        let backward = influence.backward.iter().filter(|(a, b)| starts.contains_key(a) || starts.contains_key(b)).count();
        Some(Lineage { centre: id.to_string(), hub, trees, links, roots, pages, starts, backward })
    }

    /// The backward links in words, where there are any.
    pub fn backward_words(&self) -> Option<String> {
        match self.backward {
            0 => None,
            1 => Some("1 link runs backward in time, not drawn (scan flags it)".to_string()),
            n => Some(format!("{n} links run backward in time, not drawn (scan flags them)")),
        }
    }

    /// Every strand, top to bottom (tree by tree).
    pub fn strands(&self) -> Vec<Strand> {
        let mut out = Vec::new();
        for (action, tree) in self.trees.iter().enumerate() {
            let mut mine = Vec::new();
            tree.strands(&mut mine);
            out.extend(mine.into_iter().map(|(pages, steps, end)| Strand { pages, steps, end, action }));
        }
        out
    }

    pub fn tally(&self) -> Tally {
        Tally::of(self.links.iter().map(|(_, _, s)| s))
    }
}

impl Tally {
    /// The counts of some steps (a lineage's, or the timeline layer's
    /// drawn lines, 6.8b).
    pub fn of<'a>(steps: impl IntoIterator<Item = &'a Step>) -> Tally {
        let mut t = Tally::default();
        let mut carried: BTreeMap<String, usize> = BTreeMap::new();
        for step in steps {
            match step.push {
                Some(Push::Pushed) => t.pushed += 1,
                Some(Push::Pulled) => t.pulled += 1,
                None => t.unsaid += 1,
            }
            match step.known {
                Some(Known::OwnWords) => t.own_words += 1,
                Some(Known::Exposure) => t.exposure += 1,
                Some(Known::Inference) => t.inference += 1,
                None => t.known_unsaid += 1,
            }
            if step.via.is_empty() {
                t.carrier_unsaid += 1;
            }
            for v in &step.via {
                *carried.entry(v.clone()).or_default() += 1;
            }
        }
        for c in CARRIERS {
            if let Some(n) = carried.remove(c) {
                t.carriers.push((c.to_string(), n));
            }
        }
        t.carriers.extend(carried);
        t
    }
}

impl Lineage {
    /// The small window's list: every page, oldest first, with its lines in.
    pub fn list(&self) -> Vec<ListPage> {
        list_of(&self.pages, &self.links, |id| self.starts.get(id).copied().unwrap_or((i32::MAX, 0)))
    }

    /// A page's start, as read when the view was built.
    pub fn start(&self, id: &str) -> (i32, u8) {
        self.starts.get(id).copied().unwrap_or((i32::MAX, 0))
    }

    /// On a hub: whether any of its roots is a root in another hub's
    /// cluster, and whether any page is in two, said in words.
    pub fn shared_note(&self, graph: &Graph, influence: &Influence) -> Option<String> {
        if !self.hub {
            return None;
        }
        let others: Vec<Lineage> = influence.hubs(graph).iter().filter(|h| **h != self.centre).filter_map(|h| Lineage::build(graph, influence, h)).collect();
        let n = self.roots.len();
        let roots_word = if n == 1 { "1 root page".to_string() } else { format!("{n} root pages") };
        if others.is_empty() {
            return Some(format!("NO OTHER CLUSTER. No other hub in the library has a cluster to share this one's {roots_word} with."));
        }
        let other_roots: BTreeSet<&String> = others.iter().flat_map(|o| &o.roots).collect();
        let other_pages: BTreeSet<&String> = others.iter().flat_map(|o| &o.pages).collect();
        let shared = self.roots.iter().filter(|r| other_roots.contains(r)).count();
        let in_two = self.pages.iter().filter(|p| other_pages.contains(p)).count();
        let names: Vec<String> = others.iter().map(|o| graph.get(&o.centre).map_or(o.centre.clone(), |t| short(&t.title).to_string())).collect();
        let named = match names.len() {
            1 => names[0].clone(),
            k if k <= 3 => format!("{} or {}", names[..k - 1].join(", "), names[k - 1]),
            k => format!("any of the {k} other hubs' clusters"),
        };
        let pages = match in_two {
            0 => "no page is in two clusters".to_string(),
            1 => "1 page is in two clusters".to_string(),
            k => format!("{k} pages are in two clusters"),
        };
        Some(match shared {
            0 => format!("NO SHARED ROOT. None of this cluster's {roots_word} is a root in {named}, and {pages}."),
            1 => format!("1 SHARED ROOT. 1 of this cluster's {roots_word} is a root in {named}, and {pages}."),
            k => format!("{k} SHARED ROOTS. {k} of this cluster's {roots_word} are roots in {named}, and {pages}."),
        })
    }
}

impl Tally {
    /// The top bar's counts: "PUSHED 0 · PULLED 6 · UNSAID 7".
    pub fn push_line(&self) -> String {
        format!("PUSHED {} · PULLED {} · UNSAID {}", self.pushed, self.pulled, self.unsaid)
    }

    /// Just changed's line: "How known: own-words 9 · exposure 4 ·
    /// inference 0. Carried: book 10 · institution 2." A missing how-known
    /// word is counted too, where there is one (scan warns on it); an
    /// unsaid carrier isn't, as in the mock-up (the steps say it).
    pub fn known_line(&self) -> String {
        let unsaid = |n: usize| if n > 0 { format!(" · unsaid {n}") } else { String::new() };
        let carried: Vec<String> = self.carriers.iter().map(|(c, n)| format!("{c} {n}")).collect();
        let carried = if carried.is_empty() { "none".to_string() } else { carried.join(" · ") };
        format!("How known: own-words {} · exposure {} · inference {}{}. Carried: {carried}.", self.own_words, self.exposure, self.inference, unsaid(self.known_unsaid))
    }
}

/// The small window's list of `pages` (each once, oldest first by
/// `start`, then id), each with its lines in from `links`, earliest
/// parent first: the lineage view's, and the timeline layer's (6.8b).
pub fn list_of(pages: &[String], links: &[(String, String, Step)], start: impl Fn(&str) -> (i32, u8)) -> Vec<ListPage> {
    let mut order: Vec<&String> = Vec::new();
    for p in pages {
        if !order.contains(&p) {
            order.push(p);
        }
    }
    order.sort_by_cached_key(|p| (start(p), (*p).clone()));
    order
        .into_iter()
        .map(|p| {
            let mut lines: Vec<(String, Step)> = links.iter().filter(|(_, to, _)| to == p).map(|(from, _, s)| (from.clone(), s.clone())).collect();
            lines.sort_by_cached_key(|(from, _)| (start(from), from.clone()));
            ListPage { id: p.clone(), lines }
        })
        .collect()
}

/// A page's start, to order by: (year, month); undated pages last.
pub fn start_of(graph: &Graph, id: &str) -> (i32, u8) {
    graph.get(id).and_then(|t| crate::dates::parse(&t.dates)).map_or((i32::MAX, 0), |w| (w.start.year, w.start.month.unwrap_or(0)))
}

/// Writes the test library the lineage tests, shots and walks use into
/// `dir` (a fresh folder): a small Bernays cluster with its hub, a second
/// hub, a cycle, and a page with no influence link.
#[doc(hidden)]
pub fn write_fixture(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("pages"))?;
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n")?;
    let page = |title: &str, when: &str, kind: &str, extra: &str| format!("---\ntitle: {title}\nkind: {kind}\nwhen: {when}\n{extra}---\nText.\n");
    let i = |id: &str, words: &str| format!("  - {id} | influence | {words}\n");
    let pages = [
        ("topic", "---\ntitle: Ideas\nparents:\n  - library\n---\nA topic.\n".to_string()),
        ("hub", page("Bernays and public relations: where the ideas came from", "1895–1990", "question\nstate: answered", "parents:\n  - topic\njumps:\n  - prop\n  - torch | DISPUTED\n  - cpi | DOCUMENTED\n")),
        ("crowd", page("Crowd psychology: a crowd has one mind, moved by suggestion (Le Bon, 1895)", "1895", "position", "parents:\n  - hub\n")),
        ("hidden", page("Hidden motives: people act on desires they hide from themselves", "1900–1929", "position", "parents:\n  - hub\n  - aside\n")),
        // Not a hub: one of its cluster's three roots is under it.
        ("aside", page("Smoking and advertising", "1920–1950", "thing", "parents:\n  - topic\njumps:\n  - torch\n")),
        ("herd", page("Herd instinct: people are herd animals (Trotter, 1908–1916)", "1908–1916", "position", &format!("parents:\n  - hub\n{}", i("crowd", "own-words | via book | pulled | DOCUMENTED | 1")))),
        ("war", page("The war of words: public opinion is a front in war", "1917–1920", "position", "parents:\n  - hub\n")),
        ("manuf", page("The manufacture of consent: people act on the pictures in their heads (Lippmann, 1922)", "1922", "position", &format!("parents:\n  - hub\n{}{}{}", i("herd", "exposure | via book | DISPUTED | 1"), i("war", "exposure | via book | DISPUTED | 1"), i("crowd", "exposure | via book | DISPUTED | 1")))),
        ("eng", page("The engineering of consent: experts can shape a group's opinion", "1923–1947", "position", &format!("parents:\n  - hub\n{}{}{}{}", i("herd", "own-words | via book | pulled | DOCUMENTED | 1"), i("war", "own-words | via institution | DOCUMENTED | 2"), i("manuf", "own-words | via book | pulled | DOCUMENTED | 1, 3"), i("hidden", "exposure | via book | DISPUTED | 1")))),
        ("prop", page("Propaganda (Bernays, 1928)", "1928", "work", &format!("parents:\n{}{}{}{}{}", i("crowd", "own-words | via book | pulled | DOCUMENTED | 2"), i("herd", "own-words | via book | pulled | DOCUMENTED | 2"), i("war", "own-words | via institution | DOCUMENTED | 2"), i("hidden", "own-words | via book | pulled | DOCUMENTED | 2"), i("eng", "own-words | DOCUMENTED | 2")))),
        ("torch", page("Torches of Freedom: Bernays staged women smoking in the 1929 parade", "1929", "claim", &format!("parents:\n{}{}", i("eng", "inference | via money | pushed | agent: DISPUTED | 1, 2"), i("hidden", "inference | via meeting | DISPUTED | 1, 2")))),
        // A link that runs backward in time (scan flags it): late starts
        // after cpi, so the view doesn't draw it, and counts it.
        ("cpi", page("Bernays ran the CPI's export service (1917–1919)", "1917–1919", "claim", &format!("parents:\n{}{}", i("war", "own-words | via institution | pushed | DOCUMENTED | 1"), i("late", "inference | DISPUTED")))),
        ("late", page("A later reading of the CPI", "2000", "position", "parents:\n  - topic\n")),
        ("hub2", page("Feedback: where the ideas came from", "1868–1948", "question\nstate: answered", "parents:\n  - topic\njumps:\n  - wiener\n")),
        ("gov", page("Maxwell's On Governors (1868)", "1868", "claim", "parents:\n  - hub2\n")),
        ("teleo", page("Teleology: explaining behaviour by its goal", "c. 350 BC", "position", "parents:\n  - hub2\n")),
        ("wiener", page("Wiener named cybernetics (1948)", "1948", "claim", &format!("parents:\n{}{}", i("gov", "own-words | via book | DOCUMENTED | 1"), i("teleo", "inference | DISPUTED")))),
        ("cyc1", page("Loop one", "1950", "position", &format!("parents:\n  - topic\n{}", i("cyc2", "inference | DISPUTED")))),
        ("cyc2", page("Loop two", "1950", "position", &format!("parents:\n{}", i("cyc1", "inference | DISPUTED")))),
        ("loopkid", page("After the loop", "1960", "claim", &format!("parents:\n{}", i("cyc1", "exposure | DISPUTED")))),
        ("plain", page("A plain page", "1990", "claim", "parents:\n  - topic\n")),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::unmade(&format!("lineage-{name}"));
        write_fixture(&dir).unwrap();
        dir
    }

    fn view(name: &str, id: &str) -> (Graph, Influence, Lineage) {
        let graph = crate::graph::load(&library(name));
        let influence = Influence::of(&graph);
        let lineage = Lineage::build(&graph, &influence, id).unwrap_or_else(|| panic!("no lineage on {id}"));
        (graph, influence, lineage)
    }

    /// Rule 1: every chain back to a root, one strand per chain; a page
    /// with two influence parents gives two strands.
    #[test]
    fn strands_are_every_chain_back_one_per_chain() {
        let (_, _, l) = view("chains", "manuf");
        let strands: Vec<Vec<String>> = l.strands().into_iter().map(|s| s.pages).collect();
        // manuf's three parents, oldest first: crowd, herd (itself from
        // crowd, drawn above: a repeat), war.
        assert_eq!(strands, vec![vec!["crowd".to_string(), "manuf".into()], vec!["crowd".into(), "herd".into(), "manuf".into()], vec!["war".into(), "manuf".into()]]);
        // Two parents, two strands.
        let (_, _, torch) = view("two", "torch");
        assert_eq!(torch.trees[0].kids.len(), 2);
        assert!(torch.strands().len() >= 2);
        // Propaganda: ten strands, thirteen lines, three roots.
        let (_, _, p) = view("prop", "prop");
        assert_eq!(p.strands().len(), 10);
        assert_eq!(p.links.len(), 13);
        assert_eq!(p.roots, vec!["crowd".to_string(), "hidden".into(), "war".into()]);
        // Each strand's steps sit between its pages.
        for s in p.strands() {
            assert_eq!(s.steps.len() + 1, s.pages.len());
            assert_eq!(s.pages.last().map(String::as_str), Some("prop"));
        }
    }

    /// Rule 2: oldest first along every strand.
    #[test]
    fn each_strand_reads_oldest_first() {
        for (name, id) in [("old-prop", "prop"), ("old-torch", "torch"), ("old-hub", "hub")] {
            let (g, _, l) = view(name, id);
            for s in l.strands() {
                for pair in s.pages.windows(2) {
                    assert!(start_of(&g, &pair[0]) <= start_of(&g, &pair[1]), "{} after {} on {id}", pair[0], pair[1]);
                }
            }
        }
    }

    /// Rule 3: each step's four words, a missing one said in words, and
    /// AGENT SAYS before an agent's label.
    #[test]
    fn a_steps_words_say_all_four() {
        let (_, _, l) = view("words", "torch");
        let step = |from: &str| l.links.iter().find(|(a, b, _)| a == from && b == "torch").map(|(_, _, s)| s.words()).unwrap();
        assert_eq!(step("eng"), ["inference".to_string(), "via money".into(), "pushed".into(), "AGENT SAYS DISPUTED".into()]);
        assert_eq!(step("hidden"), ["inference".to_string(), "via meeting".into(), PUSH_UNSAID.into(), "DISPUTED".into()]);
        let (_, _, p) = view("words-prop", "prop");
        let eng = p.links.iter().find(|(a, b, _)| a == "eng" && b == "prop").unwrap().2.words();
        assert_eq!(eng, ["own-words".to_string(), CARRIER_UNSAID.into(), PUSH_UNSAID.into(), "DOCUMENTED".into()]);
        let bare = Step::default().words();
        assert_eq!(bare, [KNOWN_UNSAID.to_string(), CARRIER_UNSAID.into(), PUSH_UNSAID.into(), NO_LABEL.into()]);
        let two = Step { known: Some(Known::OwnWords), via: vec!["meeting".into(), "institution".into()], push: Some(Push::Pulled), label: Label::False, by_agent: false };
        assert_eq!(two.words(), ["own-words".to_string(), "via meeting · via institution".into(), "pulled".into(), "FALSE".into()]);
    }

    /// Rule 4: a page drawn above shows again and its strand stops there;
    /// a cycle ends, it doesn't loop.
    #[test]
    fn a_repeat_stops_its_strand_and_a_cycle_ends() {
        let (_, _, p) = view("repeat", "prop");
        let strands = p.strands();
        let herd_again = strands.iter().find(|s| s.pages.first().map(String::as_str) == Some("herd")).expect("herd repeats");
        assert_eq!(herd_again.end, End::Repeat);
        assert_eq!(End::Repeat.words(), REPEAT_STOP);
        // Every page's lines are drawn once: a repeat has no kids.
        let mut expanded = HashSet::new();
        fn walk(n: &Node, expanded: &mut HashSet<String>) {
            if !n.kids.is_empty() {
                assert!(expanded.insert(n.id.clone()), "{} drawn twice", n.id);
            }
            for k in &n.kids {
                walk(k, expanded);
            }
        }
        walk(&p.trees[0], &mut expanded);
        let (_, _, c) = view("cycle", "loopkid");
        let s = c.strands();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].pages, vec!["cyc1".to_string(), "cyc2".into(), "cyc1".into(), "loopkid".into()]);
        assert_eq!(s[0].end, End::Repeat);
    }

    /// Rule 5: a strand that reaches a root says the line stops there.
    #[test]
    fn a_roots_strand_says_it_stops() {
        let (_, _, p) = view("roots", "prop");
        let first = &p.strands()[0];
        assert_eq!(first.pages, vec!["crowd".to_string(), "prop".into()]);
        assert_eq!(first.end, End::Root);
        assert_eq!(End::Root.words(), ROOT_STOP);
        assert_eq!(End::SeenRoot.words(), SEEN_ROOT_STOP);
        // Every strand ends at a root, a root seen above, or a repeat.
        assert!(p.strands().iter().filter(|s| s.end == End::Root).count() == 3);
    }

    /// Rule 6: a hub shows its whole cluster, every action's strands,
    /// actions in date order.
    #[test]
    fn a_hub_shows_its_whole_cluster() {
        let (g, inf, h) = view("hub", "hub");
        assert!(h.hub);
        let actions: Vec<&str> = h.trees.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(actions, vec!["cpi", "prop", "torch"]);
        assert_eq!(h.links.len(), 16);
        assert_eq!(inf.hubs(&g), vec!["hub".to_string(), "hub2".into()]);
        assert!(refusal(&g, &inf, "hub").is_none());
        // A page with only one of its cluster's roots under it isn't a hub.
        assert_eq!(refusal(&g, &inf, "aside"), Some(NO_LINKS));
        let note = h.shared_note(&g, &inf).unwrap();
        assert!(note.starts_with("NO SHARED ROOT."), "{note}");
        assert!(note.contains("Feedback"), "{note}");
        // A page in the cluster isn't a hub: its own lineage.
        let (_, _, p) = view("hub-prop", "prop");
        assert!(!p.hub);
        assert!(p.shared_note(&g, &inf).is_none());
    }

    /// Rule 7: the top bar's push counts and Just changed's how-known and
    /// carrier counts.
    #[test]
    fn the_counts_match_the_mock_up() {
        let (_, _, p) = view("counts", "prop");
        let t = p.tally();
        assert_eq!((t.pushed, t.pulled, t.unsaid), (0, 6, 7));
        assert_eq!(t.push_line(), "PUSHED 0 · PULLED 6 · UNSAID 7");
        assert_eq!(t.known_line(), "How known: own-words 9 · exposure 4 · inference 0. Carried: book 10 · institution 2.");
        let (_, _, h) = view("counts-hub", "hub");
        let t = h.tally();
        assert_eq!((t.pushed, t.pulled, t.unsaid), (2, 6, 8));
        assert_eq!(t.known_line(), "How known: own-words 10 · exposure 4 · inference 2. Carried: book 10 · meeting 1 · money 1 · institution 3.");
    }

    /// Rule 9's data: no influence link and no cluster, no view.
    #[test]
    fn a_page_with_no_influence_link_has_no_view() {
        let graph = crate::graph::load(&library("none"));
        let inf = Influence::of(&graph);
        assert_eq!(refusal(&graph, &inf, "plain"), Some(NO_LINKS));
        assert!(Lineage::build(&graph, &inf, "plain").is_none());
        assert!(refusal(&graph, &inf, "crowd").is_none(), "a root has a link from it");
    }

    /// Rule 10's data: each page oldest first, with its lines in.
    #[test]
    fn the_list_is_every_page_oldest_first_with_its_lines_in() {
        let (g, _, p) = view("list", "prop");
        let list = p.list();
        let ids: Vec<&str> = list.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, vec!["crowd", "hidden", "herd", "war", "manuf", "eng", "prop"]);
        for w in list.windows(2) {
            assert!(start_of(&g, &w[0].id) <= start_of(&g, &w[1].id));
        }
        let prop = list.last().unwrap();
        let froms: Vec<&str> = prop.lines.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(froms, vec!["crowd", "hidden", "herd", "war", "eng"]);
        assert!(list[0].lines.is_empty());
        let total: usize = list.iter().map(|x| x.lines.len()).sum();
        assert_eq!(total, 13);
    }

    /// Rule 2 on a library that isn't clean: an influence link from a
    /// later page to an earlier one (scan's problem) isn't drawn as a
    /// step; the view counts it, in words.
    #[test]
    fn a_backward_link_isnt_drawn_and_is_counted() {
        let (g, _, cpi) = view("back-cpi", "cpi");
        assert!(!cpi.pages.iter().any(|p| p == "late"), "{:?}", cpi.pages);
        for s in cpi.strands() {
            for pair in s.pages.windows(2) {
                assert!(start_of(&g, &pair[0]) <= start_of(&g, &pair[1]), "{} after {}", pair[0], pair[1]);
            }
        }
        assert_eq!(cpi.backward, 1);
        assert_eq!(cpi.backward_words().as_deref(), Some("1 link runs backward in time, not drawn (scan flags it)"));
        // The hub's cluster holds cpi: the same link, counted once.
        let (_, _, hub) = view("back-hub", "hub");
        assert!(!hub.pages.iter().any(|p| p == "late"));
        assert_eq!(hub.backward, 1);
        // A clean view says nothing.
        let (_, _, prop) = view("back-prop", "prop");
        assert_eq!(prop.backward, 0);
        assert_eq!(prop.backward_words(), None);
    }
}
