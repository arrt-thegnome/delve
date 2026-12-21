//! Agents' writes and the user's review of them (refactor 3d moved these here
//! from `write.rs`): the agent marks (`for_review`), confirm and accept,
//! put back, merge proposals, and one run's keep all and put back all.

use super::*;

/// Puts a page back to `before`, as one undoable change, unless it has
/// changed since `expected` (what the agent last wrote): then nothing is
/// written, so later work is never lost.
pub fn put_back(graph: &Graph, id: &str, before: &str, expected: &str) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let now = fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    if now != expected {
        return Err(format!("\"{}\" changed after the agent wrote it, so it wasn't put back (Ctrl+Alt+O to fix it by hand)", title_of(graph, id)));
    }
    Doc::parse(before).map_err(|e| format!("the copy from before is broken: {e}"))?;
    let mut plan = Plan::new();
    plan.write(&path, Some(now), before.to_string());
    plan.apply(format!("Put \"{}\" back the way it was before the agent", title_of(graph, id)))
}

/// Ctrl+Backspace on a page (and the phone's Put back): undoes what the
/// latest agents changed in it, if it's still what they left. A page an
/// agent made is archived (true with the change); one it changed gets its
/// earlier text back. Refuses, in the window's words, when there's nothing
/// to put back. Moved here from the window (brief L) so both share it.
pub fn put_back_page(dir: &Path, graph: &Graph, agents: &crate::agents::Agents, id: &str) -> Result<(Change, bool), String> {
    let thought = graph.get(id).ok_or_else(|| format!("there's no page '{id}'"))?;
    let Some(path) = thought.path.clone().filter(|_| thought.kind == graph::Kind::Thought) else {
        return Err("Only thought files have agent changes to put back".into());
    };
    let Some(review) = agents.review(&path) else {
        let text = if thought.proposed { "No copy from before the agent here (it ran on another machine?); git has the earlier version" } else { "No agent change to put back here" };
        return Err(text.into());
    };
    if review.changed_since {
        return Err(format!("\"{}\" changed after the agent wrote it (accepted or edited), so it wasn't put back", thought.title));
    }
    match &review.before {
        None => archive(dir, graph, id).map(|change| (change, true)),
        Some(before) => put_back(graph, id, before, &review.after).map(|change| (change, false)),
    }
}

