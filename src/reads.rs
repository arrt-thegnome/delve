//! How a page's sources were read, from each source line's own `(read:
//! HOW)` tag (FORMAT.md, "sources"), and the weak-read rule. Shared between
//! `delve scan --weak`, `report`, and the review list. `toread.rs` lists
//! the sources still to read (`delve toread`).

use std::collections::BTreeMap;

use crate::graph::{Graph, Kind, Label, Thought};

pub mod toread;

/// How one source was read. Ordered weakest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum How {
    /// Not read yet: listed so someone gets it (a book to borrow, an
    /// archive file to request, a source named but never tried).
    Wanted,
    /// The site blocked it.
    Refused,
    /// Only search results or a catalogue entry.
    Summary,
    Abstract,
    Excerpts,
    Full,
}

impl How {
    pub fn parse(word: &str) -> Option<How> {
        match word.trim().to_ascii_lowercase().as_str() {
            "full" => Some(How::Full),
            "excerpts" => Some(How::Excerpts),
            "abstract" => Some(How::Abstract),
            "summary" => Some(How::Summary),
            "refused" => Some(How::Refused),
            "wanted" => Some(How::Wanted),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            How::Full => "full",
            How::Excerpts => "excerpts",
            How::Abstract => "abstract",
            How::Summary => "summary",
            How::Refused => "refused",
            How::Wanted => "wanted",
        }
    }

    /// Every word, strongest first, as the refusals list them.
    pub const ALL: [How; 6] = [How::Full, How::Excerpts, How::Abstract, How::Summary, How::Refused, How::Wanted];

    /// The order sources are counted in where a reader sees the counts
    /// ("2 full, 1 wanted, 1 not said"): every word strongest first, then
    /// untagged. The debrief and the window's grade strip both use it.
    pub const COUNTED: [Option<How>; 7] = [Some(How::Full), Some(How::Excerpts), Some(How::Abstract), Some(How::Summary), Some(How::Refused), Some(How::Wanted), None];

    /// "full, excerpts, abstract, summary, refused or wanted".
    pub fn words() -> String {
        let all: Vec<&str> = How::ALL.iter().map(|h| h.word()).collect();
        format!("{} or {}", all[..all.len() - 1].join(", "), all[all.len() - 1])
    }

    /// Read enough to rest a label on: in full or in excerpts.
    pub fn read(self) -> bool {
        matches!(self, How::Full | How::Excerpts)
    }
}

/// How a page's sources were read, counted by kind, in this order
/// (untagged first: on a weak page it's usually most of them).
const ORDER: [Option<How>; 7] = [None, Some(How::Full), Some(How::Excerpts), Some(How::Abstract), Some(How::Summary), Some(How::Refused), Some(How::Wanted)];

/// `(read: HOW)`, the last one on the line.
pub fn said_level(source: &str) -> Option<How> {
    let lower = source.to_lowercase();
    let at = lower.rfind("(read:")?;
    How::parse(lower[at + 6..].split(')').next()?)
}

/// Each source's `(read: …)` tag (None: untagged).
fn reads_of(page: &Thought) -> Vec<Option<How>> {
    page.sources.iter().map(|s| said_level(s)).collect()
}

