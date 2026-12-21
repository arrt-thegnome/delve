//! The library's health, from a `Graph`: what the gardener works from
//! (`docs/reference/agents-and-cli.md`, "The gardener"). No window code:
//! `delve health`, `delve dupes` and `delve strays` print it, the
//! gardener's run carries it in its message, and the window's health
//! panel draws it.
//!
//! **The API.** `health(graph, now, added)` gives a `Health`:
//! - `pages`, `links`: how many pages (not the root) and links.
//! - `topics`: each topic (a child of the root, the README's topics) with
//!   how many pages sit under it at any depth (a page under two topics
//!   counts in both), largest first; `untopiced` counts the pages under no
//!   topic.
//! - `biggest`: the `BIGGEST` buses, most children first (then jumps):
//!   each a `Bus` (page, children, jumps, how many children are agents').
//! - `hot`: every page with more than `graph::LONG_BUS` children (the same
//!   9 the die folds at), most first, each with its children's ids.
//! - `orphans`: pages with no link at all, except the root and topics.
//! - `dupes`: likely duplicates (`dupes`), best first, each saying why.
//! - `strays`: claims, hunches and positions with no question or work
//!   above them (`strays`).
//! - `agent_pages`: pages still `from: agent`; `agent_labels`: agent labels
//!   waiting; `merges`: merge marks waiting (`Graph::merges`).
//! - `growth`: pages added in the `WEEK` before `now`, by agents (a page
//!   still `from: agent`, or one with `model:`) and by the user; None when the
//!   dates aren't known (no git). `added` is (page id, when it was first
//!   added): `sync::pages_added` reads it from git, tests pass it in.
//!
//! `Health::lines` is the plain text (`delve health`), `Health::json` the
//! same as JSON (`--json`, the panel), and `Health::garden_lines` the
//! tight lines the gardener's message carries (fuller lists, still capped).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

use crate::graph::{self, Graph, Kind, LinkKind, Thought, What};
use crate::matching;

/// How many of the biggest buses the report lists.
pub const BIGGEST: usize = 5;
/// "This week": the days growth counts back from now.
pub const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);

/// A page, by id and title.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Named {
    pub id: String,
    pub title: String,
}

impl Named {
    fn of(t: &Thought) -> Named {
        Named { id: t.id.clone(), title: t.title.clone() }
    }

    fn line(&self) -> String {
        format!("{} [{}]", self.title, self.id)
    }
}

/// A topic and the pages under it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Topic {
    pub page: Named,
    pub pages: usize,
}

/// A page's buses: how many children and jumps it has, and how many of
/// its children an agent made that the user hasn't accepted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Bus {
    pub page: Named,
    pub children: usize,
    pub jumps: usize,
    pub agent_children: usize,
    /// Its children's ids, in the die's order (hot buses only; empty in
    /// `biggest`).
    pub child_ids: Vec<String>,
}

/// Pages added this week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Growth {
    pub by_agents: usize,
    pub by_user: usize,
}

/// Two pages that may say the same thing: which to keep (the user's over an
/// agent's, a long page over a small one, then the one with more links and
/// sources), which would go, why in words, and a score to sort by.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Dupe {
    pub keep: Named,
    pub drop: Named,
    /// "same title", "3 shared sources", "text 82% alike", "titles share 2
    /// words"; first, how the two sit on the map when they're family:
    /// "parent and child", "siblings", or a split ("split out of its
    /// parent", "split out of its sibling", "one split out of the other").
    pub why: Vec<String>,
    pub score: f32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Health {
    pub pages: usize,
    pub links: usize,
    pub topics: Vec<Topic>,
    pub untopiced: usize,
    pub biggest: Vec<Bus>,
    pub hot: Vec<Bus>,
    pub orphans: Vec<Named>,
    pub dupes: Vec<Dupe>,
    pub strays: Vec<Named>,
    pub agent_pages: Vec<Named>,
    pub agent_labels: usize,
    pub merges: usize,
    pub growth: Option<Growth>,
}

/// The pages that count: every page but the root.
fn pages(graph: &Graph) -> impl Iterator<Item = &Thought> {
    graph.thoughts.values().filter(|t| t.kind != Kind::Root)
}

/// The topics: deduplicated children of every top-level page (excluding top-level pages).
fn topic_ids(graph: &Graph) -> Vec<String> {
    let top_ids = graph.top_ids();
    let top_set: BTreeSet<&str> = top_ids.iter().map(String::as_str).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::new();
    for top in &top_ids {
        for n in graph.neighbours(top).children {
            if !top_set.contains(n.id.as_str()) && seen.insert(n.id.clone()) {
                out.push(n.id);
            }
        }
    }
    out
}

/// Each page's parents (through child links), by id.
fn parents_of(graph: &Graph) -> HashMap<&str, Vec<&str>> {
    let mut up: HashMap<&str, Vec<&str>> = HashMap::new();
    for l in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from != l.to) {
        if graph.thoughts.contains_key(&l.from) && graph.thoughts.contains_key(&l.to) {
            up.entry(l.to.as_str()).or_default().push(l.from.as_str());
        }
    }
    up
}

/// The library's health now. `added`: when each page was first added (None:
/// not known, so no growth).
pub fn health(graph: &Graph, now: SystemTime, added: Option<&[(String, SystemTime)]>) -> Health {
    Health { dupes: dupes(graph), ..health_but_dupes(graph, now, added) }
}

