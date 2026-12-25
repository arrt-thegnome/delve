//! `delve show`'s "funding both ways" section (step 7.4a-2): on a group
//! that funds another group which funds it back, each direction with its
//! own records, from `delve::funding`. The map above it lists the other
//! group once, as a parent, so it can't show both. Only a reader's plain
//! `show` prints it: an agent's (`DELVE_AGENT`), a logged run's
//! (`DELVE_AGENT_LOG`) and the Navigator's (`DELVE_READ_ONLY`) text, and
//! `--json`, stay as they were. Every value from a page goes through
//! scan's `shown`.

use crate::graph::{Graph, Label, Link};
use crate::wording;
use delve::funding::{self, Direction};

use super::super::scan::shown;

/// The section's first line.
const HEADER: &str = "  funding both ways (each direction keeps its own records, as written):\n";

/// Whether a reader runs `show`: none of an agent's, a run's or the
/// Navigator's variables is set, even empty.
pub(super) fn for_reader() -> bool {
    ["DELVE_AGENT", "DELVE_AGENT_LOG", "DELVE_READ_ONLY"].iter().all(|key| std::env::var_os(key).is_none())
}

/// The section for `id`: each group it funds that funds it back, by id,
/// then the two directions, `id`'s own first. Empty when there's none.
pub(super) fn section(graph: &Graph, id: &str) -> String {
    let pairs = funding::reciprocal(graph, id);
    if pairs.is_empty() {
        return String::new();
    }
    let mut out = String::from(HEADER);
    for pair in &pairs {
        out.push_str(&format!("    {} and {}\n", shown(id), shown(pair.out.to)));
        for direction in [&pair.out, &pair.back] {
            out.push_str(&lines(direction));
        }
    }
    out
}

/// "north funds south", then one line per record.
fn lines(direction: &Direction) -> String {
    let mut out = format!("      {} funds {}\n", shown(direction.from), shown(direction.to));
    for link in &direction.records {
        out.push_str(&format!("        {}\n", record(link)));
    }
    out
}

/// "on north: source 1 · when 2001 · DOCUMENTED": the page that wrote it,
/// its valid source numbers, its date and its label, each said when absent.
fn record(link: &Link) -> String {
    let numbers: Vec<String> = link.cites.iter().map(usize::to_string).collect();
    let mut parts = vec![format!("on {}: source{} {}", shown(&link.on), if numbers.len() == 1 { "" } else { "s" }, numbers.join(", "))];
    parts.push(link.when.as_deref().map_or_else(|| "no date".to_string(), |when| format!("when {}", shown(when))));
    parts.push(label(link));
    if link.steers {
        parts.push("also steers".into());
    }
    parts.join(" · ")
}

/// "DOCUMENTED", "agent says DISPUTED (claude/claude-opus-5-5)", "agent
/// says DISPUTED (no model named)" or "no label".
fn label(link: &Link) -> String {
    match (link.label, link.label_by_agent) {
        (Label::None, _) => "no label".into(),
        (label, false) => label.word().into(),
        (label, true) => format!("{} ({})", wording::agent_says(label), link.label_model.as_deref().map_or_else(|| "no model named".to_string(), shown)),
    }
}
