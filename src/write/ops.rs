//! Changes to pages and their links (refactor 3d moved them here from
//! `write.rs`): add, link, unlink, label, kind, stance, subjects, dates,
//! rename, the text, sources and archive; each one a `Change` that can be
//! undone, written through a `Plan`.

use super::*;

/// What the other thought is to the one you're on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Role {
    Parent,
    Child,
    Jump,
}

impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Role::Parent => "parent",
            Role::Child => "child",
            Role::Jump => "jump",
        }
    }

    /// The frontmatter list that holds a link to a thought in this role.
    pub(super) fn key(self) -> &'static str {
        match self {
            Role::Parent => "parents",
            Role::Child => "children",
            Role::Jump => "jumps",
        }
    }

    /// The same link seen from the other end.
    pub(super) fn flip(self) -> Role {
        match self {
            Role::Parent => Role::Child,
            Role::Child => Role::Parent,
            Role::Jump => Role::Jump,
        }
    }

    pub fn next(self) -> Role {
        match self {
            Role::Child => Role::Parent,
            Role::Parent => Role::Jump,
            Role::Jump => Role::Child,
        }
    }

    pub fn prev(self) -> Role {
        match self {
            Role::Child => Role::Jump,
            Role::Parent => Role::Child,
            Role::Jump => Role::Parent,
        }
    }
}

/// Files to write, applied together and remembered for undo.
pub(super) struct Plan {
    pub(super) files: Vec<(PathBuf, Option<String>, Option<String>)>,
}

impl Plan {
    pub(super) fn new() -> Self {
        Plan { files: Vec::new() }
    }

    pub(super) fn write(&mut self, path: &Path, before: Option<String>, after: String) {
        self.files.push((path.to_path_buf(), before, Some(after)));
    }

    pub(super) fn remove(&mut self, path: &Path, before: String) {
        self.files.push((path.to_path_buf(), Some(before), None));
    }

    pub(super) fn apply(mut self, what: String) -> Result<Change, String> {
        if by_agent() {
            for (path, before, after) in &mut self.files {
                // Agents never change a long page, whatever the change.
                if before.as_deref().is_some_and(is_long) || after.as_deref().is_some_and(is_long) {
                    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    return Err(format!("'{name}' is a long page, so agents can't change it (they can link to it from another page)"));
                }
                // A page an agent makes says so, in the same write (so it
                // can't land looking like the user's).
                let page = path.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "pages" || n == "thoughts");
                if let (true, None, Some(text)) = (page, before.as_ref(), after.as_mut()) {
                    let mut doc = Doc::parse(text).map_err(|e| format!("{}: {e}", path.display()))?;
                    doc.set_value("from", Some("agent"));
                    if let Some(model) = agent_model() {
                        doc.set_value("model", Some(&model));
                    }
                    *text = doc.render();
                }
            }
        }
        for (done, (path, _, after)) in self.files.iter().enumerate() {
            let result = match after {
                Some(text) => save(path, text),
                None => fs::remove_file(path).map_err(|e| format!("can't move {}: {e}", path.display())),
            };
            if let Err(error) = result {
                // Put back what was already written, then say what failed.
                let _ = restore(self.files[..=done].iter().map(|(p, b, _)| (p, b)));
                return Err(error);
            }
        }
        Ok(Change { what, review_origin: None, files: self.files, moved: Vec::new(), trashed: Vec::new() })
    }
}

// ---- the changes ----

pub(super) fn title_of(graph: &Graph, id: &str) -> String {
    graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string())
}

/// The file of a page that can be written, or why it can't.
pub(super) fn file_of(graph: &Graph, id: &str) -> Result<PathBuf, String> {
    let thought = graph.get(id).ok_or(format!("there's no thought '{id}'"))?;
    match (&thought.kind, &thought.path) {
        (Kind::Thought, Some(_)) if thought.long && by_agent() => Err(format!("\"{}\" is a long page; agents can link to it but never change it", thought.title)),
        (Kind::Thought, Some(path)) => Ok(path.clone()),
        (Kind::Note, _) => Err(format!("\"{}\" is a long note; Delve only changes thought files (Ctrl+Alt+O opens the note)", thought.title)),
        (Kind::Root, _) => Err(format!("\"{}\" is the README; edit it in your editor (Ctrl+Alt+O)", thought.title)),
        (Kind::Topic, _) => Err(format!("\"{}\" comes from the root page's index (README); edit it there to change it", thought.title)),
        _ => Err(format!("\"{}\" has no file", thought.title)),
    }
}

