//! Reads a library folder into pages and typed links.
//!
//! **The library**: `README.md` is the root ("Library"), and every page is one file
//! in `pages/`, with typed links in its frontmatter (see `FORMAT.md`). Every page
//! can be written. A page marked `long: true` is a long note: its `## Sources` list
//! fills the sources column, and Markdown links in its text count as jumps with no
//! label. A long note also marked `list: true` (To read) is a list: its links make
//! no jumps; each page they name is marked as on it instead.
//!
//! **Today's research folder** is still read, for `delve migrate` and the
//! tests: thought files in `thoughts/`, long notes at the top (read-only),
//! and topics from the README index.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::SystemTime;

pub mod aka;
mod checks;
mod contacts;
mod cruxes;
mod labels;
mod link_warnings;
mod link_words;
mod links;
mod loader;
mod note_text;
mod pages;
mod read_page;
mod ties;
mod warning;
pub use labels::{agent_label_word, merge_word, parse_label, parse_label_by, parse_merge, MergeMark};
pub use links::{Link, LinkKind, Neighbour};
pub use link_words::{documented_refusal, parse_link, parse_link_with_custom, Contact, LinkWords};
pub use loader::{index_topics, is_library, load, load_pages, no_thought, pages_dir, stamp, topic_id};
pub use note_text::{note_links, note_title, slugify};
pub use pages::{Kind, Question, Stance, Thought, What, Work};
pub(crate) use checks::page_name;
pub(crate) use read_page::CORE_FRONTMATTER_KEYS;
pub use ties::{join_end_fits, join_rule};
pub use warning::{Warning, WARNING_KINDS};

/// The page-format specification shipped with the binary, checked by `delve scan`.
pub const FORMAT: &str = include_str!("../FORMAT.md");

/// The root's id: the library's README.
pub const ROOT: &str = "library";

/// A bus with more pages than this is long: the die folds its agent pages
/// (`scene::fold`), and the health report lists it as hot (`health`).
pub const LONG_BUS: usize = 9;

/// How well a link or thought is proven (DOCUMENTED, DISPUTED, FALSE or
/// none). It lives in `crates/delve-base` since refactor 2c, so the drawing
/// can read label words without this library; it's still `graph::Label`.
pub use delve_base::label::Label;

