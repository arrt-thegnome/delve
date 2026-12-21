//! Growth read from real page files, loaded as Delve loads them.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use super::*;
use crate::graph::{load, Graph};
use crate::testdir::TestDir;
use crate::write;

const BARE: Growth = Growth { seedling: true, roots: false, leaves: false };
const ROOTS: Growth = Growth { seedling: true, roots: true, leaves: false };
const LEAVES: Growth = Growth { seedling: true, roots: false, leaves: true };
const BOTH: Growth = Growth { seedling: true, roots: true, leaves: true };

/// A library of `pages` (id, its lines after the title, its text).
fn library(name: &str, pages: &[(&str, &str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("growth-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, front, body) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: The page {id}\n{front}---\n{body}")).unwrap();
    }
    dir
}

fn of(graph: &Graph, id: &str) -> Growth {
    Growth::of(graph.get(id).unwrap_or_else(|| panic!("no page {id}")))
}

/// What one page with these lines and text has grown.
fn one(name: &str, front: &str, body: &str) -> Growth {
    let dir = library(name, &[("page", front, body)]);
    of(&load(&dir), "page")
}

#[test]
fn a_page_with_a_title_only_is_a_seedling() {
    assert_eq!(one("title", "", ""), BARE);
}

#[test]
fn a_source_gives_roots_unless_it_is_wanted_or_refused() {
    for tag in [" (read: full)", " (read: excerpts)", " (read: abstract)", " (read: summary)", ""] {
        assert_eq!(one("read", &format!("sources:\n  - A book{tag}\n"), ""), ROOTS, "{tag:?}");
    }
    for tag in ["wanted", "refused"] {
        assert_eq!(one("unread", &format!("sources:\n  - A book (read: {tag})\n"), ""), BARE, "{tag} alone");
    }
    assert_eq!(one("empty", "sources:\n  -\n  - \"\"\n", ""), BARE, "an empty line is no source");
    assert_eq!(one("beside", "sources:\n  - A book (read: wanted)\n  - A paper (read: abstract)\n", ""), ROOTS, "wanted beside a read one");
}

#[test]
fn the_readers_text_gives_leaves_and_blank_lines_do_not() {
    assert_eq!(one("text", "", "What I saw.\n"), LEAVES);
    assert_eq!(one("blank", "", "\n  \n\t\n"), BARE);
}

#[test]
fn an_agents_page_grows_leaves_once_accepted() {
    for mark in ["from: agent", "status: proposed"] {
        let dir = library("agent", &[("page", &format!("{mark}\nsources:\n  - A paper (read: full)\n"), "What it says.\n")]);
        let graph = load(&dir);
        assert_eq!(of(&graph, "page"), ROOTS, "{mark}: roots, no leaves");
        let kept = write::accept(&graph, "page").unwrap();
        assert_eq!(of(&load(&dir), "page"), BOTH, "{mark}: accepted");
        kept.undo().unwrap();
        assert_eq!(of(&load(&dir), "page"), ROOTS, "{mark}: waiting again");
    }
}

#[test]
fn more_sources_and_a_longer_text_grow_no_more() {
    let sources: String = (0..10).map(|n| format!("  - Book {n} (read: full)\n")).collect();
    let much = one("much", &format!("sources:\n{sources}"), &"A long line of text.\n\n".repeat(200));
    assert_eq!(much, one("little", "sources:\n  - A book\n", "A line.\n"));
    assert_eq!(much, BOTH);
}

#[test]
fn taking_the_only_source_out_takes_the_roots_and_undo_brings_them_back() {
    let dir = library("undo", &[("page", "", "")]);
    let added = write::add_source(&load(&dir), "page", "A book (read: full)").unwrap().1;
    assert_eq!(of(&load(&dir), "page"), ROOTS);
    added.undo().unwrap();
    assert_eq!(of(&load(&dir), "page"), BARE, "undoing the source");
    let _ = write::add_source(&load(&dir), "page", "A book (read: full)").unwrap();
    let path = dir.join("pages/page.md");
    let with = fs::read_to_string(&path).unwrap();
    let without = "---\ntitle: The page page\n---\n".to_string();
    let removed = write::write_file(&path, Some(with), without, "Removed a source".into()).unwrap();
    assert_eq!(of(&load(&dir), "page"), BARE, "no source, no roots");
    removed.undo().unwrap();
    assert_eq!(of(&load(&dir), "page"), ROOTS, "undo brings them back");
}

/// Every page's growth, by id.
fn all(graph: &Graph) -> BTreeMap<String, Growth> {
    graph.thoughts.iter().map(|(id, t)| (id.clone(), Growth::of(t))).collect()
}

/// Every file under `dir`: its size and when it was written.
fn files(dir: &std::path::Path) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = fs::metadata(&path).unwrap();
        if meta.is_dir() {
            out.extend(files(&path));
        }
        out.insert(path, (meta.len(), meta.modified().unwrap()));
    }
    out
}

#[test]
fn reading_again_changes_nothing_and_writes_nothing() {
    let dir = library("again", &[("bare", "", ""), ("read", "sources:\n  - A book\n", ""), ("mine", "sources:\n  - A book\n", "Text.\n"), ("other", "", "")]);
    let before = files(&dir);
    let first = all(&load(&dir));
    assert_eq!(all(&load(&dir)), first, "the same folder read twice");
    assert_eq!(files(&dir), before, "no file made, changed or touched");
    let graph = load(&dir);
    write::write_body(&graph, "other", "An unrelated edit.", None).unwrap_or_else(|_| panic!("the edit saves"));
    let mut after = all(&load(&dir));
    assert_eq!(after.insert("other".into(), BARE), Some(LEAVES));
    assert_eq!(after, first, "every other page as it was");
}