/// `health` without the duplicates (left empty): every other part, read at
/// once (the duplicates' scoring is most of `health`'s time). HEALTH's
/// refresh after a write or an undo.
pub fn health_but_dupes(graph: &Graph, now: SystemTime, added: Option<&[(String, SystemTime)]>) -> Health {
    let top_ids = graph.top_ids();
    let top_set: BTreeSet<&str> = top_ids.iter().map(String::as_str).collect();
    let topics = topic_ids(graph);
    // Pages under each topic, at any depth.
    let mut down: HashMap<&str, Vec<&str>> = HashMap::new();
    for l in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from != l.to) {
        if graph.thoughts.contains_key(&l.from) && graph.thoughts.contains_key(&l.to) {
            down.entry(l.from.as_str()).or_default().push(l.to.as_str());
        }
    }
    let mut under_any: BTreeSet<&str> = BTreeSet::new();
    let mut topic_counts: Vec<Topic> = topics
        .iter()
        .filter_map(|id| graph.get(id))
        .map(|t| {
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            let mut stack = vec![t.id.as_str()];
            while let Some(at) = stack.pop() {
                for kid in down.get(at).into_iter().flatten() {
                    if *kid != t.id && !top_set.contains(kid) && seen.insert(kid) {
                        stack.push(kid);
                    }
                }
            }
            under_any.extend(seen.iter().copied());
            Topic { page: Named::of(t), pages: seen.len() }
        })
        .collect();
    topic_counts.sort_by(|a, b| b.pages.cmp(&a.pages).then_with(|| a.page.title.cmp(&b.page.title)));
    let untopiced = pages(graph)
        .filter(|t| !top_set.contains(t.id.as_str()) && !topics.contains(&t.id) && !under_any.contains(t.id.as_str()))
        .count();

    // Buses.
    let mut buses: Vec<Bus> = pages(graph)
        .filter(|t| !top_set.contains(t.id.as_str()))
        .map(|t| {
            let n = graph.neighbours(&t.id);
            let agent_children = n.children.iter().filter(|c| graph.get(&c.id).is_some_and(|p| p.proposed)).count();
            Bus { page: Named::of(t), children: n.children.len(), jumps: n.jumps.len(), agent_children, child_ids: n.children.into_iter().map(|c| c.id).collect() }
        })
        .collect();
    buses.sort_by(|a, b| (b.children, b.jumps).cmp(&(a.children, a.jumps)).then_with(|| a.page.title.cmp(&b.page.title)));
    let hot: Vec<Bus> = buses.iter().filter(|b| b.children > graph::LONG_BUS).cloned().collect();
    let biggest: Vec<Bus> = buses.iter().take(BIGGEST).map(|b| Bus { child_ids: Vec::new(), ..b.clone() }).collect();

    // Orphans: no link at either end (to a page that exists).
    let mut linked: BTreeSet<&str> = BTreeSet::new();
    for l in &graph.links {
        if graph.thoughts.contains_key(&l.from) && graph.thoughts.contains_key(&l.to) && l.from != l.to {
            linked.insert(l.from.as_str());
            linked.insert(l.to.as_str());
        }
    }
    let orphans: Vec<Named> = pages(graph)
        .filter(|t| !top_set.contains(t.id.as_str()) && !topics.contains(&t.id) && !linked.contains(t.id.as_str()))
        .map(Named::of)
        .collect();

    let agent_pages: Vec<Named> = pages(graph).filter(|t| t.proposed).map(Named::of).collect();
    let growth = added.map(|added| {
        let since = now.checked_sub(WEEK).unwrap_or(SystemTime::UNIX_EPOCH);
        let mut g = Growth { by_agents: 0, by_user: 0 };
        let mut counted: BTreeSet<&str> = BTreeSet::new();
        for (id, when) in added {
            let Some(t) = graph.get(id).filter(|t| t.kind != Kind::Root) else { continue };
            if *when < since || *when > now || !counted.insert(id.as_str()) {
                continue;
            }
            if t.proposed || t.model.is_some() {
                g.by_agents += 1;
            } else {
                g.by_user += 1;
            }
        }
        g
    });

    Health {
        pages: pages(graph).count(),
        links: graph.links.len(),
        topics: topic_counts,
        untopiced,
        biggest,
        hot,
        orphans,
        dupes: Vec::new(),
        strays: strays(graph),
        agent_pages,
        agent_labels: graph.review().len(),
        merges: graph.merges().len(),
        growth,
    }
}

// ---- strays ----

/// Claims, hunches and positions with no question or work above them: no
/// parent, at any depth, is a question (open or answered) or a work (a
/// song, a book: the claims about it sit rightly under it; the user's
/// pick, Dec 8 2026). A plain page (a thing) above doesn't place it. People, events,
/// groups and works never count themselves, nor long notes, lists,
/// questions or topics, nor a page the user marked `stray: fine`. A list
/// for the gardener, not a rule. In title order.
pub fn strays(graph: &Graph) -> Vec<Named> {
    let up = parents_of(graph);
    let top_ids = graph.top_ids();
    let top_set: BTreeSet<&str> = top_ids.iter().map(String::as_str).collect();
    let topics = topic_ids(graph);
    let mut out: Vec<Named> = pages(graph)
        .filter(|t| matches!(t.what, What::Claim | What::Hunch | What::Position) && !t.long && !t.list && !top_set.contains(t.id.as_str()) && !topics.contains(&t.id))
        // the user's "fine here" (`stray: fine`, F in the strays list).
        .filter(|t| !t.stray_fine)
        .filter(|t| {
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            let mut stack: Vec<&str> = up.get(t.id.as_str()).cloned().unwrap_or_default();
            while let Some(at) = stack.pop() {
                if !seen.insert(at) {
                    continue;
                }
                if graph.get(at).is_some_and(|p| matches!(p.what, What::Question | What::Work)) {
                    return false;
                }
                stack.extend(up.get(at).into_iter().flatten().copied());
            }
            true
        })
        .map(Named::of)
        .collect();
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    out
}

// ---- likely duplicates ----

/// Texts this alike or more (word overlap of the bodies) pair alone.
pub const TEXT_ALIKE: f32 = 0.6;
/// A body needs this many distinct words for its text to count.
const TEXT_WORDS: usize = 12;

/// A source's keys: its web addresses (scheme, `www.`, a trailing `/` and
/// `#…` taken off, lower case), and its citation (the words without the
/// addresses or the `(read: …)` tag) when it has 4 words or more.
fn source_keys(source: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = String::new();
    for word in source.split_whitespace() {
        let w = word.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>' | '[' | ']' | ',' | ';' | '"'));
        let lower = w.to_lowercase();
        if let Some(addr) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
            let addr = addr.split('#').next().unwrap_or("").trim_end_matches(['.', '/']);
            let addr = addr.strip_prefix("www.").unwrap_or(addr);
            if !addr.is_empty() {
                keys.push(format!("url:{addr}"));
            }
        } else {
            rest.push_str(word);
            rest.push(' ');
        }
    }
    // The read tag isn't part of what was cited.
    let rest = match rest.rfind("(read:") {
        Some(at) => &rest[..at],
        None => rest.as_str(),
    };
    let words = matching::words(rest);
    if words.len() >= 4 {
        keys.push(format!("cite:{}", words.join(" ")));
    }
    // The same piece cited twice in different words ("PolitiFact, Photos
    // of … were doctored, June 3 2020 (full text)" and "…, and on the
    // Louisville truck (summary)") starts the same way and has the same
    // numbers; one filing for two years, or two foundations' EINs, doesn't.
    if words.len() > CITE_HEAD {
        let numbers: BTreeSet<&str> = words.iter().map(String::as_str).filter(|w| w.chars().all(|c| c.is_ascii_digit())).collect();
        keys.push(format!("head:{}|{}", words[..CITE_HEAD].join(" "), numbers.into_iter().collect::<Vec<_>>().join(" ")));
    }
    keys
}

/// A citation's first this many words make a key of their own. Fewer is
/// often just the outlet and a label ("IRS e-filed Form 990-PF grant
/// list", then which foundation and year).
const CITE_HEAD: usize = 10;

/// How many of `a`'s sources share a key with one of `b`'s.
fn shared_sources(a: &[Vec<String>], b: &[Vec<String>]) -> usize {
    a.iter().filter(|ka| ka.iter().any(|k| b.iter().any(|kb| kb.contains(k)))).count()
}

/// Of two sorted lists, how many items both have, and how many in all.
fn overlap(a: &[u32], b: &[u32]) -> (usize, usize) {
    let (mut i, mut j, mut both) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                both += 1;
                i += 1;
                j += 1;
            }
        }
    }
    (both, a.len() + b.len() - both)
}

