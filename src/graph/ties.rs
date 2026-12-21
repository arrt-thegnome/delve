//! A tie's checks (step 7.1b): one link line's `funds` and `steers`
//! words, and both ends of every tie being groups. Moved out of
//! `graph.rs` (step 7.5a) so its loader has room. Step 7.5b's `served`
//! and `authored` (a person's ties) are checked here too: one line's
//! words, their ends' kinds, and the two `authored` warnings.

use std::collections::BTreeSet;

use super::{Graph, Link, LinkKind, LinkWords, Stance, Thought, Warning, What};

/// One link line's tie words (step 7.1b) and `served`/`authored` (step
/// 7.5b), checked: on a jump they're a problem and aren't shown; with no
/// source number they're a problem, and so is one that also says
/// `influence`, `for` or `against`, or a person's word beside another
/// tie word; an unreadable span is the `unreadable-tie-when` warning,
/// `when` on a line that's no tie, no `served` and no contact line (step
/// 7.5e, `contacts::contact_checks`) is `when-not-tie`, and
/// `as ROLE` on a line that isn't `served` is `role-not-served`. `said`
/// names the line (`pages/a.md children 'b'`). The return: whether the
/// tie words, and the person's words, are shown. Whether the ends are the
/// right kinds needs every page: `check_tie_ends`, `check_join_ends`.
pub(super) fn tie_checks(graph: &mut Graph, said: &str, page: &str, kind: LinkKind, words: &LinkWords, custom_allows_when: bool) -> (bool, bool) {
    let other = &words.id;
    let warn = |kind: &'static str, text: String| Warning { kind, page: page.to_string(), other: other.clone(), text };
    let when_text = || format!("when {}", words.when.as_deref().unwrap_or(""));
    // A contact line (step 7.5e) has its own checks; its `when` is its span.
    let contact = super::contacts::contact_checks(graph, said, page, kind, words);
    // A crux line (step 7.6a) too.
    super::cruxes::crux_checks(graph, said, kind, words);
    if let Some(role) = words.role.as_ref().filter(|_| !words.served) {
        graph.warnings.push(warn("role-not-served", format!("as {role}")));
    }
    let joins = words.served || words.authored;
    if !words.tie() && !words.served {
        if words.when.is_some() && !contact && !custom_allows_when && words.custom_words.is_empty() {
            graph.warnings.push(warn("when-not-tie", when_text()));
        }
        if !joins {
            return (false, false);
        }
    }
    let names = said_words(words);
    if kind == LinkKind::Jump {
        graph.problems.push(format!("{said}: '{names}' goes on a parent or child link only, so it isn't shown"));
        return (false, false);
    }
    if words.numbers.is_empty() {
        let verb = if names.contains(" and ") { "need" } else { "needs" };
        let why = if joins { "every line is written and sourced" } else { "a tie must be documented" };
        graph.problems.push(format!("{said}: {names} {verb} a source number ({why})"));
    }
    // A tie between groups keeps 7.1b's words; a person's line names its word.
    let (who, why, between) = if joins { (names.clone(), "a record of who served or wrote what", "a record") } else { ("a tie".to_string(), "a record of money or control", "between groups") };
    if words.influence {
        graph.problems.push(format!("{said}: {who} can't also say influence ({names} is {why}, not of an idea passed on)"));
    }
    if words.stance != Stance::None {
        graph.problems.push(format!("{said}: {who} can't also say {} ({names} is {between}, not evidence)", words.stance.word()));
    }
    join_mixes(graph, said, words);
    if (words.tie() || words.served) && words.when.as_deref().is_some_and(|w| crate::dates::parse(w).is_none()) {
        graph.warnings.push(warn("unreadable-tie-when", when_text()));
    }
    (words.tie(), joins)
}

/// "funds", "steers and served" and the like: the tie and person words a
/// line says, in order.
fn said_words(words: &LinkWords) -> String {
    let said: Vec<&str> = [(words.funds, "funds"), (words.steers, "steers"), (words.served, "served"), (words.authored, "authored")].into_iter().filter(|(on, _)| *on).map(|(_, w)| w).collect();
    match said.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => said.join(""),
    }
}

/// `served` and `authored` each stand alone: beside `funds`, `steers` or
/// each other, a problem naming the line.
fn join_mixes(graph: &mut Graph, said: &str, words: &LinkWords) {
    for (on, word) in [(words.served, "served"), (words.authored, "authored")] {
        if !on {
            continue;
        }
        let others = [(words.funds, "funds"), (words.steers, "steers"), (words.served && word != "served", "served"), (words.authored && word != "authored", "authored")];
        for (_, other) in others.into_iter().filter(|(o, _)| *o) {
            graph.problems.push(format!("{said}: {word} can't also say {other} (one line, one kind of tie)"));
        }
    }
}

/// "a plain page (no kind)", "a claim".
pub(super) fn kind_said(t: &Thought) -> String {
    match t.what {
        What::Thing => "a plain page (no kind)".to_string(),
        what => format!("a {}", what.word()),
    }
}

