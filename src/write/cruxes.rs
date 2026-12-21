//! A crux (step 7.6a): a question linked under the question it splits by
//! the word `crux`, with no side and no label. Written by `delve link
//! QUESTION --crux CRUX [--off]` and `delve page`'s `crux:` line (under
//! `child-of:`), through `ties::link_tie`.

use super::*;

/// "a plain page (no kind)", "a claim".
fn kind_said(t: &graph::Thought) -> String {
    if t.what == What::Thing {
        "a plain page (no kind)".to_string()
    } else {
        format!("a {}", t.what.word())
    }
}

/// Why the link between `a` and `b` can't take this stance or label: it's
/// a crux (either side's line says so), and a crux takes neither. None:
/// it can, or it's being taken off.
pub(super) fn crux_refuses(graph: &Graph, a: &str, b: &str, what: &str) -> Option<String> {
    let crux = graph.links.iter().any(|l| l.crux && ((l.from == a && l.to == b) || (l.from == b && l.to == a)));
    crux.then(|| format!("the link to \"{}\" is a crux, and a crux takes no {what} (evidence under it keeps its own for or against link to the question)", title_of(graph, b)))
}

/// Why a crux line can't say what `w` says, or None.
fn refusal(w: &LinkWords) -> Option<String> {
    if w.stance != Stance::None {
        return Some(format!("a crux takes no side; take `{}` off first (delve stance QUESTION CRUX none)", w.stance.word()));
    }
    if w.label != Label::None {
        return Some("a crux takes no label; take it off first (delve label QUESTION CRUX none)".into());
    }
    let others = [(w.influence, "influence"), (w.funds, "funds"), (w.steers, "steers"), (w.served, "served"), (w.authored, "authored")];
    let said = others.into_iter().find(|(on, _)| *on).map(|(_, word)| word).or(w.contact.map(|c| c.word()))?;
    Some(format!("the link says {said}; a crux can't also say it (take the word off first)"))
}

/// Makes one end a crux of the other, or (`on` false) takes the word off.
/// `role` is `other` seen from `at`: `Role::Child` makes `other` a crux of
/// `at`, `Role::Parent` makes `at` a crux of `other`. A parent/child link
/// already there between them gets the word where it's written (the
/// question's side first), keeping what's on the line; a new one goes on
/// the question's `children:` (`CRUX | crux`). Refused, writing nothing,
/// on a jump, when either end isn't `kind: question`, when the two are
/// joined by a jump or the crux is the question's parent, and on a line
/// with a stance, a label or another link word.
pub fn link_crux(graph: &Graph, at: &str, role: Role, other: &str, on: bool) -> Result<Change, String> {
    let (question, crux) = match role {
        Role::Child => (at, other),
        Role::Parent => (other, at),
        Role::Jump => return Err("a crux goes on a parent/child link: the crux sits under the question it splits, not beside it".into()),
    };
    if question == crux {
        return Err("a question can't be its own crux".into());
    }
    for end in [question, crux] {
        let t = graph.get(end).ok_or(format!("there's no thought '{end}'"))?;
        if t.what != What::Question {
            return Err(format!("{end} is {}: a crux is a question under the question it splits (kind: question at both ends)", kind_said(t)));
        }
    }
    let (q_title, c_title) = (title_of(graph, question), title_of(graph, crux));
    match role_between(graph, question, crux) {
        Some(Role::Jump) => return Err(format!("\"{c_title}\" is a jump here: a crux goes on a parent/child link. Unlink it first")),
        Some(Role::Parent) => return Err(format!("\"{c_title}\" is \"{q_title}\"'s parent: a crux sits under its question. Unlink it first")),
        Some(Role::Child) => {}
        None if !on => return Err(format!("\"{q_title}\" and \"{c_title}\" aren't linked")),
        None => {
            check_link(graph, question, crux)?;
            let (file, key, line) = match file_of(graph, question) {
                Ok(path) => (path, "children", format!("{crux} | crux")),
                Err(_) => (file_of(graph, crux)?, "parents", format!("{question} | crux")),
            };
            let (text, mut doc) = read(&file)?;
            doc.push_item(key, &line);
            let mut plan = Plan::new();
            plan.write(&file, Some(text), doc.render());
            return plan.apply(format!("Linked: \"{c_title}\" is a crux of \"{q_title}\""));
        }
    }
    let lines = || graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.from == question && l.to == crux);
    // What a side `delve` can't write (a long page) says still counts.
    if on {
        if let Some(l) = lines().find(|l| l.stance != Stance::None) {
            return Err(format!("a crux takes no side; take `{}` off first (delve stance QUESTION CRUX none)", l.stance.word()));
        }
        if lines().any(|l| l.label != Label::None) {
            return Err("a crux takes no label; take it off first (delve label QUESTION CRUX none)".into());
        }
    }
    let already = lines().any(|l| l.crux);
    let mut plan = Plan::new();
    // On: the word goes on one side only, the first that names the link.
    let (mut names, mut written) = (false, already);
    for (file_id, key, target) in [(question, "children", crux), (crux, "parents", question)] {
        let Ok(path) = file_of(graph, file_id) else { continue };
        let (text, mut doc) = read(&path)?;
        let (mut refused, mut changed, put) = (None, false, on && !written);
        names |= doc.edit_links(&[key], target, |w| {
            if on {
                refused = refused.take().or_else(|| refusal(w));
            }
            let crux = on && (w.crux || put);
            changed |= crux != w.crux;
            w.crux = crux;
        });
        if let Some(why) = refused {
            return Err(why);
        }
        if changed {
            written = true;
            plan.write(&path, Some(text), doc.render());
        }
    }
    if !names {
        return Err(format!("the link to \"{c_title}\" comes from a long page, so it can't take crux"));
    }
    let what = match (on, plan.files.is_empty()) {
        (true, true) => format!("\"{c_title}\" is a crux of \"{q_title}\" already"),
        (true, false) => format!("\"{c_title}\" is now a crux of \"{q_title}\""),
        (false, true) => return Err(format!("\"{c_title}\" isn't a crux of \"{q_title}\"")),
        (false, false) => format!("\"{c_title}\" is no longer a crux of \"{q_title}\" (the link stays)"),
    };
    plan.apply(what)
}
