//! `delve context ID`'s choice of pages (step 10.14a-1): the focus and the
//! claims and open questions linked to it directly, each once, with every
//! link record that joins them as one page wrote it. It reads only the
//! graph it's given (no disk); `fit` cuts the report to a budget.
//!
//! A page's side comes only from a stance on a child link from the focus.
//! A stance on a link from the page down to the focus is the focus's own
//! stance on that page, so it's said as such and never turned round. Two
//! records that disagree put the page on no single side; nothing is
//! inferred from a page's text.

use std::collections::BTreeMap;

use crate::graph::{Graph, Link, LinkKind, Question, Stance, Thought, What};

pub mod fit;

/// Where a linked page is listed. The order is the report's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    For,
    Against,
    /// A claim with no stance, or records that disagree.
    NoStance,
    /// An open question with no stance, or records that disagree.
    OpenQuestion,
}

impl Side {
    pub fn heading(self) -> &'static str {
        match self {
            Side::For => "FOR",
            Side::Against => "AGAINST",
            Side::NoStance => "LINKED, NO SINGLE STANCE",
            Side::OpenQuestion => "OPEN QUESTIONS",
        }
    }
}

/// One linked page: where it's listed and the link records joining it to
/// the focus, in the graph's order (an exact repeat once).
pub struct Item<'a> {
    pub page: &'a Thought,
    pub side: Side,
    pub records: Vec<&'a Link>,
}

pub struct Selection<'a> {
    pub focus: &'a Thought,
    /// By side, then by id.
    pub items: Vec<Item<'a>>,
    /// Linked pages that are neither claims nor open questions.
    pub others: usize,
}

/// The focus and its linked claims and open questions; None when there's
/// no page `focus`.
pub fn select<'a>(graph: &'a Graph, focus: &str) -> Option<Selection<'a>> {
    let focus_page = graph.get(focus)?;
    let mut linked: BTreeMap<&str, Vec<&Link>> = BTreeMap::new();
    for link in &graph.links {
        let other = match (link.from == focus, link.to == focus) {
            (true, false) => link.to.as_str(),
            (false, true) => link.from.as_str(),
            _ => continue,
        };
        let records = linked.entry(other).or_default();
        if !records.contains(&link) {
            records.push(link);
        }
    }
    let (mut items, mut others) = (Vec::new(), 0);
    for (id, records) in linked {
        let Some(page) = graph.get(id) else { continue };
        let open = page.what == What::Question && page.question == Some(Question::Open);
        if page.what != What::Claim && !open {
            others += 1;
            continue;
        }
        items.push(Item { page, side: side(focus, open, &records), records });
    }
    items.sort_by_key(|item| item.side);
    Some(Selection { focus: focus_page, items, others })
}

/// The page's stance on the focus, from the focus's child links only.
fn side(focus: &str, open: bool, records: &[&Link]) -> Side {
    let mut stances = records.iter().filter(|l| l.kind == LinkKind::Child && l.from == focus && l.stance != Stance::None).map(|l| l.stance);
    match stances.next() {
        Some(first) if stances.all(|s| s == first) => match first {
            Stance::For => Side::For,
            _ => Side::Against,
        },
        _ if open => Side::OpenQuestion,
        _ => Side::NoStance,
    }
}

#[cfg(test)]
mod tests;