/// A page as the dupe check reads it.
struct Read<'a> {
    page: &'a Thought,
    title: Vec<String>,
    sources: Vec<Vec<String>>,
    /// Its body's words (4 letters or more, not in a tenth or more of the
    /// pages), as sorted numbers.
    text: Vec<u32>,
    links: usize,
    /// One of the root's children: it's kept, never dropped.
    topic: bool,
    /// The pages its text says it was split out of (`split_from`).
    split: Split,
}

/// What a page's text says about splits, links as written (an id or a
/// title), lower case: the pages it was split out of ("Split out of
/// [[id]]"), whether it was split out of its parent ("split out of its
/// parent"), and the pages split out of it ("Now on their own pages:
/// [[a]], [[b]]").
#[derive(Debug, Default, PartialEq)]
struct Split {
    from: Vec<String>,
    parent: bool,
    out: Vec<String>,
}

/// The target of a `[[link]]` that `text` starts with.
fn link_at(text: &str) -> Option<String> {
    let link = text.strip_prefix("[[")?;
    let end = link.find(['|', ']']).unwrap_or(link.len());
    Some(link[..end].trim().to_string())
}

/// Reads "split out of", "split off from", "split from" and "moved out of"
/// followed by a `[[link]]`, or by "its parent" / "the parent"; and "now on
/// its own page" / "now on their own pages", with every link after it on
/// the same line.
fn split_from(body: &str) -> Split {
    let lower = body.to_lowercase();
    let mut split = Split::default();
    for phrase in ["split out of ", "split off from ", "split from ", "moved out of "] {
        for (at, _) in lower.match_indices(phrase) {
            // A link counts only where a sentence or line starts: "Split out
            // of [[x]]." is a note about the page; "the SDP split from
            // [[labour]]" is prose. "Its parent" names no other page, and
            // counts only when the two are parent and child.
            let before = lower[..at].trim_end_matches([' ', '*', '_', '(', '-', '>']);
            let starts = before.is_empty() || before.ends_with(['.', '\n', ':', ';', '!', '?']);
            let rest = &lower[at + phrase.len()..];
            if let Some(link) = link_at(rest).filter(|_| starts) {
                split.from.push(link);
            } else if rest.starts_with("its parent") || rest.starts_with("the parent") {
                split.parent = true;
            }
        }
    }
    for phrase in ["now on its own page", "now on their own pages"] {
        for (at, _) in lower.match_indices(phrase) {
            let line = lower[at..].lines().next().unwrap_or("");
            // `![[x.pdf]]` names a file, not a page.
            split.out.extend(line.match_indices("[[").filter(|(i, _)| !line[..*i].ends_with('!')).filter_map(|(i, _)| link_at(&line[i..])));
        }
    }
    split
}

/// Whether one page's text says `child` was split out of `from`:
/// `child`'s own words, or `from`'s ("now on its own page"). With
/// `from_is_parent`, "split out of its parent" counts too.
fn said_split(child: &Read, from: &Read, from_is_parent: bool) -> bool {
    let names = |r: &Read, list: &[String]| list.iter().any(|p| *p == r.page.id || *p == r.page.title.to_lowercase());
    (from_is_parent && child.split.parent) || names(from, &child.split.from) || names(child, &from.split.out)
}

/// How two pages sit on the map: one the other's parent, children of one
/// parent, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    None,
    Parent,
    Siblings,
}

/// Likely duplicates, best first: pairs whose titles say the same thing
/// (`matching::same`: plurals and typos forgiven), that share 2 sources or
/// more (the same address, or the same citation), whose texts are
/// `TEXT_ALIKE` or more alike (word overlap), or that share a source and
/// have alike texts (30%) or titles (most words shared). Family (a parent
/// and child, or siblings) is scored too, with sources counting less
/// (`pair`), and a page whose text says it was split out of another is
/// always listed, for the user to look at (his rule, Nov 29 2026). Local and cheap:
/// no model call; each body is read once into numbered words, so the pair
/// check is a merge of two short sorted lists. The root and list pages are
/// left out.
pub fn dupes(graph: &Graph) -> Vec<Dupe> {
    let shown: Vec<&Thought> = pages(graph).filter(|t| !t.list).collect();
    let mut link_count: HashMap<&str, usize> = HashMap::new();
    for l in &graph.links {
        *link_count.entry(l.from.as_str()).or_default() += 1;
        *link_count.entry(l.to.as_str()).or_default() += 1;
    }
    // Words that sit in many pages (labels, read tags) say nothing.
    let body_words: Vec<BTreeSet<String>> = shown.iter().map(|t| matching::words(&t.body).into_iter().filter(|w| w.chars().count() >= 4).collect()).collect();
    let mut df: HashMap<&str, usize> = HashMap::new();
    for words in &body_words {
        for w in words {
            *df.entry(w.as_str()).or_default() += 1;
        }
    }
    let common = (shown.len() / 10).max(20);
    let top_ids = graph.top_ids();
    let topics = topic_ids(graph);
    let mut numbers: HashMap<&str, u32> = HashMap::new();
    let reads: Vec<Read> = shown
        .iter()
        .zip(&body_words)
        .map(|(t, words)| {
            let mut text: Vec<u32> = words
                .iter()
                .filter(|w| df.get(w.as_str()).copied().unwrap_or(0) < common)
                .map(|w| {
                    let next = numbers.len() as u32;
                    *numbers.entry(w.as_str()).or_insert(next)
                })
                .collect();
            text.sort_unstable();
            Read {
                page: t,
                title: matching::words(&t.title),
                sources: t.sources.iter().map(|s| source_keys(s)).filter(|k| !k.is_empty()).collect(),
                text,
                links: link_count.get(t.id.as_str()).copied().unwrap_or(0),
                topic: topics.contains(&t.id) || top_ids.contains(&t.id) || graph.is_home(&t.id),
                split: split_from(&t.body),
            }
        })
        .collect();
    // A parent and its child, or two children of one parent, share sources
    // by design (the evidence under a question cites what it rests on), so
    // their sources count for less and their titles and texts for more. They
    // are still scored, never skipped: a page split out of another on
    // purpose may still be a duplicate made by accident.
    let up = parents_of(graph);
    let parent_of = |p: &str, c: &str| up.get(c).is_some_and(|pc| pc.contains(&p));
    let family = |a: &str, b: &str| {
        if parent_of(a, b) || parent_of(b, a) {
            Family::Parent
        } else if up.get(a).is_some_and(|pa| up.get(b).is_some_and(|pb| pa.iter().any(|p| pb.contains(p)))) {
            Family::Siblings
        } else {
            Family::None
        }
    };
    let mut out = Vec::new();
    for (i, a) in reads.iter().enumerate() {
        for b in &reads[i + 1..] {
            let split = said_split(a, b, parent_of(&b.page.id, &a.page.id)) || said_split(b, a, parent_of(&a.page.id, &b.page.id));
            if let Some(d) = pair(a, b, family(&a.page.id, &b.page.id), split) {
                out.push(d);
            }
        }
    }
    out.sort_by(|x, y| y.score.total_cmp(&x.score).then_with(|| (&x.keep.id, &x.drop.id).cmp(&(&y.keep.id, &y.drop.id))));
    out
}