thread_local! {
    pub(super) static FOR_REVIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MODEL: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// From now on (on this thread), changes are an agent's: pages they make
/// get `from: agent`, labels they set are written `agent: LABEL`, and long
/// pages can't be changed. The command line calls this: it's how agents
/// write, and the truth rules say an agent's work waits for the user's review.
/// The model doing it comes from `DELVE_MODEL` (set by `models::start`).
pub fn for_review() {
    // Tests name their model with `for_review_as`, so a DELVE_MODEL in the
    // shell that runs them can't change what they write.
    let model = if cfg!(test) { None } else { std::env::var("DELVE_MODEL").ok() };
    for_review_as(model.as_deref());
}

/// `for_review`, naming the model ("claude/claude-opus-5-5"): new pages get
/// `model: NAME`, labels `agent NAME: LABEL`. None, or a name that can't sit
/// in a label (empty, spaces, `:` or `|`), writes the plain marks as before.
pub fn for_review_as(model: Option<&str>) {
    FOR_REVIEW.set(true);
    let model = model.map(str::trim).filter(|m| !m.is_empty() && !m.contains(|c: char| c.is_whitespace() || c == ':' || c == '|'));
    MODEL.set(model.map(str::to_string));
}

/// True when changes on this thread are an agent's (see `for_review`).
pub fn by_agent() -> bool {
    FOR_REVIEW.get()
}

/// The model writing, when it's an agent's change and the model is known.
pub(super) fn agent_model() -> Option<String> {
    if by_agent() {
        MODEL.with_borrow(Clone::clone)
    } else {
        None
    }
}

/// The user confirms an agent's label on the page: `agent: DOCUMENTED` becomes
/// `DOCUMENTED`.
pub fn confirm_label(graph: &Graph, id: &str) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let (label, by_agent) = graph::parse_label(&doc.value("label")).unwrap_or((Label::None, false));
    if !by_agent {
        return Err(format!("\"{}\" has no agent's label to confirm", title_of(graph, id)));
    }
    doc.set_value("label", Some(label.word()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("Confirmed \"{}\" is {}", title_of(graph, id), label.word()))
}

/// The user confirms an agent's label on the link between two pages, on every
/// side that writes one.
pub fn confirm_link_label(graph: &Graph, at: &str, other: &str) -> Result<Change, String> {
    let mut plan = Plan::new();
    let mut confirmed = Label::None;
    for (file_id, target) in [(at, other), (other, at)] {
        let Ok(path) = file_of(graph, file_id) else { continue };
        let (text, mut doc) = read(&path)?;
        let mut any = false;
        let mut refused = None;
        doc.edit_links(&LINK_KEYS, target, |w| {
            if w.by_agent {
                any = true;
                confirmed = w.label;
                w.by_agent = false;
                refused = refused.take().or_else(|| held_words(graph, file_id, w));
            }
        });
        if let Some(why) = refused {
            return Err(why);
        }
        if any {
            plan.write(&path, Some(text), doc.render());
        }
    }
    if plan.files.is_empty() {
        return Err(format!("the link to \"{}\" has no agent's label to confirm", title_of(graph, other)));
    }
    plan.apply(format!("Confirmed the link to \"{}\" is {}", title_of(graph, other), confirmed.word()))
}

/// Why the link line `w`, written on `page`, can't carry its label
/// (`graph::documented_refusal`), taking how it's known from the link's
/// other line when this one doesn't say.
fn held_words(graph: &Graph, page: &str, w: &graph::LinkWords) -> Option<String> {
    let mut words = w.clone();
    if words.known.is_none() {
        words.known = graph.known_between(page, &w.id);
    }
    graph::documented_refusal(&words)
}

/// The user has read it and it stands: takes away `from: agent` (and today's
/// `status: proposed`) and confirms every `agent:` label in the page, its
/// own and its links'.
pub fn accept(graph: &Graph, id: &str) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let mut held = None;
    if !accept_doc(&mut doc, |w| {
        let why = held_words(graph, id, w);
        let is_held = why.is_some();
        held = held.take().or(why);
        is_held
    }) {
        // Only a mark that can't be the user's waits: say why, not "nothing".
        return Err(held.unwrap_or_else(|| format!("\"{}\" isn't waiting for review", title_of(graph, id))));
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("Accepted \"{}\"", title_of(graph, id)))
}

/// Accepts a page in its frontmatter: takes "from an agent" off it and
/// confirms every agent's label in it (its own and its links', but not
/// DOCUMENTED on an exposure or inference link). True if anything was
/// waiting.
fn accept_doc(doc: &mut Doc, mut held: impl FnMut(&graph::LinkWords) -> bool) -> bool {
    let mut any = false;
    if doc.value("from").eq_ignore_ascii_case("agent") {
        doc.set_value("from", None);
        any = true;
    }
    if doc.value("status").eq_ignore_ascii_case("proposed") {
        doc.set_value("status", None);
        any = true;
    }
    if let Some((label, true)) = graph::parse_label(&doc.value("label")) {
        doc.set_value("label", Some(label.word()));
        any = true;
    }
    for key in LINK_KEYS {
        doc.edit_items(key, |item| match graph::parse_link(item) {
            // DOCUMENTED on an exposure or inference link stays the agent's,
            // on the review list: it can't be the user's (`documented_refusal`).
            Ok(mut words) if words.by_agent && !held(&words) => {
                any = true;
                words.by_agent = false;
                Some(words.line())
            }
            _ => Some(item.to_string()),
        });
    }
    any
}

