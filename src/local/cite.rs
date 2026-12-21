//! Checking an answer (step 10.1b): each sentence's `[page-id]` cites,
//! each one sent, in the library but not sent, or no page at all; a
//! sentence with none is the model's own words. Then the Sources (each
//! cited page once, with its label as `delve show` says it) and the Sides,
//! from the map, never from the model.

use crate::graph::{Graph, Stance, Thought};
use crate::sides::Sides;
use crate::wording;

/// What a cite points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// One of the pages the model was given.
    Sent,
    /// A page in the library, but not among those given.
    NotSent,
    /// No page has this id.
    NoPage,
}

/// One `[id]` in a sentence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Cite {
    pub id: String,
    pub mark: Mark,
}

/// One sentence of the answer, with its cites.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Sentence {
    pub text: String,
    pub cites: Vec<Cite>,
    /// No cite: the model's own words.
    pub own_words: bool,
}

/// A cited page, once.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Source {
    pub id: String,
    pub title: String,
    /// The label's word ("" for none).
    pub label: &'static str,
    pub label_by_agent: bool,
    /// The label as `delve show` says it ("label: DOCUMENTED", "label:
    /// agent says DOCUMENTED (model)"), or "no label".
    pub words: String,
}

/// A question with sides among the found pages: its For and Against pages
/// that were found, and how many more each side has in the library.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SideBlock {
    pub question: String,
    pub title: String,
    #[serde(rename = "for")]
    pub for_: Vec<Source>,
    pub against: Vec<Source>,
    pub more_for: usize,
    pub more_against: usize,
}

impl Mark {
    /// The words printed after a cite ("" when it's one sent).
    pub fn words(self) -> &'static str {
        match self {
            Mark::Sent => "",
            Mark::NotSent => "not among the pages found",
            Mark::NoPage => "no such page",
        }
    }
}

/// Words before a full stop that don't end a sentence. ("No." only before
/// a number: `short_word`.)
const SHORT: [&str; 11] = ["e.g", "i.e", "mr", "mrs", "ms", "dr", "st", "jr", "sr", "vs", "cf"];

/// The `[id]` cites in a sentence, in order, each once. `[[a wiki link]]`,
/// `[words](a link)` and a bracket with spaces aren't cites.
pub fn cites_in(sentence: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while let Some(off) = sentence[at..].find('[') {
        let i = at + off;
        let rest = &sentence[i..];
        if rest.starts_with("[[") {
            at = i + rest.find("]]").map_or(2, |e| e + 2);
            continue;
        }
        match group(rest) {
            Some((ids, len)) => {
                for id in ids {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
                at = i + len;
            }
            None => at = i + 1,
        }
    }
    out
}

/// The sentence without the cites `cites_in` finds.
pub(super) fn without_cites(sentence: &str) -> String {
    let (mut out, mut at) = (String::new(), 0);
    while let Some(off) = sentence[at..].find('[') {
        let i = at + off;
        let rest = &sentence[i..];
        let end = if rest.starts_with("[[") { i + rest.find("]]").map_or(2, |e| e + 2) } else { i + 1 };
        match group(rest) {
            Some((_, len)) => {
                out.push_str(sentence[at..i].trim_end());
                at = i + len;
            }
            None => {
                out.push_str(&sentence[at..end]);
                at = end;
            }
        }
    }
    out.push_str(&sentence[at..]);
    out.trim().to_string()
}

/// A cite group at the start of `s` (`[a]`, `[a, b]`): its ids and length.
fn group(s: &str) -> Option<(Vec<String>, usize)> {
    let rest = s.strip_prefix('[').filter(|r| !r.starts_with('['))?;
    let close = rest.find(']')?;
    if rest[close + 1..].starts_with('(') {
        return None;
    }
    let ids: Vec<String> = rest[..close].split([',', ';']).map(|id| id.trim().to_string()).collect();
    // An apostrophe too: a model that writes a title's "cybersyn's" into an
    // id has cited something, and gets "no such page", not own words.
    let id_like = |id: &String| !id.is_empty() && id.len() <= 120 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '\'')) && id.chars().any(|c| c.is_ascii_alphanumeric());
    ids.iter().all(id_like).then_some((ids, close + 2))
}

