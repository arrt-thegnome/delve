//! The commands that only read (refactor 3a, Dec 3 2026: out of
//! `main.rs`): `scan`, `health` and its parts, `find`, `roots`,
//! `show`, `cost`, and `theme check`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::scan::ScanMode;
use super::Options;
use crate::scene::{self, Scene};
use crate::{agents, config, cost, graph, health, plugin, reads, sync, text, themes, wording};
use delve::lineage::{self, Influence, Lineage};
use delve::sides::Sides;

mod funding;

/// `delve cost`: Delve's lines of the cost ledger (and older run folders).
/// Reads only.
pub fn cost_command() -> Result<bool, String> {
    let lines = cost::all_lines(&cost::ledger_file(), &agents::default_root());
    let now = agents::now();
    let midnight = scene::today_start(now);
    let (weekday, day_of_month) = scene::local_day(now);
    let monday = midnight.saturating_sub(weekday * 86_400);
    let first = midnight.saturating_sub((day_of_month - 1) * 86_400);
    print!("{}", cost::report(&lines, midnight, monday, first));
    if !cost::ledger_file().exists() {
        println!("\n(No ledger yet at {}: only Delve's run folders were read.)", cost::ledger_file().display());
    }
    Ok(true)
}

pub fn scan(options: &Options) -> Result<bool, String> {
    let mut graph = graph::load(&options.dir);
    // The library's FORMAT.md is a copy of Delve's, for agents to read; an
    // old one teaches them yesterday's format. A library with none is fine.
    let format_copy = Path::new(&options.dir).join("FORMAT.md");
    if std::fs::read_to_string(&format_copy).is_ok_and(|text| text != graph::FORMAT) {
        graph.warnings.push(graph::Warning { kind: "format-copy", page: "FORMAT.md".into(), other: String::new(), text: format!("differs from Delve's FORMAT.md ({})", format_copy.display()) });
    }
    // Files sync apart from git (10.2a): a commit shouldn't carry them.
    if delve::files::not_ignored(&options.dir) {
        graph.warnings.push(graph::Warning { kind: "files-not-ignored", page: "files/".into(), other: String::new(), text: "git doesn't ignore it: add files/ to the library's .gitignore".into() });
    }
    for problem in &graph.problems {
        if options.scan == ScanMode::Places {
            eprintln!("delve: {}", super::scan::shown(problem));
        } else {
            eprintln!("delve: {problem}");
        }
    }
    if options.scan == ScanMode::Places {
        print!("{}", super::scan::places_report(&graph));
        return Ok(graph.problems.is_empty());
    }
    let review = graph.review();
    let weak = reads::weak_pages(&graph);
    if options.json {
        let thoughts: Vec<serde_json::Value> = graph
            .thoughts
            .values()
            .map(|t| {
                serde_json::json!({
                    "id": t.id, "title": t.title, "kind": format!("{:?}", t.kind).to_lowercase(), "what": what_word(t),
                    "label": t.label.word(), "label_by_agent": t.label_by_agent, "question": t.question.map(graph::Question::word),
                    "proposed": t.proposed, "long": t.long, "list": t.list, "on_lists": t.on_lists, "subjects": t.subjects, "when": t.dates, "where": t.place, "file": t.file, "stops": t.stops, "aka": t.aka_names(), "sources": t.sources.len(),
                })
            })
            .collect();
        let review: Vec<serde_json::Value> = review.iter().map(|(page, other)| serde_json::json!({ "page": page, "link": other })).collect();
        let weak: Vec<serde_json::Value> = weak.iter().map(|t| reads::weak_json(t)).collect();
        let warnings: Vec<serde_json::Value> = graph.warnings.iter().map(|w| serde_json::json!({ "kind": w.kind, "page": w.page, "other": w.other, "text": w.text })).collect();
        let report = serde_json::json!({ "dir": options.dir, "thoughts": thoughts, "links": graph.links.len(), "subjects": graph.all_subjects(), "review": review, "problems": graph.problems, "weak": weak, "warnings": warnings });
        println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    } else if options.scan == ScanMode::Warnings {
        // The warnings instead of the pages: kind, page, other page, the text.
        for w in &graph.warnings {
            println!("{:<17} {}  {}  {}", w.kind, w.page, if w.other.is_empty() { "-" } else { &w.other }, w.text);
        }
        println!("{}", warnings_words(&graph.warnings).trim_start_matches(", "));
    } else if options.scan == ScanMode::Weak {
        // The weak reads instead of the pages: who labelled it, how it was read.
        for t in &weak {
            println!("{}", reads::weak_line(t));
        }
        let agent = weak.iter().filter(|t| t.label_by_agent).count();
        println!("{} weak reads: {} confirmed, {agent} agent labels", weak.len(), weak.len() - agent);
    } else {
        for t in graph.thoughts.values() {
            let mut flags = String::new();
            if t.proposed {
                flags.push_str(&format!("  ({})", wording::FROM_AN_AGENT));
            }
            if t.label_by_agent {
                flags.push_str("  (agent's label)");
            }
            // A question has no label, so its column says what it is instead.
            let label = match t.question {
                Some(graph::Question::Open) => "? open",
                Some(graph::Question::Answered) => "? answered",
                None => t.label.word(),
            };
            println!("{:<8} {:<11} {}  [{}]{flags}", what_word(t), label, t.title, t.id);
        }
        let pages = graph.thoughts.values().filter(|t| t.kind != graph::Kind::Root).count();
        let weak_words = match weak.len() {
            0 => ", 0 weak reads".to_string(),
            n => format!(", {n} weak reads (delve scan --weak lists them)"),
        };
        let warning_words = match graph.warnings.len() {
            0 => String::new(),
            _ => format!("{} (delve scan --warnings lists them)", warnings_words(&graph.warnings)),
        };
        let root_words = if graph.has_synthetic_root() { " and the root" } else { "" };
        println!("{pages} pages{root_words}, {} links, {} agent labels to confirm, {} problems{weak_words}{warning_words}", graph.links.len(), review.len(), graph.problems.len());
    }
    // Weak reads and warnings don't fail the scan: only problems do.
    Ok(graph.problems.is_empty())
}