/// "2 untagged, 1 summary", or "no sources".
pub fn reads_words(page: &Thought) -> String {
    let reads = reads_of(page);
    if reads.is_empty() {
        return "no sources".into();
    }
    ORDER
        .iter()
        .filter_map(|kind| {
            let n = reads.iter().filter(|r| *r == kind).count();
            (n > 0).then(|| format!("{n} {}", kind.map_or("untagged", How::word)))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The same counts as `reads_words`, keyed by word, for `--json`.
pub fn reads_counts(page: &Thought) -> BTreeMap<&'static str, usize> {
    let reads = reads_of(page);
    let mut out = BTreeMap::new();
    for kind in ORDER {
        let n = reads.iter().filter(|r| **r == kind).count();
        if n > 0 {
            out.insert(kind.map_or("untagged", How::word), n);
        }
    }
    out
}

/// A DOCUMENTED page with no source read in full, in excerpts or as an
/// abstract. FALSE and DISPUTED pages, and unlabelled ones, never are.
/// Only a source line's own `(read: …)` tag counts.
pub fn is_weak(page: &Thought) -> bool {
    page.kind == Kind::Thought
        && page.label == Label::Documented
        && !page.sources.iter().any(|s| matches!(said_level(s), Some(How::Full | How::Excerpts | How::Abstract)))
}

/// Every weak page, in id order.
pub fn weak_pages(graph: &Graph) -> Vec<&Thought> {
    graph.thoughts.values().filter(|t| is_weak(t)).collect()
}

/// One weak page as `scan --json` gives it.
pub fn weak_json(page: &Thought) -> serde_json::Value {
    serde_json::json!({
        "id": page.id, "title": page.title, "label_by_agent": page.label_by_agent,
        "by": if page.label_by_agent { "agent" } else { "confirmed" },
        "reads": reads_words(page), "read_counts": reads_counts(page),
    })
}

/// One `scan --weak` line: who labelled it, how it was read, its title and id.
pub fn weak_line(page: &Thought) -> String {
    format!("{:<9} {:<28} {}  [{}]", if page.label_by_agent { "agent" } else { "confirmed" }, reads_words(page), page.title, page.id)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testdir::TestDir;

    #[test]
    fn weak_pages_are_documented_and_unread() {
        let dir = TestDir::new("reads-weak");
        let pages = dir.join("pages");
        fs::create_dir_all(&pages).unwrap();
        fs::write(dir.join("README.md"), "# Library\n\n- [[topic]]\n").unwrap();
        let write = |name: &str, body: &str| fs::write(pages.join(name), body).unwrap();
        write("topic.md", "---\ntitle: Topic\n---\n\n- [[weak-one]]\n- [[no-sources]]\n- [[strong-one]]\n- [[false-one]]\n- [[disputed-one]]\n");
        write(
            "weak-one.md",
            "---\ntitle: Weak one\nlabel: DOCUMENTED\nsources:\n  - First source\n  - Second source\n  - Third source (read: summary)\n---\n\nText.\n",
        );
        write("no-sources.md", "---\ntitle: No sources\nlabel: DOCUMENTED\n---\n\nText.\n");
        write(
            "strong-one.md",
            "---\ntitle: Strong one\nlabel: DOCUMENTED\nsources:\n  - Paper (read: abstract)\n---\n\nText.\n",
        );
        write("false-one.md", "---\ntitle: False one\nlabel: FALSE\nsources:\n  - Ref (read: summary)\n---\n\nText.\n");
        write("disputed-one.md", "---\ntitle: Disputed one\nlabel: DISPUTED\nsources:\n  - Ref (read: summary)\n---\n\nText.\n");

        let g = crate::graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let weak: Vec<&str> = weak_pages(&g).iter().map(|t| t.id.as_str()).collect();
        assert_eq!(weak, ["no-sources", "weak-one"]);
        let page = g.get("weak-one").unwrap();
        assert_eq!(reads_words(page), "2 untagged, 1 summary");
        assert_eq!(reads_words(g.get("no-sources").unwrap()), "no sources");
        assert!(!is_weak(g.get("strong-one").unwrap()), "an abstract counts as read");
        assert!(!is_weak(g.get("false-one").unwrap()), "FALSE is never weak");
        assert!(!is_weak(g.get("disputed-one").unwrap()), "DISPUTED is never weak");
        assert!(!is_weak(g.get("topic").unwrap()), "no label, never weak");
        let json = weak_json(page);
        assert_eq!((json["by"].as_str(), json["read_counts"]["untagged"].as_u64()), (Some("confirmed"), Some(2)));
        assert!(weak_line(page).starts_with("confirmed 2 untagged, 1 summary"), "{}", weak_line(page));
    }
}