pub(super) fn read(path: &Path) -> Result<(String, Doc), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let doc = Doc::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((text, doc))
}

/// Why a new page named `name` can't be added at `at`: a page with that
/// title, or that `aka:` name (step 7.5g), is already `at` itself or linked
/// to it (the Ctrl+N box's LINKED row; the phone refuses the same). Case
/// and spacing don't count.
pub fn taken_here(graph: &Graph, at: &str, name: &str) -> Option<String> {
    let name = one_spaced(name);
    let named = |t: &graph::Thought| t.title.eq_ignore_ascii_case(&name) || t.aka_names().into_iter().any(|aka| one_spaced(aka).eq_ignore_ascii_case(&name));
    graph.find_with_aka(&name, usize::MAX).into_iter().map(|(t, _)| t).find(|t| named(t) && (t.id == at || role_between(graph, at, &t.id).is_some())).map(|t| taken_words(graph, at, t))
}

/// A page elsewhere that a new page named `name` at `at` would likely
/// duplicate: one not `at` and not linked to it, whose title is the name
/// exactly (case and spacing don't count), or else the best close match:
/// its whole title or one of its `aka:` names (step 7.5g) is the name,
/// plurals forgiven (`Graph::find_with_aka`, as `delve find` reads it).
/// Looked for in every match. The add box offers to link it first (Nov 26
/// 2026); the phone's capture offers "Link it here" (brief W).
pub fn likely_same<'a>(graph: &'a Graph, at: &str, name: &str) -> Option<&'a graph::Thought> {
    let name = one_spaced(name);
    let here = |t: &graph::Thought| t.id == at || role_between(graph, at, &t.id).is_some();
    let free: Vec<_> = graph.find_with_aka(&name, usize::MAX).into_iter().filter(|(t, _)| !here(t)).collect();
    free.iter().find(|(t, _)| t.title.eq_ignore_ascii_case(&name)).or_else(|| free.iter().find(|(_, h)| h.close)).map(|(t, _)| *t)
}

/// `name` with its spaces made single, ends trimmed.
fn one_spaced(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How the add box says `t` is already here: linked to `at` in a role, or
/// `at` itself.
pub fn taken_words(graph: &Graph, at: &str, t: &graph::Thought) -> String {
    match role_between(graph, at, &t.id) {
        Some(role) => format!("\"{}\" is already a {} here", t.title, role.word()),
        None => format!("\"{}\" is the thought you're on", t.title),
    }
}

/// How `at` and `other` are linked now, if at all, seen from `at`.
pub fn role_between(graph: &Graph, at: &str, other: &str) -> Option<Role> {
    graph.links.iter().find_map(|l| match l.kind {
        LinkKind::Child if l.from == at && l.to == other => Some(Role::Child),
        LinkKind::Child if l.from == other && l.to == at => Some(Role::Parent),
        LinkKind::Jump if (l.from == at && l.to == other) || (l.from == other && l.to == at) => Some(Role::Jump),
        _ => None,
    })
}

/// A file name for a new page: its title as a slug, made unique.
pub(crate) fn new_id(dir: &Path, graph: &Graph, title: &str) -> String {
    let base = slug(graph, title);
    let pages = graph::pages_dir(dir);
    let taken = |id: &str| graph.thoughts.contains_key(id) || pages.join(format!("{id}.md")).exists();
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).expect("some number is free")
}

/// A title as `new_id`'s slug, before it's made unique: its `slug_words`,
/// or `thought` when it has none or they'd name the README or the root.
pub(crate) fn slug(graph: &Graph, title: &str) -> String {
    let base = slug_words(title);
    if base.is_empty() || base == "readme" || (graph.has_synthetic_root() && base == graph::ROOT) {
        return "thought".into();
    }
    base
}

/// A title's lowercase words joined by `-`, whole words up to about 60
/// bytes. Empty when it has no letter or digit.
pub(crate) fn slug_words(title: &str) -> String {
    let mut base: String = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            base.extend(c.to_lowercase());
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base = base.trim_end_matches('-').to_string();
    // Long titles make long file names; keep whole words up to about 60.
    if base.len() > 60 {
        // Byte 60 may fall inside a letter like "é"; step back to a whole one.
        let mut end = 60;
        while !base.is_char_boundary(end) {
            end -= 1;
        }
        let cut = base[..end].rfind('-').unwrap_or(end);
        base.truncate(cut);
    }
    base
}