/// True when `now` differs from `then` only by keeping: each is the same
/// page once everything in it is accepted (`accept_doc`). User's K, Keep
/// all and confirms change a file only so.
pub fn only_kept_since(then: &str, now: &str) -> bool {
    let accepted = |text: &str| {
        let mut doc = Doc::parse(text).ok()?;
        accept_doc(&mut doc, |w| graph::documented_refusal(w).is_some());
        Some(doc.render())
    };
    then != now && accepted(then).is_some_and(|a| accepted(now) == Some(a))
}

// ---- merge proposals ----

/// Why DROP can't go into KEEP, or Ok: both pages there, not the same,
/// neither the root, DROP no topic (a child of the root) or long page, and
/// KEEP no long page (its sources live in its text, so a merge into it is
/// done by hand).
fn check_merge(graph: &Graph, drop: &str, keep: &str) -> Result<(), String> {
    for id in [drop, keep] {
        let Some(thought) = graph.get(id) else {
            return Err(format!("there's no page '{id}'"));
        };
        if thought.kind == Kind::Root {
            return Err("the root (the README) never merges, either way".into());
        }
    }
    if drop == keep {
        return Err("a page can't merge into itself".into());
    }
    if !graph.has_synthetic_root() && graph.is_home(drop) {
        return Err(format!("\"{}\" is your Home page; set another page as Home first", title_of(graph, drop)));
    }
    if graph.is_top(drop) {
        return Err(format!("\"{}\" is a top-level page, so it doesn't merge away", title_of(graph, drop)));
    }
    if graph.top_ids().iter().any(|top| role_between(graph, top, drop) == Some(Role::Child)) {
        return Err(format!("\"{}\" is a topic, so it doesn't merge away", title_of(graph, drop)));
    }
    if graph.get(drop).is_some_and(|t| t.long) {
        return Err(format!("\"{}\" is a long page, so it doesn't merge away (merge the other into it by hand)", title_of(graph, drop)));
    }
    if graph.get(keep).is_some_and(|t| t.long) {
        return Err(format!("\"{}\" is a long page; its sources live in its text, so merging into it is done by hand", title_of(graph, keep)));
    }
    file_of(graph, drop)?;
    file_of(graph, keep)?;
    Ok(())
}

/// `delve merge DROP KEEP`: proposes DROP goes into KEEP, as a mark on
/// DROP (`merge: agent: KEEP`, or `merge: agent MODEL: KEEP` naming the
/// model, as labels do), and nothing more: no other line or file changes
/// until the user confirms it (`confirm_merge`). Refused for the root, a
/// topic, a long page, DROP = KEEP, a missing page, or a DROP that already
/// has a merge mark.
pub fn propose_merge(graph: &Graph, drop: &str, keep: &str) -> Result<Change, String> {
    check_merge(graph, drop, keep)?;
    let path = file_of(graph, drop)?;
    let (text, mut doc) = read(&path)?;
    if doc.find("merge").is_some() {
        let now = graph.get(drop).and_then(|t| t.merge.as_ref()).map(|m| format!(" into '{}'", m.keep)).unwrap_or_default();
        return Err(format!("\"{}\" already has a merge mark{now}; confirm or clear it first", title_of(graph, drop)));
    }
    if graph.get(keep).and_then(|t| t.merge.as_ref()).is_some_and(|m| m.keep == drop) {
        return Err(format!("\"{}\" is already marked to merge into \"{}\"", title_of(graph, keep), title_of(graph, drop)));
    }
    doc.set_value("merge", Some(&graph::merge_word(keep, by_agent(), agent_model().as_deref())));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let whose = if by_agent() { " (an agent's proposal, until confirmed)" } else { "" };
    plan.apply(format!("Proposed merging \"{}\" into \"{}\"{whose}", title_of(graph, drop), title_of(graph, keep)))
}