// (`PartialEq`: a shot reuses HEALTH's scan only while its pages are the
// library's as read, `shot::health_scans`.)
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Graph {
    pub thoughts: BTreeMap<String, Thought>,
    pub links: Vec<Link>,
    /// Indices in the loader's append-only link list where a contact word
    /// was dropped from a funding line. Keep that line out of the funding
    /// evidence without changing the link shown on the map or in JSON.
    pub(crate) funding_with_contact: BTreeSet<usize>,
    pub problems: Vec<String>,
    /// Newest change time of anything read, to notice edits.
    pub stamp: Option<SystemTime>,
    /// Unconfirmed agent labels, as `review` gives them.
    agent_labels: Vec<(String, Option<String>)>,
    /// (list page, page it names): a list page's links, kept out of `links`.
    list_entries: Vec<(String, String)>,
    /// `delve scan`'s warnings (step 6.1), in the order found. They never
    /// fail the scan; `problems` do.
    pub warnings: Vec<Warning>,
    /// Resolved `<library>/schema.toml`, if present and valid (8.5c).
    pub schema: Option<crate::schema::Schema>,
    /// Schema-specific problems (parse errors, `takes_label`, typed field & custom link violations).
    pub schema_problems: Vec<String>,
    /// The library's Home page id (empty in `Graph::default()`; resolved by `home_id`).
    pub home: String,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Neighbours {
    pub parents: Vec<Neighbour>,
    pub children: Vec<Neighbour>,
    pub jumps: Vec<Neighbour>,
    pub siblings: Vec<Neighbour>,
}

impl Graph {
    pub fn get(&self, id: &str) -> Option<&Thought> {
        self.thoughts.get(id)
    }

    pub fn has_synthetic_root(&self) -> bool {
        self.thoughts.values().any(|t| t.kind == Kind::Root)
    }

    pub fn home_id(&self) -> &str {
        if !self.home.is_empty() && self.thoughts.contains_key(&self.home) {
            return &self.home;
        }
        if self.thoughts.get("home").is_some_and(|t| t.home) {
            return "home";
        }
        if let Some((id, _)) = self.thoughts.iter().find(|(_, t)| t.home) {
            return id.as_str();
        }
        if self.thoughts.contains_key(ROOT) {
            return ROOT;
        }
        self.thoughts.keys().next().map(String::as_str).unwrap_or(ROOT)
    }

    pub fn is_home(&self, id: &str) -> bool {
        self.home_id() == id && self.thoughts.contains_key(id)
    }

    pub fn top_ids(&self) -> Vec<String> {
        if self.has_synthetic_root() {
            return vec![ROOT.to_string()];
        }
        let mut has_parent: BTreeSet<&str> = BTreeSet::new();
        let mut has_child: BTreeSet<&str> = BTreeSet::new();
        for link in &self.links {
            if link.kind == LinkKind::Child
                && link.from != link.to
                && self.thoughts.contains_key(&link.from)
                && self.thoughts.contains_key(&link.to)
            {
                has_child.insert(link.from.as_str());
                has_parent.insert(link.to.as_str());
            }
        }
        let home = self.home_id();
        self.thoughts
            .keys()
            .filter(|id| !has_parent.contains(id.as_str()) && (id.as_str() == home || has_child.contains(id.as_str())))
            .cloned()
            .collect()
    }

    pub fn is_top(&self, id: &str) -> bool {
        if !self.thoughts.contains_key(id) {
            return false;
        }
        if self.has_synthetic_root() {
            return id == ROOT;
        }
        let has_parent = self.links.iter().any(|l| {
            l.kind == LinkKind::Child && l.to == id && l.from != id && self.thoughts.contains_key(&l.from)
        });
        if has_parent {
            return false;
        }
        id == self.home_id()
            || self.links.iter().any(|l| {
                l.kind == LinkKind::Child && l.from == id && l.to != id && self.thoughts.contains_key(&l.to)
            })
    }

    /// Everything linked to `id`, sorted by title (proposed thoughts last).
    pub fn neighbours(&self, id: &str) -> Neighbours {
        let mut parents = BTreeMap::new();
        let mut children = BTreeMap::new();
        let mut jumps = BTreeMap::new();
        let add = |map: &mut BTreeMap<String, Neighbour>, other: &str, link: &Link| {
            if other == id || !self.thoughts.contains_key(other) {
                return;
            }
            let entry = map.entry(other.to_string()).or_insert_with(|| Neighbour::new(other));
            // The ticks drawn are the side with the most sources (on a tie,
            // the centre's own, so they light its notes from either end).
            if link.cites.len() > entry.cites.len() || (!link.cites.is_empty() && link.cites.len() == entry.cites.len() && link.on == id) {
                entry.cites = link.cites.clone();
                entry.cites_here = link.on == id;
            }
            // Two sides may both write a link. If their labels differ, the
            // sources disagree: that is DISPUTED (and `load` reports it).
            if entry.label == Label::None {
                entry.label = link.label;
                entry.sources = entry.sources.max(link.sources);
                entry.label_by_agent = link.label_by_agent;
                entry.label_model = link.label_model.clone();
            } else if link.label != Label::None && link.label != entry.label {
                entry.label = Label::Disputed;
                entry.sources = entry.sources.max(link.sources);
                entry.label_by_agent |= link.label_by_agent;
            } else {
                entry.sources = entry.sources.max(link.sources);
                entry.label_by_agent |= link.label_by_agent && link.label != Label::None;
            }
            // Of two agents' labels on one link, the first one that names its model.
            if entry.label_model.is_none() && link.label_by_agent {
                entry.label_model = link.label_model.clone();
            }
            if entry.stance == Stance::None {
                entry.stance = link.stance;
            }
            entry.influence |= link.influence;
            if entry.known.is_none() {
                entry.known = link.known;
            }
            for carrier in &link.via {
                if !entry.via.contains(carrier) {
                    entry.via.push(carrier.clone());
                }
            }
            for push in &link.push {
                if !entry.push.contains(push) {
                    entry.push.push(*push);
                }
            }
            entry.funds |= link.funds;
            entry.steers |= link.steers;
            if entry.when.is_none() {
                entry.when.clone_from(&link.when);
            }
            entry.served |= link.served;
            entry.authored |= link.authored;
            if entry.role.is_none() {
                entry.role.clone_from(&link.role);
            }
            if entry.contact.is_none() && link.contact.is_some() {
                (entry.contact, entry.contact_theirs) = (link.contact, link.from == other);
            }
            entry.crux |= link.crux;
            for word in &link.custom_words {
                if !entry.custom_words.contains(word) {
                    entry.custom_words.push(word.clone());
                }
            }
        };
        for link in &self.links {
            match link.kind {
                LinkKind::Child if link.from == id => add(&mut children, &link.to, link),
                LinkKind::Child if link.to == id => add(&mut parents, &link.from, link),
                LinkKind::Jump if link.from == id => add(&mut jumps, &link.to, link),
                LinkKind::Jump if link.to == id => add(&mut jumps, &link.from, link),
                _ => {}
            }
        }
        // A thought that is both parent and child shows once, as a parent.
        for key in parents.keys() {
            children.remove(key);
            jumps.remove(key);
        }
        for key in children.keys() {
            jumps.remove(key);
        }
        let mut siblings = BTreeMap::new();
        for parent in parents.keys() {
            for link in &self.links {
                if link.kind == LinkKind::Child && &link.from == parent && link.to != id && !parents.contains_key(&link.to) && !children.contains_key(&link.to) && !jumps.contains_key(&link.to) && self.thoughts.contains_key(&link.to) {
                    siblings.insert(link.to.clone(), Neighbour::new(&link.to));
                }
            }
        }
        let sorted = |map: BTreeMap<String, Neighbour>| {
            let mut list: Vec<Neighbour> = map.into_values().collect();
            list.sort_by_cached_key(|n| {
                let thought = &self.thoughts[&n.id];
                (thought.proposed, thought.title.to_lowercase())
            });
            list
        };
        Neighbours { parents: sorted(parents), children: sorted(children), jumps: sorted(jumps), siblings: sorted(siblings) }
    }

    /// Thoughts that match `query`, best first (`find_hits` without the why).
    pub fn find(&self, query: &str, limit: usize) -> Vec<&Thought> {
        self.find_hits(query, limit).into_iter().map(|(t, _)| t).collect()
    }

    /// Thoughts that match `query` (`matching`: every word inside the
    /// title first, as before, then plurals, typos, the id and subjects),
    /// best first, each with how it matched.
    pub fn find_hits(&self, query: &str, limit: usize) -> Vec<(&Thought, crate::matching::Hit)> {
        let query = crate::matching::Query::new(query);
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(&Thought, crate::matching::Hit)> = self.thoughts.values().filter_map(|t| query.score(&t.title, &t.id, &t.subjects).map(|h| (t, h))).collect();
        hits.sort_by(|(a, x), (b, y)| (x.rank, &a.title).cmp(&(y.rank, &b.title)));
        hits.truncate(limit);
        hits
    }

    /// Merge proposals waiting for the user, as (DROP, its mark), by DROP's id:
    /// beside `review` (the labels), and shown in the same review list.
    /// Only marks whose KEEP exists.
    pub fn merges(&self) -> Vec<(String, MergeMark)> {
        self.thoughts.values().filter_map(|t| t.merge.clone().filter(|m| self.thoughts.contains_key(&m.keep)).map(|m| (t.id.clone(), m))).collect()
    }

    /// Every subject any page has (its own or inherited), sorted.
    pub fn all_subjects(&self) -> Vec<String> {
        let all: BTreeSet<&String> = self.thoughts.values().flat_map(|t| t.subjects.iter()).collect();
        all.into_iter().cloned().collect()
    }

    /// Unconfirmed agent labels: (page id, None) for a page's own label,
    /// (page id, Some(other id)) for a link label written in that page.
    pub fn review(&self) -> Vec<(String, Option<String>)> {
        self.agent_labels.clone()
    }

    /// How the influence between `a` and `b` is known, from whichever page's
    /// line says it (a link can be written on both).
    pub fn known_between(&self, a: &str, b: &str) -> Option<Known> {
        self.links.iter().filter(|l| l.kind != LinkKind::Jump && ((l.from == a && l.to == b) || (l.from == b && l.to == a))).find_map(|l| l.known)
    }

    /// Why a review-list entry can't be confirmed, or None: an agent's
    /// DOCUMENTED written on `page`'s line to `other`, on a link either
    /// page says is exposure or inference (`documented_refusal`). Such a
    /// mark stays on the list until it's changed by hand or relabelled.
    pub fn held(&self, page: &str, other: Option<&str>) -> Option<String> {
        let other = other?;
        let link = self.links.iter().find(|l| l.on == page && l.label_by_agent && ((l.from == page && l.to == other) || (l.from == other && l.to == page)))?;
        let words = LinkWords { label: link.label, known: link.known.or_else(|| self.known_between(page, other)), ..LinkWords::default() };
        documented_refusal(&words)
    }

    /// Rebuilds the review list from the pages' and links' marks, for marks
    /// set in memory (`shot --demo`). A link label keeps the page it was
    /// written in when the list had it; a new one is listed under the link's
    /// upper end. Same order as at load.
    pub fn refresh_review(&mut self) {
        let mut list: Vec<(String, Option<String>)> =
            self.thoughts.values().filter(|t| t.label_by_agent && t.label != Label::None).map(|t| (t.id.clone(), None)).collect();
        for link in self.links.iter().filter(|l| l.label_by_agent && l.label != Label::None) {
            let known = self.agent_labels.iter().find(|(page, other)| {
                other.as_ref().is_some_and(|other| (*page == link.from && *other == link.to) || (*page == link.to && *other == link.from))
            });
            list.push(known.cloned().unwrap_or_else(|| (link.from.clone(), Some(link.to.clone()))));
        }
        list.sort();
        list.dedup();
        self.agent_labels = list;
    }
}

/// Splits `---` frontmatter from the body. None when there is none.
fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    let end = rest.find("\n---")?;
    let front = &rest[..end];
    let after = &rest[end + 4..];
    let body = after.split_once('\n').map(|(_, b)| b).unwrap_or("");
    Some((front, body))
}

