//! What a page has grown in Living Garden, read from the page as it is
//! now. Nothing is saved or counted: the same page always gives the same
//! growth, and a page that loses its only source loses its roots.
//!
//! An agent's edit to the text of a page the reader made leaves no mark on
//! the page, so that text counts as the reader's.

use crate::graph::Thought;
use crate::reads::{said_level, How};

/// The stages a page has. Each is yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Growth {
    /// The page exists.
    pub seedling: bool,
    /// It has a source that someone got to: any but `(read: wanted)` and
    /// `(read: refused)`, an untagged one included.
    pub roots: bool,
    /// It has text, and it isn't an agent's page still waiting for the
    /// reader (`from: agent`).
    pub leaves: bool,
}

impl Growth {
    /// What `page` has grown.
    pub fn of(page: &Thought) -> Growth {
        Growth {
            seedling: true,
            roots: page.sources.iter().any(|s| !s.trim().is_empty() && !matches!(said_level(s), Some(How::Wanted | How::Refused))),
            leaves: !page.proposed && !page.body.trim().is_empty(),
        }
    }
}

#[cfg(test)]
mod tests;
