//! A page's text for the phone: plain, in pieces, with `[[Name]]` mentions
//! and `[text](id.md)` page links that name a page, and bare web addresses,
//! made tappable.

use serde_json::Value;

use crate::graph::Graph;
use crate::wiki;

/// The text as pieces: `{"text"}`, `{"text", "page": id}` or `{"text", "url"}`.
pub fn pieces(graph: &Graph, text: &str) -> Vec<Value> {
    wiki::pieces(graph, text)
        .into_iter()
        .map(|piece| serde_json::to_value(piece).expect("wiki::Piece always serializes"))
        .collect()
}