/// Pages of these kinds can say the same thing: the same kind, or a claim
/// and a hunch (one sourced, one not yet), or a group and a plain page
/// (groups were plain pages before the kind, step 7.1a), or a person and a
/// plain page (likewise, 7.5a; never a person and a group). A question and
/// its answer, or a work and a claim citing it, share words and sources
/// without being one.
fn kin(a: What, b: What) -> bool {
    a == b
        || matches!(
            (a, b),
            (What::Claim, What::Hunch) | (What::Hunch, What::Claim) | (What::Group | What::Person, What::Thing) | (What::Thing, What::Group | What::Person)
        )
}

/// Family pairs (a parent and child, or siblings) this alike in text, with
/// close titles, pair.
const FAMILY_TEXT: f32 = 0.25;

/// Two pages scored; Some when they're likely the same. Pairs of
/// different kinds (`kin`) only on the same title, or when one says it was
/// split out of the other (`split`: always flagged, for the user to look at).
/// `family`: one is the other's parent, or they share one; then shared
/// sources count half and never pair on their own, since the evidence
/// under one question cites the same records, and close titles with
/// somewhat alike texts (`FAMILY_TEXT`) pair instead.
fn pair(a: &Read, b: &Read, family: Family, split: bool) -> Option<Dupe> {
    let same_title = matching::same(&a.title, &b.title);
    let shared_title = a.title.iter().filter(|w| b.title.contains(w)).count();
    let short = a.title.len().min(b.title.len());
    let titles_close = !same_title && shared_title >= 2 && shared_title * 4 >= short * 3;
    let shared = shared_sources(&a.sources, &b.sources).min(shared_sources(&b.sources, &a.sources));
    let text = if a.text.len() >= TEXT_WORDS && b.text.len() >= TEXT_WORDS {
        let (both, all) = overlap(&a.text, &b.text);
        both as f32 / all.max(1) as f32
    } else {
        0.0
    };
    let likely = if split || same_title {
        true
    } else if !kin(a.page.what, b.page.what) {
        false
    } else if family != Family::None {
        text >= TEXT_ALIKE || (titles_close && text >= FAMILY_TEXT)
    } else {
        // Sources alone pair only when they're all of both pages' sources:
        // two claims from one run cite the same records without saying the
        // same thing.
        let sources_alone = shared >= 2 && shared == a.sources.len() && shared == b.sources.len();
        sources_alone || text >= TEXT_ALIKE || (shared >= 1 && (text >= 0.3 || titles_close))
    };
    if !likely {
        return None;
    }
    let mut why = Vec::new();
    match (family, split) {
        (Family::Parent, true) => why.push("split out of its parent".to_string()),
        (Family::Siblings, true) => why.push("split out of its sibling".to_string()),
        (Family::None, true) => why.push("one split out of the other".to_string()),
        (Family::Parent, false) => why.push("parent and child".to_string()),
        (Family::Siblings, false) => why.push("siblings".to_string()),
        (Family::None, false) => {}
    }
    if same_title {
        why.push("same title".to_string());
    } else if titles_close {
        why.push(format!("titles share {shared_title} words"));
    }
    if shared > 0 {
        why.push(format!("{shared} shared source{}", if shared == 1 { "" } else { "s" }));
    }
    // Family pairs on text from FAMILY_TEXT, so the reason says it from there.
    if text >= 0.3 || (family != Family::None && text >= FAMILY_TEXT) {
        why.push(format!("text {}% alike", (text * 100.0).round() as u32));
    }
    // Family: sources count half, close titles and text count more, and a
    // split says most.
    let (title_weight, source_weight, text_weight) = if family == Family::None { (1.0, 1.0, 4.0) } else { (1.5, 0.5, 5.0) };
    let title_score = if same_title { 3.0 } else if titles_close { title_weight } else { 0.0 };
    let score = title_score + source_weight * shared.min(4) as f32 + text_weight * text + if split { 2.0 } else { 0.0 };
    // Keep a topic (it can't go), the user's over an agent's, then the one
    // with more links, then more sources, then the first by id.
    let rank = |r: &Read| keep_rank(r.page, r.links, r.topic);
    let (keep, drop) = if rank(b) > rank(a) { (b, a) } else { (a, b) };
    // `delve merge` refuses these: a long page's sources are in its text,
    // and a topic never goes. The user merges them by hand, or not at all.
    if keep.page.long || drop.page.long {
        why.push("by hand: a long page".to_string());
    } else if drop.topic {
        why.push("by hand: two topics".to_string());
    }
    Some(Dupe { keep: Named::of(keep.page), drop: Named::of(drop.page), why, score })
}

/// "Keep [keep] · drop [drop]: same title, 2 shared sources".
pub fn dupe_line(d: &Dupe) -> String {
    format!("{} / {}: {}", d.keep.line(), d.drop.line(), d.why.join(", "))
}

pub fn dupe_json(d: &Dupe) -> Value {
    json!({ "keep": { "id": d.keep.id, "title": d.keep.title }, "drop": { "id": d.drop.id, "title": d.drop.title }, "why": d.why, "score": (d.score * 100.0).round() / 100.0 })
}

fn named_json(n: &Named) -> Value {
    json!({ "id": n.id, "title": n.title })
}

