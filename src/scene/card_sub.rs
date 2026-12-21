//! Pure card-foot subline wording for map neighbour cells.
//!
//! Hides redundant `NO LABEL` noise on non-claim cards (`thing`, `topic`,
//! `question`, `hunch`, `position`, `work`, `group`, `note`, `root`, and
//! `long: true`), showing direct child counts in Default look where useful
//! while keeping unlabelled `claim` cards flagged.

use crate::graph::{Kind, Label, Neighbour, Stance, Thought, What};
use crate::looks::Mini;

/// True only for short `claim` thoughts, which should still flag `NO LABEL`
/// on their map card when unlabelled.
pub(super) fn shows_no_label(page: &Thought) -> bool {
    page.kind == Kind::Thought && !page.long && page.question.is_none() && page.what == What::Claim
}

/// Computes `(stance_prefix, candidate_words, neutral_ink)` for a neighbour
/// card's foot subline.
///
/// - When `neutral_ink` is true, the subline renders in `ink2` (never a label colour).
/// - When `candidate_words` is empty, the card has no link subline (no dangling
///   `" · "` separator in Default/compact cards, and no bottom label line in Silicon rig).
pub(super) fn card_sub_words(
    page: &Thought,
    n: &Neighbour,
    words: &[String],
    mini: Mini,
    has_legs: bool,
) -> (Option<String>, Vec<String>, bool) {
    if n.label == Label::None && !n.label_by_agent && !shows_no_label(page) {
        return match n.stance {
            // A crux (step 7.6a) takes no side: its link says CRUX where a
            // no-stance child says nothing.
            Stance::None if n.crux => (None, vec!["CRUX".into()], true),
            Stance::For => (None, vec!["FOR".into()], true),
            Stance::Against => (None, vec!["AGAINST".into()], true),
            Stance::None if !has_legs && mini.children > 0 => {
                let count = if mini.children == 1 {
                    "1 CHILD".to_string()
                } else {
                    format!("{} CHILDREN", mini.children)
                };
                (None, vec![count], true)
            }
            Stance::None => (None, Vec::new(), true),
        };
    }
    let stance_prefix = match n.stance {
        Stance::For => Some("FOR · ".to_string()),
        Stance::Against => Some("AGAINST · ".to_string()),
        Stance::None => None,
    };
    // A label on a card is the link's, not the page's (find e, learning
    // curve 1): the words say so, longest first. Last comes the bare
    // shortest word, for a card too small for any "LINK ·" form, so the
    // label itself is never cut (Silicon rig's compact plates at 560x480).
    // An unlabelled claim's NO LABEL stays as it was.
    let words = if n.label == Label::None {
        words.to_vec()
    } else {
        words.iter().map(|w| format!("LINK · {w}")).chain(words.last().cloned()).collect()
    };
    (stance_prefix, words, false)
}

/// Shortest rendered foot tail (`" · ..."` or empty) used by Silicon rig's
/// `legs::kind_line_with_counts` fit check when kind and link share a foot line.
pub(super) fn shortest_foot_tail(
    stance_prefix: Option<&str>,
    words: &[String],
    lower: impl Fn(&str) -> String,
) -> String {
    let Some(last) = words.last() else {
        return String::new();
    };
    let prefix = stance_prefix.map(&lower).unwrap_or_default();
    format!(" · {prefix}{}", lower(last))
}

/// Lowers the stance prefix and candidate words and picks the longest candidate
/// that fits on the card's line, returning `(lowered_stance, lowered_words, chosen)`.
pub(super) fn fit_subline(
    stance_prefix: Option<&str>,
    words: &[String],
    kind_words: &str,
    shared_line: bool,
    lower: impl Fn(&str) -> String,
    mut fits: impl FnMut(&str) -> bool,
) -> (String, Vec<String>, String) {
    let stance = stance_prefix.map(&lower).unwrap_or_default();
    let lowered: Vec<String> = words.iter().map(|w| lower(w)).collect();
    if lowered.is_empty() {
        return (stance, lowered, String::new());
    }
    let mut chosen = lowered.last().cloned().unwrap_or_default();
    for w in &lowered {
        let line = if shared_line {
            format!("{kind_words} · {stance}{w}")
        } else {
            format!("{stance}{w}")
        };
        if fits(&line) {
            chosen = w.clone();
            break;
        }
    }
    let link_words = format!("{stance}{chosen}");
    (stance, lowered, link_words)
}

#[cfg(test)]
#[path = "card_sub_tests.rs"]
mod tests;
