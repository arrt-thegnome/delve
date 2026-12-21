//! Finding the pages for a question (step 10.1b): the question's vector
//! against every piece, one score per page (its best piece), and the
//! prompt the chat model gets, cut to the context budget.

use std::collections::BTreeMap;

use super::index::normal;
use super::near::dot;
use super::{pieces, Index, NOTHING_THRESHOLD};
use crate::graph::{Graph, Kind, Thought};
use crate::wording;

/// How many pages a question gets by default (`--limit` 1 to 20).
pub const DEFAULT_LIMIT: usize = 8;

/// Characters of page text the prompt holds at most: about 6,000 of
/// `NUM_CTX`'s 8,192 tokens, leaving room for the rules and the answer.
pub const PAGES_BUDGET: usize = 18_000;

/// A page found for a question, and the text it's sent with.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub page: String,
    pub score: f32,
    /// The long note's matching section, else None.
    pub heading: Option<String>,
    /// What the model reads of it: a short page whole, a long note's best
    /// section.
    pub text: String,
}

/// A page's text as the chat model was given it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub id: String,
    pub title: String,
    /// The long note's section that was sent, else None.
    pub section: Option<String>,
    /// The text after the cut, without the words that say it was cut.
    pub text: String,
    /// Characters cut off its end (0: sent whole).
    pub cut: usize,
}

/// The prompt: the rules, and the question with its pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    /// Each page's text as it stands in `user`, in the same order.
    pub passages: Vec<Passage>,
}

/// The rules the chat model gets, as sent.
pub const RULES: &str = "You answer a question from a research library, using only the pages given with it. Rules:
1. Use only what the pages say. Add nothing from elsewhere.
2. End every sentence that states something from a page with that page's id in square brackets, like [page-id]. For two pages write [one-id][other-id]. Use only the ids given.
3. If the pages don't answer the question, say so plainly in one sentence, and don't guess.
4. If the question has sides, or the pages disagree, give each side with its pages; don't choose one.
5. Be brief: a few sentences in plain words.";

/// The `limit` pages closest to the question's vector, best first: never
/// a list page or the root, nor a page the library no longer has (archived
/// since the index was built).
pub fn find(index: &Index, graph: &Graph, question: &[f32], limit: usize) -> Vec<Found> {
    let q = normal(question.to_vec());
    let shown = |t: &&Thought| t.kind != Kind::Root && !t.list;
    let mut best: BTreeMap<&str, (f32, usize)> = BTreeMap::new();
    for (j, e) in index.entries.iter().enumerate() {
        if graph.thoughts.get(&e.page).filter(shown).is_none() {
            continue;
        }
        let score = dot(&q, index.vector(j));
        let slot = best.entry(e.page.as_str()).or_insert((f32::MIN, j));
        if score > slot.0 {
            *slot = (score, j);
        }
    }
    let mut ranked: Vec<(&str, f32, usize)> = best.into_iter().map(|(page, (score, j))| (page, score, j)).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked.truncate(limit);
    let all = pieces(graph);
    ranked
        .into_iter()
        .map(|(page, score, j)| {
            let entry = &index.entries[j];
            let t = &graph.thoughts[page];
            // A stale index (read only, Ollama down) may hold a section
            // that has moved: its heading first, then its old place.
            let mine: Vec<&super::Piece> = all.iter().filter(|p| p.page == page).collect();
            let piece = mine
                .iter()
                .find(|p| p.heading == entry.heading && p.n == entry.n)
                .or_else(|| mine.iter().find(|p| !entry.heading.is_empty() && p.heading == entry.heading))
                .or_else(|| mine.iter().find(|p| p.n == entry.n))
                .or_else(|| mine.first());
            let text = piece.map(|p| p.text.strip_prefix(&format!("{}\n\n", t.title)).unwrap_or(&p.text).to_string()).unwrap_or_default();
            // The sent section's own heading, so name and text agree.
            let heading = piece.map(|p| p.heading.clone()).filter(|h| !h.is_empty() && t.long);
            Found { page: page.to_string(), score, heading, text }
        })
        .collect()
}

/// True when the library has nothing on the question: no page, or the best
/// under `NOTHING_THRESHOLD`.
pub fn nothing(found: &[Found]) -> bool {
    found.first().is_none_or(|f| f.score < NOTHING_THRESHOLD)
}

/// The prompt for `question` with these pages, best first, each as `[id]
/// title` with its label and its text, the texts within `budget`
/// characters: when they don't fit, the longest are cut to an equal share
/// and the cut is said.
pub fn prompt(graph: &Graph, question: &str, found: &[Found], budget: usize) -> Prompt {
    let cap = share(&found.iter().map(|f| f.text.chars().count()).collect::<Vec<_>>(), budget);
    let mut user = format!("Question: {question}\n\nPages, closest first:\n");
    let mut passages = Vec::new();
    for f in found {
        let Some(t) = graph.get(&f.page) else { continue };
        let label = wording::label_words(t.label, t.label_by_agent).map(|w| format!(" · {w}")).unwrap_or_default();
        let section = f.heading.as_ref().map(|h| format!(" (section: {h})")).unwrap_or_default();
        let (text, more) = cut(&f.text, cap);
        let notice = if more > 0 { format!(" … (cut here: {more} more characters of this page aren't shown)") } else { String::new() };
        user.push_str(&format!("\n[{}] {}{label}{section}\n{text}{notice}\n", t.id, t.title));
        passages.push(Passage { id: t.id.clone(), title: t.title.clone(), section: f.heading.clone(), text: text.to_string(), cut: more });
    }
    Prompt { system: RULES.to_string(), user, passages }
}

/// The most characters each text may keep so that all fit in `budget`
/// (short ones whole, the rest an equal share of what's left).
fn share(lengths: &[usize], budget: usize) -> usize {
    let mut sorted = lengths.to_vec();
    sorted.sort_unstable();
    let mut left = budget;
    for (i, len) in sorted.iter().enumerate() {
        let each = left / (sorted.len() - i);
        if *len > each {
            return each;
        }
        left -= len;
    }
    usize::MAX
}

/// The text within `cap` characters, cut at a word, and how many
/// characters that leaves out.
fn cut(text: &str, cap: usize) -> (&str, usize) {
    let total = text.chars().count();
    if total <= cap {
        return (text.trim(), 0);
    }
    let end = text.char_indices().nth(cap).map_or(text.len(), |(i, _)| i);
    let kept = &text[..end];
    let kept = kept.rfind(char::is_whitespace).map_or(kept, |i| &kept[..i]).trim_end();
    (kept, total - kept.chars().count())
}