/// ", 81 warnings: 79 unreadable dates, 2 influence links with no
/// how-it's-known word", each kind counted (`graph::WARNING_KINDS`).
fn warnings_words(warnings: &[graph::Warning]) -> String {
    let kinds: Vec<String> = graph::WARNING_KINDS
        .iter()
        .filter_map(|(kind, words)| {
            let n = warnings.iter().filter(|w| w.kind == *kind).count();
            (n > 0).then(|| format!("{n} {words}"))
        })
        .collect();
    match warnings.len() {
        0 => ", 0 warnings".into(),
        1 => format!(", 1 warning: {}", kinds.join(", ")),
        n => format!(", {n} warnings: {}", kinds.join(", ")),
    }
}

/// `delve health`, `delve dupes` (and `find --dupes`) and `delve strays`:
/// the library's health or one of its parts (`health.rs`), as plain lines
/// or JSON. Reads only.
pub fn health_command(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).map_err(|e| e.to_string());
    let mut out = Vec::new();
    match options.command.as_str() {
        "health" => {
            let now = std::time::SystemTime::now();
            let added = sync::pages_added(&options.dir, now - health::WEEK).map(health::first_added);
            let report = health::health(&graph, now, added.as_deref());
            if options.json {
                let mut v = report.json();
                v["dir"] = serde_json::json!(options.dir);
                out.push(pretty(v)?);
            } else {
                out.extend(report.lines());
            }
        }
        "strays" => {
            let list = health::strays(&graph);
            if options.json {
                out.push(pretty(serde_json::json!({ "dir": options.dir, "strays": health::strays_json(&list) }))?);
            } else {
                out.extend(list.iter().map(|n| format!("{} [{}]", n.title, n.id)));
                out.push(format!("{} strays: claims, hunches and positions with no question or work above them (a list for the gardener, not a rule)", list.len()));
            }
        }
        _ => {
            let started = Instant::now();
            let pairs = health::dupes(&graph);
            let took = started.elapsed();
            if options.json {
                let list: Vec<serde_json::Value> = pairs.iter().map(health::dupe_json).collect();
                out.push(pretty(serde_json::json!({ "dir": options.dir, "pairs": list, "seconds": took.as_secs_f64() }))?);
            } else {
                out.extend(pairs.iter().map(health::dupe_line));
                let pages = graph.thoughts.len().saturating_sub(1);
                out.push(format!("{} likely duplicate pair{} in {pages} pages, keep / drop: why ({:.2} s). delve merge DROP KEEP proposes one; confirm it in review.", pairs.len(), if pairs.len() == 1 { "" } else { "s" }, took.as_secs_f64()));
            }
        }
    }
    say_to(&mut std::io::stdout().lock(), &out)?;
    Ok(true)
}