/// A new page, linked to `at` (if given) as its `role`. `proposed` (or an
/// agent writing) marks it `from: agent`.
pub fn add(dir: &Path, graph: &Graph, title: &str, link: Option<(&str, Role)>, proposed: bool) -> Result<(String, Change), String> {
    let title = clean_title(title);
    if title.is_empty() {
        return Err("a thought needs a name".into());
    }
    let id = new_id(dir, graph, &title);
    let mut doc = Doc { fields: Vec::new(), body: String::new() };
    doc.set_value("title", Some(&title));
    if proposed {
        doc.set_value("from", Some("agent"));
    }
    let mut what = format!("Added \"{title}\"");
    if let Some((at, role)) = link {
        if !graph.thoughts.contains_key(at) {
            return Err(format!("there's no thought '{at}'"));
        }
        // The new thought is `role` to `at`, so `at` is the flip of it to the new one.
        doc.push_item(role.flip().key(), at);
        let to = if role == Role::Jump { "from" } else { "of" };
        what = format!("Added \"{title}\" as a {} {to} \"{}\"", role.word(), title_of(graph, at));
    }
    let path = graph::pages_dir(dir).join(format!("{id}.md"));
    let mut plan = Plan::new();
    plan.write(&path, None, doc.render());
    Ok((id, plan.apply(what)?))
}

/// Why `link` would refuse to link these two (in any role), or Ok: not
/// itself, both there, not linked yet, and one end writable.
pub fn check_link(graph: &Graph, at: &str, other: &str) -> Result<(), String> {
    if at == other {
        return Err("a thought can't link to itself".into());
    }
    for id in [at, other] {
        if !graph.thoughts.contains_key(id) {
            return Err(format!("there's no thought '{id}'"));
        }
    }
    if let Some(now) = role_between(graph, at, other) {
        return Err(format!("\"{}\" is already a {} here; unlink it first to change that", title_of(graph, other), now.word()));
    }
    if let (Err(first), Err(_)) = (file_of(graph, at), file_of(graph, other)) {
        return Err(format!("{first}. Link it from a thought file instead"));
    }
    Ok(())
}

/// Links `other` to `at` as `role`. Written in `at`'s file if it can be,
/// else in `other`'s.
pub fn link(graph: &Graph, at: &str, role: Role, other: &str) -> Result<Change, String> {
    check_link(graph, at, other)?;
    let (file, key, target) = match file_of(graph, at) {
        Ok(path) => (path, role.key(), other),
        Err(first) => match file_of(graph, other) {
            Ok(path) => (path, role.flip().key(), at),
            Err(_) => return Err(format!("{first}. Link it from a thought file instead")),
        },
    };
    let (text, mut doc) = read(&file)?;
    doc.push_item(key, target);
    let mut plan = Plan::new();
    plan.write(&file, Some(text), doc.render());
    plan.apply(format!("Linked \"{}\" as a {}", title_of(graph, other), role.word()))
}

/// Removes every link line between the two, in whichever files hold one.
pub fn unlink(graph: &Graph, at: &str, other: &str) -> Result<Change, String> {
    let mut plan = Plan::new();
    for (file_id, gone) in [(at, other), (other, at)] {
        let Ok(path) = file_of(graph, file_id) else { continue };
        let (text, mut doc) = read(&path)?;
        if doc.drop_links_to(gone) {
            plan.write(&path, Some(text), doc.render());
        }
    }
    if plan.files.is_empty() {
        return Err(format!("the link to \"{}\" comes from a note's text, the README index or a long page; edit that to remove it", title_of(graph, other)));
    }
    plan.apply(format!("Unlinked \"{}\" from \"{}\"", title_of(graph, other), title_of(graph, at)))
}

/// Why the page `id` can't take a label at all (no thought file, or a
/// question/hunch/position with no existing label to clear), matching
/// `set_label`'s exact refusal messages without writing anything.
pub fn label_refusal(graph: &Graph, id: &str) -> Option<String> {
    if let Err(err) = file_of(graph, id) {
        return Some(err);
    }
    let t = graph.get(id)?;
    if t.label == Label::None && !t.what.takes_label() {
        let why = match t.what {
            What::Question => "a question, so it takes no label; its children carry the labels (Ctrl+/ marks it open or answered)",
            What::Hunch => "a hunch, so it takes no label; make it a claim once it's sourced",
            _ => "a position, so it takes no label; its children carry the labels",
        };
        return Some(format!("\"{}\" is {why}", title_of(graph, id)));
    }
    None
}

