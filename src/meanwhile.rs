//! Meanwhile: the rest of the library from a question's years, under its
//! timeline's rows. No drawing here:
//! the strip is `scene/timeline/strip_marks.rs`.
//!
//! Its pages: every page other than the question and its rows whose
//! `when:` (read by `dates::parse`) **starts** within the question's
//! years, from the timeline's earliest start to its latest end (an open
//! end runs to now). Linked or not. A page with no `when:`, or one Delve
//! can't read, has no years and isn't in it; the strip says how many
//! unreadable ones it left out, when there are any.
//!
//! A page's subject (Delve had none; the mock-up's rule): its own first
//! `subjects:`, as written, else its parents', up the parents, depth
//! first in the order the links were read, stopping on a loop; none at
//! all is NO SUBJECT. As with Delve's own subjects, none passes down an
//! influence link (FORMAT.md, subjects).
//!
//! Top by links: parents, children and jumps, both sides, each pair
//! once, most first, ties by title. Never by visits (Delve keeps none).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::dates::When;
use crate::graph::{Graph, LinkKind};
use crate::timeline::{span_of, year_words, Axis, Timeline};

/// A page with no subject anywhere up its parents.
pub const NO_SUBJECT: &str = "NO SUBJECT";

/// One page in Meanwhile.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    /// The `when:` as the page wrote it.
    pub when_text: String,
    pub when: When,
    /// Where it starts, in years.
    pub start: f64,
    /// Its subject (lowercase, as Delve reads subjects); None: no subject.
    pub subject: Option<String>,
    /// Its parents, children and jumps, each other page once.
    pub links: usize,
}

impl Page {
    /// "TECHNOLOGY", or NO SUBJECT.
    pub fn subject_words(&self) -> String {
        subject_name(&self.subject)
    }

    /// Its words on the axis: "◆ 1950 · 1 LINK · TECHNOLOGY".
    pub fn words(&self) -> String {
        format!("◆ {} · {} LINK{} · {}", self.when_text.trim(), self.links, if self.links == 1 { "" } else { "S" }, self.subject_words())
    }
}

fn subject_name(s: &Option<String>) -> String {
    s.as_deref().map_or(NO_SUBJECT.to_string(), str::to_uppercase)
}

/// A lane: one subject, or the rest together ("3 OTHER SUBJECTS").
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Lane {
    /// Its name as drawn, without its total.
    pub name: String,
    pub total: usize,
    /// The subjects it holds.
    pub subjects: Vec<Option<String>>,
}

/// A stretch of the axis a count chip stands for: part of a stretch of
/// years, or a whole cut.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Bucket {
    pub from: f64,
    pub to: f64,
    pub xa: f32,
    pub xb: f32,
    /// A cut: none of the question's pages, but Meanwhile's can start in it.
    pub cut: bool,
}

/// A question's Meanwhile.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize)]
pub struct Meanwhile {
    /// Oldest start first, then title.
    pub pages: Vec<Page>,
    /// The question's years (None: none of its rows is dated).
    pub years: Option<(f64, f64)>,
    /// Pages left out because Delve can't read their `when:`.
    pub unreadable: usize,
}

impl Meanwhile {
    pub fn build(graph: &Graph, timeline: &Timeline) -> Meanwhile {
        let years = timeline.years();
        let mut own: BTreeSet<&str> = timeline.rows.iter().map(|r| r.id.as_str()).collect();
        own.insert(timeline.question.as_str());
        let links = link_counts(graph);
        let parents = parent_map(graph);
        let mut pages = Vec::new();
        let mut unreadable = 0;
        for t in graph.thoughts.values() {
            if own.contains(t.id.as_str()) || t.dates.trim().is_empty() {
                continue;
            }
            let Some(when) = crate::dates::parse(&t.dates) else {
                unreadable += 1;
                continue;
            };
            let start = span_of(&when, timeline.now).from;
            let Some((a, b)) = years else { continue };
            if start < a || start > b {
                continue;
            }
            pages.push(Page {
                id: t.id.clone(),
                title: t.title.clone(),
                when_text: t.dates.clone(),
                when,
                start,
                subject: subject_in(graph, &parents, &t.id),
                links: links.get(t.id.as_str()).copied().unwrap_or(0),
            });
        }
        pages.sort_by(|p, q| p.start.total_cmp(&q.start).then_with(|| p.title.to_lowercase().cmp(&q.title.to_lowercase())));
        Meanwhile { pages, years, unreadable }
    }