/// Writes `lines` to `to`, each with a newline. A reader that stops early
/// (`delve strays | head`) closes the pipe; that ends the printing quietly
/// instead of the panic `println!` gives.
pub(super) fn say_to(to: &mut impl std::io::Write, lines: &[String]) -> Result<(), String> {
    let wrote = lines.iter().try_for_each(|line| writeln!(to, "{line}")).and_then(|()| to.flush());
    match wrote {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// `delve find TEXT`: the best matches, each with why it matched; or
/// `--dupes`, the likely duplicates (`delve dupes`). Reads only.
pub fn find_command(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let line = |t: &graph::Thought| format!("{:<8} {}  [{}]", what_word(t), t.title, t.id);
    let page = |t: &graph::Thought| serde_json::json!({ "id": t.id, "title": t.title, "what": what_word(t) });
    if options.dupes {
        // The same list as `delve dupes`.
        return health_command(options);
    }
    let text = options.words.join(" ");
    let hits = graph.find_with_aka(&text, options.limit);
    if options.json {
        let list: Vec<serde_json::Value> = hits
            .iter()
            .map(|(t, h)| {
                let mut v = page(t);
                v["why"] = h.why.into();
                if let Some(name) = h.aka {
                    v["aka"] = name.into();
                }
                v["close"] = h.close.into();
                v
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "dir": options.dir, "query": text, "matches": list })).map_err(|e| e.to_string())?);
    } else if hits.is_empty() {
        println!("no page matches \"{text}\": a new page is no duplicate");
    } else {
        for (t, h) in &hits {
            let close = if h.close { ", close" } else { "" };
            let why = h.aka.map_or_else(|| h.why.to_string(), |name| format!("aka {name}"));
            println!("{}  ({why}{close})", line(t));
        }
        if hits.iter().any(|(_, h)| h.close) {
            println!("a close match is probably the same page: link it instead of adding a new one");
        }
    }
    Ok(true)
}

/// `delve roots [ID]`: ID's influence roots, exactly the lineage view's
/// (`Lineage::build(...).roots`, a hub's whole cluster on a hub), oldest
/// first, each with its `stops:` reason; with no ID, every hub's. Where
/// the view would refuse, its refusal and false (exit 1). Reads only.
pub fn roots_command(options: &Options) -> Result<bool, String> {
    let graph = graph::load(&options.dir);
    let (lines, found) = roots_lines(&graph, options.id.as_deref(), options.json)?;
    say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(found)
}

/// One lineage's roots, as `delve roots` says them (text and JSON).
struct Roots<'a> {
    page: &'a graph::Thought,
    hub: bool,
    roots: Vec<&'a graph::Thought>,
}

impl Roots<'_> {
    fn reasons(&self) -> usize {
        self.roots.iter().filter(|t| !t.stops.is_empty()).count()
    }

    /// The heading, a line per root (indented), and the count line.
    fn lines(&self) -> Vec<String> {
        let cluster = if self.hub { " (a hub: its whole cluster)" } else { "" };
        let mut lines = vec![format!("{} · {}{cluster}", self.page.id, lineage::short(&self.page.title))];
        for t in &self.roots {
            let when = if t.dates.is_empty() { "no date" } else { t.dates.as_str() };
            let stops = if t.stops.is_empty() { "(no stops: line)".to_string() } else { format!("stops: {}", t.stops) };
            lines.push(format!("  {} · {when} · {} · {stops}", t.id, lineage::short(&t.title)));
        }
        lines.push(format!("  {}, {} with a reason", count(self.roots.len(), "root"), self.reasons()));
        lines
    }

    fn json(&self) -> serde_json::Value {
        let words = |s: &str| (!s.is_empty()).then(|| s.to_string());
        let roots: Vec<serde_json::Value> = self.roots.iter().map(|t| serde_json::json!({ "id": t.id, "title": t.title, "when": words(&t.dates), "stops": words(&t.stops) })).collect();
        serde_json::json!({ "page": self.page.id, "roots": roots })
    }
}