/// Sets the page's own label. User's label is his (any `agent:` mark goes);
/// an agent's is written `agent: LABEL`.
pub fn set_label(graph: &Graph, id: &str, label: Label) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    if let Some(t) = graph.get(id).filter(|t| label != Label::None && !t.what.takes_label()) {
        let why = match t.what {
            What::Question => "a question, so it takes no label; its children carry the labels (Ctrl+/ marks it open or answered)",
            What::Hunch => "a hunch, so it takes no label; make it a claim once it's sourced",
            _ => "a position, so it takes no label; its children carry the labels",
        };
        return Err(format!("\"{}\" is {why}", title_of(graph, id)));
    }
    let (text, mut doc) = read(&path)?;
    doc.set_value("label", (label != Label::None).then(|| label_word(label)).as_deref());
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("\"{}\" is now {}", title_of(graph, id), said_label(label)))
}

/// Makes the page a question (open or answered), or not one. A question
/// takes no label, so making one takes its label away, and says so. A page
/// of another kind (a claim) keeps it in `was:`, so "not a question" gives
/// it back instead of making it a plain thing.
pub fn set_question(graph: &Graph, id: &str, question: Option<Question>) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let had_label = graph.get(id).is_some_and(|t| t.label != Label::None) || doc.find("label").is_some();
    let now = graph.get(id).map(|t| t.what).unwrap_or_default();
    let was_question = now == What::Question;
    // Today's `question:` line becomes `kind:` and `state:`.
    doc.set_value("question", None);
    let mut what = match question {
        Some(state) => {
            if !matches!(now, What::Thing | What::Question) {
                doc.set_value("was", Some(now.word()));
            }
            doc.set_value("kind", Some("question"));
            doc.set_value("state", Some(state.word()));
            format!("\"{}\" is now an {} question", title_of(graph, id), state.word())
        }
        None => {
            let back = What::parse(&doc.value("was")).filter(|w| *w != What::Question).unwrap_or_default();
            if was_question || doc.value("kind").eq_ignore_ascii_case("question") {
                doc.set_value("kind", (back != What::Thing).then_some(back.word()));
            }
            doc.set_value("was", None);
            doc.set_value("state", None);
            match back {
                What::Thing => format!("\"{}\" is no longer a question", title_of(graph, id)),
                _ => format!("\"{}\" is no longer a question; it's a {} again", title_of(graph, id), back.word()),
            }
        }
    };
    if question.is_some() && had_label {
        doc.set_value("label", None);
        what.push_str("; its label is gone, since a question claims nothing");
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(what)
}

/// Sets what the page is: claim, question, hunch, position, work, group,
/// person, or a plain thing. A question starts open (or keeps its state). Questions,
/// hunches and positions take no label, so their label goes, and it says so.
pub fn set_what(graph: &Graph, id: &str, what: What) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let thought = graph.get(id).ok_or(format!("there's no thought '{id}'"))?;
    doc.set_value("kind", (what != What::Thing).then_some(what.word()));
    doc.set_value("question", None);
    // A kind set by name replaces any kept from before a question.
    doc.set_value("was", None);
    if what == What::Question {
        let state = thought.question.unwrap_or(Question::Open);
        doc.set_value("state", Some(state.word()));
    } else {
        doc.set_value("state", None);
    }
    let name = match what {
        What::Thing => "a plain thing".to_string(),
        What::Question => format!("an {} question", thought.question.unwrap_or(Question::Open).word()),
        _ => format!("a {}", what.word()),
    };
    let mut said = format!("\"{}\" is now {name}", thought.title);
    if !what.takes_label() && (thought.label != Label::None || doc.find("label").is_some()) {
        doc.set_value("label", None);
        said.push_str(&format!("; its label is gone, since a {} claims nothing", what.word()));
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(said)
}

/// The fields of a work page that `set_work` writes (`graph::Work`);
/// `link` (its URL, FORMAT.md) for the phone's captured links (brief W).
pub const WORK_KEYS: [&str; 6] = ["format", "by", "piece", "stage", "sheet", "link"];