fn bus_json(b: &Bus) -> Value {
    let mut v = json!({ "id": b.page.id, "title": b.page.title, "children": b.children, "jumps": b.jumps, "agent_children": b.agent_children });
    if !b.child_ids.is_empty() {
        v["child_ids"] = json!(b.child_ids);
    }
    v
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// At most `most` of a list as lines under a heading, and how many more.
fn listed(out: &mut Vec<String>, items: &[String], most: usize) {
    for item in items.iter().take(most) {
        out.push(format!("  {item}"));
    }
    if items.len() > most {
        out.push(format!("  …and {} more", items.len() - most));
    }
}

impl Health {
    /// The plain report (`delve health`): every part, lists cut short.
    pub fn lines(&self) -> Vec<String> {
        self.lines_with(5, 10, false)
    }

    /// The gardener's message: the same parts with fuller lists (still
    /// capped, so the message stays small) and each hot bus's children.
    pub fn garden_lines(&self) -> Vec<String> {
        self.lines_with(30, 60, true)
    }

    fn lines_with(&self, few: usize, many: usize, children: bool) -> Vec<String> {
        let mut out = vec![format!("Library health: {} pages, {} links", self.pages, self.links)];
        out.push("Pages per topic, largest first:".into());
        for t in &self.topics {
            out.push(format!("  {:>4}  {}", t.pages, t.page.line()));
        }
        out.push(format!("  {:>4}  under no topic", self.untopiced));
        out.push("Biggest buses:".into());
        for b in &self.biggest {
            out.push(format!("  {}: {} children, {} jumps", b.page.line(), b.children, b.jumps));
        }
        out.push(format!("Hot buses (more than {} children): {}", graph::LONG_BUS, self.hot.len()));
        for b in &self.hot {
            out.push(format!("  {}: {} children, {} from agents", b.page.line(), b.children, b.agent_children));
            if children {
                out.push(format!("    children: {}", b.child_ids.join(", ")));
            }
        }
        out.push(format!("Orphans (no link at all): {}", self.orphans.len()));
        listed(&mut out, &self.orphans.iter().map(Named::line).collect::<Vec<_>>(), many);
        out.push(format!("Likely duplicates: {} (keep / drop: why; delve dupes lists them all)", self.dupes.len()));
        listed(&mut out, &self.dupes.iter().map(dupe_line).collect::<Vec<_>>(), few.max(if children { 30 } else { 0 }));
        out.push(format!("Strays (claims with no question or work above them): {} (delve strays lists them)", self.strays.len()));
        listed(&mut out, &self.strays.iter().map(Named::line).collect::<Vec<_>>(), many);
        out.push(format!(
            "Agent pile: {} page{} from agents not accepted, {} agent label{} waiting, {} merge{} waiting",
            self.agent_pages.len(),
            s(self.agent_pages.len()),
            self.agent_labels,
            s(self.agent_labels),
            self.merges,
            s(self.merges)
        ));
        out.push(match self.growth {
            Some(g) => format!("Growth this week: {} pages added, {} by agents, {} by you", g.by_agents + g.by_user, g.by_agents, g.by_user),
            None => "Growth this week: not known (the library isn't a git repo)".into(),
        });
        out
    }

    /// The report as JSON (`delve health --json`, the panel): every list whole.
    pub fn json(&self) -> Value {
        json!({
            "pages": self.pages,
            "links": self.links,
            "topics": self.topics.iter().map(|t| json!({ "id": t.page.id, "title": t.page.title, "pages": t.pages })).collect::<Vec<_>>(),
            "untopiced": self.untopiced,
            "biggest": self.biggest.iter().map(bus_json).collect::<Vec<_>>(),
            "long_bus": graph::LONG_BUS,
            "hot": self.hot.iter().map(bus_json).collect::<Vec<_>>(),
            "orphans": self.orphans.iter().map(named_json).collect::<Vec<_>>(),
            "dupes": self.dupes.iter().map(dupe_json).collect::<Vec<_>>(),
            "strays": self.strays.iter().map(named_json).collect::<Vec<_>>(),
            "agent_pages": self.agent_pages.iter().map(named_json).collect::<Vec<_>>(),
            "agent_labels": self.agent_labels,
            "merges": self.merges,
            "growth": self.growth.map(|g| json!({ "by_agents": g.by_agents, "by_user": g.by_user, "days": WEEK.as_secs() / 86_400 })),
        })
    }
}

/// `strays` as JSON.
pub fn strays_json(list: &[Named]) -> Value {
    Value::Array(list.iter().map(named_json).collect())
}

/// The first-added time of each page, for `health`'s growth, keyed by id
/// (the earliest when git lists one twice).
pub fn first_added(list: Vec<(String, SystemTime)>) -> Vec<(String, SystemTime)> {
    let mut first: BTreeMap<String, SystemTime> = BTreeMap::new();
    for (id, when) in list {
        first.entry(id).and_modify(|t| *t = (*t).min(when)).or_insert(when);
    }
    first.into_iter().collect()
}

// --- Shared with search by meaning (`crate::local`, step 10.1a) ---

/// Which of two pages a merge keeps, highest first: a topic (it can't
/// go), the user's over an agent's, then more links, then more sources.
fn keep_rank(page: &Thought, links: usize, topic: bool) -> (bool, bool, usize, usize) {
    (topic, !page.proposed, links, page.sources.len())
}

/// `dupes`' keep and drop rule for pairs found another way (`delve dupes
/// --meaning`).
pub struct Keeper<'g> {
    links: HashMap<&'g str, usize>,
    topics: Vec<String>,
}

