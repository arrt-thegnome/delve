//! Loading a folder into a `Graph`: a library's `pages/` or today's
//! research folder, its `schema.toml`, the change stamp that says whether
//! to read it again, a README index's topics, and a long note's or list's
//! links. Moved out of `graph.rs` (split 1b); re-exported from `graph`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::checks::finish;
use super::note_text::note_parts;
use super::read_page::{read_page, read_page_text};
use super::{note_links, note_title, slugify, Graph, Kind, Link, LinkKind, Thought, Warning, ROOT};

pub(super) fn newer(stamp: &mut Option<SystemTime>, path: &Path) {
    if let Ok(time) = fs::metadata(path).and_then(|m| m.modified()) {
        if stamp.is_none_or(|s| time > s) {
            *stamp = Some(time);
        }
    }
}

/// True for a library folder (it has `pages/`), false for today's research
/// folder.
pub fn is_library(dir: &Path) -> bool {
    dir.join("pages").is_dir()
}

/// The folder new pages go in: `pages/` in a library, `thoughts/` in today's
/// research folder.
pub fn pages_dir(dir: &Path) -> PathBuf {
    if is_library(dir) {
        dir.join("pages")
    } else {
        dir.join("thoughts")
    }
}

/// The newest change time in the folder, cheaply, to see whether anything
/// needs reading again. Counts files too, so a delete shows.
pub fn stamp(dir: &Path) -> (Option<SystemTime>, usize) {
    let mut stamp = None;
    let mut count = 0;
    // (`highlights/`: a PDF's highlights added from a terminal show in an
    // open reader.)
    for folder in [dir.to_path_buf(), dir.join("thoughts"), dir.join("pages"), dir.join(crate::highlights::FOLDER)] {
        newer(&mut stamp, &folder);
        if let Ok(entries) = fs::read_dir(&folder) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "md") {
                    count += 1;
                    newer(&mut stamp, &path);
                }
            }
        }
    }
    newer(&mut stamp, &dir.join("schema.toml"));
    (stamp, count)
}

/// The `.md` files in a folder, sorted, without its README.
fn md_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "md")).collect())
        .unwrap_or_default();
    files.retain(|p| !p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("readme")));
    files.sort();
    files
}

fn stem_of(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
}

/// What `delve show` and `delve web` say for an id the library hasn't.
pub fn no_thought(id: &str) -> String {
    format!("there is no thought '{id}'")
}

pub fn load(dir: &Path) -> Graph {
    let mut graph = Graph::default();
    let library = is_library(dir);
    let synth_root = |graph: &mut Graph, title: &str, readme: &Path| {
        let mut root = Thought::blank(ROOT, title, Kind::Root, Some(readme.to_path_buf()));
        if let Ok(text) = fs::read_to_string(readme) {
            root.body = note_parts(&text).0;
        }
        graph.thoughts.insert(ROOT.into(), root);
        graph.home = ROOT.into();
    };
    let readme = dir.join("README.md");
    if !dir.is_dir() {
        let title = if library { "Library" } else { "Research" };
        graph.thoughts.insert(ROOT.into(), Thought::blank(ROOT, title, Kind::Root, Some(readme)));
        graph.home = ROOT.into();
        graph.problems.push(format!("{} is not a folder", dir.display()));
        return graph;
    }
    newer(&mut graph.stamp, &readme);
    let schema_file = dir.join("schema.toml");
    let loaded_schema = if schema_file.is_file() {
        newer(&mut graph.stamp, &schema_file);
        let plugins = crate::plugin::discover(&crate::config::load()).plugins;
        match crate::schema::load_for_library(dir, &plugins) {
            Ok(schema) => schema,
            Err(err) => {
                let msg = format!("schema.toml: {err}");
                graph.problems.push(msg.clone());
                graph.schema_problems.push(msg);
                None
            }
        }
    } else {
        None
    };
    if library {
        let mut library_md: Option<PathBuf> = None;
        for path in md_files(&dir.join("pages")) {
            let stem = stem_of(&path);
            if stem == ROOT {
                library_md = Some(path);
                continue;
            }
            let name = format!("pages/{stem}.md");
            read_page(&mut graph, &stem, &name, &path, loaded_schema.as_ref());
        }
        if let Some(path) = library_md {
            let name = format!("pages/{ROOT}.md");
            let has_other_home = graph.thoughts.values().any(|t| t.home);
            let self_is_home = if has_other_home {
                true
            } else {
                let mut probe = Graph::default();
                read_page(&mut probe, ROOT, &name, &path, loaded_schema.as_ref());
                probe.thoughts.get(ROOT).is_some_and(|t| t.home)
            };
            if self_is_home {
                read_page(&mut graph, ROOT, &name, &path, loaded_schema.as_ref());
            } else {
                graph.problems.push(format!("{name} has the same id as the library's root, so it isn't shown; rename it"));
            }
        }
        let home_ids: Vec<String> = graph.thoughts.values().filter(|t| t.home).map(|t| t.id.clone()).collect();
        if !home_ids.is_empty() {
            let winner = if home_ids.iter().any(|id| id == "home") {
                "home".to_string()
            } else {
                home_ids[0].clone()
            };
            for other_id in home_ids {
                if other_id != winner {
                    graph.warnings.push(Warning {
                        kind: "multiple-homes",
                        page: other_id,
                        other: winner.clone(),
                        text: format!("home: true (Home is {winner})"),
                    });
                }
            }
            graph.home = winner;
        } else {
            synth_root(&mut graph, "Library", &readme);
        }
    } else {
        graph.thoughts.insert(ROOT.into(), Thought::blank(ROOT, "Research", Kind::Root, Some(readme.clone())));
        graph.home = ROOT.into();
        load_research(&mut graph, dir, &readme, loaded_schema.as_ref());
    }
    finish(&mut graph);
    crate::files::check(&mut graph, dir);
    if let Some(schema) = loaded_schema {
        let extra = crate::schema::validate(&schema, &graph);
        graph.schema_problems.extend(extra.iter().cloned());
        graph.problems.extend(extra);
        graph.schema = Some(schema);
    }
    graph
}

