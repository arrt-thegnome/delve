//! The warnings one link line's influence words give (step 6.1). Moved
//! out of `graph.rs` (step 7.5e) so its loader has room.

use super::{LinkWords, Push, Warning, CARRIERS};

/// The warnings one link line's influence words give (step 6.1): on an
/// influence link, no how-it's-known word, a carrier not in `CARRIERS`,
/// `pushed` with no source number, both `pushed` and `pulled`; on any other
/// link, the words at all. `line` is the line as written.
pub(super) fn link_word_warnings(warnings: &mut Vec<Warning>, page: &str, other: &str, line: &str, words: &LinkWords, influence: bool) {
    let mut warn = |kind: &'static str, text: String| warnings.push(Warning { kind, page: page.to_string(), other: other.to_string(), text });
    if !influence {
        let mut said: Vec<String> = words.known.iter().map(|k| k.word().to_string()).collect();
        said.extend(words.via.iter().map(|c| format!("via {c}")));
        said.extend(words.push.iter().map(|p| p.word().to_string()));
        if !said.is_empty() {
            warn("not-influence", said.join(" | "));
        }
        return;
    }
    if words.known.is_none() {
        warn("no-known", line.trim().to_string());
    }
    for carrier in words.via.iter().filter(|c| !CARRIERS.contains(&c.to_ascii_lowercase().as_str())) {
        warn("unknown-via", format!("via {carrier}"));
    }
    if words.push.contains(&Push::Pushed) && words.numbers.is_empty() {
        warn("pushed-no-source", line.trim().to_string());
    }
    if words.push.len() > 1 {
        warn("pushed-and-pulled", line.trim().to_string());
    }
}