impl<'g> Keeper<'g> {
    pub fn new(graph: &'g Graph) -> Keeper<'g> {
        let mut links: HashMap<&str, usize> = HashMap::new();
        for l in &graph.links {
            *links.entry(l.from.as_str()).or_default() += 1;
            *links.entry(l.to.as_str()).or_default() += 1;
        }
        let mut topics = topic_ids(graph);
        for id in graph.top_ids() {
            if !topics.contains(&id) {
                topics.push(id);
            }
        }
        if !graph.has_synthetic_root() {
            let home = graph.home_id().to_string();
            if !topics.contains(&home) {
                topics.push(home);
            }
        }
        Keeper { links, topics }
    }

    pub fn is_topic(&self, id: &str) -> bool {
        self.topics.iter().any(|t| t == id)
    }

    /// (keep, drop); the first on a tie, as `dupes` does.
    pub fn split<'a>(&self, a: &'a Thought, b: &'a Thought) -> (&'a Thought, &'a Thought) {
        let rank = |t: &Thought| keep_rank(t, self.links.get(t.id.as_str()).copied().unwrap_or(0), self.is_topic(&t.id));
        if rank(b) > rank(a) {
            (b, a)
        } else {
            (a, b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch library from (file stem, page text) pairs.
    fn library(name: &str, pages: &[(&str, &str)]) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::new(&format!("health-{name}"));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        for (id, text) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
        }
        dir
    }

    fn ids(list: &[Named]) -> Vec<&str> {
        list.iter().map(|n| n.id.as_str()).collect()
    }

    fn page(title: &str, extra: &str) -> String {
        format!("---\ntitle: {title}\n{extra}---\nText.\n")
    }

    fn sample(name: &str) -> crate::testdir::TestDir {
        let mut pages: Vec<(String, String)> = vec![
            ("topic-a".into(), page("Topic A", "parents:\n  - library\n")),
            ("topic-b".into(), page("Topic B", "parents:\n  - library\n")),
            ("lone".into(), page("A lone page", "")),
            ("q".into(), page("Who paid?", "kind: question\nparents:\n  - topic-b\n")),
            ("answer".into(), page("The Foundation paid", "kind: claim\nparents:\n  - q\n")),
            ("deep".into(), page("The ledger shows it", "kind: claim\nparents:\n  - answer\n")),
            ("loose".into(), page("A claim under a topic", "kind: claim\nparents:\n  - topic-b\n")),
            ("hunch".into(), page("A hunch under a topic", "kind: hunch\nparents:\n  - topic-b\n")),
            ("person".into(), page("Warren Weaver", "parents:\n  - topic-b\n")),
            ("book".into(), page("A book", "kind: work\nparents:\n  - topic-b\n")),
            ("agent-label".into(), page("Labelled by an agent", "kind: claim\nlabel: agent: DISPUTED\nparents:\n  - q\n")),
            ("marked".into(), page("Marked to merge", "merge: agent: answer\nparents:\n  - q\n")),
        ];
        for i in 0..8 {
            pages.push((format!("t{i}"), page(&format!("User {i}"), "parents:\n  - topic-a\n")));
        }
        for i in 0..3 {
            pages.push((format!("a{i}"), page(&format!("Agent {i}"), "from: agent\nmodel: claude/claude-opus-5-5\nparents:\n  - topic-a\n")));
        }
        let borrowed: Vec<(&str, &str)> = pages.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        library(name, &borrowed)
    }

    fn at(days_ago: u64, now: SystemTime) -> SystemTime {
        now - Duration::from_secs(days_ago * 86_400)
    }

    #[test]
    fn health_counts_every_part() {
        let dir = sample("parts");
        let g = graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let added = vec![("a0".to_string(), at(1, now)), ("t0".to_string(), at(2, now)), ("t1".to_string(), at(9, now)), ("gone".to_string(), at(1, now))];
        let h = health(&g, now, Some(&added));
        assert_eq!(h.pages, 23);
        // Topics, largest first: A has 11, B has 9 (q, answer, deep, …).
        assert_eq!(h.topics.iter().map(|t| (t.page.id.as_str(), t.pages)).collect::<Vec<_>>(), [("topic-a", 11), ("topic-b", 9)]);
        assert_eq!(h.untopiced, 1, "the lone page");
        // The biggest bus, and the hot ones (more than LONG_BUS children).
        assert_eq!((h.biggest[0].page.id.as_str(), h.biggest[0].children, h.biggest[0].agent_children), ("topic-a", 11, 3));
        assert_eq!(h.biggest.len(), BIGGEST);
        assert_eq!(h.hot.iter().map(|b| b.page.id.as_str()).collect::<Vec<_>>(), ["topic-a"]);
        assert_eq!(h.hot[0].child_ids.len(), 11);
        // Orphans: no link at all; topics never count.
        assert_eq!(ids(&h.orphans), ["lone"]);
        // Strays: a claim and a hunch with no question above; the answers,
        // the person and the work don't count.
        assert_eq!(ids(&h.strays), ["loose", "hunch"]);
        // The agent pile.
        assert_eq!(ids(&h.agent_pages), ["a0", "a1", "a2"]);
        assert_eq!((h.agent_labels, h.merges), (1, 1));
        // Growth this week: one agent page and one of the user; nine days ago
        // and a page that's gone don't count.
        assert_eq!(h.growth, Some(Growth { by_agents: 1, by_user: 1 }));
        assert_eq!(health(&g, now, None).growth, None);
        // Plain lines and JSON say the same.
        let text = h.lines().join("\n");
        assert!(text.contains("Hot buses (more than 9 children): 1") && text.contains("Growth this week: 2 pages added, 1 by agents, 1 by you"), "{text}");
        assert_eq!(h.json()["hot"][0]["children"], 11);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn strays_follow_questions_at_any_depth() {
        let dir = sample("strays");
        let g = graph::load(&dir);
        let s = strays(&g);
        assert!(!ids(&s).contains(&"deep"), "two levels under a question");
        assert!(!ids(&s).iter().any(|id| ["person", "book", "q", "topic-a"].contains(id)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// the user's F in the strays list (Nov 29 2026): `stray: fine` takes a
    /// claim off the list for good; the others stay.
    #[test]
    fn a_stray_marked_fine_here_leaves_the_list() {
        let dir = library(
            "fine",
            &[
                ("topic", &page("Topic", "parents:\n  - library\n")),
                ("song", &page("A song", "kind: work\nparents:\n  - topic\n")),
                ("in-the-song", &page("A line in the song", "kind: claim\nstray: fine\nparents:\n  - song\n")),
                ("loose", &page("A loose claim", "kind: claim\nparents:\n  - topic\n")),
            ],
        );
        assert_eq!(ids(&strays(&graph::load(&dir))), ["loose"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The user's pick, Dec 8 2026 ("Work counts as placed"): a work above a claim,
    /// hunch or position, at any depth, places it as a question does.
    /// Nothing is written for it. A plain page (a thing) doesn't place.
    fn works_library(name: &str) -> crate::testdir::TestDir {
        library(
            name,
            &[
                ("topic", &page("Topic", "parents:\n  - library\n")),
                ("song", &page("A song", "kind: work\nparents:\n  - topic\n")),
                ("in-song", &page("A line in the song", "kind: claim\nparents:\n  - song\n")),
                ("verse", &page("The second verse", "parents:\n  - song\n")),
                ("in-verse", &page("The verse names the town", "kind: claim\nparents:\n  - verse\n")),
                ("song-hunch", &page("The song is about him", "kind: hunch\nparents:\n  - song\n")),
                ("song-position", &page("The song is overrated", "kind: position\nparents:\n  - song\n")),
                ("thing", &page("A town", "parents:\n  - topic\n")),
                ("in-thing", &page("The town had a mill", "kind: claim\nparents:\n  - thing\n")),
                ("no-parent", &page("A claim alone", "kind: claim\n")),
            ],
        )
    }

    #[test]
    fn a_work_above_places_a_claim_as_a_question_does() {
        let dir = works_library("works");
        let g = graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let s = strays(&g);
        assert!(!ids(&s).contains(&"in-song"), "a claim whose parent is a work isn't a stray: {:?}", ids(&s));
        assert!(!ids(&s).contains(&"in-verse"), "two levels under a work (claim → thing → work) isn't a stray: {:?}", ids(&s));
        assert!(!ids(&s).contains(&"song-hunch"), "a hunch under a work isn't a stray");
        assert!(!ids(&s).contains(&"song-position"), "a position under a work isn't a stray");
        assert!(ids(&s).contains(&"in-thing"), "a claim under a thing, no question or work above, is still a stray");
        assert!(ids(&s).contains(&"no-parent"), "a claim with no parent is still a stray");
        // Nothing written: no page got `stray: fine` for it.
        for id in ["in-song", "in-verse", "song-hunch", "song-position"] {
            assert!(!std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap().contains("stray:"), "{id}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One rule: HEALTH's list, `delve strays` and `delve strays --json`
    /// all come from `strays`, and the help says the rule.
    #[test]
    fn the_cli_and_health_share_one_strays_rule() {
        let dir = works_library("one-rule");
        let g = graph::load(&dir);
        let list = strays(&g);
        let report = health_but_dupes(&g, SystemTime::UNIX_EPOCH, None);
        assert_eq!(ids(&report.strays), ids(&list));
        let json: Vec<String> = strays_json(&list).as_array().unwrap().iter().map(|v| v["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(json, ids(&list));
        assert_eq!(ids(&list), ["no-parent", "in-thing"], "title order");
        let read = include_str!("cli/read.rs");
        assert_eq!(read.matches("health::strays(&graph)").count(), 1, "`delve strays` reads health::strays");
        assert!(read.contains("no question or work above them"), "the CLI's count line says the rule");
        let help = include_str!("cli/mod.rs");
        assert!(help.contains("with no question or work above them"), "`delve strays`'s help says the rule");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn body(words: &str) -> String {
        format!("kind: claim\n---\n{words}\n")
    }

    fn with_body(title: &str, front: &str, text: &str) -> String {
        format!("---\ntitle: {title}\n{front}---\n{text}\n")
    }

    const MACY: &str = "Frank Fremont-Smith chaired the Macy conferences on cybernetics from 1946 to 1953 in New York, with Warren McCulloch running the meetings.";

    fn dupe_library(name: &str) -> crate::testdir::TestDir {
        let shared = "Rockefeller Foundation grants ledger nineteen thirty two Chatham House funding minutes trustees officers program report annual volume printed archive";
        library(
            name,
            &[
                // A real duplicate: the same title (a plural) and the same text.
                ("macy-conferences", &with_body("The Macy conferences", "kind: claim\n", MACY)),
                ("macy-conference", &with_body("Macy conference", "kind: claim\nfrom: agent\n", MACY)),
                // A near miss: titles share words, texts and sources differ.
                ("macy-funding", &with_body("Macy conferences funding", "kind: claim\nsources:\n  - Josiah Macy Jr. Foundation annual report 1950\n", "The foundation paid for the meetings out of its medical budget, said its treasurer.")),
                ("macy-attendees", &with_body("Macy conferences attendees", "kind: claim\nsources:\n  - Heims, The Cybernetics Group, MIT Press 1991, p. 12\n", "Wiener, Mead, Bateson and von Neumann came to most of them, Heims lists.")),
                // Caught only by sources: different titles and texts, the
                // same address (written two ways) and the same citation.
                ("grant", &with_body("A grant to Chatham House", "kind: claim\nsources:\n  - \"Rockefeller Foundation, Annual Report 1932, p. 40: https://www.rockefellerfoundation.org/report-1932/ (read: full)\"\n  - The Times, 4 March 1933, page 9 letters column\n", "One sentence of its own.")),
                ("money", &with_body("Money for the Institute", "kind: claim\nsources:\n  - \"RF report: http://rockefellerfoundation.org/report-1932#p40 (read: excerpts)\"\n  - The Times, 4 March 1933, page 9 letters column (read: summary)\n", "Another sentence entirely.")),
                ("other", &body(shared)),
            ],
        )
    }

    #[test]
    fn dupes_pair_a_real_duplicate_and_say_why() {
        let dir = dupe_library("real");
        let d = dupes(&graph::load(&dir));
        let found = d.iter().find(|d| [d.keep.id.as_str(), d.drop.id.as_str()] == ["macy-conferences", "macy-conference"]).unwrap_or_else(|| panic!("{d:#?}"));
        assert!(found.why.contains(&"same title".to_string()), "{:?}", found.why);
        assert!(found.why.iter().any(|w| w == "text 100% alike"), "{:?}", found.why);
        assert_eq!(found.drop.id, "macy-conference", "the agent's page goes, the user's stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dupes_leave_a_near_miss_alone() {
        let dir = dupe_library("near");
        let d = dupes(&graph::load(&dir));
        let pair = |a: &str, b: &str| d.iter().any(|d| (d.keep.id == a && d.drop.id == b) || (d.keep.id == b && d.drop.id == a));
        assert!(!pair("macy-funding", "macy-attendees"), "{d:#?}");
        assert!(!pair("macy-funding", "macy-conferences"), "{d:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dupes_catch_a_pair_by_its_sources_alone() {
        let dir = dupe_library("sources");
        let d = dupes(&graph::load(&dir));
        let found = d.iter().find(|d| [d.keep.id.as_str(), d.drop.id.as_str()].iter().all(|id| ["grant", "money"].contains(id))).unwrap_or_else(|| panic!("{d:#?}"));
        assert_eq!(found.why, ["2 shared sources"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dupes_pair_a_group_with_a_plain_page() {
        // Review of 7.1a: groups were plain pages until the kind; a new
        // group page and an old plain one on the same body still pair.
        let sources = "sources:\n  - \"Rockefeller Foundation, Annual Report 1932, p. 40: https://www.rockefellerfoundation.org/report-1932/ (read: full)\"\n  - The Times, 4 March 1933, page 9 letters column\n";
        let dir = library(
            "group-thing",
            &[
                ("rf-group", &with_body("The Rockefeller trustees", &format!("kind: group\nwhere: New York\n{sources}"), "One sentence of its own.")),
                ("rf-plain", &with_body("A New York philanthropy", sources, "Another sentence entirely.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        assert!(d.iter().any(|d| [d.keep.id.as_str(), d.drop.id.as_str()].iter().all(|id| ["rf-group", "rf-plain"].contains(id))), "{d:#?}");
    }

    #[test]
    fn dupes_pair_a_person_with_a_plain_page_not_with_a_group() {
        // Step 7.5a: people were plain pages until the kind (7.5c moves
        // them), so a person written twice, once each way, still pairs. A
        // person and a group are never one by their sources and text (a
        // same title pairs any kinds).
        let sources = "sources:\n  - \"Edward Bernays, Biography of an Idea (Simon and Schuster, 1965), p. 12 (read: full)\"\n  - The Times, 4 March 1933, page 9 letters column\n";
        let dir = library(
            "person-thing",
            &[
                ("eb-person", &with_body("Edward Bernays", &format!("kind: person\nwhen: 1891–1995\n{sources}"), "One sentence of its own.")),
                ("eb-plain", &with_body("The father of public relations", sources, "Another sentence entirely.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        assert!(d.iter().any(|d| [d.keep.id.as_str(), d.drop.id.as_str()].iter().all(|id| ["eb-person", "eb-plain"].contains(id))), "{d:#?}");

        let dir = library(
            "person-group",
            &[
                ("eb-person", &with_body("Edward Bernays", &format!("kind: person\nwhen: 1891–1995\n{sources}"), "One sentence of its own.")),
                ("eb-group", &with_body("The father of public relations", &format!("kind: group\nwhere: New York\n{sources}"), "Another sentence entirely.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        assert!(!d.iter().any(|d| [d.keep.id.as_str(), d.drop.id.as_str()].iter().all(|id| ["eb-person", "eb-group"].contains(id))), "{d:#?}");
    }

    #[test]
    fn a_pair_delve_merge_would_refuse_says_by_hand() {
        let dir = library(
            "by-hand",
            &[
                ("macy-note", &with_body("The Macy conferences", "long: true\n", MACY)),
                ("macy-claim", &with_body("Macy conference", "kind: claim\nfrom: agent\n", MACY)),
                ("plain", &with_body("Wiener", "kind: claim\n", "")),
                ("plain-2", &with_body("Wiener", "kind: claim\nfrom: agent\n", "")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        let long = d.iter().find(|d| [&d.keep.id, &d.drop.id].contains(&&"macy-note".to_string())).unwrap_or_else(|| panic!("{d:#?}"));
        assert!(long.why.contains(&"by hand: a long page".to_string()), "{:?}", long.why);
        let plain = d.iter().find(|d| d.drop.id == "plain-2").unwrap_or_else(|| panic!("{d:#?}"));
        assert!(!plain.why.iter().any(|w| w.starts_with("by hand")), "{:?}", plain.why);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // a page split out of another on purpose is still
    // flagged as a likely duplicate, for him to review, in case he made a
    // duplicate by accident. Never skipped.

    const RIOTS: &str = "No record shows the foundation paying protesters, funding antifa groups or buying riot supplies. The doctored photograph of buses was traced to a limousine company in Michigan, and the Louisville truck was rented privately by a bail fund worker on her own time.";
    const BUSES: &str = "Split out of [[riots]]. No record shows the foundation paying for buses or travel to the riots. The doctored photograph of buses was traced to a limousine company in Michigan, whose safety director sent the original picture to the checkers.";

    fn pair_of<'a>(d: &'a [Dupe], a: &str, b: &str) -> Option<&'a Dupe> {
        d.iter().find(|d| (d.keep.id == a && d.drop.id == b) || (d.keep.id == b && d.drop.id == a))
    }

    #[test]
    fn a_child_split_out_of_its_parent_is_flagged() {
        let sources = "sources:\n  - PolitiFact, Photos of riot dance squad buses were doctored, June 3 2020\n  - US Department of Justice, Over 300 People Facing Federal Charges, Sept 24 2020\n";
        let dir = library(
            "split",
            &[
                ("q", &with_body("Who paid for the riots?", "kind: question\n", "")),
                ("riots", &with_body("The foundation funds riots and paid protesters", &format!("kind: claim\n{sources}parents:\n  - q\n"), RIOTS)),
                ("buses", &with_body("The foundation paid to bus people to the riots", &format!("kind: claim\n{sources}parents:\n  - riots\n"), BUSES)),
            ],
        );
        let d = dupes(&graph::load(&dir));
        let found = pair_of(&d, "riots", "buses").unwrap_or_else(|| panic!("{d:#?}"));
        assert!(found.why.contains(&"split out of its parent".to_string()) && found.why.contains(&"2 shared sources".to_string()), "{:?}", found.why);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_siblings_saying_the_same_thing_are_flagged() {
        let dir = library(
            "siblings",
            &[
                ("q", &with_body("Who ran the Macy conferences?", "kind: question\n", "")),
                ("chair", &with_body("Fremont-Smith chaired the Macy conferences", "kind: claim\nparents:\n  - q\n", MACY)),
                ("chaired", &with_body("Frank Fremont-Smith chaired the Macy meetings", "kind: claim\nfrom: agent\nparents:\n  - q\n", "Frank Fremont-Smith chaired the Macy meetings on cybernetics, held in New York, while the foundation printed the transactions and paid every guest's travel and hotel.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        let found = pair_of(&d, "chair", "chaired").unwrap_or_else(|| panic!("{d:#?}"));
        assert!(found.why.contains(&"siblings".to_string()), "{:?}", found.why);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_claims_under_one_question_sharing_sources_are_not_flagged() {
        let sources = "sources:\n  - Josiah Macy Jr. Foundation annual report 1950\n  - Heims, The Cybernetics Group, MIT Press 1991, p. 12\n";
        let dir = library(
            "one-question",
            &[
                ("q", &with_body("What were the Macy conferences?", "kind: question\n", "")),
                ("funding", &with_body("Macy conferences funding", &format!("kind: claim\n{sources}parents:\n  - q\n"), "The foundation paid for the meetings out of its medical budget, said its treasurer in the annual report that year.")),
                ("attendees", &with_body("Macy conferences attendees", &format!("kind: claim\n{sources}parents:\n  - q\n"), "Wiener, Mead, Bateson and von Neumann came to most of them, Heims lists, along with Lewin and Kubie.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        assert!(pair_of(&d, "funding", "attendees").is_none(), "{d:#?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_from_reads_both_sides_of_a_split() {
        let s = split_from("Research agent. Split out of [[Riots|the riots page]].\n- **Now on their own pages:** the money ([[The Macy money]], likely) and [[lsd-firsts]].\nOther: [[not-this]].");
        assert_eq!(s, Split { from: vec!["riots".into()], parent: false, out: vec!["the macy money".into(), "lsd-firsts".into()] });
        assert!(split_from("This page was split out of its parent.").parent);
        assert_eq!(split_from("Each claim has its own page: [[a]]."), Split::default(), "an index isn't a split");
        assert_eq!(split_from("The SDP split from [[labour-party]] in 1981, and the family moved out of [[detroit]]."), Split::default(), "prose isn't a split");
        assert_eq!(split_from("- **Split off from [[riots]]** on Nov 26.").from, ["riots"]);
    }

    /// `![[x.pdf]]` names a file (10.2a), never a page split out.
    #[test]
    fn split_from_skips_an_embed() {
        assert_eq!(split_from("Now on their own pages: ![[x.pdf]] and [[b]].").out, ["b"]);
        assert_eq!(split_from("Split out of ![[x.pdf]].").from, Vec::<String>::new());
    }

    #[test]
    fn a_parent_saying_its_child_is_on_its_own_page_is_flagged() {
        let dir = library(
            "own-page",
            &[
                ("study", &with_body("Abramson's CIA-funded research", "kind: claim\n", "- **Now on its own page:** the money's route ([[The Macy money]], likely).")),
                ("macy-money", &with_body("The Macy money", "kind: claim\nparents:\n  - study\n", "One sentence of its own.")),
            ],
        );
        let d = dupes(&graph::load(&dir));
        let found = pair_of(&d, "study", "macy-money").unwrap_or_else(|| panic!("{d:#?}"));
        assert_eq!(found.why, ["split out of its parent"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn source_keys_read_addresses_and_citations() {
        assert_eq!(source_keys("See https://www.Example.org/a/b/#top (read: full)"), ["url:example.org/a/b"]);
        assert_eq!(source_keys("Heims, The Cybernetics Group, MIT Press 1991 (read: summary)"), ["cite:heims cybernetics group mit press 1991"]);
        assert!(source_keys("Wikipedia").is_empty(), "too short to tell");
        // One piece cited in two wordings shares its opening words.
        let a = source_keys("PolitiFact, \"Photos of 'George Soros riot dance squad' buses were doctored,\" June 3 2020 (full text)");
        let b = source_keys("PolitiFact, Photos of George Soros riot dance squad buses were doctored, June 3 2020, and on the Louisville U-Haul claim (summary)");
        assert_eq!(shared_sources(&[a], &[b]), 1);
        // Two filings that start alike are still two sources.
        let fpos = source_keys("IRS e-filed Form 990-PF grant list, Foundation to Promote Open Society, tax year 2020 (read: full)");
        let osi = source_keys("IRS e-filed Form 990-PF grant list, Open Society Institute, tax year 2015 (read: full)");
        let osi_2016 = source_keys("IRS e-filed Form 990-PF grant list, Open Society Institute, tax year 2016 (read: full)");
        assert_eq!(shared_sources(&[osi_2016], std::slice::from_ref(&osi)), 0, "one filing, two years");
        assert_eq!(shared_sources(&[fpos], &[osi]), 0);
    }
}