/// Builds an in-memory graph from `(id, markdown)` pairs without reading disk,
/// plugins, schema files or live library assets.
pub fn load_pages(pages: &[(String, String)]) -> Graph {
    let mut graph = Graph::default();
    for (id, text) in pages {
        read_page_text(&mut graph, id, &format!("after/{id}.md"), None, text, None);
    }
    finish(&mut graph);
    graph
}

/// Today's research folder: notes at the top, topics from the README index,
/// thought files in `thoughts/`.
fn load_research(graph: &mut Graph, dir: &Path, readme: &Path, schema: Option<&crate::schema::Schema>) {
    let mut note_text = Vec::new();
    for path in md_files(dir) {
        let stem = stem_of(&path);
        newer(&mut graph.stamp, &path);
        match fs::read_to_string(&path) {
            Ok(text) => {
                let (body, sources) = note_parts(&text);
                let mut note = Thought::blank(&stem, &note_title(&text, &stem), Kind::Note, Some(path.clone()));
                note.body = body;
                note.sources = sources;
                graph.thoughts.insert(stem.clone(), note);
                note_text.push((stem, text));
            }
            Err(error) => graph.problems.push(format!("{} can't be read: {error}", path.display())),
        }
    }
    for (stem, text) in &note_text {
        push_note_links(graph, stem, text);
    }

    if let Ok(text) = fs::read_to_string(readme) {
        if let Some(root) = graph.thoughts.get_mut(ROOT) {
            root.body = note_parts(&text).0;
        }
        for (heading, lines) in index_topics(&text) {
            let id = topic_id(&heading);
            let mut topic = Thought::blank(&id, &heading, Kind::Topic, Some(readme.to_path_buf()));
            graph.links.push(Link::plain(ROOT, &id, LinkKind::Child));
            for line in &lines {
                for slug in note_links(line) {
                    graph.links.push(Link::plain(&id, &slug, LinkKind::Child));
                }
                if line.trim_start().starts_with('-') {
                    topic.body.push_str(line);
                    topic.body.push('\n');
                }
            }
            graph.thoughts.insert(id, topic);
        }
    }

    for path in md_files(&dir.join("thoughts")) {
        let stem = stem_of(&path);
        let name = format!("thoughts/{stem}.md");
        if graph.thoughts.contains_key(&stem) {
            graph.problems.push(format!("{name} has the same name as a note or topic, so it isn't shown; rename it"));
            continue;
        }
        read_page(graph, &stem, &name, &path, schema);
    }
    // Here the root was called `research`; links to it are links to the root.
    for link in &mut graph.links {
        for end in [&mut link.from, &mut link.to] {
            if end == "research" {
                *end = ROOT.to_string();
            }
        }
    }
}

/// The id a README index heading's topic gets: `topic-` and its slug.
pub fn topic_id(heading: &str) -> String {
    format!("topic-{}", slugify(heading))
}

/// The `###` headings under a README's `## Index`, each with the lines under it.
pub fn index_topics(readme: &str) -> Vec<(String, Vec<String>)> {
    let mut topics: Vec<(String, Vec<String>)> = Vec::new();
    let mut in_index = false;
    let mut current = false;
    for line in readme.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            in_index = heading.trim().eq_ignore_ascii_case("index");
            current = false;
        } else if let Some(heading) = line.strip_prefix("### ").filter(|_| in_index) {
            topics.push((heading.trim().to_string(), Vec::new()));
            current = true;
        } else if current {
            if let Some((_, lines)) = topics.last_mut() {
                lines.push(line.to_string());
            }
        }
    }
    topics
}

/// A long note's Markdown links to other pages: jumps with no label. A link
/// to the README isn't one (`note_links` leaves it out): it cites the truth
/// rules ("Labels follow the [truth rules](README.md)"), it doesn't connect
/// the page to the library (19 notes jumped to Library for that alone).
pub(super) fn push_note_links(graph: &mut Graph, stem: &str, text: &str) {
    for other in note_links(text) {
        if other != stem {
            graph.links.push(Link::plain(stem, &other, LinkKind::Jump));
        }
    }
}

/// A list page's Markdown links (To read): entries, not connections. They
/// make no jumps; the pages they name get a mark instead (the user, Nov 26
/// 2026: a quarter of the library's jumps were To read lines).
pub(super) fn push_list_entries(graph: &mut Graph, stem: &str, text: &str) {
    for other in note_links(text) {
        if other != stem {
            graph.list_entries.push((stem.to_string(), other));
        }
    }
}