/// The small part of YAML pages use: `key: value` and `key:` followed by
/// `  - item` lines. Quotes around a value are taken off.
fn parse_front(front: &str) -> Result<HashMap<String, Vec<String>>, String> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<String> = None;
    for (number, line) in front.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(item) = trimmed.strip_prefix("- ").or_else(|| (trimmed == "-").then_some("")) {
            let key = current.as_ref().ok_or(format!("line {}: a list item with no key above it", number + 1))?;
            map.get_mut(key).expect("key added when seen").push(unquote(item));
            continue;
        }
        let (key, value) = trimmed.split_once(':').ok_or(format!("line {}: expected 'key: value'", number + 1))?;
        let key = key.trim().to_string();
        let value = value.trim();
        let entry = map.entry(key.clone()).or_default();
        if value.starts_with('[') && value.ends_with(']') {
            entry.extend(value[1..value.len() - 1].split(',').map(unquote).filter(|v| !v.is_empty()));
        } else if !value.is_empty() {
            entry.push(unquote(value));
        }
        current = Some(key);
    }
    Ok(map)
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if value.len() >= 2 && value.starts_with(quote) && value.ends_with(quote) {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// How an influence is known (step 6.1): the person said so (`own-words`,
/// can be DOCUMENTED), a record shows the idea reached them (`exposure`),
/// or a scholar argues it (`inference`). The last two are DISPUTED at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Known {
    OwnWords,
    Exposure,
    Inference,
}

