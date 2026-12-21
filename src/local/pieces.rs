//! What gets a vector: every page but a list page. A short page is one
//! piece, its title then its text; a long note one piece per `## `
//! section, the title first in each (its words before the first heading go
//! with the first section). Sources are left out (the loader keeps them
//! apart), and a link keeps only its words.

use crate::graph::{Graph, Kind};

/// One text sent to the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub page: String,
    /// Its place in the page, from 0.
    pub n: u32,
    /// The section's heading (a long note), else empty.
    pub heading: String,
    pub text: String,
    /// `text_hash(text)`.
    pub hash: u64,
}

/// Every page's pieces, by page id then place (the graph's pages are in id
/// order).
pub fn pieces(graph: &Graph) -> Vec<Piece> {
    let mut out = Vec::new();
    for t in graph.thoughts.values().filter(|t| t.kind != Kind::Root && !t.list) {
        let body = plain(&without_sources(&t.body));
        let mut parts: Vec<(String, String)> = Vec::new();
        if t.long {
            let mut intro = String::new();
            for line in body.lines() {
                match line.strip_prefix("## ") {
                    Some(heading) => parts.push((heading.trim().to_string(), std::mem::take(&mut intro))),
                    None => match parts.last_mut() {
                        Some((_, text)) => push_line(text, line),
                        None => push_line(&mut intro, line),
                    },
                }
            }
            if parts.is_empty() {
                parts.push((String::new(), intro));
            }
        } else {
            parts.push((String::new(), body));
        }
        for (n, (heading, text)) in parts.into_iter().enumerate() {
            let text = match heading.as_str() {
                "" => format!("{}\n\n{}", t.title, text.trim()),
                h => format!("{}\n\n## {h}\n{}", t.title, text.trim()),
            };
            out.push(Piece { page: t.id.clone(), n: n as u32, heading, hash: text_hash(&text), text });
        }
    }
    out
}

/// The text without a `## Sources` section or a `# Title` line (a short
/// page's body keeps both; a long note's loader already took them out).
fn without_sources(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut skipping = false;
    for line in body.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            skipping = heading.trim().eq_ignore_ascii_case("sources");
        }
        if !skipping && !line.starts_with("# ") {
            push_line(&mut out, line);
        }
    }
    out
}

fn push_line(text: &mut String, line: &str) {
    text.push_str(line);
    text.push('\n');
}

/// Markdown links as their words: `[[Title]]` is Title, `[words](url)`
/// is words, a file's `![[name]]` its name.
fn plain(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find('[') {
        let after = &rest[at..];
        let link = after.strip_prefix("[[").and_then(|a| a.split_once("]]"));
        let before = &rest[..at];
        out.push_str(if link.is_some() { before.strip_suffix('!').unwrap_or(before) } else { before });
        if let Some(inner) = link {
            out.push_str(inner.0.split('|').next_back().unwrap_or(inner.0));
            rest = inner.1;
        } else if let Some((words, tail)) = after[1..].split_once("](").filter(|(w, _)| !w.contains(['[', '\n'])) {
            match tail.split_once(')') {
                Some((_, tail)) => {
                    out.push_str(words);
                    rest = tail;
                }
                None => {
                    out.push('[');
                    rest = &after[1..];
                }
            }
        } else {
            out.push('[');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

/// FNV-1a, 64 bits: the same text, the same number, on any machine.
pub fn text_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}
