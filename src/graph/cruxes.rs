//! A crux's checks (step 7.6a): a `kind: question` page linked under the
//! question it splits by the word `crux`, with no side and no label, and
//! its `settles:` line, which a hunch carries too (step 7.7a). One line's words (`crux_checks`, from
//! `ties::tie_checks`), and the checks that need every page
//! (`check_cruxes`, from `ties::check_tie_ends`), so `graph.rs`'s loader
//! gains no call.

use std::collections::BTreeSet;

use super::ties::kind_said;
use super::{Graph, Label, LinkKind, LinkWords, Stance, Warning, What};

/// One link line's `crux`, checked: on a jump it's a problem and isn't
/// shown; with `for` or `against`, a label, or another link word that says
/// what the link is (`influence`, a tie, `served`, `authored`, a contact
/// word), a problem each. `said` names the line (`pages/q.md children
/// 'c'`).
pub(super) fn crux_checks(graph: &mut Graph, said: &str, kind: LinkKind, words: &LinkWords) {
    if !words.crux {
        return;
    }
    if kind == LinkKind::Jump {
        graph.problems.push(format!("{said}: 'crux' goes on a parent/child link only (a crux is a question under the question it splits), so it isn't shown"));
        return;
    }
    if words.stance != Stance::None {
        graph.problems.push(format!("{said}: a crux takes no side, so not {} (evidence under it keeps its own for or against link to the question)", words.stance.word()));
    }
    if words.label != Label::None {
        graph.problems.push(format!("{said}: a crux takes no label (it's a question; the evidence under it carries the labels)"));
    }
    let others = [(words.influence, "influence"), (words.funds, "funds"), (words.steers, "steers"), (words.served, "served"), (words.authored, "authored")];
    let contact = words.contact.map(|c| c.word());
    for other in others.into_iter().filter(|(on, _)| *on).map(|(_, w)| w).chain(contact) {
        graph.problems.push(format!("{said}: crux can't also say {other} (a crux is a question that splits its question, nothing else)"));
    }
}

/// The checks that need every page: both ends of a crux are questions
/// (a problem naming each end that isn't, and its kind), the other side's
/// line of a crux pair takes no side, label or influence either (each pair once);
/// `crux-no-side`, `settles-not-crux` and `hunch-no-settles`.
pub(super) fn check_cruxes(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for link in graph.links.iter().filter(|l| l.crux) {
        if !seen.insert((&link.from, &link.to)) {
            continue;
        }
        for end in [&link.from, &link.to] {
            let Some(t) = graph.thoughts.get(end).filter(|t| t.what != What::Question) else { continue };
            problems.push(format!("'{}' crux '{}', but '{}' is {}: a crux is a question under the question it splits (kind: question at both ends)", link.from, link.to, t.id, kind_said(t)));
        }
        let pair = graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == link.from && l.to == link.to && l.on != link.on);
        for other in pair {
            let side = (other.stance != Stance::None).then(|| other.stance.word()).into_iter();
            let label = (other.label != Label::None).then_some("a label");
            // The other words on the far line have their own checks; influence doesn't.
            let influence = other.influence.then_some("influence");
            for said in side.chain(label).chain(influence) {
                problems.push(format!("'{}' crux '{}' on {}'s line, but {}'s line says {said}: a crux takes no side, no label and no influence",link.from, link.to, link.on, other.on));
            }
        }
    }
    graph.problems.extend(problems);
    crux_no_side(graph);
    settles_not_crux(graph);
}

/// `crux-no-side`: a page under a crux with no `for` or `against` link to
/// the crux's question. Its side comes from that link, so it's never
/// written twice. Once per page and question. A crux under a crux takes no
/// side either, so it's left out.
fn crux_no_side(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut warnings = Vec::new();
    for crux in graph.links.iter().filter(|l| l.crux) {
        let (question, c) = (&crux.from, &crux.to);
        for under in graph.links.iter().filter(|l| l.kind == LinkKind::Child && &l.from == c && !l.crux && &l.to != question) {
            let sided = graph.links.iter().any(|l| l.kind == LinkKind::Child && &l.from == question && l.to == under.to && l.stance != Stance::None);
            if sided || !seen.insert((under.to.clone(), question.clone())) {
                continue;
            }
            let text = format!("under the crux '{c}', with no for or against link to '{question}'");
            warnings.push(Warning { kind: "crux-no-side", page: under.to.clone(), other: question.clone(), text });
        }
    }
    graph.warnings.extend(warnings);
}

/// `settles-not-crux`: a `settles:` line on a page that is neither a
/// question's crux nor a hunch (step 7.7a widened it to hunches; the name
/// stays, as scan's output and the docs already say it). And
/// `hunch-no-settles`: a hunch with no `settles:` line, once per page.
fn settles_not_crux(graph: &mut Graph) {
    let cruxes: BTreeSet<&str> = graph.links.iter().filter(|l| l.crux).map(|l| l.to.as_str()).collect();
    let lone = graph.thoughts.values().filter(|t| !t.settles.is_empty() && t.what != What::Hunch && !cruxes.contains(t.id.as_str()));
    let mut warnings: Vec<Warning> = lone.map(|t| Warning { kind: "settles-not-crux", page: t.id.clone(), other: String::new(), text: format!("settles: {}", t.settles) }).collect();
    let bare = graph.thoughts.values().filter(|t| t.what == What::Hunch && t.settles.is_empty());
    warnings.extend(bare.map(|t| Warning { kind: "hunch-no-settles", page: t.id.clone(), other: String::new(), text: "no settles: line (what would settle it)".to_string() }));
    graph.warnings.extend(warnings);
}
