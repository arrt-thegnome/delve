//! The SETTLE IT plate (step 7.7b, part 3b): on a hunch page, what would
//! settle it and where it came from, at the top of its text.
//!
//! A block of the page's text, drawn as the review note is (`review_note`:
//! a `###` head, its lines, a rule under it), after the review note and
//! before the file chip (`notes_head`), so it shows wherever the text does:
//! the side panel, the notes under the map in a small window, page mode
//! and the page window. Only on a hunch (`What::Hunch`), never on a crux,
//! whose `settles:` shows in Properties. It only reads the page.
//!
//! - **Would settle it:** the page's `settles:` line, escaped so `[[…]]`,
//!   `*` and `#` show as written; with none, that nothing says yet and
//!   which key writes it.
//! - **Came from:** an agent's run (its `model:`, short), or you.
//!
//! Direction B's HUNTED and WHEN FOUND rows and its `⇧H hunt` line come
//! with hunts (7.7c).

use super::Scene;
use crate::graph::{Thought, What};

/// Markdown that shows `text` exactly as written (every ASCII punctuation
/// mark escaped, as `notes_head` escapes a cut title).
pub(super) fn literal(text: &str) -> String {
    text.chars().flat_map(|c| if c.is_ascii_punctuation() { vec!['\\', c] } else { vec![c] }).collect()
}

/// The plate's markdown for `t` (empty on anything but a hunch); `key` is
/// the key that opens Properties.
pub(super) fn plate(t: &Thought, key: &str) -> String {
    if t.what != What::Hunch {
        return String::new();
    }
    let settles = t.settles.trim();
    let would = if settles.is_empty() { format!("_Nothing says yet · {} writes it_", literal(key)) } else { literal(settles) };
    let came = match t.model.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        Some(model) => literal(&format!("an agent's run ({})", super::chat::short_model(model))),
        None => "you".to_string(),
    };
    format!("### Settle it\n\n**Would settle it:** {would}\n\n**Came from:** {came}\n\n---\n\n")
}

impl Scene {
    /// The centre's plate, for `notes_head`.
    pub(super) fn settle_plate(&self) -> String {
        plate(self.thought(), self.actions.key_for("core.toggle_properties").unwrap_or("Ctrl+I"))
    }
}

#[cfg(test)]
#[path = "settle_plate_tests.rs"]
mod tests;