/// The page a `[[name]]` will mean once `drop` is gone (`wiki::resolve`
/// without it).
fn resolve_after<'a>(graph: &'a Graph, name: &str, drop: &str) -> Option<&'a graph::Thought> {
    let name = name.trim();
    if let Some(t) = graph.get(name).filter(|t| t.id != drop) {
        return Some(t);
    }
    let lower = name.to_lowercase();
    graph.thoughts.values().find(|t| t.id != drop && t.title.to_lowercase() == lower)
}

/// What to write between `[[ ]]` for KEEP once DROP is gone: its title,
/// unless that would mean another page (or holds a bracket); then its id.
fn keep_name_after(graph: &Graph, keep: &str, drop: &str) -> String {
    let title = title_of(graph, keep);
    let readable = !title.contains(['[', ']']) && !title.trim().is_empty();
    if readable && resolve_after(graph, &title, drop).is_some_and(|t| t.id == keep) {
        title
    } else {
        keep.to_string()
    }
}

/// `text` with each `[[Name]]` that names `drop` (by title or id), and
/// won't name `keep` by itself once `drop` is gone (two pages titled the
/// same), naming `keep_name` instead; None when there's none.
fn retarget_mentions(graph: &Graph, text: &str, drop: &str, keep: &str, keep_name: &str) -> Option<String> {
    let mut out = String::new();
    let mut last = 0;
    for mention in crate::wiki::mentions(text) {
        let names_drop = crate::wiki::resolve(graph, &mention.name).is_some_and(|t| t.id == drop);
        if names_drop && !resolve_after(graph, &mention.name, drop).is_some_and(|t| t.id == keep) {
            out.push_str(&text[last..mention.range.start]);
            out.push_str(&format!("[[{keep_name}]]"));
            last = mention.range.end;
        }
    }
    if last == 0 {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

/// One frontmatter list's items, unquoted (none when it isn't there).
fn items_of(text: &str, key: &str) -> Vec<String> {
    fields(text).and_then(|(fields, _)| fields.into_iter().find(|(k, _)| k == key).map(|(_, items)| items)).unwrap_or_default()
}

/// One source in a merge: the same words, ignoring case and the spaces
/// around and between them ("smith 2001" is "Smith 2001"). The merge and
/// the merge screen both count by this, so the screen says what it does.
pub fn same_source(a: &str, b: &str) -> bool {
    let key = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    key(a) == key(b)
}

/// How many of DROP's sources aren't added to KEEP when they merge: KEEP
/// already has them (`same_source`), or an earlier one of DROP's said it.
pub fn shared_sources(keep: &[String], drop: &[String]) -> usize {
    let mut have: Vec<&str> = keep.iter().map(String::as_str).collect();
    let mut shared = 0;
    for d in drop {
        if have.iter().any(|k| same_source(k, d)) {
            shared += 1;
        } else {
            have.push(d);
        }
    }
    shared
}

/// The user confirms DROP's merge mark, as his write (never an agent's):
/// DROP's sources go onto KEEP (one KEEP already has, by `same_source`, is
/// used, not repeated), DROP's links move to KEEP with their cites renumbered (a page
/// KEEP already links keeps KEEP's link and label; a link to KEEP itself
/// drops), links to DROP in other pages now name KEEP (or drop, where that
/// page already links KEEP), and DROP is archived the way the user's archive
/// does it. One change, so one undo.
pub fn confirm_merge(dir: &Path, graph: &Graph, drop: &str) -> Result<Change, String> {
    if by_agent() {
        return Err("confirming a merge is user-only: an agent's proposal waits for review".into());
    }
    let mark = graph.get(drop).ok_or(format!("there's no page '{drop}'"))?.merge.clone().ok_or(format!("\"{}\" has no merge mark to confirm", title_of(graph, drop)))?;
    let keep = mark.keep.as_str();
    check_merge(graph, drop, keep)?;
    // A long page (or a list page) that links DROP in its text: its text
    // is the user's to change, so the merge waits for him to change it.
    for other in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.long && t.id != drop) {
        let Some(text) = other.path.as_ref().and_then(|p| fs::read_to_string(p).ok()) else { continue };
        let body = fields(&text).map(|(_, body)| body).unwrap_or_default();
        if graph::note_links(&body).contains(drop) || retarget_mentions(graph, &body, drop, keep, keep).is_some() {
            return Err(format!("\"{}\" (a long page) links \"{}\" in its text; change that link by hand first, then merge", other.title, title_of(graph, drop)));
        }
    }
    let keep_name = keep_name_after(graph, keep, drop);
    let drop_path = file_of(graph, drop)?;
    let keep_path = file_of(graph, keep)?;
    let drop_text = fs::read_to_string(&drop_path).map_err(|e| format!("can't read {}: {e}", drop_path.display()))?;
    let (keep_text, mut keep_doc) = read(&keep_path)?;

    // Sources: each of DROP's gets its number on KEEP.
    let mut keep_sources = items_of(&keep_text, "sources");
    let mut number = std::collections::HashMap::new();
    for (i, source) in items_of(&drop_text, "sources").iter().enumerate() {
        let n = match keep_sources.iter().position(|k| same_source(k, source)) {
            Some(at) => at + 1,
            None => {
                keep_doc.push_item("sources", &quote(source));
                keep_sources.push(source.clone());
                keep_sources.len()
            }
        };
        number.insert(i + 1, n);
    }

    // DROP's own links, onto KEEP.
    let mut moved = std::collections::BTreeSet::new();
    for key in LINK_KEYS {
        for item in items_of(&drop_text, key) {
            let other = link_id(&item).to_string();
            if other == keep || other == drop || role_between(graph, keep, &other).is_some() || !moved.insert(other.clone()) {
                continue;
            }
            let line = match graph::parse_link(&item) {
                Ok(mut words) => {
                    let mut numbers: Vec<usize> = words.numbers.iter().filter_map(|n| number.get(n).copied()).collect();
                    numbers.sort_unstable();
                    numbers.dedup();
                    words.numbers_text = numbers.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
                    words.numbers = numbers;
                    words.line()
                }
                Err(_) => item.clone(),
            };
            keep_doc.push_item(key, &line);
        }
    }
    // A link to KEEP in DROP's own file is gone with DROP; one KEEP writes to
    // DROP is taken out.
    keep_doc.drop_links_to(drop);
    // KEEP's own mark into DROP would name itself: it goes. `[[Drop]]` in
    // KEEP's text names KEEP.
    if graph.get(keep).and_then(|t| t.merge.as_ref()).is_some_and(|m| m.keep == drop) {
        keep_doc.set_value("merge", None);
    }
    if let Some(body) = retarget_mentions(graph, &keep_doc.body, drop, keep, &keep_name) {
        keep_doc.body = body;
    }

    let mut plan = Plan::new();
    plan.write(&keep_path, Some(keep_text), keep_doc.render());
    // Links to DROP written in other pages: now to KEEP, or gone where the
    // page already links KEEP (or is KEEP).
    for other in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.id != drop && t.id != keep) {
        let Some(path) = &other.path else { continue };
        let Ok((text, mut doc)) = read(path) else { continue };
        let has_keep = role_between(graph, &other.id, keep).is_some();
        let mut changed = false;
        for key in LINK_KEYS {
            changed |= doc.edit_items(key, |item| {
                if link_id(item) != drop {
                    return Some(item.to_string());
                }
                if has_keep {
                    return None;
                }
                Some(match graph::parse_link(item) {
                    Ok(mut words) => {
                        words.id = keep.to_string();
                        words.line()
                    }
                    Err(_) => item.replacen(drop, keep, 1),
                })
            });
        }
        // A merge mark into DROP now names KEEP, as its proposer had it.
        if let Some(m) = other.merge.as_ref().filter(|m| m.keep == drop) {
            doc.set_value("merge", Some(&graph::merge_word(keep, m.by_agent, m.model.as_deref())));
            changed = true;
        }
        // `[[Drop]]` in its text names KEEP.
        if let Some(body) = retarget_mentions(graph, &doc.body, drop, keep, &keep_name) {
            doc.body = body;
            changed = true;
        }
        if changed {
            plan.write(path, Some(text), doc.render());
        }
    }
    let target = archive_target(dir, &drop_path);
    plan.write(&target, None, drop_text.clone());
    plan.remove(&drop_path, drop_text);
    let base = if graph::is_library(dir) { dir } else { dir.parent().unwrap_or(dir) };
    let shown = target.strip_prefix(base).unwrap_or(&target).display().to_string();
    plan.apply(format!("Merged \"{}\" into \"{}\" (its sources and links moved; archived to {shown})", title_of(graph, drop), title_of(graph, keep)))
}

