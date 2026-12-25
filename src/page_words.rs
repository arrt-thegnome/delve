//! How a page and a link record are worded in the reader reports, shared
//! by `delve context` (`context::fit`) and `delve relies` (`relies`) so the
//! two can't drift apart. Every value from a page is escaped (`shown`).

use crate::graph::{Label, Link, Thought, What};
use crate::wording::{self, shown};

/// "claim · agent says DISPUTED (no model named) · from an agent".
pub fn facts(t: &Thought) -> String {
    let mut parts = vec![if t.what.word().is_empty() { "page".to_string() } else { t.what.word().to_string() }];
    parts.extend(t.question.map(|q| q.word().to_string()));
    parts.extend(label(t.label, t.label_by_agent, &t.label_model, t.what == What::Claim));
    if t.proposed {
        parts.push(t.model.as_deref().map_or_else(|| wording::FROM_AN_AGENT.to_string(), |m| format!("{} ({})", wording::FROM_AN_AGENT, shown(m))));
    }
    parts.join(" · ")
}

/// A label as written, an agent's with its model; "no label" only where `bare`.
pub fn label(label: Label, by_agent: bool, model: &Option<String>, bare: bool) -> Option<String> {
    match (label, by_agent) {
        (Label::None, _) => bare.then(|| "no label".to_string()),
        (label, false) => Some(label.word().to_string()),
        (label, true) => Some(format!("{} ({})", wording::agent_says(label), model.as_deref().map_or_else(|| "no model named".to_string(), shown))),
    }
}

/// The end of a link record, the same from either page: its label, the
/// page that wrote it and the sources of that page it cites:
/// ["link label DOCUMENTED", "written on ferry", "cites source 1 of ferry"].
pub fn record_tail(link: &Link) -> Vec<String> {
    let mut parts: Vec<String> = label(link.label, link.label_by_agent, &link.label_model, false).map(|l| format!("link label {l}")).into_iter().collect();
    parts.push(format!("written on {}", shown(&link.on)));
    let numbers: Vec<String> = link.cites.iter().map(usize::to_string).collect();
    parts.push(match numbers.len() {
        0 => "no source cited".into(),
        n => format!("cites source{} {} of {}", if n == 1 { "" } else { "s" }, numbers.join(", "), shown(&link.on)),
    });
    parts
}

/// "1 page", "3 pages".
pub fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}