/// The answer as sentences: each line on its own, split after `.`, `!` or
/// `?` and a space; cites just after the stop go with the sentence before.
pub fn sentences(answer: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in answer.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let bytes = line.as_bytes();
        let (mut start, mut i) = (0, 0);
        while i < line.len() {
            if !matches!(bytes[i], b'.' | b'!' | b'?') || (bytes[i] == b'.' && short_word(&line[start..i], &line[i + 1..])) {
                i += 1;
                continue;
            }
            let mut end = i + 1;
            while let Some(c) = line[end..].chars().next().filter(|c| matches!(c, '"' | '\'' | ')' | '*' | '\u{201d}' | '\u{2019}')) {
                end += c.len_utf8();
            }
            // Not an end when a word follows with no space ("3.5", "a.b");
            // a cite straight after the stop ("war.[b]") still is one.
            if end < line.len() && !line[end..].starts_with(char::is_whitespace) && group(&line[end..]).is_none() {
                i = end;
                continue;
            }
            loop {
                let rest = &line[end..];
                let gap = rest.len() - rest.trim_start().len();
                match group(&rest[gap..]) {
                    Some((_, len)) => end += gap + len,
                    None => break,
                }
            }
            out.push(line[start..end].trim().to_string());
            (start, i) = (end, end);
        }
        if !line[start..].trim().is_empty() {
            out.push(line[start..].trim().to_string());
        }
    }
    out
}

/// True when the word before a full stop is an initial, a short form, a
/// numbered list's number ("2. The next point"), or "No." before a number
/// ("No. 5"; "the answer is no." ends its sentence). `after`: the text
/// after the stop.
fn short_word(before: &str, after: &str) -> bool {
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("").trim_start_matches(['(', '"', '\'']);
    let one_letter = word.chars().count() == 1 && word.chars().all(char::is_alphabetic);
    let numbered = !before.trim().is_empty() && before.trim().chars().all(|c| c.is_ascii_digit());
    let number_no = word.eq_ignore_ascii_case("no") && after.trim_start().starts_with(|c: char| c.is_ascii_digit());
    one_letter || numbered || number_no || SHORT.contains(&word.to_lowercase().as_str())
}

/// Every sentence of the answer with its cites checked against the pages
/// `sent` and the library.
pub fn check(answer: &str, sent: &[String], graph: &Graph) -> Vec<Sentence> {
    sentences(answer)
        .into_iter()
        .map(|text| {
            let cites: Vec<Cite> = cites_in(&text)
                .into_iter()
                .map(|id| {
                    let mark = if sent.contains(&id) { Mark::Sent } else if graph.thoughts.contains_key(&id) { Mark::NotSent } else { Mark::NoPage };
                    Cite { id, mark }
                })
                .collect();
            Sentence { own_words: cites.is_empty(), text, cites }
        })
        .collect()
}

/// A page as a source: its title, id and label, in `delve show`'s words.
pub(super) fn source(t: &Thought) -> Source {
    let model = t.label_model.as_ref().filter(|_| t.label_by_agent).map(|m| format!(" ({m})")).unwrap_or_default();
    let words = wording::label_words(t.label, t.label_by_agent).map_or_else(|| "no label".to_string(), |w| format!("label: {w}{model}"));
    Source { id: t.id.clone(), title: t.title.clone(), label: t.label.word(), label_by_agent: t.label_by_agent, words }
}

/// Each cited page that exists, once, in the order first cited.
pub fn sources(sentences: &[Sentence], graph: &Graph) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for cite in sentences.iter().flat_map(|s| &s.cites) {
        if let Some(t) = graph.get(&cite.id).filter(|_| !out.iter().any(|s| s.id == cite.id)) {
            out.push(source(t));
        }
    }
    out
}

/// The questions with sides that the found pages are, or bear on (a found
/// page is linked for or against them): each side's found pages, and how
/// many more it has, from the map alone.
pub fn sides(graph: &Graph, found: &[String]) -> Vec<SideBlock> {
    let mut asked: Vec<String> = Vec::new();
    for id in found {
        for q in std::iter::once(id.clone()).chain(graph.neighbours(id).parents.into_iter().map(|p| p.id)) {
            if !asked.contains(&q) {
                asked.push(q);
            }
        }
    }
    let mut out = Vec::new();
    for q in asked {
        let (Some(s), Some(t)) = (Sides::build(graph, &q), graph.get(&q)) else { continue };
        let children = graph.neighbours(&q).children;
        let side = |stance: Stance| -> Vec<&str> { children.iter().filter(|n| !n.crux && n.stance == stance).map(|n| n.id.as_str()).collect() };
        let (for_ids, against_ids) = (side(Stance::For), side(Stance::Against));
        let bears = found.contains(&q) || for_ids.iter().chain(&against_ids).any(|id| found.iter().any(|f| f == id));
        if for_ids.is_empty() && against_ids.is_empty() || !bears {
            continue;
        }
        let pick = |ids: &[&str]| -> Vec<Source> { ids.iter().filter(|id| found.iter().any(|f| f == *id)).filter_map(|id| graph.get(id)).map(source).collect() };
        let (for_, against) = (pick(&for_ids), pick(&against_ids));
        let (more_for, more_against) = (s.plate.for_.pages.saturating_sub(for_.len()), s.plate.against.pages.saturating_sub(against.len()));
        out.push(SideBlock { question: q.clone(), title: t.title.clone(), for_, against, more_for, more_against });
    }
    out
}
