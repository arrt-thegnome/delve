//! A page's one-line fields: `aka:`, `when:`, `where:`, `file:`, `stops:` and `settles:` (moved out of
//! `ops.rs` in step 6.9, which kept it under its 900-line cap).

use super::*;

/// Sets `file:`, a work's own copy: a flat name in the library's `files/`
/// (`crate::files::valid_name`), after `link:` and before `sources:`.
/// Empty takes it out. The file needn't be there yet (it may not have
/// synced to this machine).
pub fn set_file(graph: &Graph, id: &str, name: &str) -> Result<Change, String> {
    let name = name.trim();
    if !name.is_empty() && !crate::files::valid_name(name) {
        return Err(format!("'{name}' isn't a file name in files/ ({})", crate::files::NAME_RULE));
    }
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    doc.set_value("file", (!name.is_empty()).then_some(name));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if name.is_empty() { "has no file".to_string() } else { format!("has the file {name}") };
    plan.apply(format!("\"{}\" {said}", title_of(graph, id)))
}

/// Sets `when:` (a year, a span, "c. 300 BC"); today's `dates:` line goes.
/// Empty takes it out.
pub fn set_when(graph: &Graph, id: &str, when: &str) -> Result<Change, String> {
    let when = clean_title(when);
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    doc.set_value("dates", None);
    doc.set_value("when", (!when.is_empty()).then_some(when.as_str()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if when.is_empty() { "no date".to_string() } else { when };
    plan.apply(format!("\"{}\" is now dated {said}", title_of(graph, id)))
}

/// Sets `where:`. Empty takes it out.
pub fn set_place(graph: &Graph, id: &str, place: &str) -> Result<Change, String> {
    let place = clean_title(place);
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    doc.set_value("where", (!place.is_empty()).then_some(place.as_str()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if place.is_empty() { "no place".to_string() } else { place };
    plan.apply(format!("\"{}\" is now placed in {said}", title_of(graph, id)))
}

/// Sets `aka:`, the page's other names (step 7.5f), right after `title:`.
/// `names` is comma-separated: each is trimmed, an empty one or one that is
/// the title (any case) dropped, a repeat (any case) kept once. A comma
/// always splits, so a name can't hold one. Nothing left takes it out.
pub fn set_aka(graph: &Graph, id: &str, names: &str) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let title = title_of(graph, id);
    let mut seen = vec![title.to_lowercase()];
    let mut kept: Vec<String> = Vec::new();
    for name in names.split(',').map(clean_title) {
        if !name.is_empty() && !seen.contains(&name.to_lowercase()) {
            seen.push(name.to_lowercase());
            kept.push(name);
        }
    }
    let aka = kept.join(", ");
    let (text, mut doc) = read(&path)?;
    doc.set_value("aka", (!aka.is_empty()).then_some(aka.as_str()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if aka.is_empty() { "has no other names".to_string() } else { format!("is also called {aka}") };
    plan.apply(format!("\"{title}\" {said}"))
}

/// Sets `stops:`, why a root's line of influence stops (step 6.9), one
/// line, after `where:`. Empty takes it out.
pub fn set_stops(graph: &Graph, id: &str, stops: &str) -> Result<Change, String> {
    let stops = clean_title(stops);
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    doc.set_value("stops", (!stops.is_empty()).then_some(stops.as_str()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if stops.is_empty() { "says no reason of its own".to_string() } else { format!("stops: {stops}") };
    plan.apply(format!("\"{}\"'s line {said}", title_of(graph, id)))
}

/// Sets `settles:`, what would settle a crux (step 7.6a) or a hunch (step
/// 7.7a), one line, right after `stops:`. Empty takes it out. `delve
/// settles`, `delve page`'s `settles:` line and Properties write it.
pub fn set_settles(graph: &Graph, id: &str, settles: &str) -> Result<Change, String> {
    let settles = clean_title(settles);
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    doc.set_value("settles", (!settles.is_empty()).then_some(settles.as_str()));
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let said = if settles.is_empty() { "says nothing settles it".to_string() } else { format!("settles: {settles}") };
    plan.apply(format!("\"{}\" {said}", title_of(graph, id)))
}

/// Renames a file in every page that names it (10.2a-2, `delve files
/// rename`): each `file: OLD` line and each `![[OLD]]` in a page's text
/// (outside code) becomes NEW; every other byte stays. The change, and the
/// pages rewritten by title. OLD goes on the library's trash list and NEW
/// comes off it (`list_gone`), in the same change, so sync takes the old
/// name away on every machine; the kept-copies record's lines for OLD name
/// NEW in it too. Refused, writing nothing, when a page that
/// names OLD (`crate::files::uses`) can't be rewritten (a long note, a
/// `file: [OLD]` list). The file itself is moved by `crate::files::rename`.
pub fn rename_file_lines(graph: &Graph, dir: &Path, old: &str, new: &str, day: &str) -> Result<(Change, Vec<String>), String> {
    let mut plan = Plan::new();
    let mut titles = Vec::new();
    let mut rewritten = Vec::new();
    for t in graph.thoughts.values().filter(|t| t.kind == Kind::Thought) {
        let Some(path) = &t.path else { continue };
        let Ok(text) = fs::read_to_string(path) else { continue };
        if let Some(after) = file_lines_renamed(&text, old, new) {
            plan.write(path, Some(text), after);
            titles.push(t.title.clone());
            rewritten.push(t.id.as_str());
        }
    }
    let uses = crate::files::uses(graph, dir);
    let mut left: Vec<String> = uses.get(old).into_iter().flatten().filter(|(id, _)| !rewritten.contains(&id.as_str())).map(|(id, _)| format!("\"{}\"", title_of(graph, id))).collect();
    left.dedup();
    if !left.is_empty() {
        return Err(format!("nothing was renamed: {} name{} {old} in a way rename can't rewrite (change it there by hand first)", left.join(", "), if left.len() == 1 { "s" } else { "" }));
    }
    gone_into(&mut plan, dir, &[old], &[new], day)?;
    rework_list(&mut plan, &crate::files::kept_path(dir), |text| crate::files::kept::renamed(text, old, new))?;
    // Its highlights go with it, heading and all (10.2e-2a).
    let (from, to) = (crate::highlights::path(dir, old), crate::highlights::path(dir, new));
    let marked = match fs::read_to_string(&from) {
        Ok(text) => {
            if to.exists() {
                return Err(format!("nothing was renamed: {}/{new}.md is already there; move it first", crate::highlights::FOLDER));
            }
            plan.write(&to, None, crate::highlights::renamed(&text, old, new));
            plan.remove(&from, text);
            " and its highlights"
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "",
        Err(e) => return Err(format!("can't read {}: {e}", from.display())),
    };
    let n = titles.len();
    let change = plan.apply(format!("Renamed the file {old} to {new} in {n} page{}{marked}", if n == 1 { "" } else { "s" }))?;
    Ok((change, titles))
}

/// Writes `after` to `path`, a library file that isn't a page (a PDF's
/// highlights), which holds `before` now (None: no file): one change said
/// as `what`, whose undo puts `before` back (removing a file it made).
pub fn write_file(path: &Path, before: Option<String>, after: String, what: String) -> Result<Change, String> {
    change_file(path, before, Some(after), what)
}

/// Writes or removes `path` (`after: None` removes the file), a library file
/// that isn't a page, which holds `before` now: one change said as `what`,
/// whose undo puts `before` back identically.
pub fn change_file(path: &Path, before: Option<String>, after: Option<String>, what: String) -> Result<Change, String> {
    let mut plan = Plan::new();
    match after {
        Some(text) => plan.write(path, before, text),
        None => {
            if let Some(before) = before {
                plan.remove(path, before);
            }
        }
    }
    plan.apply(what)
}

/// Puts `add` on the library's trash list (`crate::files::GONE`), dated
/// `day`, and takes `remove` off it, as one change. None when the list
/// stays as it was.
pub fn list_gone(dir: &Path, add: &[&str], remove: &[&str], day: &str) -> Result<Option<Change>, String> {
    let mut plan = Plan::new();
    if !gone_into(&mut plan, dir, add, remove, day)? {
        return Ok(None);
    }
    let what = match (add, remove) {
        ([], [one]) => format!("Took {one} off the trash list"),
        ([], many) => format!("Took {} files off the trash list", many.len()),
        ([one], _) => format!("Listed {one} as gone"),
        (many, _) => format!("Listed {} files as gone", many.len()),
    };
    plan.apply(what).map(Some)
}

/// Takes the copies named in `remove` off the library's kept-copies record
/// (`crate::files::KEPT`), then puts `add` on it, as one change. None when
/// the record stays as it was.
pub fn list_kept(dir: &Path, add: &[crate::files::Copy], remove: &[&str]) -> Result<Option<Change>, String> {
    let mut plan = Plan::new();
    if !rework_list(&mut plan, &crate::files::kept_path(dir), |text| crate::files::kept::reworked(text, add, remove))? {
        return Ok(None);
    }
    plan.apply(if add.is_empty() { format!("Took {} off {}", remove.join(", "), crate::files::KEPT) } else { format!("Listed {} in {}", add.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "), crate::files::KEPT) }).map(Some)
}

/// The trash list's rework added to `plan`; false when it stays as it was.
fn gone_into(plan: &mut Plan, dir: &Path, add: &[&str], remove: &[&str], day: &str) -> Result<bool, String> {
    rework_list(plan, &crate::files::gone_path(dir), |text| crate::files::reworked(text, add, remove, day))
}

/// What `rework` makes of the list at `path` (no file: empty) added to
/// `plan`; false when it leaves the list as it was.
fn rework_list(plan: &mut Plan, path: &Path, rework: impl Fn(&str) -> Option<String>) -> Result<bool, String> {
    let before = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read {}: {e}", path.display())),
    };
    let Some(after) = rework(before.as_deref().unwrap_or("")) else { return Ok(false) };
    plan.write(path, before, after);
    Ok(true)
}

/// `text` with its `file: OLD` line and its `![[OLD]]` embeds naming NEW,
/// or None when it names OLD nowhere. The line keeps its indent and its
/// quotes (`file: "OLD"`, `file: 'OLD'`), as the page reader takes them.
pub fn file_lines_renamed(text: &str, old: &str, new: &str) -> Option<String> {
    let start = body_start(text).unwrap_or(0);
    let (head, body) = text.split_at(start);
    let mut out = String::new();
    let mut changed = false;
    for line in head.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        let rest = bare.trim_start();
        let indent = &bare[..bare.len() - rest.len()];
        let value = rest.strip_prefix("file:").map(str::trim);
        let quote = value.and_then(|v| ['"', '\''].into_iter().find(|&q| v.len() >= 2 && v.starts_with(q) && v.ends_with(q)));
        let named = value.map(|v| if quote.is_some() { &v[1..v.len() - 1] } else { v });
        if named == Some(old) {
            let q = quote.map(String::from).unwrap_or_default();
            out.push_str(&format!("{indent}file: {q}{new}{q}{}", &line[bare.len()..]));
            changed = true;
        } else {
            out.push_str(line);
        }
    }
    let mut last = 0;
    for embed in crate::wiki::embeds(body).into_iter().filter(|e| e.name == old) {
        out.push_str(&body[last..embed.range.start]);
        out.push_str(&format!("![[{new}]]"));
        last = embed.range.end;
        changed = true;
    }
    out.push_str(&body[last..]);
    changed.then_some(out)
}
