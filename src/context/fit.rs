//! `delve context`'s report, cut to an estimated token budget (step
//! 10.14a-1). The estimate is ceil(UTF-8 bytes / 3) of the whole text as
//! printed, headings, cut notes and the last newline included: no
//! tokenizer. The focus comes first; then the shortest head on each side
//! and of an open question; then every other head; then texts; then
//! sources, a round at a time, so one huge page can't crowd out short
//! evidence. Every value from a page is escaped (`wording::shown`) before
//! it's measured or cut, a cut never splits a character or an escape, and
//! a source is printed whole or not at all.

use super::{Selection, Side};
use crate::graph::{Link, LinkKind, Stance, Thought, What};
use crate::page_words::{count, facts, record_tail};
use crate::wording::{push_shown, shown};

pub const DEFAULT_TOKENS: u64 = 2_000;
pub const MAX_TOKENS: u64 = 1_000_000;
/// Titles and texts longer than these are cut even when there's room.
const TITLE_MAX: usize = 120;
const TEXT_MAX: usize = 240;
/// The least room a text is cut into, rather than left out.
const TEXT_MIN: usize = 24;
const CUT: &str = "…";

/// The estimate of `bytes` bytes: ceil(bytes / 3).
pub fn estimate(bytes: usize) -> u64 {
    (bytes as u64).div_ceil(3)
}

/// The report within `limit` estimated tokens, or Err(the least budget that
/// holds the focus and the status lines).
pub fn report(selection: &Selection, limit: u64) -> Result<String, u64> {
    let mut plan = Plan::new(selection, limit);
    let room = (limit as usize).saturating_mul(3);
    if plan.bytes() > room {
        return Err(plan.need());
    }
    let mut all = plan.clone();
    for page in &mut all.pages {
        (page.shown, page.text) = (true, page.excerpt.clone());
        page.printed.fill(true);
    }
    if all.bytes() <= room {
        return Ok(all.finish());
    }
    let reserved = [Some(Side::For), Some(Side::Against), None].map(|side| {
        let fits = |p: &&Page| p.side.is_some() && side.map_or(p.open, |s| p.side == Some(s));
        plan.pages.iter().enumerate().filter(|(_, p)| fits(p)).min_by_key(|(_, p)| p.head.len()).map(|(i, _)| i)
    });
    for i in reserved.into_iter().flatten().chain(1..plan.pages.len()) {
        plan.pages[i].shown = true;
        plan.keep_if_fits(room, |p| p.pages[i].shown = false);
    }
    let shown_pages: Vec<usize> = (0..plan.pages.len()).filter(|i| plan.pages[*i].shown).collect();
    for &i in &shown_pages {
        plan.pages[i].text = plan.pages[i].excerpt.clone();
        plan.keep_if_fits(room, |p| p.pages[i].text = None);
        if plan.pages[i].text.is_none() && plan.pages[i].excerpt.is_some() {
            // Measured with an empty cut text in place, so the room left is
            // what's left once the status line says "shortened".
            plan.pages[i].text = Some((String::new(), true));
            let left = room.saturating_sub(plan.bytes());
            plan.pages[i].text = (left >= TEXT_MIN).then(|| clip(flat(&plan.pages[i].thought.body), left.min(TEXT_MAX)));
            plan.keep_if_fits(room, |p| p.pages[i].text = None);
        }
    }
    let rounds = plan.pages.iter().map(|p| p.sources.len()).max().unwrap_or(0);
    for k in 0..rounds {
        for &i in shown_pages.iter().filter(|i| k < plan.pages[**i].sources.len()).collect::<Vec<_>>() {
            plan.pages[i].printed[k] = true;
            plan.keep_if_fits(room, |p| p.pages[i].printed[k] = false);
        }
    }
    Ok(plan.finish())
}

/// The focus (first) and each linked page, and what of them is printed.
#[derive(Clone)]
struct Plan<'a> {
    focus: String,
    pages: Vec<Page<'a>>,
    others: usize,
    limit: u64,
}

#[derive(Clone)]
struct Page<'a> {
    thought: &'a Thought,
    /// None on the focus.
    side: Option<Side>,
    open: bool,
    /// The title line, then its link records.
    head: String,
    title_cut: bool,
    /// Its text, at most `TEXT_MAX` bytes, and whether that cut it.
    excerpt: Option<(String, bool)>,
    sources: Vec<String>,
    shown: bool,
    text: Option<(String, bool)>,
    printed: Vec<bool>,
}