/// "1 root", "8 roots".
fn count(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// `delve roots`' lines, and false where the view refuses `id`. An id
/// with no page is an error.
fn roots_lines(graph: &graph::Graph, id: Option<&str>, json: bool) -> Result<(Vec<String>, bool), String> {
    let influence = Influence::of(graph);
    let of = |id: &str| -> Option<Roots<'_>> {
        let view = Lineage::build(graph, &influence, id)?;
        Some(Roots { page: graph.get(id)?, hub: view.hub, roots: view.roots.iter().filter_map(|r| graph.get(r)).collect() })
    };
    let pretty = |v: serde_json::Value| serde_json::to_string_pretty(&v).map_err(|e| e.to_string());
    let Some(id) = id else {
        let all: Vec<Roots> = influence.hubs(graph).iter().filter_map(|h| of(h)).collect();
        if json {
            return Ok((vec![pretty(serde_json::Value::Array(all.iter().map(Roots::json).collect()))?], true));
        }
        let mut lines: Vec<String> = all.iter().flat_map(Roots::lines).collect();
        // Each root page once, though two hubs' clusters may share it: the
        // total is the count a brief quotes, so it never double-counts.
        let pages: std::collections::BTreeMap<&str, &graph::Thought> = all.iter().flat_map(|r| r.roots.iter().map(|t| (t.id.as_str(), *t))).collect();
        let listed: usize = all.iter().map(|r| r.roots.len()).sum();
        let reasons = pages.values().filter(|t| !t.stops.is_empty()).count();
        let shared = pages.keys().filter(|id| all.iter().filter(|r| r.roots.iter().any(|t| t.id == **id)).count() > 1).count();
        let shared = if listed > pages.len() { format!(" ({shared} under more than one hub)") } else { String::new() };
        lines.push(format!("{}, {}{shared}, {reasons} with a reason", count(all.len(), "hub"), count(pages.len(), "root")));
        return Ok((lines, true));
    };
    if graph.get(id).is_none() {
        return Err(format!("there is no thought '{id}'"));
    }
    match of(id) {
        Some(roots) if json => Ok((vec![pretty(roots.json())?], true)),
        Some(roots) => Ok((roots.lines(), true)),
        None => {
            let why = lineage::refusal(graph, &influence, id).unwrap_or(lineage::NO_LINKS);
            let line = if json { pretty(serde_json::json!({ "page": id, "refusal": why }))? } else { format!("{id}: {why}") };
            Ok((vec![line], false))
        }
    }
}

/// The first column of `scan`: what a page is (`long` for a long page,
/// `page` for a plain thing, or its custom schema kind), or root, topic, note.
fn what_word(t: &graph::Thought) -> &str {
    match t.kind {
        graph::Kind::Thought if t.long => "long",
        graph::Kind::Thought if t.custom_kind.is_some() => t.custom_kind.as_deref().unwrap_or("page"),
        graph::Kind::Thought if t.what == graph::What::Thing => "page",
        graph::Kind::Thought => t.what.word(),
        graph::Kind::Root => "root",
        graph::Kind::Topic => "topic",
        graph::Kind::Note => "note",
    }
}

/// " (claude/claude-opus-5-5)" after an agent's label that names its model.
fn by_model(model: &Option<String>) -> String {
    model.as_ref().map(|m| format!(" ({m})")).unwrap_or_default()
}

