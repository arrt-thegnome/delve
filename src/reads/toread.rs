//! `delve toread`: every source still to read, built from the pages' own
//! `(read: …)` tags. A source tagged `wanted`, `refused` or `summary` is
//! one item; reading it and re-tagging it (`delve source ID N --read HOW`)
//! takes it off.

use crate::graph::{Graph, Kind, Label, Thought};

use super::{said_level, How};

/// The read words that mean "still to read", in the list's order.
pub const UNREAD: [How; 3] = [How::Wanted, How::Refused, How::Summary];

/// How long a source's text may run on a line before it's cut.
const TEXT_CHARS: usize = 90;

/// One source still to read, as `--json` gives it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Item {
    pub page: String,
    pub title: String,
    /// The page's label word (`DOCUMENTED`), None when it has none.
    pub label: Option<&'static str>,
    /// Who set the label: `agent` or `confirmed`; None with no label.
    pub setter: Option<&'static str>,
    /// The source's number on its page (1 is the first).
    pub n: usize,
    pub how: &'static str,
    pub text: String,
}

/// DOCUMENTED pages first (the weak reads that matter most), then
/// DISPUTED, then the rest.
fn label_rank(page: &Thought) -> u8 {
    match page.label {
        Label::Documented => 0,
        Label::Disputed => 1,
        _ => 2,
    }
}

/// The sources tagged one of `hows` (none given: `UNREAD`), on every page
/// or only on `page`. Sorted by label (`label_rank`), then read word
/// (wanted, refused, summary), then page title, then number.
pub fn list(graph: &Graph, hows: &[How], page: Option<&str>) -> Result<Vec<Item>, String> {
    if let Some(id) = page {
        graph.get(id).filter(|t| t.kind == Kind::Thought).ok_or(format!("there's no page '{id}'"))?;
    }
    let hows = if hows.is_empty() { &UNREAD[..] } else { hows };
    let mut found: Vec<(u8, How, String, &Thought, usize)> = Vec::new();
    for t in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && page.is_none_or(|id| t.id == id)) {
        for (i, source) in t.sources.iter().enumerate() {
            if let Some(how) = said_level(source).filter(|h| hows.contains(h)) {
                found.push((label_rank(t), how, t.title.to_lowercase(), t, i + 1));
            }
        }
    }
    found.sort_by(|a, b| (a.0, a.1, &a.2, &a.3.id, a.4).cmp(&(b.0, b.1, &b.2, &b.3.id, b.4)));
    Ok(found
        .into_iter()
        .map(|(_, how, _, t, n)| Item {
            page: t.id.clone(),
            title: t.title.clone(),
            label: (t.label != Label::None).then(|| t.label.word()),
            setter: (t.label != Label::None).then_some(if t.label_by_agent { "agent" } else { "confirmed" }),
            n,
            how: how.word(),
            text: t.sources[n - 1].clone(),
        })
        .collect())
}

/// One line: the read word, the page's label, its title and id, the
/// source's number and its text, cut to fit.
pub fn line(item: &Item) -> String {
    let text = if item.text.chars().count() > TEXT_CHARS { format!("{}…", item.text.chars().take(TEXT_CHARS - 1).collect::<String>()) } else { item.text.clone() };
    format!("{:<8} {:<10} {}  [{}]  {}: {text}", item.how, item.label.unwrap_or("-"), item.title, item.page, item.n)
}

/// The last line: "7 to read: 2 wanted, 2 refused, 3 summary".
pub fn count_line(items: &[Item]) -> String {
    if items.is_empty() {
        return "Nothing to read: no source is tagged that way.".into();
    }
    // In the read words' order, weakest first.
    let mut order: Vec<How> = items.iter().filter_map(|i| How::parse(i.how)).collect();
    order.sort();
    order.dedup();
    let parts: Vec<String> = order.iter().map(|h| format!("{} {}", items.iter().filter(|i| i.how == h.word()).count(), h.word())).collect();
    format!("{} to read: {}", items.len(), parts.join(", "))
}
