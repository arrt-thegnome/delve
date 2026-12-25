//! The words Delve shows for a page's kind and an agent's marks, in one
//! place, so the window, `delve show` and the phone can't drift apart
//! (brief L, Nov 30 2026). The window draws them in its heading caps
//! (`to_uppercase()`); `delve show` and the phone use them as they are.

use crate::graph::{Kind, Label, Question, Thought, What};

/// A page an agent made and the user hasn't kept yet.
pub const FROM_AN_AGENT: &str = "from an agent";

/// An agent's label, not confirmed yet: "agent says DOCUMENTED".
pub fn agent_says(label: Label) -> String {
    format!("agent says {}", label.word())
}

/// A label as Delve says it: its word, or "agent says …" while it's an
/// agent's. None for no label.
pub fn label_words(label: Label, by_agent: bool) -> Option<String> {
    match label {
        Label::None => None,
        _ if by_agent => Some(agent_says(label)),
        _ => Some(label.word().to_string()),
    }
}

/// The sources a link cites, as a link's row in page mode says them:
/// "sources 1–4", "source 2", "sources 1 and 3"; "its sources 1–3" where
/// they are the other page's (`Neighbour::cites_here` false); nothing for
/// none.
pub fn cited_words(cites: &[usize], here: bool) -> String {
    let words = crate::debrief::numbered(cites, true);
    if here || words.is_empty() {
        words
    } else {
        format!("its {words}")
    }
}

/// A page's kind word, as its cell on the map says it.
pub fn kind_word(t: &Thought) -> &'static str {
    if let Some(q) = t.question {
        return match q {
            Question::Open => "OPEN QUESTION",
            Question::Answered => "ANSWERED",
        };
    }
    match (t.kind, t.what) {
        (Kind::Root, _) => "LIBRARY",
        (Kind::Topic, _) => "TOPIC",
        (_, What::Hunch) => "HUNCH",
        (_, What::Position) => "POSITION",
        (_, What::Work) => "WORK",
        (_, What::Group) => "GROUP",
        (_, What::Person) => "PERSON",
        _ if t.long => "LONG NOTE",
        (Kind::Note, _) => "NOTE",
        (_, What::Claim) => "CLAIM",
        _ => "THING",
    }
}

/// A crux link (step 7.6a), from the page you're on: `crux of this
/// question` on the question, listing the crux (`crux_listed`); `a crux of
/// it` on the crux, listing its question.
pub fn crux_said(crux_listed: bool) -> &'static str {
    if crux_listed {
        "crux of this question"
    } else {
        "a crux of it"
    }
}

/// `text` safe for a terminal, nothing cut: control and direction
/// characters as `\u{..}` escapes, and a backslash doubled so an escape
/// written in the page can't pass for one (`delve scan --places`, `show`'s
/// funding, `context`).
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    text.chars().for_each(|c| push_shown(&mut out, c));
    out
}

/// One character of `shown`.
pub fn push_shown(out: &mut String, c: char) {
    if c == '\\' {
        out.push_str("\\\\");
    } else if c.is_control() || matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}') {
        out.extend(c.escape_unicode());
    } else {
        out.push(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row's label line names the sources its link cites: a run of
    /// three or more as a range (en dash), "its" where they are the other
    /// page's, nothing for none (polish 5g).
    #[test]
    fn a_links_cited_sources_in_words() {
        assert_eq!(cited_words(&[1, 2, 3, 4], true), "sources 1–4");
        assert_eq!(cited_words(&[2], true), "source 2");
        assert_eq!(cited_words(&[1, 3], true), "sources 1 and 3");
        assert_eq!(cited_words(&[1, 2, 4], true), "sources 1, 2 and 4");
        assert_eq!(cited_words(&[], true), "");
        assert_eq!(cited_words(&[1, 2, 3], false), "its sources 1–3");
        assert_eq!(cited_words(&[1, 2], false), "its sources 1 and 2");
        assert_eq!(cited_words(&[4], false), "its source 4");
        assert_eq!(cited_words(&[], false), "");
        // Runs and lone numbers together.
        assert_eq!(cited_words(&[1, 2, 3, 5], true), "sources 1–3 and 5");
        assert_eq!(cited_words(&[1, 3, 4, 5, 6, 9], true), "sources 1, 3–6 and 9");
        assert_eq!(cited_words(&[1, 2, 4, 5], true), "sources 1, 2, 4 and 5");
    }
}