/// What `show` adds under the map: the page's own fields, and the words on
/// its links (stance, influence, an agent's label).
pub(super) fn page_fields(graph: &graph::Graph, id: &str) -> String {
    let Some(t) = graph.get(id) else { return String::new() };
    let kind_word = t.custom_kind.as_deref().unwrap_or(if t.what == graph::What::Thing { "a plain thing" } else { t.what.word() });
    let mut facts = vec![format!("kind: {kind_word}")];
    if let Some(state) = t.question {
        facts.push(format!("state: {}", state.word()));
    }
    if t.label != graph::Label::None {
        facts.push(if t.label_by_agent { format!("label: {}{}", wording::agent_says(t.label), by_model(&t.label_model)) } else { format!("label: {}", t.label.word()) });
    }
    if t.proposed {
        facts.push(wording::FROM_AN_AGENT.into());
    }
    if let Some(model) = &t.model {
        facts.push(format!("made by {model}"));
    }
    if t.long {
        facts.push(if t.list { "long, a list (its links make no jumps)".into() } else { "long".into() });
    }
    for list in &t.on_lists {
        facts.push(format!("on {}", graph.get(list).map_or(list.as_str(), |l| l.title.as_str())));
    }
    let mut out = format!("  {}\n", facts.join(" · "));
    // Its other names: a second `delve aka` replaces them, so an agent
    // must see the ones there (step 7.5f review).
    let aka = t.aka_names();
    if !aka.is_empty() {
        out.push_str(&format!("  aka: {}\n", aka.join(", ")));
    }
    if !t.subjects.is_empty() {
        let inherited: Vec<&String> = t.subjects.iter().filter(|s| !t.own_subjects.contains(s)).collect();
        let from = if inherited.is_empty() { String::new() } else { format!(" (inherited: {})", inherited.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) };
        out.push_str(&format!("  subjects: {}{from}\n", t.subjects.join(", ")));
    }
    let mut place = Vec::new();
    if !t.dates.is_empty() {
        place.push(format!("when: {}", t.dates));
    }
    if !t.place.is_empty() {
        place.push(format!("where: {}", t.place));
    }
    if !place.is_empty() {
        out.push_str(&format!("  {}\n", place.join(" · ")));
    }
    if !t.file.is_empty() {
        out.push_str(&format!("  file: {}\n", t.file));
    }
    if !t.stops.is_empty() {
        out.push_str(&format!("  stops: {}\n", t.stops));
    }
    if !t.settles.is_empty() {
        out.push_str(&format!("  settles: {}\n", t.settles));
    }
    if let Some(work) = &t.work {
        let parts: Vec<String> = [("format", &work.format), ("by", &work.by), ("link", &work.link)].iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| format!("{k}: {v}")).collect();
        out.push_str(&format!("  work: {}\n", if parts.is_empty() { "no details yet".into() } else { parts.join(" · ") }));
    }
    let around = graph.neighbours(id);
    let mut words = Vec::new();
    for (side, list) in [("parent", &around.parents), ("child", &around.children), ("jump", &around.jumps)] {
        for n in list.iter() {
            let mut said = Vec::new();
            // A crux (step 7.6a), from the page you're on.
            if n.crux {
                said.push(wording::crux_said(side == "child").to_string());
            }
            if n.stance != graph::Stance::None {
                said.push(n.stance.word().to_string());
            }
            if n.influence {
                // "influence: came from · exposure · via book · pulled".
                let mut words = vec![if side == "parent" { "influence: came from".to_string() } else { "influence: led to".to_string() }];
                words.extend(n.known.map(|k| k.word().to_string()));
                words.extend(n.via.iter().map(|c| format!("via {c}")));
                words.extend(n.push.iter().map(|p| p.word().to_string()));
                said.push(words.join(" · "));
            }
            if n.funds || n.steers || n.served || n.authored {
                // A tie between groups (step 7.1b): "funds · steers · when 1973–";
                // a person's (7.5b): "served · when 1917–1919 · as director", "authored".
                let mut words: Vec<String> = [(n.funds, "funds"), (n.steers, "steers"), (n.served, "served"), (n.authored, "authored")].iter().filter(|(on, _)| *on).map(|(_, w)| w.to_string()).collect();
                words.extend(n.when.as_ref().map(|w| format!("when {w}")));
                words.extend(n.role.as_ref().map(|r| format!("as {r}")));
                said.push(words.join(" · "));
            }
            if let Some(contact) = n.contact {
                // A contact jump (step 7.5e): the line's words, "taught ·
                // when 1904–1909"; from the student's page, "taught this · …".
                let word = match (contact, n.contact_theirs) {
                    (graph::Contact::Taught, true) => "taught this",
                    (graph::Contact::Taught, false) => "taught",
                    (graph::Contact::WorkedWith, _) => "worked-with",
                    (graph::Contact::Related, _) => "related",
                };
                let mut words = vec![word.to_string()];
                words.extend(n.when.as_ref().map(|w| format!("when {w}")));
                said.push(words.join(" · "));
            }
            if n.label_by_agent {
                said.push(format!("{}{}", wording::agent_says(n.label), by_model(&n.label_model)));
            }
            if !said.is_empty() {
                words.push(format!("    {side} {}: {}\n", n.id, said.join(", ")));
            }
        }
    }
    if !words.is_empty() {
        out.push_str("  link words:\n");
        out.extend(words);
    }
    out
}