/// Takes DROP's merge mark away, and only the mark (Delete in the review
/// list). User's.
pub fn remove_merge(graph: &Graph, drop: &str) -> Result<Change, String> {
    if by_agent() {
        return Err("taking a merge mark away is user-only".into());
    }
    let path = file_of(graph, drop)?;
    let (text, mut doc) = read(&path)?;
    if doc.find("merge").is_none() {
        return Err(format!("\"{}\" has no merge mark to take away", title_of(graph, drop)));
    }
    doc.set_value("merge", None);
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("Took away the proposal to merge \"{}\"", title_of(graph, drop)))
}

/// F in the strays list: `stray: fine` on the page, so
/// `health::strays` leaves it out for good (a claim rightly under a song or
/// a book). User's write, never an agent's; one undo step.
pub fn mark_stray_fine(graph: &Graph, id: &str) -> Result<Change, String> {
    if by_agent() {
        return Err("\"fine here\" is user-only; an agent can't set it".into());
    }
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    if doc.value("stray").trim().eq_ignore_ascii_case("fine") {
        return Err(format!("\"{}\" is already marked fine here", title_of(graph, id)));
    }
    doc.set_value("stray", Some("fine"));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("\"{}\" is fine here: off the strays list (Ctrl+Z puts it back)", title_of(graph, id)))
}