/// Sets one-line fields of a work page (a video page's `format`, `by`,
/// `piece`, `stage`, `sheet`), in one write; an empty value takes the line
/// out. Only a page that is a work, and only those keys.
pub fn set_work(graph: &Graph, id: &str, values: &[(&str, &str)]) -> Result<Change, String> {
    let thought = graph.get(id).ok_or(format!("there's no thought '{id}'"))?;
    if thought.what != What::Work {
        return Err(format!("\"{}\" isn't a work (kind: work), so it has no {}", thought.title, values.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")));
    }
    let path = file_of(graph, id)?;
    let (text, mut doc) = read(&path)?;
    let mut said = Vec::new();
    for (key, value) in values {
        if !WORK_KEYS.contains(key) {
            return Err(format!("'{key}' isn't a work's field ({})", WORK_KEYS.join(", ")));
        }
        let value = clean_title(value);
        doc.set_value(key, (!value.is_empty()).then_some(value.as_str()));
        said.push(if value.is_empty() { format!("no {key}") } else { format!("{key} {value}") });
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("\"{}\" now has {}", thought.title, said.join(", ")))
}

/// Sets the stance of a child link (for, against, or none), on every side
/// that writes it, keeping its label and sources.
pub fn set_stance(graph: &Graph, at: &str, other: &str, stance: Stance) -> Result<Change, String> {
    match role_between(graph, at, other) {
        Some(Role::Child | Role::Parent) => {}
        Some(Role::Jump) => return Err(format!("\"{}\" is a jump here; for and against go on a child link only", title_of(graph, other))),
        None => return Err(format!("\"{}\" and \"{}\" aren't linked", title_of(graph, at), title_of(graph, other))),
    }
    // A tie is between groups, not evidence (review of 7.1b): no for or
    // against on it; taking a stance off is still fine.
    if stance != Stance::None && (ties::pair_says(graph, at, other).0 || ties::pair_says(graph, other, at).0) {
        return Err(format!("the link to \"{}\" is a tie (funds, steers, served or authored), so it takes no for or against", title_of(graph, other)));
    }
    if let Some(why) = super::cruxes::crux_refuses(graph, at, other, "side").filter(|_| stance != Stance::None) {
        return Err(why);
    }
    let mut plan = Plan::new();
    for (file_id, target) in [(at, other), (other, at)] {
        let Ok(path) = file_of(graph, file_id) else { continue };
        let (text, mut doc) = read(&path)?;
        if doc.edit_links(&CHILD_KEYS, target, |w| w.stance = stance) {
            plan.write(&path, Some(text), doc.render());
        }
    }
    if plan.files.is_empty() {
        return Err(format!("the link to \"{}\" comes from the README index or a long page, so it can't take a stance", title_of(graph, other)));
    }
    let word = if stance == Stance::None { "no stance".to_string() } else { stance.word().to_string() };
    plan.apply(format!("Link to \"{}\" is now {word}", title_of(graph, other)))
}

/// The words an influence link is written with (step 6.1): how it's known
/// (required on every new one), its carriers and pushed or pulled. `delve
/// link --influence` and `delve page`'s `influence:` line give them.
#[derive(Debug, Clone, PartialEq)]
pub struct Influence {
    pub known: graph::Known,
    pub via: Vec<String>,
    pub push: Option<graph::Push>,
}

impl Influence {
    /// `delve page`'s `influence:` value: `exposure via book via meeting
    /// pulled`, how it's known first or anywhere, each carrier after `via`.
    pub fn parse(text: &str) -> Result<Influence, String> {
        let mut known = None;
        let mut via = Vec::new();
        let mut push = None;
        let mut words = text.split_whitespace();
        while let Some(word) = words.next() {
            if word.eq_ignore_ascii_case("via") {
                let carrier = words.next().ok_or(format!("via needs a carrier: {}", graph::carriers_words()))?;
                via.push(carrier_word(carrier)?);
            } else if let Some(k) = graph::Known::parse(word) {
                if known.replace(k).is_some() {
                    return Err("give one of own-words, exposure or inference".into());
                }
            } else if let Some(p) = graph::Push::parse(word) {
                if push.replace(p).is_some() {
                    return Err("give one of pushed or pulled".into());
                }
            } else {
                return Err(format!("'{word}' isn't own-words, exposure, inference, via and a carrier, pushed or pulled"));
            }
        }
        let known = known.ok_or("an influence says how it's known: own-words, exposure or inference")?;
        Ok(Influence { known, via, push })
    }
}

/// A carrier for `via`, lowercased, or why not: one of `graph::CARRIERS`.
pub fn carrier_word(word: &str) -> Result<String, String> {
    let word = word.trim().to_ascii_lowercase();
    if graph::CARRIERS.contains(&word.as_str()) {
        Ok(word)
    } else {
        Err(format!("'{word}' isn't a carrier: via takes {}", graph::carriers_words()))
    }
}

/// Makes `other` `at`'s parent or child (`role`) by influence, with these
/// words. A link already there in that role keeps its label, stance and
/// numbers and gets the words, on every side that writes it; otherwise it's
/// written as `link` writes one. Refused on a jump, and where the label
/// would break `graph::documented_refusal`. Also gives the page whose file
/// holds the line when it's pushed with no source number yet (to cite).
pub fn link_influence(graph: &Graph, at: &str, role: Role, other: &str, words: &Influence) -> Result<(Change, Option<String>), String> {
    if role == Role::Jump {
        return Err("influence goes on a parent or child link, not a jump".into());
    }
    // Every line of the pair, including one on a page delve can't write
    // (Gemini's review of 7.1b).
    let (parent, child) = if role == Role::Child { (at, other) } else { (other, at) };
    if ties::pair_says(graph, parent, child).0 {
        return Err("the link says funds, steers, served or authored; a tie can't also be an influence".into());
    }
    let set = |w: &mut LinkWords| {
        w.influence = true;
        w.known = Some(words.known);
        w.via.clone_from(&words.via);
        w.push = words.push.into_iter().collect();
    };
    let mut plan = Plan::new();
    let mut needs_cite = None;
    let what = if role_between(graph, at, other) == Some(role) {
        let mut cited = false;
        let mut holder = None;
        for (file_id, target) in [(at, other), (other, at)] {
            let Ok(path) = file_of(graph, file_id) else { continue };
            let (text, mut doc) = read(&path)?;
            let mut refused = None;
            let names_it = doc.edit_links(&CHILD_KEYS, target, |w| {
                if w.tie() || w.served || w.authored {
                    refused = Some("the link says funds, steers, served or authored; a tie can't also be an influence".into());
                }
                set(w);
                cited |= !w.numbers.is_empty();
                refused = refused.take().or_else(|| graph::documented_refusal(w));
            });
            if let Some(why) = refused {
                return Err(why);
            }
            if names_it {
                holder.get_or_insert((file_id, target));
                plan.write(&path, Some(text), doc.render());
            }
        }
        if plan.files.is_empty() {
            return Err(format!("the link to \"{}\" comes from the README index or a long page, so it can't take influence words", title_of(graph, other)));
        }
        if !cited {
            needs_cite = holder.map(|(page, other)| format!("{page} {other}"));
        }
        format!("Link to \"{}\" is now an influence ({})", title_of(graph, other), influence_said(words))
    } else {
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
        needs_cite = Some(format!("{holder} {target}"));
        format!("Linked \"{}\" as a {} by influence ({})", title_of(graph, other), role.word(), influence_said(words))
    };
    let needs_cite = needs_cite.filter(|_| words.push == Some(graph::Push::Pushed));
    Ok((plan.apply(what)?, needs_cite))
}

/// "exposure, via book, pulled".
fn influence_said(words: &Influence) -> String {
    let mut said = vec![words.known.word().to_string()];
    said.extend(words.via.iter().map(|c| format!("via {c}")));
    said.extend(words.push.map(|p| p.word().to_string()));
    said.join(", ")
}

/// Why a subject word can't be used, or Ok with it lowercased.
pub fn subject_word(word: &str) -> Result<String, String> {
    let word = word.trim().to_lowercase();
    if word.is_empty() || word.chars().any(|c| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '|' | '#' | ':' | '"' | '\'')) {
        return Err(format!("'{word}' isn't a subject: one lowercase word, like history (use - between words)"));
    }
    Ok(word)
}

/// Sets the page's own subjects (inherited ones aren't written), as one
/// `subjects: [a, b]` line. Empty takes the line out.
pub fn set_subjects(graph: &Graph, id: &str, subjects: &[String]) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    let mut words: Vec<String> = Vec::new();
    for subject in subjects {
        let word = subject_word(subject)?;
        if !words.contains(&word) {
            words.push(word);
        }
    }
    let (text, mut doc) = read(&path)?;
    let line = (!words.is_empty()).then(|| format!("subjects: [{}]", words.join(", ")));
    doc.put("subjects", line.into_iter().collect());
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let list = if words.is_empty() { "no subjects of its own".to_string() } else { words.join(", ") };
    plan.apply(format!("\"{}\" now has {list}", title_of(graph, id)))
}