pub fn show(options: &Options) -> Result<bool, String> {
    if options.json {
        println!("{}", serde_json::to_string_pretty(&show_json(options)?).map_err(|e| e.to_string())?);
    } else {
        print!("{}", show_text(options)?);
    }
    Ok(true)
}

/// `delve show ID --json`: the page as the phone's API gives it
/// (`Library::page`: its fields and its links' words, step 7.6a's
/// `settles` and `crux`), plus `sides` on a question (step 7.6b).
pub fn show_json(options: &Options) -> Result<serde_json::Value, String> {
    let library = delve::Library::open(&options.dir);
    let id = options.id.clone().unwrap_or_else(|| library.graph().home_id().to_string());
    let page = library.page(&id).ok_or_else(|| delve::graph::no_thought(&id))?;
    let mut value = serde_json::to_value(&page).map_err(|e| e.to_string())?;
    if let (Some(sides), Some(map)) = (Sides::build(library.graph(), &id), value.as_object_mut()) {
        map.insert("sides".into(), serde_json::to_value(&sides).map_err(|e| e.to_string())?);
    }
    Ok(value)
}

/// `delve show ID`: the map's first line, the page's fields, its SIDES
/// block on a question (step 7.6b), then the rest of the map; for a
/// reader, last, a group's funding both ways (step 7.4a-2, `funding`).
pub fn show_text(options: &Options) -> Result<String, String> {
    let mut scene = Scene::new(options.dir.clone());
    let id = options.id.clone().unwrap_or_else(|| scene.graph.home_id().to_string());
    if scene.graph.get(&id).is_none() {
        return Err(delve::graph::no_thought(&id));
    }
    scene.focus = id.clone();
    scene.relayout();
    let map = scene.describe();
    let (head, rest) = map.split_once('\n').unwrap_or((&map, ""));
    let sides: String = Sides::build(&scene.graph, &id).map(|s| s.lines()).unwrap_or_default().iter().map(|l| format!("{l}\n")).collect();
    let mut text = format!("{head}\n{}{sides}{rest}", page_fields(&scene.graph, &id));
    let both = if funding::for_reader() { funding::section(&scene.graph, &id) } else { String::new() };
    if !both.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    Ok(text + &both)
}

/// `delve theme check FILE [--out PNG]`: each problem with the theme file
/// printed (not TOML, unknown keys, bad values, a missing based-on,
/// contrast failures), and a swatch sheet of its colours and checks
/// written (`--out`, else FILE's name with `-swatches.png` beside it).
/// Ok(true) only when it's clean. Other themes in its folder are read too,
/// so its `based-on` may name one of them.
pub fn theme_command(arguments: &[String]) -> Result<bool, String> {
    const USE: &str = "usage: delve theme check FILE.toml [--out SWATCHES.png]";
    let (mut file, mut out) = (None, None);
    let mut rest = arguments.iter();
    match rest.next().map(String::as_str) {
        Some("check") => {}
        _ => return Err(USE.into()),
    }
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--out" => out = Some(PathBuf::from(rest.next().ok_or(USE)?)),
            _ if file.is_none() && !argument.starts_with('-') => file = Some(PathBuf::from(argument)),
            _ => return Err(USE.into()),
        }
    }
    let file = file.ok_or(USE)?;
    if !file.is_file() {
        return Err(format!("no theme file {}", file.display()));
    }
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let out = out.unwrap_or_else(|| file.with_file_name(format!("{}-swatches.png", file.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default())));
    let report = themes::check(&file);
    for problem in &report.problems {
        println!("{} {problem}", if problem.error { "error:" } else { "warning:" });
    }
    if let Some(why) = &report.unbuilt {
        println!("error: {name}: {why}");
    }
    for line in &report.contrast {
        println!("contrast: {line}");
    }
    if let Some(theme) = &report.theme {
        let (width, height, pixels) = themes::swatches(&mut text::TextEngine::new(), theme);
        image::save_buffer(&out, &pixels, width, height, image::ExtendedColorType::Rgba8).map_err(|e| format!("{} can't be written: {e}", out.display()))?;
        println!("swatches: {}", out.display());
    }
    let clean = report.clean();
    println!("{name}: {}", if clean { "clean".to_string() } else { format!("{} problem(s)", report.problems.len() + report.contrast.len() + usize::from(report.unbuilt.is_some())) });
    Ok(clean)
}