// ---- one run: keep all, put back all ----

/// "the Expand on "Macy conferences"", "the Ask "Who went?"", "the agent's
/// work on …".
fn run_name(graph: &Graph, record: &Record) -> String {
    let on = if record.focus_title.is_empty() { title_of(graph, &record.focus) } else { record.focus_title.clone() };
    match &record.mode {
        RunMode::Expand => format!("the Expand on \"{on}\""),
        RunMode::Ask { question } => format!("the Ask \"{question}\""),
        RunMode::Free => format!("the agent's work on \"{on}\""),
        RunMode::Garden => "the gardener's work".to_string(),
        RunMode::Hunt => format!("the Hunt on \"{on}\""),
    }
}

/// Keeping and putting back are the user's, and wait for the run to end.
fn user_only(record: &Record, doing: &str) -> Result<(), String> {
    // An agent's writes (`for_review`), or anything started under one.
    if by_agent() || std::env::var_os("DELVE_AGENT").is_some() {
        return Err(format!("{doing} a run is user-only: an agent's work waits for review"));
    }
    if record.running {
        return Err(format!("run {} is still running; wait for it to finish, or stop it", record.run));
    }
    Ok(())
}

/// The file as it is now, if keep or put back may write it: a page in the
/// library's pages, not long, and just as the run left it. Else why not.
fn standing(dir: &Path, file: &RunFile) -> Result<String, String> {
    let pages = fs::canonicalize(graph::pages_dir(dir)).unwrap_or_else(|_| graph::pages_dir(dir));
    let parent = file.path.parent().map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
    if parent.as_deref() != Some(pages.as_path()) || file.path.extension().is_none_or(|e| e != "md") {
        return Err("not a page of this library".into());
    }
    let now = match fs::read_to_string(&file.path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("gone since".into()),
        Err(e) => return Err(format!("can't read it: {e}")),
    };
    if now != file.after {
        return Err("changed since".into());
    }
    // Someone else wrote it between the run's writes (`before/NAME.gap`).
    if file.now == crate::agents::FileNow::During {
        return Err("changed during the run, by someone else too".into());
    }
    if is_long(&now) {
        return Err("a long page".into());
    }
    Ok(now)
}