/// Both ends of a tie must be groups (step 7.1b): a problem for each end
/// that isn't, naming it and its kind. Each pair once.
pub(super) fn check_tie_ends(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.tie()) {
        if !seen.insert((link.from.clone(), link.to.clone())) {
            continue;
        }
        let word = if link.funds { "funds" } else { "steers" };
        other_side_says(graph, link, word, "a tie", &mut problems);
        for end in [&link.from, &link.to] {
            let Some(t) = graph.thoughts.get(end).filter(|t| t.what != What::Group) else { continue };
            problems.push(format!("'{}' {word} '{}', but '{}' is {}: a tie runs between groups (kind: group)", link.from, link.to, t.id, kind_said(t)));
        }
    }
    graph.problems.extend(problems);
    // A contact jump's ends (step 7.5e), from here so `graph.rs` gains no call.
    super::contacts::check_contact_ends(graph);
    // A crux's ends and warnings (step 7.6a), from here too.
    super::cruxes::check_cruxes(graph);
}

/// Influence, for or against on the other side's line of the pair (one
/// line alone is `tie_checks`'; Gemini's review of 7.1b).
fn other_side_says(graph: &Graph, link: &Link, word: &str, who: &str, problems: &mut Vec<String>) {
    for other in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == link.from && l.to == link.to && l.on != link.on) {
        let said = if other.influence { Some("influence") } else if other.stance != Stance::None { Some(other.stance.word()) } else { None };
        if let Some(said) = said {
            problems.push(format!("'{}' {word} '{}' on {}'s line, but {}'s line says {said}: {who} can't also say {said}", link.from, link.to, link.on, other.on));
        }
    }
}

/// The ends of a person's ties (step 7.5b): `served` runs from a group
/// down to a person (a person sits below the groups they served), and
/// `authored` from a person down to a work or a position. A problem for
/// each end that's the wrong kind, naming it and its kind. Each pair once.
pub(super) fn check_join_ends(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut problems = Vec::new();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.joins()) {
        if !seen.insert((link.from.clone(), link.to.clone(), link.served)) {
            continue;
        }
        let word = if link.served { "served" } else { "authored" };
        other_side_says(graph, link, word, word, &mut problems);
        for (end, is_parent) in [(&link.from, true), (&link.to, false)] {
            let Some(t) = graph.thoughts.get(end).filter(|t| !join_end_fits(link.served, is_parent, t.what)) else { continue };
            problems.push(format!("'{}' {word} '{}', but '{}' is {}: {}", link.from, link.to, t.id, kind_said(t), join_rule(link.served)));
        }
    }
    graph.problems.extend(problems);
}

/// Whether a page of kind `what` may be the parent (or the child) end of
/// `served` (`served` true) or `authored`: served, a group above a person;
/// authored, a person above a work or a position. Scan and `delve link`
/// both ask it.
pub fn join_end_fits(served: bool, is_parent: bool, what: What) -> bool {
    match (served, is_parent) {
        (true, true) => what == What::Group,
        (true, false) | (false, true) => what == What::Person,
        (false, false) => matches!(what, What::Work | What::Position),
    }
}

/// The rule `join_end_fits` checks, in words.
pub fn join_rule(served: bool) -> &'static str {
    if served {
        "served runs from a group (kind: group, the parent) down to a person who served it (kind: person, the child)"
    } else {
        "authored runs from a person (kind: person, the parent) down to a work or position they wrote or argued (the child)"
    }
}

/// The two `authored` warnings (step 7.5b), each pair once:
/// `authored-by-other`, a work whose `by:` holds none of the person's
/// names (its title, its title's last word, or an `aka:` name; whole
/// words, any case); and `authored-before-birth`, a work or position whose
/// `when:` starts before the person's does (by year). An undated end gives
/// no warning.
pub(super) fn check_authored(graph: &mut Graph) {
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for link in graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.authored) {
        let (Some(person), Some(work)) = (graph.thoughts.get(&link.from), graph.thoughts.get(&link.to)) else { continue };
        if person.what != What::Person || !seen.insert((link.from.clone(), link.to.clone())) {
            continue;
        }
        let warn = |kind: &'static str, text: String| Warning { kind, page: person.id.clone(), other: work.id.clone(), text };
        if let Some(by) = work.work.as_ref().map(|w| w.by.trim()).filter(|by| !by.is_empty()) {
            if !names_of(person).iter().any(|name| holds_words(by, name)) {
                found.push(warn("authored-by-other", format!("by: {by} (not {})", person.title)));
            }
        }
        if let (Some(born), Some(made)) = (crate::dates::parse(&person.dates), crate::dates::parse(&work.dates)) {
            if made.start.year < born.start.year {
                found.push(warn("authored-before-birth", format!("{} when: {}, before {} when: {}", work.id, work.dates, person.id, person.dates)));
            }
        }
    }
    graph.warnings.extend(found);
}

/// A person's names: the title, its last word, and each `aka:` name.
fn names_of(person: &Thought) -> Vec<String> {
    let mut names = vec![person.title.clone()];
    names.extend(person.title.split_whitespace().last().map(str::to_string));
    names.extend(person.aka_names().into_iter().map(str::to_string));
    names
}

/// Whether `text` holds `name` as whole words, in any case.
fn holds_words(text: &str, name: &str) -> bool {
    let words = |s: &str| -> Vec<String> { s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect() };
    let (text, name) = (words(text), words(name));
    !name.is_empty() && text.windows(name.len()).any(|w| w == name.as_slice())
}