impl Known {
    pub fn parse(word: &str) -> Option<Known> {
        match word.trim().to_ascii_lowercase().as_str() {
            "own-words" => Some(Known::OwnWords),
            "exposure" => Some(Known::Exposure),
            "inference" => Some(Known::Inference),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Known::OwnWords => "own-words",
            Known::Exposure => "exposure",
            Known::Inference => "inference",
        }
    }
}

/// Whether an idea was `pushed` (someone paid or campaigned; needs a
/// source number) or `pulled` (taken up unasked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Push {
    Pushed,
    Pulled,
}

impl Push {
    pub fn parse(word: &str) -> Option<Push> {
        match word.trim().to_ascii_lowercase().as_str() {
            "pushed" => Some(Push::Pushed),
            "pulled" => Some(Push::Pulled),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Push::Pushed => "pushed",
            Push::Pulled => "pulled",
        }
    }
}

/// The carriers an influence link may name after `via` (`via book`).
pub const CARRIERS: [&str; 6] = ["book", "teacher", "meeting", "money", "institution", "media"];

/// "book, teacher, meeting, money, institution or media".
pub fn carriers_words() -> String {
    format!("{} or {}", CARRIERS[..5].join(", "), CARRIERS[5])
}

#[cfg(test)]
mod tests;