/// `delve plugins [list|check] [--json]`: discovers and validates user plugins
/// from `$XDG_CONFIG_HOME/delve/plugins/` (never from a library folder, and
/// never executing actions, hooks, or command adapters).
pub fn plugins_command(options: &Options) -> Result<bool, String> {
    let sub = options.words.first().map(String::as_str).unwrap_or("list");
    let cfg = config::load();
    let report = plugin::discover(&cfg);
    if options.json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    } else {
        for p in &report.plugins {
            let state = if p.enabled { "enabled" } else { "disabled" };
            println!(
                "{:<20} {:<10} {:<9} {} ({} actions, {} hooks, {} adapters)",
                p.manifest.id,
                p.manifest.tier.word(),
                state,
                p.manifest.name,
                p.manifest.actions.len(),
                p.manifest.hooks.len(),
                p.manifest.adapters.len(),
            );
        }
        for err in &report.errors {
            eprintln!("delve plugins: {}: {}", err.path.display(), err.message);
        }
        println!(
            "{} plugin(s) in {}, {} error(s)",
            report.plugins.len(),
            report.plugins_dir.display(),
            report.errors.len()
        );
    }
    Ok(if sub == "check" { report.errors.is_empty() } else { true })
}

/// `delve models [list] [--json]`: lists built-in + configured/plugin model
/// backends and their readiness/config status (never prints secret values).
pub fn models_command(options: &Options) -> Result<bool, String> {
    let registry = crate::models::ModelRegistry::load();
    let report = registry.report();
    if options.json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    } else {
        for m in &report.models {
            let modes = if m.modes.is_empty() { "-".to_string() } else { m.modes.join(",") };
            let cost = if m.paid { "paid" } else { "free" };
            let net = if m.requires_network { "network" } else { "local" };
            let mut extras = Vec::new();
            if let Some(dm) = &m.default_model {
                extras.push(format!("default={dm}"));
            }
            if let Some(ep) = &m.endpoint {
                extras.push(format!("endpoint={ep}"));
            }
            if let Some(env_name) = &m.api_key_env {
                let state = if m.api_key_set == Some(true) { "set" } else { "unset" };
                extras.push(format!("key={env_name}({state})"));
            }
            if let Some(status) = &m.status {
                extras.push(status.clone());
            }
            println!(
                "{:<16} {:<8} {:<15} {:<5} {:<8} {}",
                m.id,
                m.kind,
                modes,
                cost,
                net,
                extras.join(" · "),
            );
        }
        for err in &report.errors {
            eprintln!("delve models: {err}");
        }
    }
    Ok(true)
}

/// `delve actions [list] [--json]`: lists registered `core.*` and enabled
/// `plugin.*` actions, their scopes, active keys from `keymap.toml`, `[bar]`
/// overrides, warnings, and binding conflicts. Reads only.
pub fn actions_command(options: &Options) -> Result<bool, String> {
    let registry = crate::actions::ActionRegistry::load()?;
    let report = registry.report();
    if options.json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    } else {
        for a in &report.actions {
            let key = a.active_key.as_deref().unwrap_or("(unbound)");
            let bank = a.bank.as_deref().unwrap_or("-");
            println!(
                "{:<28} {:<8} {:<8} {:<15} {:<6} {}",
                a.id,
                a.scope.as_str(),
                a.kind.as_str(),
                key,
                bank,
                a.label,
            );
        }
        if report.bar.hidden || !report.bar.hide.is_empty() || !report.bar.banks.is_empty() {
            println!(
                "bar: hidden={}, hide=[{}], custom_banks=[{}]",
                report.bar.hidden,
                report.bar.hide.join(", "),
                report.bar.banks.keys().cloned().collect::<Vec<_>>().join(", "),
            );
        }
        for w in &report.warnings {
            eprintln!("delve actions: warning: {w}");
        }
        for c in &report.conflicts {
            eprintln!(
                "delve actions: conflict in {} scope on '{}': kept '{}', dropped '{}'",
                c.scope.as_str(),
                c.key,
                c.kept_action,
                c.dropped_action
            );
        }
        println!(
            "{} action(s), {} warning(s), {} conflict(s)",
            report.actions.len(),
            report.warnings.len(),
            report.conflicts.len(),
        );
    }
    Ok(true)
}