/// `standing`, for Keep all: a file changed since only by keeping
/// (`RunFile::only_kept`) may be kept too, as it is now, if it's still
/// a page of this library and not long.
fn standing_or_kept(dir: &Path, file: &RunFile) -> Result<String, String> {
    match standing(dir, file) {
        Err(why) if file.only_kept => {
            // Read again: it may have changed since the record was read.
            let now = fs::read_to_string(&file.path).map_err(|_| "gone since".to_string())?;
            if !only_kept_since(&file.after, &now) {
                return Err(why);
            }
            standing(dir, &RunFile { after: now, now: crate::agents::FileNow::Stands, ..file.clone() })
        }
        result => result,
    }
}

/// Says what was left alone: "; left alone: "X" (changed since)".
fn left_alone(skipped: &[String]) -> String {
    if skipped.is_empty() {
        String::new()
    } else {
        format!("; left alone: {}", skipped.join(", "))
    }
}

/// Keep all, for one run: confirms every agent's label it set that still
/// waits (pages' own and links') and takes `from: agent` off the pages it
/// made. A file changed since the run (by the user, a sync, another agent) is
/// left alone, and the message says so, unless all that changed is
/// keeping (the user's K on one of its pages confirms links in others' files:
/// the rest still waits, so Keep all keeps it). One change, so one undo.
/// User's only: refused for an agent, and while the run is still going.
/// Window only: Keep all, on the run's card.
pub fn keep_run(dir: &Path, graph: &Graph, record: &Record) -> Result<Change, String> {
    user_only(record, "keeping")?;
    let mut plan = Plan::new();
    let mut skipped = Vec::new();
    let mut held: Option<String> = None;
    let (mut pages, mut labels) = (0, 0);
    for file in &record.files {
        let ours: Vec<&RunLabel> = record.labels.iter().filter(|l| l.page == file.id && l.waiting).collect();
        let made = file.before.is_none();
        if ours.is_empty() && !made {
            continue;
        }
        let text = match standing_or_kept(dir, file) {
            Ok(text) => text,
            Err(why) => {
                skipped.push(format!("\"{}\" ({why})", title_of(graph, &file.id)));
                continue;
            }
        };
        let Ok(mut doc) = Doc::parse(&text) else {
            skipped.push(format!("\"{}\" (its frontmatter is broken)", title_of(graph, &file.id)));
            continue;
        };
        let mut changed = false;
        if made && doc.value("from").eq_ignore_ascii_case("agent") {
            doc.set_value("from", None);
            pages += 1;
            changed = true;
        }
        for label in ours {
            match &label.other {
                None => {
                    if let Some((word, true)) = graph::parse_label(&doc.value("label")) {
                        doc.set_value("label", Some(word.word()));
                        labels += 1;
                        changed = true;
                    }
                }
                Some(other) => {
                    let mut any = false;
                    doc.edit_links(&LINK_KEYS, other, |w| {
                        // Not DOCUMENTED on an exposure or inference link:
                        // that stays the agent's (`documented_refusal`).
                        if w.by_agent {
                            match held_words(graph, &file.id, w) {
                                None => {
                                    w.by_agent = false;
                                    any = true;
                                }
                                Some(why) => held = held.take().or(Some(why)),
                            }
                        }
                    });
                    if any {
                        labels += 1;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            plan.write(&file.path, Some(text), doc.render());
        }
    }
    let name = run_name(graph, record);
    if plan.files.is_empty() {
        if let Some(why) = held {
            return Err(format!("nothing from {name} can be kept: {why}{}", left_alone(&skipped)));
        }
        return Err(format!("nothing from {name} is waiting{}", left_alone(&skipped)));
    }
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut said = Vec::new();
    if pages > 0 {
        said.push(format!("{} accepted", plural(pages, "page")));
    }
    if labels > 0 {
        said.push(format!("{} confirmed", plural(labels, "label")));
    }
    plan.apply(format!("Kept {name}: {}{}", said.join(", "), left_alone(&skipped)))
}

/// The title of a page that links to `id` and isn't in `leaving` (pages
/// being archived or put back with it), if any: in its link lists, or a
/// long page's Markdown link.
fn linked_from(graph: &Graph, id: &str, leaving: &[&str]) -> Option<String> {
    graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.id != id && !leaving.contains(&t.id.as_str())).find_map(|t| {
        let text = fs::read_to_string(t.path.as_ref()?).ok()?;
        let (fields, body) = fields(&text)?;
        let listed = fields.iter().filter(|(k, _)| LINK_KEYS.contains(&k.as_str())).flat_map(|(_, items)| items).any(|item| link_id(item) == id);
        let in_text = t.long && body.contains(&format!("]({id}.md)"));
        (listed || in_text).then(|| t.title.clone())
    })
}

/// Put back all, for one run: archives the pages it made, and puts each
/// page it changed back as it was before the run (which takes out the
/// links and labels it set there). A file changed since the run is left
/// alone, and so is a page it made that something it doesn't put back now
/// links to; the message says which. Long pages and the README are never
/// written. One change, so one undo. User's only, like `keep_run`.
/// Window only, like `keep_run`: Put back all, on the run's card.
pub fn put_back_run(dir: &Path, graph: &Graph, record: &Record) -> Result<Change, String> {
    user_only(record, "putting back")?;
    let mut skipped = Vec::new();
    let mut restore: Vec<(&RunFile, String, &str)> = Vec::new();
    let mut made: Vec<(&RunFile, String)> = Vec::new();
    for file in &record.files {
        if file.before.as_deref() == Some(file.after.as_str()) {
            continue;
        }
        match standing(dir, file) {
            Ok(text) => match &file.before {
                Some(before) if Doc::parse(before).is_ok() => restore.push((file, text, before)),
                Some(_) => skipped.push(format!("\"{}\" (the copy from before is broken)", title_of(graph, &file.id))),
                None => made.push((file, text)),
            },
            Err(why) => skipped.push(format!("\"{}\" ({why})", title_of(graph, &file.id))),
        }
    }
    // A page it made that a page staying links to stays too (it would
    // leave a link to nothing); that may keep another one, so repeat.
    loop {
        let leaving: Vec<&str> = made.iter().map(|(f, _)| f.id.as_str()).chain(restore.iter().map(|(f, _, _)| f.id.as_str())).collect();
        let blocked = made.iter().enumerate().find_map(|(at, (f, _))| linked_from(graph, &f.id, &leaving).map(|by| (at, by)));
        let Some((at, by)) = blocked else { break };
        let (file, _) = made.remove(at);
        skipped.push(format!("\"{}\" (\"{by}\" links to it now)", title_of(graph, &file.id)));
    }
    let mut plan = Plan::new();
    for (file, now, before) in &restore {
        plan.write(&file.path, Some(now.clone()), before.to_string());
    }
    for (file, now) in &made {
        let target = archive_target(dir, &file.path);
        plan.write(&target, None, now.clone());
        plan.remove(&file.path, now.clone());
    }
    let name = run_name(graph, record);
    if plan.files.is_empty() {
        return Err(format!("nothing from {name} can be put back{}", left_alone(&skipped)));
    }
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let mut said = Vec::new();
    if !made.is_empty() {
        said.push(format!("archived {} it made", plural(made.len(), "page")));
    }
    if !restore.is_empty() {
        said.push(format!("put back {} it changed", plural(restore.len(), "page")));
    }
    plan.apply(format!("Put back {name}: {}{}", said.join(", "), left_alone(&skipped)))
}
