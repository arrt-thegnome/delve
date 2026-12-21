//! The sides of a question (step 7.6b): For and Against, the cruxes
//! between them, each page on the crux it bears on, and the same-standard
//! plate that counts both sides the same way, with its CHECK line. Built
//! from the graph alone, so the Sides view, `delve show` and the crux run
//! read one answer.

use std::collections::{BTreeMap, BTreeSet};

use crate::graph::{Graph, Label, Neighbour, Stance, Thought, What};
use crate::reads::{self, How};

/// Two shares differ when the lower is at least this far below the
/// higher (a starting point, estimate).
pub const DIFFER: f64 = 0.25;

/// One page on a side, as a card.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Card {
    pub id: String,
    pub title: String,
    /// `wording::kind_word`: CLAIM, POSITION, THING.
    pub kind: &'static str,
    /// The link's label to the question, and whether an agent set it.
    pub link_label: Label,
    pub link_by_agent: bool,
    /// The page's own label.
    pub label: Label,
    pub label_by_agent: bool,
    /// An agent made the page (`from: agent`).
    pub agent: bool,
    /// Its sources read in full or excerpts (`How::read`), of all of them.
    pub read: usize,
    pub sources: usize,
    /// On a later crux, the number (1-based) of the first crux it's on:
    /// the dotted "also on crux 1" card. None on its first.
    pub also: Option<usize>,
}

/// One crux of the question, with its pages by side.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CruxRow {
    pub id: String,
    pub title: String,
    pub settles: String,
    /// The crux page is an agent's (`from: agent`).
    pub agent: bool,
    #[serde(rename = "for")]
    pub for_: Vec<Card>,
    pub against: Vec<Card>,
    /// Pages under the crux with no for or against link to the question.
    pub no_side: Vec<Card>,
}

/// The stanced children that hang on no crux ("On no crux").
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Loose {
    #[serde(rename = "for")]
    pub for_: Vec<Card>,
    pub against: Vec<Card>,
}

/// A weak read on a side (`reads::is_weak`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Weak {
    pub id: String,
    pub title: String,
}

/// One side's same-standard counts. Each page once, however many cruxes
/// it's on. Agent labels count like the owner's; `agent_labels` and
/// `agent_links` say how many are an agent's.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct SideCount {
    pub pages: usize,
    pub documented: usize,
    pub disputed: usize,
    #[serde(rename = "false")]
    pub false_: usize,
    pub unlabelled: usize,
    pub agent_labels: usize,
    pub links: usize,
    pub labelled: usize,
    pub agent_links: usize,
    pub sources: usize,
    pub read: usize,
    pub weak: Vec<Weak>,
}

/// The same-standard plate: each side's counts and the CHECK line.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Plate {
    #[serde(rename = "for")]
    pub for_: SideCount,
    pub against: SideCount,
    pub check: String,
}

/// A question's sides.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Sides {
    pub question: String,
    pub cruxes: Vec<CruxRow>,
    pub loose: Loose,
    /// The question's no-stance children on no crux.
    pub no_stance: Vec<Card>,
    /// The question's children with no stance, crux or not on one (the
    /// header's NO STANCE, in the timeline's words).
    pub no_stance_count: usize,
    pub plate: Plate,
}

