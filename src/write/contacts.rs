//! A contact link (step 7.5e): `taught`, `worked-with` or `related` on a
//! jump between two people, with an optional span. Written by `delve link
//! --taught|--worked-with|--related` and `delve page`'s `taught:`,
//! `worked-with:` and `related:` lines, through `ties::link_tie`.

use super::*;

/// The key a contact line is written under: it's a sideways jump.
const JUMP_KEYS: [&str; 1] = ["jumps"];

/// Makes `other` a contact of `at` (`role` must be `Role::Jump`): `at`
/// taught `other`, or they worked together or are related, maybe `when` a
/// year or span (`Some("")` takes it away). A jump already there keeps its
/// label and source numbers and gets the word: `taught` on the teacher's
/// (`at`'s) line only, refused when it's written on `other`'s page; the
/// mutual words wherever it's written (the side that cites, if any). A new
/// one goes on `at`'s `jumps:`. Refused, writing nothing, when an end isn't
/// a person, the two are parent and child, or the line says another tie or
/// contact word. Also gives "PAGE OTHER" for the `delve cite` to run when
/// no line cites.
pub fn link_contact(graph: &Graph, at: &str, role: Role, other: &str, contact: graph::Contact, when: Option<&str>) -> Result<(Change, Option<String>), String> {
    let word = contact.word();
    if role != Role::Jump {
        return Err(format!("{word} goes on a jump (a contact link is sideways: neither person sits above the other), not a parent or child link"));
    }
    if when.is_some_and(|w| w.contains(['|', '\n', '\r'])) {
        return Err("a contact link's span is one date or span, like 1904 or 1904–1909: no '|' and no line break".into());
    }
    for end in [at, other] {
        let Some(t) = graph.get(end).filter(|t| t.what != What::Person) else { continue };
        let kind = if t.what == What::Thing { "a plain page (no kind)".to_string() } else { format!("a {}", t.what.word()) };
        return Err(format!("{end} is {kind}: {word} runs between two people (kind: person)"));
    }
    if let Some(now @ (Role::Parent | Role::Child)) = role_between(graph, at, other) {
        return Err(format!("{other} is {at}'s {}: a contact link is a jump between two people, and these two are parent and child already. Unlink it first", now.word()));
    }
    let set = |w: &mut LinkWords| -> Option<String> {
        let ties = [(w.influence, "influence"), (w.funds, "funds"), (w.steers, "steers"), (w.served, "served"), (w.authored, "authored")];
        if let Some((_, said)) = ties.into_iter().find(|(on, _)| *on) {
            return Some(format!("the jump says {said}; {word} can't also say it (take the word off first)"));
        }
        if let Some(there) = w.contact.filter(|c| *c != contact) {
            return Some(format!("the jump says {}; one contact word per line (take it off first)", there.word()));
        }
        w.contact = Some(contact);
        match when.map(str::trim) {
            Some("") => w.when = None,
            Some(span) => w.when = Some(span.to_string()),
            None => {}
        }
        None
    };
    let said_when = when.map(str::trim).filter(|w| !w.is_empty()).map(|w| format!(", when {w}")).unwrap_or_default();
    let phrase = match contact {
        graph::Contact::Taught => "taught",
        graph::Contact::WorkedWith => "worked with",
        graph::Contact::Related => "is related to",
    };
    let (first, second) = (title_of(graph, at), title_of(graph, other));
    let mut plan = Plan::new();
    let (what, (holder, target), cited) = if role_between(graph, at, other) == Some(Role::Jump) {
        // Every side that writes the jump is checked for a refusal; the
        // word goes on one side only.
        let mut sides = Vec::new();
        for (file_id, target) in [(at, other), (other, at)] {
            let Ok(path) = file_of(graph, file_id) else { continue };
            let (_, mut doc) = read(&path)?;
            let (mut refused, mut cites) = (None, false);
            let names_it = doc.edit_links(&JUMP_KEYS, target, |w| {
                refused = refused.take().or_else(|| set(&mut w.clone()));
                cites |= !w.numbers.is_empty();
            });
            if let Some(why) = refused {
                return Err(why);
            }
            if names_it {
                sides.push((file_id, target, path, cites));
            }
        }
        let side = match contact {
            // `taught` reads from the page that writes it: the teacher's.
            graph::Contact::Taught => match sides.iter().find(|s| s.0 == at) {
                Some(side) => Some(side),
                None if !sides.is_empty() => return Err(format!("taught is written on the teacher's page; the jump to {at} is on {other}'s page. Unlink it and run delve link {at} --taught {other}")),
                None => None,
            },
            graph::Contact::WorkedWith | graph::Contact::Related => sides.iter().find(|s| s.3).or_else(|| sides.first()),
        };
        let Some((file_id, target, path, cited)) = side.cloned() else {
            return Err(format!("the jump to \"{second}\" comes from a long page, so it can't take {word}"));
        };
        let (text, mut doc) = read(&path)?;
        doc.edit_links(&JUMP_KEYS, target, |w| {
            set(w);
        });
        plan.write(&path, Some(text), doc.render());
        (format!("\"{first}\" {phrase} \"{second}\"{said_when}"), (file_id, target), cited)
    } else {
        check_link(graph, at, other)?;
        let (file, holder, target) = match file_of(graph, at) {
            Ok(path) => (path, at, other),
            Err(first) if contact == graph::Contact::Taught => return Err(format!("{first}; taught is written on the teacher's page")),
            Err(first) => match file_of(graph, other) {
                Ok(path) => (path, other, at),
                Err(_) => return Err(format!("{first}. Link it from a thought file instead")),
            },
        };
        let mut line = LinkWords { id: target.to_string(), ..LinkWords::default() };
        set(&mut line);
        let (text, mut doc) = read(&file)?;
        doc.push_item("jumps", &line.line());
        plan.write(&file, Some(text), doc.render());
        (format!("Linked: \"{first}\" {phrase} \"{second}\"{said_when}"), (holder, target), false)
    };
    let needs_cite = (!cited).then(|| format!("{holder} {target}"));
    Ok((plan.apply(what)?, needs_cite))
}