    /// "MEANWHILE 503".
    pub fn head(&self) -> String {
        format!("MEANWHILE {}", self.pages.len())
    }

    /// The header's words after it: the years, how it's laid out, how it
    /// ranks, and the unreadable ones left out (when there are any).
    pub fn words(&self) -> String {
        let years = match self.years {
            Some((a, b)) => format!("other pages from {} to {}, linked or not", year_words(a), year_words(b - 0.01)),
            None => "no dated rows, so no years".to_string(),
        };
        let mut out = format!("{years} · a lane per subject, a count per stretch · top by links (parents, children and jumps), never by visits");
        if self.unreadable > 0 {
            out.push_str(&format!(" · {} with a when: Delve can't read, left out", self.unreadable));
        }
        out
    }

    /// A small window's one line, after the head.
    pub fn small_words(&self) -> String {
        "by subject · ↓ opens it".to_string()
    }

    /// The top `n` subjects by count (ties by name), then the rest in one
    /// lane, "K OTHER SUBJECTS", when any are left.
    pub fn lanes(&self, n: usize) -> Vec<Lane> {
        let mut by: BTreeMap<Option<String>, usize> = BTreeMap::new();
        for p in &self.pages {
            *by.entry(p.subject.clone()).or_default() += 1;
        }
        let mut subjects: Vec<(Option<String>, usize)> = by.into_iter().collect();
        subjects.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| subject_name(&a.0).cmp(&subject_name(&b.0))));
        let mut out: Vec<Lane> = subjects.iter().take(n).map(|(s, c)| Lane { name: subject_name(s), total: *c, subjects: vec![s.clone()] }).collect();
        let rest: Vec<&(Option<String>, usize)> = subjects.iter().skip(n).collect();
        if !rest.is_empty() {
            let k = rest.len();
            out.push(Lane {
                name: format!("{k} OTHER SUBJECT{}", if k == 1 { "" } else { "S" }),
                total: rest.iter().map(|r| r.1).sum(),
                subjects: rest.iter().map(|r| r.0.clone()).collect(),
            });
        }
        out
    }

    /// A lane's count in each bucket. Every page lands in exactly one, so
    /// they add up to the lane's total.
    pub fn counts(&self, lane: &Lane, buckets: &[Bucket]) -> Vec<usize> {
        let mut out = vec![0; buckets.len()];
        if buckets.is_empty() {
            return out;
        }
        for p in self.pages.iter().filter(|p| lane.subjects.contains(&p.subject)) {
            out[bucket_of(buckets, p.start)] += 1;
        }
        out
    }

    /// The top `n` by links, most first, ties by title.
    pub fn top(&self, n: usize) -> Vec<&Page> {
        let mut all: Vec<&Page> = self.pages.iter().collect();
        all.sort_by(|a, b| b.links.cmp(&a.links).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())).then_with(|| a.id.cmp(&b.id)));
        all.truncate(n);
        all
    }
}

/// Which bucket a start falls in: buckets run left to right without gaps;
/// before the first is the first, past the last the last.
fn bucket_of(buckets: &[Bucket], start: f64) -> usize {
    buckets.iter().position(|b| start < b.to).unwrap_or(buckets.len() - 1)
}

