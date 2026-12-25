//! Reading one page file into the graph (`read_page`): its frontmatter,
//! kind, label, fields and link lines, each checked as it's read, and the
//! frontmatter fields beyond Delve's own keys. Moved out of `graph.rs`
//! (split 1b); `CORE_FRONTMATTER_KEYS` is re-exported from `graph`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use super::link_warnings::link_word_warnings;
use super::loader::{newer, push_list_entries, push_note_links};
use super::note_text::note_parts;
use super::ties::tie_checks;
use super::{documented_refusal, note_title, parse_front, parse_label_by, parse_link_with_custom, parse_merge, split_frontmatter};
use super::{Graph, Kind, Label, Link, LinkKind, Question, Stance, Thought, Warning, What, Work};

/// Reads one page (a library page or a thought file) into the graph.
pub(super) fn read_page(graph: &mut Graph, stem: &str, name: &str, path: &Path, schema: Option<&crate::schema::Schema>) {
    newer(&mut graph.stamp, path);
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            graph.problems.push(format!("{name} can't be read: {error}"));
            return;
        }
    };
    read_page_text(graph, stem, name, Some(path.to_path_buf()), &text, schema);
}

/// Parses one page's Markdown text into `graph` without touching disk.
pub(crate) fn read_page_text(graph: &mut Graph, stem: &str, name: &str, path: Option<PathBuf>, text: &str, schema: Option<&crate::schema::Schema>) {
    let Some((front, body)) = split_frontmatter(text) else {
        graph.problems.push(format!("{name} has no frontmatter (--- at the top)"));
        return;
    };
    let fields = match parse_front(front) {
        Ok(fields) => fields,
        Err(error) => {
            graph.problems.push(format!("{name}: {error}"));
            return;
        }
    };
    let one = |key: &str| fields.get(key).and_then(|v| v.first()).cloned().unwrap_or_default();
    let has = |key: &str| fields.contains_key(key);
    let problems = &mut graph.problems;

    let raw_kind = one("kind");
    let mut custom_kind: Option<String> = None;
    let mut custom_takes_label = true;
    let mut what = match What::parse(&raw_kind) {
        Some(what) => what,
        None => {
            let lower_kind = raw_kind.trim().to_ascii_lowercase();
            if let Some(spec) = schema.and_then(|s| s.kinds.get(&lower_kind)) {
                custom_kind = Some(lower_kind);
                custom_takes_label = spec.takes_label;
                What::Thing
            } else {
                problems.push(format!("{name}: kind '{raw_kind}' is not claim, question, hunch, position, work, group or person"));
                What::Thing
            }
        }
    };
    // A question's state: `state:`, or today's `question:` line.
    let state_word = if has("state") { one("state") } else { one("question") };
    let state = match Question::parse(&state_word) {
        Some(state) => state,
        None => {
            let key = if has("state") { "state" } else { "question" };
            problems.push(format!("{name}: {key} '{state_word}' is not open or answered"));
            None
        }
    };
    let question = match what {
        What::Question => Some(state.unwrap_or(Question::Open)),
        // Today's `question: open` with no kind still makes a question.
        What::Thing if custom_kind.is_none() && !has("state") && state.is_some() => {
            what = What::Question;
            state
        }
        _ => {
            if state.is_some() {
                let key = if has("state") { "state" } else { "question" };
                let kind_desc = custom_kind.as_deref().unwrap_or(if what == What::Thing { "a plain thing" } else { what.word() });
                problems.push(format!("{name} has a {key} but its kind is {kind_desc}, not question; it isn't shown"));
            }
            None
        }
    };

    let (mut label, mut label_by_agent, mut label_model) = match parse_label_by(&one("label")) {
        Some(found) => found,
        None => {
            problems.push(format!("{name}: label '{}' is not DOCUMENTED, DISPUTED or FALSE", one("label")));
            (Label::None, false, None)
        }
    };
    // Questions, hunches and positions claim nothing, so a label would read as proof.
    if !what.takes_label() && label != Label::None {
        let why = match what {
            What::Question => "is a question, so it takes no label (its children carry the labels)",
            What::Hunch => "is a hunch, so it takes no label (make it a claim once it's sourced)",
            _ => "is a position, so it takes no label (its children carry the labels)",
        };
        problems.push(format!("{name} {why}; its {} isn't shown", label.word()));
        label = Label::None;
        label_by_agent = false;
        label_model = None;
    } else if let Some(ck) = &custom_kind {
        if !custom_takes_label && label != Label::None {
            let msg = format!("{name} is kind '{ck}', which takes no label; its {} isn't shown", label.word());
            problems.push(msg.clone());
            graph.schema_problems.push(msg);
            label = Label::None;
            label_by_agent = false;
            label_model = None;
        }
    }

    let from = one("from");
    if !from.is_empty() && !from.eq_ignore_ascii_case("agent") {
        problems.push(format!("{name}: from '{from}' isn't 'agent' (leave it out when you made it)"));
    }
    let proposed = from.eq_ignore_ascii_case("agent") || one("status").eq_ignore_ascii_case("proposed");
    let long = one("long").eq_ignore_ascii_case("true");
    if long && body.trim().is_empty() {
        problems.push(format!("{name} is marked long: true but has no text"));
    }
    let list = one("list").eq_ignore_ascii_case("true");
    if list && !long {
        problems.push(format!("{name} is marked list: true but isn't a long note (list: true needs long: true)"));
    }
    let raw_home = one("home");
    let mut home = if raw_home.is_empty() {
        false
    } else if raw_home.eq_ignore_ascii_case("true") {
        true
    } else {
        problems.push(format!("{name}: home '{raw_home}' isn't 'true' (leave it out on other pages)"));
        false
    };
    if home && list {
        problems.push(format!("{name} is a list page, so it can't be Home"));
        home = false;
    }

    let mut own_subjects: Vec<String> = fields.get("subjects").into_iter().flatten().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    let first_subject = own_subjects.first().cloned();
    own_subjects.sort();
    own_subjects.dedup();

    let mut thought = Thought::blank(stem, &one("title"), Kind::Thought, path);
    let mut sources = fields.get("sources").cloned().unwrap_or_default();
    if long {
        let (text, note_sources) = note_parts(body);
        thought.body = text;
        sources.extend(note_sources);
        if thought.title.is_empty() {
            thought.title = note_title(body, stem);
        }
    } else {
        thought.body = body.trim().to_string();
    }
    if thought.title.is_empty() {
        thought.title = stem.to_string();
    }
    let source_count = sources.len();
    thought.sources = sources;
    thought.label = label;
    thought.label_by_agent = label_by_agent;
    thought.label_model = label_model;
    thought.model = Some(one("model")).filter(|m| !m.is_empty());
    thought.question = question;
    thought.proposed = proposed;
    thought.dates = if has("when") { one("when") } else { one("dates") };
    if !thought.dates.trim().is_empty() && crate::dates::parse(&thought.dates).is_none() {
        graph.warnings.push(Warning { kind: "unreadable-when", page: stem.to_string(), other: String::new(), text: thought.dates.clone() });
    }
    if what == What::Person && thought.dates.trim().is_empty() {
        graph.warnings.push(Warning { kind: "person-no-when", page: stem.to_string(), other: String::new(), text: "no when:".into() });
    }
    thought.place = one("where");
    if what == What::Group && thought.place.trim().is_empty() {
        graph.warnings.push(Warning { kind: "group-no-where", page: stem.to_string(), other: String::new(), text: "no where:".into() });
    }
    thought.file = one("file").trim().to_string();
    thought.stops = one("stops").trim().to_string();
    thought.settles = one("settles").trim().to_string();
    thought.what = what;
    thought.custom_kind = custom_kind;
    thought.extra_fields = extra_frontmatter_fields(&fields, what);
    thought.long = long;
    thought.list = list && long;
    thought.home = home;
    thought.own_subjects = own_subjects;
    thought.first_subject = first_subject;
    if has("merge") {
        thought.merge = parse_merge(&one("merge"));
        if thought.merge.is_none() {
            graph.problems.push(format!("{name}: merge '{}' isn't 'agent: ID' (or a page's id)", one("merge")));
        }
    }
    thought.stray_fine = one("stray").trim().eq_ignore_ascii_case("fine");
    if what == What::Work {
        thought.work = Some(Work { format: one("format"), by: one("by"), link: one("link"), piece: one("piece"), stage: one("stage"), sheet: one("sheet") });
    }
    if label_by_agent {
        graph.agent_labels.push((stem.to_string(), None));
    }

    let custom_link_words = schema.map(crate::schema::Schema::custom_link_words);
    for (key, kind, reverse) in [("children", LinkKind::Child, false), ("parents", LinkKind::Child, true), ("jumps", LinkKind::Jump, false)] {
        // Saved copies use exact keys too. Warn without turning a near match
        // into a real link or changing how the live library is loaded.
        if thought.path.is_none() {
            let mut ignored: Vec<_> = fields.keys().filter(|k| *k != key && k.eq_ignore_ascii_case(key)).collect();
            ignored.sort();
            for k in ignored {
                graph.problems.push(format!("{name}: ignored '{k}', expected '{key}'"));
            }
        }
        for entry in fields.get(key).into_iter().flatten() {
            match parse_link_with_custom(entry, custom_link_words.as_ref()) {
                Ok(words) => {
                    let other = words.id.clone();
                    // Only numbers that name one of this page's sources count as ticks.
                    let bad: Vec<String> = words.numbers.iter().filter(|n| **n == 0 || **n > source_count).map(|n| n.to_string()).collect();
                    if !bad.is_empty() {
                        graph.problems.push(format!("{name} {key} '{other}': source {} isn't in its sources list ({source_count})", bad.join(", ")));
                    }
                    let mut stance = words.stance;
                    let mut influence = words.influence;
                    if kind == LinkKind::Jump && stance != Stance::None {
                        graph.problems.push(format!("{name} jumps '{other}': '{}' goes on a child link only, so it isn't shown", stance.word()));
                        stance = Stance::None;
                    }
                    if kind == LinkKind::Jump && influence {
                        graph.problems.push(format!("{name} jumps '{other}': 'influence' goes on a parent or child link only, so it isn't shown"));
                        influence = false;
                    }
                    if words.by_agent {
                        graph.agent_labels.push((stem.to_string(), Some(other.clone())));
                    }
                    if let Some(why) = documented_refusal(&words) {
                        graph.problems.push(format!("{name} {key} '{other}': {why}"));
                    }
                    link_word_warnings(&mut graph.warnings, stem, &other, entry, &words, influence);
                    let custom_allows_when = schema.is_some_and(|s| s.allows_when_for(&words.custom_words));
                    let (tie, joins) = tie_checks(graph, &format!("{name} {key} '{other}'"), stem, kind, &words, custom_allows_when);
                    let sources = words.numbers.len() - bad.len();
                    let cites: Vec<usize> = words.numbers.iter().copied().filter(|n| *n != 0 && *n <= source_count).collect();
                    let (from, to) = if reverse { (other, stem.to_string()) } else { (stem.to_string(), other) };
                    let (funds, steers) = (words.funds && tie, words.steers && tie);
                    let (served, authored) = (words.served && joins, words.authored && joins);
                    let role = words.role.filter(|_| served);
                    // Reject `when` on custom links when schema sets `allow_when = false` (not a tie).
                    if words.when.is_some() && !tie && !served && !custom_allows_when && !words.custom_words.is_empty() {
                        if let Some(s) = schema {
                            for word in &words.custom_words {
                                if s.links.get(word).is_some_and(|spec| !spec.allow_when) {
                                    let msg = format!("'{from}' {word} '{to}': '{word}' does not allow 'when'");
                                    graph.problems.push(msg.clone());
                                    graph.schema_problems.push(msg);
                                }
                            }
                        }
                    }
                    // Keep `when` for ties and for schema custom links with `allow_when = true`.
                    if funds && words.contact.is_some() {
                        graph.funding_with_contact.insert(graph.links.len());
                    }
                    let contact = words.contact.filter(|_| kind == LinkKind::Jump);
                    let when = words.when.filter(|_| tie || served || contact.is_some() || custom_allows_when);
                    graph.links.push(Link { from, to, kind, label: words.label, sources, stance, influence, label_by_agent: words.by_agent, label_model: words.model, on: stem.to_string(), cites, known: words.known, via: words.via, push: words.push, funds, steers, when, served, authored, role, contact, crux: words.crux && kind == LinkKind::Child, custom_words: words.custom_words });
                }
                Err(error) => graph.problems.push(format!("{name} {key}: {error}")),
            }
        }
    }
    if long && list {
        push_list_entries(graph, stem, body);
    } else if long {
        push_note_links(graph, stem, body);
    }
    graph.thoughts.insert(stem.to_string(), thought);
}

/// Reserved core frontmatter keys handled directly by Delve's parser.
/// Shared with `crate::schema` so `schema.toml` cannot declare colliding fields.
pub(crate) const CORE_FRONTMATTER_KEYS: &[&str] = &[
    "title", "home", "kind", "label", "state", "question", "from", "status", "long", "list", "subjects", "sources",
    "model", "when", "dates", "where", "file", "stops", "settles", "merge", "stray", "was", "parents", "children", "jumps",
];

fn extra_frontmatter_fields(fields: &HashMap<String, Vec<String>>, what: What) -> BTreeMap<String, Vec<String>> {
    const WORK_KEYS: &[&str] = &["format", "by", "link", "piece", "stage", "sheet"];
    let mut extra = BTreeMap::new();
    for (k, v) in fields {
        let lower = k.to_ascii_lowercase();
        if CORE_FRONTMATTER_KEYS.contains(&lower.as_str()) {
            continue;
        }
        if what == What::Work && WORK_KEYS.contains(&lower.as_str()) {
            continue;
        }
        extra.insert(k.clone(), v.clone());
    }
    extra
}