/// `delve layout [--json]`: prints the effective `layout.toml` configuration
/// and config path (defaults when the file is absent). Reads only.
pub fn layout_command(options: &Options) -> Result<bool, String> {
    let path = delve::config::layout_file();
    let cfg = delve::layout::LayoutConfig::load_from(&path)?;
    let report = cfg.report(Some(path.clone()));
    if options.json {
        println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    } else {
        let status = if report.exists { "loaded" } else { "defaults (file not present)" };
        println!("path: {} ({status})", path.display());
        println!("side_placement:     {}", cfg.side_placement.as_str());
        println!("side_pane_width:    {}", cfg.side_pane_width);
        println!("show_key_bar:       {}", cfg.show_key_bar);
        println!("show_top_bar:       {}", cfg.show_top_bar);
        println!("board_mode:         {}", cfg.board_mode.as_str());
        println!("card_density:       {}", cfg.card_density.as_str());
        println!("bus_fold_threshold: {}", cfg.bus_fold_threshold);
        match cfg.reduced_motion {
            Some(v) => println!("reduced_motion:     {v}"),
            None => println!("reduced_motion:     system"),
        }
    }
    Ok(true)
}

/// `delve schema check [--dir FOLDER] [--json]`: validates `<library>/schema.toml`
/// (and any enabled plugin schema packs) against the library's pages and links.
pub fn schema_command(options: &Options) -> Result<bool, String> {
    if !options.dir.is_dir() {
        return Err(format!("{} is not a folder", options.dir.display()));
    }
    let schema_file = options.dir.join("schema.toml");
    let has_schema = schema_file.is_file();
    let graph = graph::load(&options.dir);
    let problems = &graph.schema_problems;
    let loaded_schema = &graph.schema;

    if options.json {
        let payload = serde_json::json!({
            "dir": options.dir,
            "has_schema": has_schema,
            "schema": loaded_schema,
            "problems": problems,
        });
        println!("{}", serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?);
    } else if !has_schema {
        println!("{}: no schema.toml (standard library rules apply)", options.dir.display());
    } else {
        for p in problems {
            eprintln!("delve schema: {p}");
        }
        if let Some(ref s) = loaded_schema {
            println!(
                "{}: {} custom kind(s), {} custom link(s), {} problem(s)",
                schema_file.display(),
                s.kinds.len(),
                s.links.len(),
                problems.len()
            );
        } else {
            println!("{}: {} problem(s)", schema_file.display(), problems.len());
        }
    }
    Ok(problems.is_empty())
}

/// Prints the validated `delve open --dry-run [--json]` summary without
/// touching any display or Unix socket.
pub fn print_open_dry_run(dir: &std::path::Path, library: Option<&str>, target: Option<&delve::deeplink::DeepLink>, focus_id: Option<&str>, json: bool) {
    use delve::deeplink::DeepLink;
    let dir_s = dir.to_string_lossy();
    let effective = target.cloned().or_else(|| {
        focus_id.map(|id| DeepLink::Page {
            id: id.to_string(),
            library: library.map(str::to_string),
        })
    });
    if json {
        let value = match &effective {
            Some(DeepLink::Page { id, .. }) => serde_json::json!({
                "action": "page",
                "id": id,
                "library": library,
                "dir": dir_s,
                "url": effective.as_ref().map(DeepLink::to_url),
            }),
            Some(DeepLink::Review { pages, .. }) => serde_json::json!({
                "action": "review",
                "pages": pages,
                "library": library,
                "dir": dir_s,
                "url": effective.as_ref().map(DeepLink::to_url),
            }),
            None => serde_json::json!({
                "action": "open",
                "library": library,
                "dir": dir_s,
            }),
        };
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
        return;
    }
    match library {
        Some(slug) => println!("library: {dir_s} ({slug})"),
        None => println!("library: {dir_s}"),
    }
    match &effective {
        Some(link @ DeepLink::Page { id, .. }) => {
            println!("action: page");
            println!("id: {id}");
            println!("url: {}", link.to_url());
        }
        Some(link @ DeepLink::Review { pages, .. }) => {
            println!("action: review");
            if pages.is_empty() {
                println!("pages: (all)");
            } else {
                println!("pages: {}", pages.join(", "));
            }
            println!("url: {}", link.to_url());
        }
        None => println!("action: open"),
    }
}