/// The axis cut into buckets: each stretch into equal parts at least
/// `min_w` wide (one, if it's narrower), and each cut a bucket of its own,
/// left to right.
pub fn buckets(axis: &Axis, min_w: f32) -> Vec<Bucket> {
    let mut out = Vec::new();
    for (i, s) in axis.segs.iter().enumerate() {
        if i > 0 {
            if let Some(b) = axis.breaks.get(i - 1) {
                out.push(Bucket { from: b.from, to: b.to, xa: b.xa, xb: b.xb, cut: true });
            }
        }
        let n = (((s.xb - s.xa) / min_w).floor() as usize).max(1);
        for k in 0..n {
            let (f, g) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            out.push(Bucket {
                from: s.from + (s.to - s.from) * f,
                to: s.from + (s.to - s.from) * g,
                xa: s.xa + (s.xb - s.xa) * f as f32,
                xb: s.xa + (s.xb - s.xa) * g as f32,
                cut: false,
            });
        }
    }
    out
}

/// Every page's parents, children and jumps, each pair once.
fn link_counts(graph: &Graph) -> HashMap<&str, usize> {
    let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    for l in &graph.links {
        if l.from == l.to || !graph.thoughts.contains_key(&l.from) || !graph.thoughts.contains_key(&l.to) {
            continue;
        }
        let (a, b) = if l.from < l.to { (l.from.as_str(), l.to.as_str()) } else { (l.to.as_str(), l.from.as_str()) };
        pairs.insert((a, b));
    }
    let mut out: HashMap<&str, usize> = HashMap::new();
    for (a, b) in pairs {
        *out.entry(a).or_default() += 1;
        *out.entry(b).or_default() += 1;
    }
    out
}

/// Each page's plain parents (not influence), in the order read.
fn parent_map(graph: &Graph) -> HashMap<&str, Vec<&str>> {
    let mut out: HashMap<&str, Vec<&str>> = HashMap::new();
    for l in graph.links.iter().filter(|l| l.kind == LinkKind::Child && !l.influence) {
        if graph.thoughts.contains_key(&l.from) {
            let list = out.entry(l.to.as_str()).or_default();
            if !list.contains(&l.from.as_str()) {
                list.push(l.from.as_str());
            }
        }
    }
    out
}

/// A page's subject: its own first, else its parents', depth first.
pub fn subject(graph: &Graph, id: &str) -> Option<String> {
    subject_in(graph, &parent_map(graph), id)
}