/// Sets the label of the link between two pages, on every side that writes
/// it, keeping its stance and source numbers.
pub fn set_link_label(graph: &Graph, at: &str, other: &str, label: Label) -> Result<Change, String> {
    if let Some(why) = super::cruxes::crux_refuses(graph, at, other, "label").filter(|_| label != Label::None) {
        return Err(why);
    }
    let mut plan = Plan::new();
    let mut refused = None;
    for (file_id, target) in [(at, other), (other, at)] {
        let Ok(path) = file_of(graph, file_id) else { continue };
        let (text, mut doc) = read(&path)?;
        let names_it = doc.edit_links(&LINK_KEYS, target, |w| {
            w.label = label;
            w.by_agent = by_agent() && label != Label::None;
            w.model = agent_model().filter(|_| w.by_agent);
            refused = refused.take().or_else(|| graph::documented_refusal(w));
        });
        if let Some(why) = refused.take() {
            return Err(why);
        }
        // Written even if the label was already this, so the footer and undo agree.
        if names_it {
            plan.write(&path, Some(text), doc.render());
        }
    }
    if plan.files.is_empty() {
        return Err(format!("the link to \"{}\" comes from a note's text, so it can't take a label", title_of(graph, other)));
    }
    // Both pages named, so it reads as the link's label (find e).
    plan.apply(format!("Link between \"{}\" and \"{}\" is now {}", title_of(graph, at), title_of(graph, other), said_label(label)))
}

