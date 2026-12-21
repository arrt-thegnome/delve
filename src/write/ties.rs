//! Ties between groups: `funds` and `steers`, written by `delve link --funds|--steers` and `delve
//! page`'s `funds:` and `steers:` lines. Beside `ops::link_influence`,
//! built the same way. A person's ties, `served` and `authored` (step
//! 7.5b), are written by the same writer: `delve link --served|--authored`
//! and `delve page`'s `served:` and `authored:` lines.

use super::*;

/// The words a tie is written with (step 7.1b): `funds`, `steers` (either
/// or both), and its span; or a person's word (step 7.5b), `served` (with
/// a span and a role) or `authored`, alone. `delve link --funds|--steers
/// OTHER [--when SPAN]`, `--served GROUP [--when SPAN] [--as ROLE]`,
/// `--authored OTHER`, and `delve page`'s matching lines give them.
/// `when` and `role`: None leaves what's there, `Some("")` takes it away,
/// `Some(..)` sets it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tie {
    pub funds: bool,
    pub steers: bool,
    pub served: bool,
    pub authored: bool,
    pub when: Option<String>,
    pub role: Option<String>,
    /// A contact jump's word (step 7.5e), written by
    /// `contacts::link_contact`, with `when` its span.
    pub contact: Option<graph::Contact>,
    /// A crux (step 7.6a), written by `cruxes::link_crux`: Some(true) puts
    /// the word on, Some(false) takes it off and leaves the link.
    pub crux: Option<bool>,
}

impl Tie {
    /// "funds", "steers", "funds and steers", "served" or "authored"; a
    /// contact word; "crux".
    pub fn words(&self) -> &'static str {
        if let Some(contact) = self.contact {
            return contact.word();
        }
        if self.crux.is_some() {
            return "crux";
        }
        match (self.funds, self.steers, self.served, self.authored) {
            (_, _, true, _) => "served",
            (_, _, _, true) => "authored",
            (true, true, ..) => "funds and steers",
            (true, false, ..) => "funds",
            _ => "steers",
        }
    }

    /// A person's tie: served or authored.
    fn joins(&self) -> bool {
        self.served || self.authored
    }
}

/// What every line of the parent-to-child pair says, from the graph, so a
/// side `delve` can't write (a long page) still counts (Gemini's review of
/// 7.1b): whether any line is a tie (or says served or authored, step
/// 7.5b), and the first `influence`, `for` or `against` on any line.
pub(super) fn pair_says<'g>(graph: &'g Graph, parent: &str, child: &str) -> (bool, Option<&'g str>) {
    let lines = || graph.links.iter().filter(|l| l.kind == graph::LinkKind::Child && l.from == parent && l.to == child);
    let tie = lines().any(|l| l.tie() || l.joins());
    let said = lines().find_map(|l| if l.influence { Some("influence") } else if l.stance != graph::Stance::None { Some(l.stance.word()) } else { None });
    (tie, said)
}