impl Sides {
    /// None when the page has no stanced child and no crux, unless it's a
    /// question with children (no-stance ones only: CHECK rule 1).
    pub fn build(graph: &Graph, question: &str) -> Option<Sides> {
        let page = graph.get(question)?;
        let (crux_kids, evidence): (Vec<Neighbour>, Vec<Neighbour>) = graph.neighbours(question).children.into_iter().partition(|n| n.crux);
        let stanced = evidence.iter().any(|n| n.stance != Stance::None);
        let asked = page.what == What::Question && !evidence.is_empty();
        if !stanced && crux_kids.is_empty() && !asked {
            return None;
        }
        let links: BTreeMap<&str, &Neighbour> = evidence.iter().map(|n| (n.id.as_str(), n)).collect();
        let mut first = BTreeMap::new();
        let cruxes: Vec<CruxRow> = crux_kids.iter().enumerate().filter_map(|(i, c)| crux_row(graph, question, &c.id, i + 1, &links, &mut first)).collect();
        let off_crux = |stance: Stance| -> Vec<Card> {
            let off = evidence.iter().filter(|n| n.stance == stance && !first.contains_key(&n.id));
            off.filter_map(|n| card(graph, &n.id, Some(n), None)).collect()
        };
        let loose = Loose { for_: off_crux(Stance::For), against: off_crux(Stance::Against) };
        let no_stance = off_crux(Stance::None);
        let no_stance_count = evidence.iter().filter(|n| n.stance == Stance::None).count();
        let no_side: BTreeSet<&str> = cruxes.iter().flat_map(|r| r.no_side.iter().map(|c| c.id.as_str())).collect();
        let plate = Plate::of(graph, &evidence, no_side.len());
        Some(Sides { question: question.to_string(), cruxes, loose, no_stance, no_stance_count, plate })
    }

    /// "6 FOR · 2 AGAINST · 1 NO STANCE · 3 CRUXES", in the timeline's words.
    pub fn counts_words(&self) -> String {
        let n = self.cruxes.len();
        format!("{} FOR · {} AGAINST · {} NO STANCE · {n} {}", self.plate.for_.pages, self.plate.against.pages, self.no_stance_count, if n == 1 { "CRUX" } else { "CRUXES" })
    }

    /// The SIDES block `delve show` prints: the header, the plate's rows
    /// (For | Against), CHECK, each crux with its pages by side, then On no
    /// crux and No stance.
    pub fn lines(&self) -> Vec<String> {
        let (f, a) = (&self.plate.for_, &self.plate.against);
        let row = |name: &str, said: fn(&SideCount) -> String| format!("  {name} {} | {}", said(f), said(a));
        let mut out = vec![
            format!("SIDES  {}", self.counts_words()),
            row("pages", |s| s.pages.to_string()),
            row("page labels", SideCount::labels_words),
            row("links labelled", |s| format!("{} of {}{}", s.labelled, s.links, agents_words(s.agent_links))),
            row("sources read", |s| format!("{} of {}", s.read, s.sources)),
            row("weak reads", |s| if s.weak.is_empty() { "none".into() } else { s.weak.iter().map(|w| w.title.as_str()).collect::<Vec<_>>().join(", ") }),
            format!("  CHECK: {}", self.plate.check),
        ];
        for (i, r) in self.cruxes.iter().enumerate() {
            out.push(format!("  crux {}: {} [{}]{}", i + 1, r.title, r.id, if r.agent { " · an agent's" } else { "" }));
            if !r.settles.is_empty() {
                out.push(format!("    settles: {}", r.settles));
            }
            for (side, cards) in [("for", &r.for_), ("against", &r.against)] {
                if cards.is_empty() {
                    out.push(format!("    {side}: no page yet (? asks for one)"));
                }
                out.extend(cards.iter().map(|c| format!("    {side}: {}", c.words())));
            }
            out.extend(r.no_side.iter().map(|c| format!("    no side: {}", c.words())));
        }
        let loose: Vec<String> = [("for", &self.loose.for_), ("against", &self.loose.against)].iter().flat_map(|(side, cards)| cards.iter().map(move |c| format!("    {side}: {}", c.words()))).collect();
        for (heading, list) in [("On no crux", loose), ("No stance", self.no_stance.iter().map(|c| format!("    {}", c.words())).collect())] {
            if list.is_empty() {
                out.push(format!("  {heading}: none"));
            } else {
                out.push(format!("  {heading}"));
                out.extend(list);
            }
        }
        out
    }
}