fn subject_in<'g>(graph: &'g Graph, parents: &HashMap<&'g str, Vec<&'g str>>, id: &str) -> Option<String> {
    fn walk<'g>(graph: &'g Graph, parents: &HashMap<&'g str, Vec<&'g str>>, id: &'g str, seen: &mut BTreeSet<&'g str>) -> Option<String> {
        if !seen.insert(id) {
            return None;
        }
        if let Some(s) = graph.get(id).and_then(|t| t.first_subject.clone()) {
            return Some(s);
        }
        for up in parents.get(id).into_iter().flatten() {
            if let Some(s) = walk(graph, parents, up, seen) {
                return Some(s);
            }
        }
        None
    }
    let (key, _) = graph.thoughts.get_key_value(id)?;
    walk(graph, parents, key.as_str(), &mut BTreeSet::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::write_fixture;

    const NOW: f64 = 2026.9;

    fn library(name: &str) -> (Graph, crate::testdir::TestDir) {
        let dir = crate::testdir::TestDir::unmade(&format!("meanwhile-{name}"));
        write_fixture(&dir).unwrap();
        (crate::graph::load(&dir), dir)
    }

    fn of(g: &Graph, q: &str) -> Meanwhile {
        Meanwhile::build(g, &Timeline::build(g, q, NOW).expect("a timeline"))
    }

    fn ids(m: &Meanwhile) -> Vec<&str> {
        let mut out: Vec<&str> = m.pages.iter().map(|p| p.id.as_str()).collect();
        out.sort();
        out
    }

    /// Test 1: a page whose `when:` starts inside the question's years is
    /// in, linked to the question or not.
    #[test]
    fn it_holds_pages_from_the_years_linked_or_not() {
        let (g, _) = library("holds");
        let m = of(&g, "q");
        let ids = ids(&m);
        assert!(ids.contains(&"mw-tech"), "no link to the question: {ids:?}");
        assert!(ids.contains(&"mw-linked"), "a jump to the question: {ids:?}");
        assert!(ids.contains(&"orphan"), "a page on its own: {ids:?}");
        assert_eq!(m.pages.len(), 36, "{ids:?}");
        let p = m.pages.iter().find(|p| p.id == "mw-tech").unwrap();
        assert_eq!(p.when_text, "1950");
        assert_eq!(p.start, 1950.0);
    }

    /// Test 2: it leaves out the question, its rows, a page starting before
    /// the first start or after the last end, and pages with no `when:` or
    /// one Delve can't read; an open end runs the years to now.
    #[test]
    fn it_leaves_out_the_question_its_rows_and_the_undated() {
        let (g, _) = library("leaves");
        let m = of(&g, "q");
        let ids = ids(&m);
        for out in ["q", "cave", "bartlett", "script", "narr", "frame", "prime", "replic", "undated", "renaiss", "mw-early", "mw-nowhen", "mw-unread", "mw-parent"] {
            assert!(!ids.contains(&out), "{out} is left out: {ids:?}");
        }
        assert_eq!(m.unreadable, 1, "mw-unread; renaiss is a row");
        // q's narr is "c. 1990–": the years run to now, so 2026 is in.
        assert!(ids.contains(&"mw-recent"), "{ids:?}");
        assert_eq!(m.years, Some((-375.0, NOW)));
        // big's last end is 2024's end: 2026 starts after it.
        let big = of(&g, "big");
        let bids: Vec<&str> = big.pages.iter().map(|p| p.id.as_str()).collect();
        assert!(!bids.contains(&"mw-recent"), "{bids:?}");
        for i in 1..=24 {
            assert!(!bids.contains(&format!("b{i:02}").as_str()), "big's rows are out: {bids:?}");
        }
        assert_eq!(bids, ["replic", "prime"], "2001 to 2024's end: Feb 2005 and 2016 (q's rows, not big's); 1999 is before");
        // A dated question: itself and its rows are out, others from its years in.
        let q2 = of(&g, "q2");
        let q2ids = ids_of(&q2);
        assert!(!q2ids.contains(&"q2") && !q2ids.contains(&"kid2"), "{q2ids:?}");
        assert!(q2ids.contains(&"orphan"), "1999 is in 1995 to 2000: {q2ids:?}");
        assert!(!q2ids.contains(&"mw-hub"), "1990 starts before 1995: {q2ids:?}");
    }

    fn ids_of(m: &Meanwhile) -> Vec<&str> {
        m.pages.iter().map(|p| p.id.as_str()).collect()
    }

    /// Test 3: a page's subject: its first `subjects:` (as written, not
    /// sorted); else its parent's; else NO SUBJECT; a parent loop ends.
    #[test]
    fn a_pages_subject() {
        let (g, _) = library("subject");
        assert_eq!(subject(&g, "mw-tech").as_deref(), Some("technology"));
        assert_eq!(subject(&g, "mw-parent").as_deref(), Some("music"), "first as written: music, history");
        assert_eq!(subject(&g, "mw-kid").as_deref(), Some("music"), "its parent's");
        assert_eq!(subject(&g, "mw-nosub-kid"), None);
        assert_eq!(subject(&g, "loop-a"), None, "a loop ends");
        assert_eq!(subject(&g, "loop-b"), None);
        let m = of(&g, "q");
        let p = m.pages.iter().find(|p| p.id == "loop-a").unwrap();
        assert_eq!(p.subject_words(), NO_SUBJECT);
        let p = m.pages.iter().find(|p| p.id == "mw-kid").unwrap();
        assert_eq!(p.subject_words(), "MUSIC");
    }

    /// Test 4: lanes by count (ties by name), the top N, then "K OTHER
    /// SUBJECTS" with the rest's total; each lane's counts per stretch and
    /// per cut add up to its total, a page in a cut counted in that cut.
    #[test]
    fn lanes_and_their_counts() {
        let (g, _) = library("lanes");
        let t = Timeline::build(&g, "q", NOW).unwrap();
        let m = Meanwhile::build(&g, &t);
        let lanes = m.lanes(2);
        let names: Vec<(&str, usize)> = lanes.iter().map(|l| (l.name.as_str(), l.total)).collect();
        assert_eq!(names, [("NO SUBJECT", 30), ("TECHNOLOGY", 3), ("3 OTHER SUBJECTS", 3)]);
        // Ties by name: history, music, psychology have one page each.
        let lanes = m.lanes(3);
        assert_eq!(lanes[2].name, "HISTORY");
        assert_eq!(lanes[3].name, "2 OTHER SUBJECTS");
        // Every subject shown: no "other" lane.
        assert_eq!(m.lanes(9).len(), 5);
        let axis = Axis::build(&t.stretches(), 300.0, 1500.0, 74.0);
        let buckets = buckets(&axis, 52.0);
        assert!(buckets.iter().any(|b| b.cut), "q's axis has a cut");
        assert!(buckets.iter().filter(|b| !b.cut).all(|b| b.xb - b.xa >= 52.0 - 0.01 || axis.segs.iter().any(|s| (s.xb - s.xa) < 52.0)), "{buckets:?}");
        for lane in m.lanes(2) {
            let counts = m.counts(&lane, &buckets);
            assert_eq!(counts.len(), buckets.len());
            assert_eq!(counts.iter().sum::<usize>(), lane.total, "{}", lane.name);
        }
        // mw-bc (c. 300 BC) starts inside the cut: counted in it.
        let history = m.lanes(3).into_iter().find(|l| l.name == "HISTORY").unwrap();
        let counts = m.counts(&history, &buckets);
        let at = counts.iter().position(|c| *c == 1).unwrap();
        assert!(buckets[at].cut, "{:?}", buckets[at]);
    }

    /// Test 5: top by links (parents, children and jumps, both sides, each
    /// pair once), most first, ties by title.
    #[test]
    fn top_by_links() {
        let (g, _) = library("top");
        let m = of(&g, "q");
        let top: Vec<(&str, usize)> = m.top(4).iter().map(|p| (p.id.as_str(), p.links)).collect();
        // mw-hub: tech (both sides once), bc, linked. q2: topic, kid2.
        // mw-linked: hub, q. Then mw-bc ("A page inside the cut"), first of the ones.
        assert_eq!(top, [("mw-hub", 3), ("q2", 2), ("mw-linked", 2), ("mw-bc", 1)]);
        let loop_a = m.pages.iter().find(|p| p.id == "loop-a").unwrap();
        assert_eq!(loop_a.links, 1, "two parent lines, one pair");
        let all = m.top(usize::MAX);
        assert_eq!(all.len(), m.pages.len());
        assert!(all.windows(2).all(|w| w[0].links > w[1].links || (w[0].links == w[1].links && w[0].title.to_lowercase() <= w[1].title.to_lowercase())));
        assert_eq!(m.pages.iter().find(|p| p.id == "orphan").unwrap().words(), "◆ 1999 · 0 LINKS · NO SUBJECT");
        assert_eq!(m.pages.iter().find(|p| p.id == "mw-tech").unwrap().words(), "◆ 1950 · 1 LINK · TECHNOLOGY");
    }

    /// Test 6: the header's words.
    #[test]
    fn the_header_says_what_it_holds() {
        let (g, _) = library("head");
        let m = of(&g, "q");
        assert_eq!(m.head(), "MEANWHILE 36");
        let words = m.words();
        assert!(words.starts_with("other pages from 375 BC to 2026, linked or not"), "{words}");
        assert!(words.contains("top by links (parents, children and jumps), never by visits"), "{words}");
        assert!(words.contains("1 with a when: Delve can't read, left out"), "{words}");
        assert_eq!(m.small_words(), "by subject · ↓ opens it");
        // A span's end year is its last: 1995–2000 says 2000.
        let q2 = of(&g, "q2");
        assert!(q2.words().starts_with("other pages from 1995 to 2000, linked or not"), "{}", q2.words());
        // None unreadable: not said.
        let none = Meanwhile { unreadable: 0, ..q2 };
        assert!(!none.words().contains("can't read"), "{}", none.words());
    }
}
