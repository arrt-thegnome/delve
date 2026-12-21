//! A contact link's checks (step 7.5e): one line's `taught`, `worked-with`
//! or `related`, and both ends of every contact jump being people. Called
//! from `ties.rs` (`tie_checks`, `check_tie_ends`), so `graph.rs`'s loader
//! stays as it is.

use std::collections::BTreeSet;

use super::ties::kind_said;
use super::{Graph, LinkKind, LinkWords, Stance, Warning, What};

/// One link line's contact word, checked: off a jump it's a problem and
/// isn't shown; with no source number a problem; with `influence`, `for`,
/// `against` or a tie word a problem each; an unreadable span is the
/// `unreadable-tie-when` warning. `said` names the line (`pages/a.md jumps
/// 'b'`). The return: whether the line is a contact line (so `when` on it
/// is no `when-not-tie`).
pub(super) fn contact_checks(graph: &mut Graph, said: &str, page: &str, kind: LinkKind, words: &LinkWords) -> bool {
    let Some(contact) = words.contact else { return false };
    let word = contact.word();
    if kind != LinkKind::Jump {
        graph.problems.push(format!("{said}: '{word}' goes on a jump only (a contact link is sideways: neither person sits above the other), so it isn't shown"));
        return true;
    }
    if words.numbers.is_empty() {
        graph.problems.push(format!("{said}: {word} needs a source number (a contact link is a record that two people were in reach)"));
    }
    let stance = (words.stance != Stance::None).then(|| words.stance.word());
    let others = [(words.influence, "influence"), (words.funds, "funds"), (words.steers, "steers"), (words.served, "served"), (words.authored, "authored")];
    for other in others.into_iter().filter(|(on, _)| *on).map(|(_, w)| w).chain(stance) {
        graph.problems.push(format!("{said}: {word} can't also say {other} (a contact link says two people were in reach, not that an idea passed)"));
    }
    if words.when.as_deref().is_some_and(|w| crate::dates::parse(w).is_none()) {
        let text = format!("when {}", words.when.as_deref().unwrap_or(""));
        graph.warnings.push(Warning { kind: "unreadable-tie-when", page: page.to_string(), other: words.id.clone(), text });
    }
    true
}

/// Both ends of a contact jump must be people (`kind: person`): a problem
/// for each end that isn't, naming it and its kind. Each pair once, from
/// either side.
pub(super) fn check_contact_ends(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Jump) {
        let Some(contact) = link.contact else { continue };
        let pair = if link.from < link.to { (&link.from, &link.to) } else { (&link.to, &link.from) };
        if !seen.insert(pair) {
            continue;
        }
        for end in [&link.from, &link.to] {
            let Some(t) = graph.thoughts.get(end).filter(|t| t.what != What::Person) else { continue };
            problems.push(format!("'{}' {} '{}', but '{}' is {}: a contact link runs between two people (kind: person)", link.from, contact.word(), link.to, t.id, kind_said(t)));
        }
    }
    graph.problems.extend(problems);
}