/// Renames a page, and rewrites `[[Old title]]` to `[[New title]]` in every
/// page's text, so those links keep working. One change.
pub fn rename(graph: &Graph, id: &str, title: &str) -> Result<Change, String> {
    let title = clean_title(title);
    if title.is_empty() {
        return Err("a thought needs a name".into());
    }
    let path = file_of(graph, id)?;
    let old = title_of(graph, id);
    let (text, mut doc) = read(&path)?;
    doc.set_value("title", Some(&title));
    if let Some(body) = crate::wiki::rename_in(graph, &doc.body, id, &old, &title) {
        doc.body = body;
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    let mut rewrote = 0;
    for other in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.id != id) {
        let Some(other_path) = &other.path else { continue };
        let Ok(other_text) = fs::read_to_string(other_path) else { continue };
        let Some(start) = body_start(&other_text) else { continue };
        if let Some(body) = crate::wiki::rename_in(graph, &other_text[start..], id, &old, &title) {
            // Only the text changes; the frontmatter stays byte for byte.
            plan.write(other_path, Some(other_text.clone()), format!("{}{body}", &other_text[..start]));
            rewrote += 1;
        }
    }
    let mut what = format!("Renamed to \"{title}\"");
    if rewrote > 0 {
        let name = crate::wiki::name_for(graph, id, &title);
        what.push_str(&format!("; [[{name}]] written in {rewrote} other thought{}", if rewrote == 1 { "" } else { "s" }));
    }
    plan.apply(what)
}

/// Why the window's save didn't happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyError {
    /// The file isn't what it was when editing started.
    ChangedOnDisk,
    Failed(String),
}

/// The same implicit links are checked by hunts and written by the body editor.
pub(crate) fn body_jumps(graph: &Graph, id: &str, body: &str) -> Vec<String> {
    crate::wiki::targets(graph, body.trim_end()).into_iter().filter(|t| t != id && role_between(graph, id, t).is_none()).collect()
}

/// Replaces the page's text (everything under the frontmatter), and links
/// each `[[Name]]` in it that names a thought not linked yet, as a jump.
/// With `since`, refuses if the file isn't that text any more. Long pages
/// too (for the user; agents can't change them).
///
/// Only the text changes: the frontmatter is kept byte for byte, except
/// for the new links' lines.
pub fn write_body(graph: &Graph, id: &str, body: &str, since: Option<&str>) -> Result<Change, BodyError> {
    let body = body.trim_end();
    let body = if body.is_empty() { String::new() } else { format!("{body}\n") };
    write_body_exact(graph, id, &body, since)
}