/// Makes `other` `at`'s parent or child (`role`) by a tie: the parent is
/// the group that acts, so it funds or steers the child. A parent-to-child
/// link already there in that role keeps its label and source numbers and
/// gets the words, on one side that writes it (the one that cites, if
/// any); otherwise it's written as
/// `link` writes one. Refused on a jump, where the link already runs the
/// other way, and on a line that says influence, for or against. A
/// person's tie (`served`, `authored`; step 7.5b) is written the same way,
/// also refused when an end is the wrong kind (before anything is
/// written) and beside another tie word. Also gives "PAGE OTHER" for the
/// `delve cite` to run when no line cites.
pub fn link_tie(graph: &Graph, at: &str, role: Role, other: &str, tie: &Tie) -> Result<(Change, Option<String>), String> {
    if let Some(contact) = tie.contact {
        return super::contacts::link_contact(graph, at, role, other, contact, tie.when.as_deref());
    }
    if let Some(on) = tie.crux {
        return Ok((super::cruxes::link_crux(graph, at, role, other, on)?, None));
    }
    let words = tie.words();
    // 7.1b's wording for a tie between groups; a person's word names itself.
    let who = if tie.joins() { words } else { "a tie" };
    if role == Role::Jump {
        return Err(if tie.joins() { format!("{words} goes on a parent or child link, not a jump") } else { "funds and steers go on a parent or child link (the group that acts is the parent), not a jump".into() });
    }
    if tie.when.as_deref().is_some_and(|w| w.contains(['|', '\n', '\r'])) {
        return Err("a tie's span is one date or span, like 1973 or 1973–1990: no '|' and no line break".into());
    }
    if tie.role.as_deref().is_some_and(|r| r.contains(['|', '\n', '\r'])) {
        return Err("a role is words, like director or client: no '|' and no line break".into());
    }
    let (parent, child) = if role == Role::Child { (at, other) } else { (other, at) };
    if tie.joins() {
        join_kinds(graph, parent, child, tie)?;
    }
    if let (_, Some(said)) = pair_says(graph, parent, child) {
        return Err(format!("the link says {said}; {who} can't also say it (unlink it, or take the word off first)"));
    }
    let set = |w: &mut LinkWords| -> Option<String> {
        if w.influence || w.stance != graph::Stance::None {
            let said = if w.influence { "influence" } else { w.stance.word() };
            return Some(format!("the link says {said}; {who} can't also say it (unlink it, or take the word off first)"));
        }
        let mut there: Vec<&str> = [(w.funds, "funds"), (w.steers, "steers"), (w.served, "served"), (w.authored, "authored")].into_iter().filter(|(on, _)| *on).map(|(_, s)| s).collect();
        there.retain(|s| if tie.joins() { *s != words } else { matches!(*s, "served" | "authored") });
        if let Some(said) = there.first() {
            return Some(format!("the link says {said}; {who} can't also say it (one line, one kind of tie: take the word off first)"));
        }
        w.funds |= tie.funds;
        w.steers |= tie.steers;
        w.served |= tie.served;
        w.authored |= tie.authored;
        match tie.when.as_deref().map(str::trim) {
            Some("") => w.when = None,
            Some(span) => w.when = Some(span.to_string()),
            None => {}
        }
        match tie.role.as_deref().map(str::trim) {
            Some("") => w.role = None,
            Some(role) => w.role = Some(role.to_string()),
            None => {}
        }
        None
    };
    let said_role = tie.role.as_deref().map(str::trim).filter(|r| !r.is_empty()).map(|r| format!(", as {r}")).unwrap_or_default();
    let said_when = tie.when.as_deref().map(str::trim).filter(|w| !w.is_empty()).map(|w| format!(", when {w}")).unwrap_or_default() + &said_role;
    // "Bernays" served "CPI": the person first; otherwise the parent acts.
    let (first, second) = if tie.served { (child, parent) } else { (parent, child) };
    let (first, second) = (title_of(graph, first), title_of(graph, second));
    let mut plan = Plan::new();
    let now = role_between(graph, at, other);
    let (what, holder, cited) = if now == Some(role) {
        // Every side that writes the link is checked for a refusal, but the
        // words go on one side only (FORMAT.md: write a link on one side):
        // the side that cites and is a tie, else the one that cites, else
        // one already a tie, else the first. Scan
        // checks each line's source alone, so a tie on an uncited side of a
        // cited link would fail it (review of 7.1b).
        let mut sides = Vec::new();
        for (file_id, target) in [(at, other), (other, at)] {
            let Ok(path) = file_of(graph, file_id) else { continue };
            let (_, mut doc) = read(&path)?;
            let (mut refused, mut cites, mut is_tie) = (None, false, false);
            let names_it = doc.edit_links(&CHILD_KEYS, target, |w| {
                refused = refused.take().or_else(|| set(&mut w.clone()));
                cites |= !w.numbers.is_empty();
                is_tie |= w.tie() || w.served || w.authored;
            });
            if let Some(why) = refused {
                return Err(why);
            }
            if names_it {
                sides.push((file_id, target, path, cites, is_tie));
            }
        }
        let Some((file_id, target, path, cited, _)) = sides.iter().find(|s| s.3 && s.4).or_else(|| sides.iter().find(|s| s.3)).or_else(|| sides.iter().find(|s| s.4)).or_else(|| sides.first()).cloned() else {
            return Err(format!("the link to \"{}\" comes from the README index or a long page, so it can't take {words}", title_of(graph, other)));
        };
        let (text, mut doc) = read(&path)?;
        doc.edit_links(&CHILD_KEYS, target, |w| {
            set(w);
        });
        plan.write(&path, Some(text), doc.render());
        (format!("\"{first}\" now {words} \"{second}\"{said_when}"), Some((file_id, target)), cited)
    } else {
        if now == Some(role.flip()) {
            let other_is = if role == Role::Child { "parent" } else { "child" };
            let rule = match (tie.served, tie.authored) {
                (true, _) => "a person sits below the groups they served",
                (_, true) => "authored runs from the person down to what they wrote or argued",
                _ => "a tie runs from the group that acts down to the one it funds or steers",
            };
            return Err(format!("{rule}; {other} is {at}'s {other_is}. Unlink it first if the link runs the other way"));
        }
        check_link(graph, at, other)?;
        let (file, key, target) = match file_of(graph, at) {
            Ok(path) => (path, role.key(), other),
            Err(first) => match file_of(graph, other) {
                Ok(path) => (path, role.flip().key(), at),
                Err(_) => return Err(format!("{first}. Link it from a thought file instead")),
            },
        };
        let mut line = LinkWords { id: target.to_string(), ..LinkWords::default() };
        set(&mut line);
        let (text, mut doc) = read(&file)?;
        doc.push_item(key, &line.line());
        plan.write(&file, Some(text), doc.render());
        let holder = if target == other { at } else { other };
        (format!("Linked: \"{first}\" {words} \"{second}\"{said_when}"), Some((holder, target)), false)
    };
    let needs_cite = holder.filter(|_| !cited).map(|(page, target)| format!("{page} {target}"));
    Ok((plan.apply(what)?, needs_cite))
}

/// A person's tie needs the right kinds at its ends (step 7.5b): served,
/// a group above a person; authored, a person above a work or a position.
/// Refused before anything is written, naming the page and its kind. A
/// page that isn't there is `check_link`'s to refuse.
fn join_kinds(graph: &Graph, parent: &str, child: &str, tie: &Tie) -> Result<(), String> {
    for (end, is_parent) in [(parent, true), (child, false)] {
        let Some(t) = graph.get(end).filter(|t| !graph::join_end_fits(tie.served, is_parent, t.what)) else { continue };
        let kind = if t.what == graph::What::Thing { "a plain page (no kind)".to_string() } else { format!("a {}", t.what.word()) };
        return Err(format!("{end} is {kind}: {}", graph::join_rule(tie.served)));
    }
    Ok(())
}

