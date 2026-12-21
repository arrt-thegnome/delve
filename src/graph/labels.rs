//! Labels and merge marks as written on a page: `agent MODEL: LABEL`
//! (`parse_label_by`) and `merge: agent MODEL: KEEP` (`parse_merge`), read
//! and written back. Moved out of `graph.rs` (split 1b); re-exported from
//! `graph`.

use super::Label;

/// A label as written: `DOCUMENTED`, or `agent: DOCUMENTED` when an agent set
/// it and the user hasn't confirmed it. None if the word isn't a label.
pub fn parse_label(text: &str) -> Option<(Label, bool)> {
    parse_label_by(text).map(|(label, by_agent, _)| (label, by_agent))
}

/// `parse_label`, with the model an agent's label names: `agent
/// claude/claude-opus-5-5: DOCUMENTED` gives Some("claude/claude-opus-5-5");
/// plain `agent: DOCUMENTED` gives None. The model is kept only on an
/// agent's label (never on `agent MODEL: none`).
pub fn parse_label_by(text: &str) -> Option<(Label, bool, Option<String>)> {
    let text = text.trim();
    let Some(rest) = text.get(..5).filter(|head| head.eq_ignore_ascii_case("agent")).map(|_| &text[5..]) else {
        return Label::parse(text).map(|l| (l, false, None));
    };
    let (model, word) = if let Some(word) = rest.strip_prefix(':') {
        (None, word)
    } else if rest.starts_with(char::is_whitespace) {
        let (model, word) = rest.split_once(':')?;
        let model = model.trim();
        if model.is_empty() || model.contains(char::is_whitespace) {
            return None;
        }
        (Some(model.to_string()), word)
    } else {
        return Label::parse(text).map(|l| (l, false, None));
    };
    let label = Label::parse(word)?;
    let by_agent = label != Label::None;
    Some((label, by_agent, model.filter(|_| by_agent)))
}

/// An agent's label as written: `agent MODEL: LABEL`, or `agent: LABEL`
/// when the model isn't known (`DELVE_MODEL` unset, or an old page).
pub fn agent_label_word(label: Label, model: Option<&str>) -> String {
    match model {
        Some(model) => format!("agent {model}: {}", label.word()),
        None => format!("agent: {}", label.word()),
    }
}

/// A page's merge mark (`merge: agent: KEEP`, `merge: agent MODEL: KEEP`):
/// someone proposes this page goes into KEEP. A mark, nothing more, until
/// The user confirms it (`write::confirm_merge`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MergeMark {
    pub keep: String,
    /// Written by an agent (`agent:`), not the user.
    pub by_agent: bool,
    /// The model an agent's mark names, if any.
    pub model: Option<String>,
}

/// Reads a `merge:` value: `agent: KEEP`, `agent MODEL: KEEP`, or a bare
/// `KEEP` (the user's own). None when it names no page.
pub fn parse_merge(text: &str) -> Option<MergeMark> {
    let text = text.trim();
    let agent = text.get(..5).is_some_and(|head| head.eq_ignore_ascii_case("agent")) && text[5..].starts_with([':', ' ', '\t']);
    let (by_agent, model, keep) = if agent {
        let (model, keep) = text[5..].split_once(':')?;
        let model = model.trim();
        if model.contains(char::is_whitespace) {
            return None;
        }
        (true, Some(model.to_string()).filter(|m| !m.is_empty()), keep.trim())
    } else {
        (false, None, text)
    };
    let keep = keep.trim_end_matches(".md");
    if keep.is_empty() || keep.contains(char::is_whitespace) || keep.contains('|') {
        return None;
    }
    Some(MergeMark { keep: keep.to_string(), by_agent, model })
}

/// A merge mark as written: `agent MODEL: KEEP`, `agent: KEEP`, or `KEEP`
/// when it's the user's (`by_agent` false).
pub fn merge_word(keep: &str, by_agent: bool, model: Option<&str>) -> String {
    match (by_agent, model) {
        (false, _) => keep.to_string(),
        (true, Some(model)) => format!("agent {model}: {keep}"),
        (true, None) => format!("agent: {keep}"),
    }
}