/// Write a prepared body without normalizing whitespace around a partial edit.
pub(crate) fn write_body_exact(graph: &Graph, id: &str, body: &str, since: Option<&str>) -> Result<Change, BodyError> {
    let fail = BodyError::Failed;
    let path = file_of(graph, id).map_err(fail)?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if since.is_some() && e.kind() == std::io::ErrorKind::NotFound => return Err(BodyError::ChangedOnDisk),
        Err(e) => return Err(fail(format!("can't read {}: {e}", path.display()))),
    };
    if since.is_some_and(|s| s != text) {
        return Err(BodyError::ChangedOnDisk);
    }
    let start = body_start(&text).ok_or_else(|| fail(format!("{}: no frontmatter (--- at the top)", path.display())))?;
    // A file that ends right after `---` needs its line break.
    let head = if text[..start].ends_with('\n') { text[..start].to_string() } else { format!("{}\n", &text[..start]) };
    let mut after = format!("{head}{body}");
    let new = body_jumps(graph, id, body);
    if !new.is_empty() {
        let mut doc = Doc::parse(&after).map_err(|e| fail(format!("{}: {e}", path.display())))?;
        for target in &new {
            doc.push_item(Role::Jump.key(), target);
        }
        after = doc.render();
    }
    let mut what = format!("Saved \"{}\"", title_of(graph, id));
    if !new.is_empty() {
        what.push_str(&format!(". Linked {}", new.len()));
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), after);
    plan.apply(what).map_err(fail)
}

/// `write_body` for the command line: no check against an earlier copy.
pub fn set_body(graph: &Graph, id: &str, body: &str) -> Result<Change, String> {
    write_body(graph, id, body, None).map_err(|e| match e {
        BodyError::ChangedOnDisk => "the file changed while it was being written".into(),
        BodyError::Failed(why) => why,
    })
}

/// Sets which of `at`'s sources back its link to `other` (the ticks), keeping
/// the link's label and stance. `numbers` is like "1, 3"; empty clears them.
pub fn set_link_sources(graph: &Graph, at: &str, other: &str, numbers: &str) -> Result<Change, String> {
    let count = graph.get(at).map(|t| t.sources.len()).unwrap_or(0);
    let mut list = Vec::new();
    for part in numbers.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let n: usize = part.parse().map_err(|_| format!("'{part}' is not a source number"))?;
        if n == 0 || n > count {
            return Err(format!("\"{}\" has {count} sources, so there's no source {n}", title_of(graph, at)));
        }
        list.push(n.to_string());
    }
    let path = file_of(graph, at)?;
    let (text, mut doc) = read(&path)?;
    let found = doc.edit_links(&LINK_KEYS, other, |w| w.numbers_text = list.join(", "));
    if !found {
        return Err(format!("\"{}\"'s file has no link to '{other}'; the sources go in the file that writes the link", title_of(graph, at)));
    }
    let mut plan = Plan::new();
    plan.write(&path, Some(text), doc.render());
    plan.apply(format!("Link to \"{}\" now cites sources {}", title_of(graph, other), if list.is_empty() { "none".into() } else { list.join(", ") }))
}

/// Where archived pages go: `archives/` in a library; for a legacy research
/// folder, a parent `archives/` directory if one exists, else a hidden
/// folder Delve doesn't read.
fn archive_dir(dir: &Path) -> PathBuf {
    if graph::is_library(dir) {
        return dir.join("archives");
    }
    match dir.parent().map(|p| p.join("archives")) {
        Some(archives) if archives.is_dir() => archives.join("research-thoughts"),
        _ => dir.join("thoughts").join(".archive"),
    }
}

/// Where an archived page goes: its name in the archive, made unique.
pub(super) fn archive_target(dir: &Path, path: &Path) -> PathBuf {
    let folder = archive_dir(dir);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("thought.md").to_string();
    let stem = name.trim_end_matches(".md");
    let mut target = folder.join(&name);
    let mut n = 2;
    while target.exists() {
        target = folder.join(format!("{stem}-{n}.md"));
        n += 1;
    }
    target
}

/// Moves a page to the archive (never deletes it) and takes the links to it
/// out of other pages.
pub fn archive(dir: &Path, graph: &Graph, id: &str) -> Result<Change, String> {
    let path = file_of(graph, id)?;
    if !graph.has_synthetic_root() && graph.is_home(id) {
        return Err(format!("\"{}\" is your Home page; set another page as Home first (delve home OTHER)", title_of(graph, id)));
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let target = archive_target(dir, &path);
    let mut plan = Plan::new();
    plan.write(&target, None, text.clone());
    plan.remove(&path, text);
    for other in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.id != id) {
        let Some(other_path) = &other.path else { continue };
        let Ok((other_text, mut doc)) = read(other_path) else { continue };
        if doc.drop_links_to(id) {
            plan.write(other_path, Some(other_text), doc.render());
        }
    }
    let base = if graph::is_library(dir) { dir } else { dir.parent().unwrap_or(dir) };
    let shown = target.strip_prefix(base).unwrap_or(&target).display().to_string();
    plan.apply(format!("Archived \"{}\" to {shown}", title_of(graph, id)))
}