/// One crux's row: the pages under it (not cruxes, not the question), each
/// on its side from its own link to the question. `first` keeps each
/// page's first crux number, for `also`.
fn crux_row(graph: &Graph, question: &str, crux: &str, number: usize, links: &BTreeMap<&str, &Neighbour>, first: &mut BTreeMap<String, usize>) -> Option<CruxRow> {
    let t = graph.get(crux)?;
    let mut row = CruxRow { id: t.id.clone(), title: t.title.clone(), settles: t.settles.clone(), agent: t.proposed, for_: Vec::new(), against: Vec::new(), no_side: Vec::new() };
    for under in graph.neighbours(crux).children.iter().filter(|n| !n.crux && n.id != question) {
        let link = links.get(under.id.as_str()).copied();
        let also = first.get(&under.id).copied();
        first.entry(under.id.clone()).or_insert(number);
        let Some(card) = card(graph, &under.id, link, also) else { continue };
        match link.map_or(Stance::None, |l| l.stance) {
            Stance::For => row.for_.push(card),
            Stance::Against => row.against.push(card),
            Stance::None => row.no_side.push(card),
        }
    }
    Some(row)
}

/// A page's card; `link` is its link to the question, if any.
fn card(graph: &Graph, id: &str, link: Option<&Neighbour>, also: Option<usize>) -> Option<Card> {
    let t = graph.get(id)?;
    let (read, sources) = reads(t);
    Some(Card {
        id: t.id.clone(),
        title: t.title.clone(),
        kind: crate::wording::kind_word(t),
        link_label: link.map_or(Label::None, |l| l.label),
        link_by_agent: link.is_some_and(|l| l.label != Label::None && l.label_by_agent),
        label: t.label,
        label_by_agent: t.label_by_agent,
        agent: t.proposed,
        read,
        sources,
        also,
    })
}

/// Sources read in full or excerpts, and all of them. Untagged: not read.
fn reads(t: &Thought) -> (usize, usize) {
    (t.sources.iter().filter(|s| reads::said_level(s).is_some_and(How::read)).count(), t.sources.len())
}

impl Card {
    /// "Title [id] · claim · read 1 of 2 · link DOCUMENTED", or "also on
    /// crux 1: Title [id]" for a repeat.
    pub fn words(&self) -> String {
        if let Some(k) = self.also {
            return format!("also on crux {k}: {} [{}]", self.title, self.id);
        }
        let link = match (self.link_label, self.link_by_agent) {
            (Label::None, _) => "no label".to_string(),
            (l, true) => format!("agent says {}", l.word()),
            (l, false) => l.word().to_string(),
        };
        let page = if self.label == Label::None { String::new() } else { format!(" · page {}{}", self.label.word(), if self.label_by_agent { " (an agent's)" } else { "" }) };
        format!("{} [{}] · {} · read {} of {} · link {link}{page}", self.title, self.id, self.kind.to_lowercase(), self.read, self.sources)
    }
}

impl SideCount {
    /// One side's counts: each stanced child once.
    fn of<'a>(graph: &Graph, side: impl Iterator<Item = &'a Neighbour>) -> SideCount {
        let mut c = SideCount::default();
        for n in side {
            let Some(t) = graph.get(&n.id) else { continue };
            c.pages += 1;
            match t.label {
                Label::Documented => c.documented += 1,
                Label::Disputed => c.disputed += 1,
                Label::False => c.false_ += 1,
                Label::None => c.unlabelled += 1,
            }
            c.agent_labels += usize::from(t.label != Label::None && t.label_by_agent);
            c.links += 1;
            c.labelled += usize::from(n.label != Label::None);
            c.agent_links += usize::from(n.label != Label::None && n.label_by_agent);
            let (read, sources) = reads(t);
            (c.read, c.sources) = (c.read + read, c.sources + sources);
            if reads::is_weak(t) {
                c.weak.push(Weak { id: t.id.clone(), title: t.title.clone() });
            }
        }
        c
    }

    /// "3 documented · 2 disputed · 1 none", or "none" with no pages.
    fn labels_words(&self) -> String {
        let parts = [(self.documented, "documented"), (self.disputed, "disputed"), (self.false_, "false"), (self.unlabelled, "none")];
        let words: Vec<String> = parts.iter().filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}")).collect();
        if words.is_empty() { "none".into() } else { format!("{}{}", words.join(" · "), agents_words(self.agent_labels)) }
    }
}