impl<'a> Plan<'a> {
    fn new(selection: &Selection<'a>, limit: u64) -> Plan<'a> {
        let focus = &selection.focus.id;
        let mut pages = vec![Page::new(selection.focus, None, &[], focus)];
        pages[0].shown = true;
        pages.extend(selection.items.iter().map(|item| Page::new(item.page, Some(item.side), &item.records, focus)));
        Plan { focus: shown(focus), pages, others: selection.others, limit }
    }

    fn keep_if_fits(&mut self, room: usize, undo: impl FnOnce(&mut Self)) {
        if self.bytes() > room {
            undo(self);
        }
    }

    /// The report's size at this budget (its estimate's digits at most the limit's).
    fn bytes(&self) -> usize {
        self.render(self.limit).len()
    }

    /// The least budget whose report holds this plan.
    fn need(&self) -> u64 {
        let mut at = self.clone();
        at.limit = 1;
        loop {
            let need = estimate(at.bytes());
            if need <= at.limit {
                return at.limit;
            }
            at.limit = need;
        }
    }

    /// The text, its estimate line saying its own size.
    fn finish(&self) -> String {
        let mut said = 1;
        loop {
            let text = self.render(said);
            match estimate(text.len()) {
                n if n == said => return text,
                n => said = n,
            }
        }
    }

    fn render(&self, said: u64) -> String {
        let mut out = format!("Context for {}: the page and the claims and open questions linked to it directly.\n", self.focus);
        out += &format!("Budget: {} tokens, estimated as ceil(UTF-8 bytes / 3) of this whole text, not by a tokenizer.\n", self.limit);
        let mut heading = None;
        for page in self.pages.iter().filter(|p| p.shown) {
            if heading != Some(page.side) {
                heading = Some(page.side);
                out += &page.side.map_or_else(|| "\nFOCUS (the page asked for)\n".to_string(), |s| {
                    let on_side = || self.pages.iter().filter(|p| p.side == Some(s));
                    match (on_side().filter(|p| p.shown).count(), on_side().count()) {
                        (listed, all) if listed == all => format!("\n{} ({all})\n", s.heading()),
                        (listed, all) => format!("\n{} ({listed} of {all})\n", s.heading()),
                    }
                });
            }
            out += &page.head;
            if let Some((text, _)) = &page.text {
                out += &format!("    text: {text}\n");
            }
            page.sources.iter().zip(&page.printed).filter(|(_, printed)| **printed).for_each(|(line, _)| out += line);
            if page.sources.is_empty() {
                out += "    no page sources\n";
            }
        }
        if self.pages.len() == 1 {
            out += "\nNo claims or open questions are linked to it directly.\n";
        }
        let pages = self.pages.iter().filter(|p| !p.shown).count();
        // Of the pages listed: a page left out is counted once, as a page.
        let printed = || self.pages.iter().filter(|p| p.shown);
        let sources = printed().map(|p| p.printed.iter().filter(|printed| !**printed).count()).sum();
        let dropped = printed().filter(|p| p.excerpt.is_some() && p.text.is_none()).count();
        let texts: usize = printed().map(|p| usize::from(p.title_cut) + usize::from(p.text.as_ref().is_some_and(|(_, cut)| *cut))).sum();
        let left: Vec<String> = [(pages, "page", ""), (sources, "source", ""), (dropped, "text", " left out"), (texts, "text", " shortened")].iter().filter(|(n, ..)| *n > 0).map(|(n, word, after)| format!("{}{after}", count(*n, word))).collect();
        out += &format!("\nLeft out to fit: {}.\n", if left.is_empty() { "nothing".to_string() } else { left.join(", ") });
        if self.others > 0 {
            out += &format!("Not included: {} (not claims or open questions).\n", count(self.others, "other linked page"));
        }
        out += &format!("Follow any [id] with delve show ID or delve context ID.\nEstimated {said} of {} tokens.\n", self.limit);
        out
    }
}

impl<'a> Page<'a> {
    fn new(thought: &'a Thought, side: Option<Side>, records: &[&Link], focus: &str) -> Page<'a> {
        let (title, title_cut) = clip(thought.title.chars(), TITLE_MAX);
        let mut head = format!("  {title} [{}] · {}\n", shown(&thought.id), facts(thought));
        records.iter().for_each(|link| head += &record(link, focus));
        let has_text = flat(&thought.body).next().is_some();
        Page {
            thought,
            side,
            open: thought.what == What::Question && side.is_some() && thought.question == Some(crate::graph::Question::Open),
            head,
            title_cut,
            excerpt: has_text.then(|| clip(flat(&thought.body), TEXT_MAX)),
            sources: thought.sources.iter().enumerate().map(|(n, s)| format!("    page source {}: {}\n", n + 1, shown(s))).collect(),
            shown: false,
            text: None,
            printed: vec![false; thought.sources.len()],
        }
    }
}

/// "    link: child of the focus · for the focus · written on ferry · no source cited".
fn record(link: &Link, focus: &str) -> String {
    let mut parts: Vec<String> = match (link.kind, link.from == focus, link.stance) {
        (LinkKind::Jump, ..) => vec!["jump".into()],
        (LinkKind::Child, true, Stance::None) => vec!["child of the focus".into(), "no stance".into()],
        (LinkKind::Child, true, stance) => vec!["child of the focus".into(), format!("{} the focus", stance.word())],
        (LinkKind::Child, false, Stance::None) => vec!["parent of the focus".into()],
        (LinkKind::Child, false, stance) => vec!["parent of the focus".into(), format!("the focus is {} it", stance.word())],
    };
    parts.extend(record_tail(link));
    format!("    link: {}\n", parts.join(" · "))
}

/// `text` trimmed, each run of ASCII spaces, tabs and line ends one space.
fn flat(text: &str) -> impl Iterator<Item = char> + '_ {
    let mut space = false;
    text.trim_matches(|c: char| c.is_ascii_whitespace()).chars().filter_map(move |c| match (c.is_ascii_whitespace(), space) {
        (true, true) => None,
        (white, _) => {
            space = white;
            Some(if white { ' ' } else { c })
        }
    })
}

/// `chars` escaped in at most `max` bytes: whole, or cut between two
/// characters (never inside an escape) with "…", and whether it was cut.
fn clip(chars: impl Iterator<Item = char>, max: usize) -> (String, bool) {
    let (mut out, mut keep) = (String::new(), 0);
    for c in chars {
        if out.len() + CUT.len() <= max {
            keep = out.len();
        }
        push_shown(&mut out, c);
        if out.len() > max {
            out.truncate(keep);
            out.push_str(CUT);
            return (out, true);
        }
    }
    (out, false)
}