/// " (2 an agent's)" when any are, else nothing.
fn agents_words(n: usize) -> String {
    if n == 0 { String::new() } else { format!(" ({n} an agent's)") }
}

/// CHECK rule 7's line: no rule found anything to fix.
const PASSES: &str = "Both sides pass the same checks.";

impl Plate {
    /// Whether both sides pass every check (CHECK rule 7), however its line
    /// is worded.
    pub fn passes(&self) -> bool {
        self.check == PASSES
    }

    fn of(graph: &Graph, evidence: &[Neighbour], no_side: usize) -> Plate {
        let side = |s: Stance| SideCount::of(graph, evidence.iter().filter(move |n| n.stance == s));
        let (for_, against) = (side(Stance::For), side(Stance::Against));
        let check = check(&for_, &against, no_side);
        Plate { for_, against, check }
    }
}

/// N of M as a share, 0 when M is 0.
fn share((n, m): (usize, usize)) -> f64 {
    if m == 0 { 0.0 } else { n as f64 / m as f64 }
}

/// Whether two shares (N of M, 0 when M is 0) differ by `DIFFER` or more.
pub fn differ(a: (usize, usize), b: (usize, usize)) -> bool {
    (share(a) - share(b)).abs() >= DIFFER - 1e-9
}

/// A side's name and one share of it (N of M).
type Share = (&'static str, (usize, usize));

/// The lower side first, when the two shares differ: (low name, low, high
/// name, high).
fn apart(f: (usize, usize), a: (usize, usize)) -> Option<(Share, Share)> {
    if !differ(f, a) {
        return None;
    }
    Some(if share(f) < share(a) { (("For", f), ("Against", a)) } else { (("Against", a), ("For", f)) })
}

/// The CHECK line: the first rule that applies (step 7.6b-1's brief).
fn check(f: &SideCount, a: &SideCount, no_side: usize) -> String {
    if f.pages == 0 && a.pages == 0 {
        return "No page takes a side yet: set for or against on the map.".into();
    }
    if f.pages == 0 || a.pages == 0 {
        return format!("{} has no page yet: ? asks for one.", if a.pages == 0 { "Against" } else { "For" });
    }
    if let Some(((low, (n, m)), (high, (hn, hm)))) = apart((f.labelled, f.links), (a.labelled, a.links)) {
        let lead = match (n, m) {
            (0, 1) => format!("{low}'s 1 link has no label yet"),
            (0, _) => format!("{low}'s {m} links have no label yet"),
            _ => format!("{low} has {n} of {m} links labelled"),
        };
        return format!("{lead}; {high} has {hn} of {hm}. Label them before weighing the sides.");
    }
    if let Some(((low, (n, m)), (high, (hn, hm)))) = apart((f.read, f.sources), (a.read, a.sources)) {
        return format!("{low} has read {n} of {m} sources; {high} {hn} of {hm}. Read more before weighing the sides.");
    }
    for (name, s) in [("For", f), ("Against", a)] {
        match s.weak.as_slice() {
            [] => {}
            [one] => return format!("{name} rests a label on a weak read: {}.", one.title),
            many => return format!("{name} rests {} labels on weak reads.", many.len()),
        }
    }
    match no_side {
        0 => PASSES.into(),
        1 => "1 page under a crux takes no side on the question: set one on the map.".into(),
        n => format!("{n} pages under a crux take no side on the question: set one on the map."),
    }
}

#[cfg(test)]
mod tests;
