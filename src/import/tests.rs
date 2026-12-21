//! `import` on the made-up vault in `fixtures/import-vault/`, one test per
//! line of brief 6a, through the library function. The first two also run
//! through `delve import` in `tests/import.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::graph::{Label, LinkKind};
use crate::testdir::TestDir;

fn vault() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/import-vault")
}

/// The fixture imported into a fresh DEST (no git), its report, the
/// library loaded.
fn imported(name: &str) -> (TestDir, PathBuf, ImportReport, Graph) {
    let root = TestDir::new(&format!("import-lib-{name}"));
    let dest = root.join("garden");
    let report = import(&vault(), &dest, false, false).unwrap();
    let graph = graph::load(&dest);
    (root, dest, report, graph)
}

fn titled<'a>(graph: &'a Graph, title: &str) -> &'a str {
    let ids: Vec<&str> = graph.thoughts.values().filter(|t| t.title == title).map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), 1, "pages titled {title:?}: {ids:?}");
    ids[0]
}

fn parents(graph: &Graph, id: &str) -> Vec<String> {
    graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.to == id).map(|l| l.from.clone()).collect()
}

fn jumps(graph: &Graph, id: &str) -> BTreeSet<String> {
    graph.links.iter().filter(|l| l.kind == LinkKind::Jump && (l.from == id || l.to == id)).map(|l| if l.from == id { l.to.clone() } else { l.from.clone() }).collect()
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(path.strip_prefix(dir).unwrap().to_path_buf(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

fn imported_pages(graph: &Graph) -> Vec<&Thought> {
    graph.thoughts.values().filter(|t| t.id != "home" && t.id != "getting-started").collect()
}

#[test]
fn makes_a_library_whose_only_problems_are_the_missing_links() {
    let (_root, dest, report, graph) = imported("library");
    assert!(dest.join("pages/home.md").is_file() && dest.join("pages/getting-started.md").is_file() && dest.join("README.md").is_file());
    assert!(!graph.has_synthetic_root());
    assert_eq!(fs::read_to_string(dest.join("FORMAT.md")).unwrap(), graph::FORMAT);
    // The embedded sketch.png is copied into files/, so only the missing link is a problem.
    assert_eq!(graph.problems, ["pages/welcome.md: [[Missing Page]] names no thought"]);
    assert!(graph.warnings.is_empty(), "{:?}", graph.warnings);
    assert_eq!((report.pages, report.notes, report.folders, report.folder_notes), (14, 12, 3, 1));
    assert!(!report.git_initialized);
}

#[test]
fn leaves_the_source_byte_for_byte() {
    let before = snapshot(&vault());
    let _done = imported("source");
    assert_eq!(snapshot(&vault()), before);
}

#[test]
fn refuses_a_library_and_writes_nothing() {
    for name in ["pages", "README.md", "FORMAT.md"] {
        let root = TestDir::new("import-lib-refuse");
        fs::create_dir_all(root.join(name)).unwrap();
        for dry_run in [false, true] {
            let err = import(&vault(), &root, dry_run, false).unwrap_err();
            assert!(err.contains("refusing to overwrite"), "{name}: {err}");
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "{name}");
    }
    // Nor inside the notes, where it would write to SRC.
    let err = import(&vault(), &vault().join("lib"), true, false).unwrap_err();
    assert!(err.contains("inside"), "{err}");
}

#[test]
fn each_note_is_a_page_titled_by_frontmatter_or_file_name() {
    let (_root, dest, _report, graph) = imported("titles");
    assert_eq!(imported_pages(&graph).len(), 14);
    assert_eq!(graph.get("garden-plan").unwrap().title, "Garden Plan", "title: wins");
    assert_eq!(graph.get("seed-list").unwrap().title, "Seed List", "the file name");
    assert_eq!(fs::read_to_string(dest.join("pages/seed-list.md")).unwrap(), "---\ntitle: Seed List\nparents:\n  - reading\n---\nBeans, peas, squash. Planted as [[garden-plan]] says.\n");
}

#[test]
fn same_titles_get_their_own_ids() {
    let (_root, _dest, _report, graph) = imported("same-title");
    assert_eq!((graph.get("ideas").unwrap().title.as_str(), graph.get("ideas-2").unwrap().title.as_str()), ("Ideas", "Ideas"));
    assert_eq!(parents(&graph, "ideas"), ["projects"]);
    assert_eq!(parents(&graph, "ideas-2"), ["reading"]);
}

#[test]
fn folders_are_pages_under_their_parent_folder() {
    let (_root, _dest, _report, graph) = imported("folders");
    for top in ["projects", "reading", "welcome", "inbox"] {
        assert_eq!(parents(&graph, top), ["home"], "{top}");
    }
    assert_eq!(parents(&graph, "workshop"), ["projects"]);
    assert_eq!(parents(&graph, "bench-build"), ["workshop"]);
    assert_eq!(graph.get("workshop").unwrap().body, "", "a folder without a note has no text");
}

#[test]
fn a_folder_note_is_the_folders_one_page() {
    let (_root, _dest, _report, graph) = imported("folder-note");
    assert_eq!(titled(&graph, "Projects"), "projects");
    assert!(graph.get("projects").unwrap().body.contains("All the projects under way."));
    assert!(!graph.thoughts.contains_key("projects-2"));
}

#[test]
fn links_become_jumps_named_as_delve_reads_them() {
    let (_root, _dest, report, graph) = imported("links");
    assert_eq!(jumps(&graph, "welcome"), ["garden-plan", "soil-notes", "ideas", "ideas-2"].map(String::from).into_iter().collect());
    let body = &graph.get("welcome").unwrap().body;
    assert!(body.contains("Start with [[Garden Plan]], read [[Soil Notes]] and its [[Soil Notes]] part."), "{body}");
    assert!(body.contains("[[Ideas]] and [[ideas-2]]"), "the second Ideas by its id: {body}");
    // A link to the page's own folder is already a parent link: no jump.
    assert!(jumps(&graph, "projects").is_empty());
    // One jump per pair, whichever side links first.
    assert!(!jumps(&graph, "ideas").is_empty() && graph.links.iter().filter(|l| l.kind == LinkKind::Jump).count() == 10);
    assert_eq!((report.links_made, report.shown_dropped, report.headings_dropped), (10, 3, 1));
    assert!(graph.get("seed-list").unwrap().body.contains("[[garden-plan]]"), "a file-name link reads as the id");
}

#[test]
fn a_missing_link_stays_and_is_reported() {
    let (_root, _dest, report, graph) = imported("missing");
    assert!(graph.get("welcome").unwrap().body.contains("[[Missing Page]]"));
    assert_eq!(report.links_missing, ["Missing Page"]);
    assert!(report.lines().iter().any(|l| l == "  1 link names no note, left as written: Missing Page"));
}

#[test]
fn tags_become_subjects() {
    let (_root, dest, _report, graph) = imported("tags");
    // Written in the note's order; Delve sorts them as it loads.
    assert_eq!(graph.get("welcome").unwrap().own_subjects, ["home", "start"]);
    assert_eq!(graph.get("garden-plan").unwrap().own_subjects, ["garden", "planning"]);
    assert_eq!(graph.get("soil-notes").unwrap().own_subjects, ["soil", "soil-science"]);
    assert_eq!(graph.get("bench-build").unwrap().own_subjects, ["outdoors", "woodwork"]);
    assert!(fs::read_to_string(dest.join("pages/welcome.md")).unwrap().contains("\nsubjects: [start, home]\n"));
    assert!(graph.get("welcome").unwrap().body.contains("#draft stays as text."));
}

#[test]
fn other_keys_are_counted_by_name() {
    let (_root, _dest, report, _graph) = imported("keys");
    assert_eq!(report.keys_dropped, [("aliases".to_string(), 2), ("created".to_string(), 3), ("cssclass".to_string(), 1)].into_iter().collect());
}

#[test]
fn an_embedded_attachment_is_copied_and_other_files_and_hidden_folders_are_counted() {
    let (_root, dest, report, graph) = imported("not-copied");
    // sketch.png is embedded, so it's copied and the embed kept; budget.csv
    // no note uses, so it's left out.
    assert_eq!((report.embeds, report.not_markdown, report.hidden_folders), (0, 1, 2));
    let body = &graph.get("welcome").unwrap().body;
    assert!(body.contains("\n![[sketch.png]]\n"), "the embed stays an embed: {body}");
    assert_eq!(fs::read(dest.join("files/sketch.png")).unwrap(), fs::read(vault().join("Attachments/sketch.png")).unwrap());
    assert!(!dest.join("files/budget.csv").exists());
    assert!(!dest.join("Attachments").exists() && !dest.join(".obsidian").exists());
    let lines = report.lines();
    assert!(lines.contains(&"  1 file copied into files/".to_string()), "{lines:?}");
    assert!(lines.contains(&"  1 file no note uses was left out".to_string()), "{lines:?}");
    assert!(lines.contains(&"  not copied: 2 hidden folders".to_string()), "{lines:?}");
}

#[test]
fn import_keeps_a_vaults_attachments_in_one_flat_folder() {
    let (_root, src, dest) = small_vault(
        "attachments",
        &[
            ("Welcome.md", "![[pic.png]]\n\nGone: ![[Missing.png]].\n\nSized: ![[pic.png|300]], part: ![[C/doc.pdf#page=3]].\n"),
            ("pic.png", "pic"),
            ("A/one.md", "First: ![[a.png]]\n"),
            ("A/a.png", "first a"),
            ("B/two.md", "Second: ![[a.png]] here.\n"),
            ("B/a.png", "second a"),
            ("C/doc.pdf", "doc"),
            ("notes.pdf", "no note embeds this"),
        ],
    );
    let dry = import(&src, &dest, true, false).unwrap();
    assert!(!dest.exists(), "a dry run copies nothing");
    let report = import(&src, &dest, false, false).unwrap();
    assert_eq!(dry.lines()[1..], report.lines()[1..], "a dry run counts the same");
    let graph = graph::load(&dest);
    let file = |name: &str| fs::read_to_string(dest.join("files").join(name)).ok();
    assert_eq!(file("pic.png").as_deref(), Some("pic"));
    assert_eq!(file("a.png").as_deref(), Some("first a"));
    assert_eq!(file("a-2.png").as_deref(), Some("second a"), "the second a.png gets -2");
    assert_eq!(file("doc.pdf").as_deref(), Some("doc"));
    assert_eq!(file("notes.pdf"), None, "no note embeds it");
    let welcome = &graph.get("welcome").unwrap().body;
    assert!(welcome.starts_with("![[pic.png]]\n"), "{welcome}");
    assert!(welcome.contains("Gone: `![[Missing.png]]`."), "an embed naming nothing stays inline code: {welcome}");
    assert!(welcome.contains("Sized: ![[pic.png]], part: ![[doc.pdf]]."), "sized and part embeds are written plain: {welcome}");
    assert_eq!(graph.get("one").unwrap().body, "First: ![[a.png]]");
    assert_eq!(graph.get("two").unwrap().body, "Second: ![[a-2.png]] here.", "the second note's embed is renamed");
    let lines = report.lines();
    assert!(lines.contains(&"  4 files copied into files/".to_string()), "{lines:?}");
    assert!(lines.contains(&"  1 file no note uses was left out".to_string()), "{lines:?}");
    assert!(lines.contains(&"  2 sized or part embeds written plain".to_string()), "{lines:?}");
    assert!(lines.contains(&"  not copied: 1 embed naming nothing (kept as inline code)".to_string()), "{lines:?}");
    // The new library's scan finds every file it names.
    assert!(!graph.warnings.iter().any(|w| w.kind == "file-missing" || w.kind == "file-unlinked"), "{:?}", graph.warnings);
}

#[test]
fn an_import_with_git_ignores_files() {
    let root = TestDir::new("import-lib-git");
    let dest = root.join("garden");
    let report = import(&vault(), &dest, false, true).unwrap();
    assert!(report.git_initialized, "git is on");
    let ignore = fs::read_to_string(dest.join(".gitignore")).unwrap_or_default();
    assert!(crate::files::ignores_files(&ignore), "files/ stays out of git: {ignore:?}");
    assert!(dest.join("files/sketch.png").is_file());
}

#[test]
fn pages_carry_no_label_or_mark() {
    let (_root, _dest, _report, graph) = imported("marks");
    for page in imported_pages(&graph) {
        assert!(!page.proposed && !page.label_by_agent && page.label == Label::None && page.model.is_none(), "{}", page.id);
    }
}

#[test]
fn a_file_that_isnt_utf8_is_named() {
    let (_root, _dest, report, _graph) = imported("utf8");
    assert_eq!(report.skipped, [("not UTF-8".to_string(), vec!["Reading/old-letter.md".to_string()])].into_iter().collect());
    assert_eq!(report.pages, 14);
}

#[test]
fn dry_run_reports_the_same_and_writes_nothing() {
    let root = TestDir::new("import-lib-dry");
    let dest = root.join("garden");
    let dry = import(&vault(), &dest, true, false).unwrap();
    assert!(!dest.exists());
    let real = import(&vault(), &dest, false, false).unwrap();
    assert_eq!(ImportReport { dry_run: false, ..dry.clone() }, real);
    assert_eq!(dry.lines()[1..], real.lines()[1..]);
    assert!(dry.lines()[0].starts_with("Would import "));
}

/// A made-up vault of `(path, text)` notes under a fresh folder, and where
/// to import it.
fn small_vault(name: &str, notes: &[(&str, &str)]) -> (TestDir, PathBuf, PathBuf) {
    let root = TestDir::new(&format!("import-small-{name}"));
    let src = root.join("vault");
    for (path, text) in notes {
        let file = src.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let dest = root.join("lib");
    (root, src, dest)
}

#[test]
fn logseq_title_and_tags_lines_are_read_and_its_folder_skipped() {
    let (_root, src, dest) = small_vault(
        "logseq",
        &[
            ("pages/my page.md", "title:: Better Title\ntags:: alpha, [[Beta Gamma]]\nicon:: leaf\n\n- first block\n- second:: not a page property\n"),
            ("pages/plain.md", "- no properties here\n"),
            ("logseq/bak/pages/my page/2026-01-01.md", "title:: Better Title\n"),
            ("logseq/config.edn", "{}"),
        ],
    );
    let report = import(&src, &dest, false, false).unwrap();
    let graph = graph::load(&dest);
    let id = titled(&graph, "Better Title");
    assert_eq!(graph.get(id).unwrap().own_subjects, ["alpha", "beta-gamma"]);
    assert_eq!(graph.get(id).unwrap().body, "- first block\n- second:: not a page property", "the property lines leave the text");
    assert_eq!(titled(&graph, "plain"), "plain");
    assert_eq!(report.notes, 2, "no backup became a page");
    assert_eq!(report.keys_dropped, [("icon".to_string(), 1)].into_iter().collect());
    assert_eq!(report.skipped, [("Logseq's own folder".to_string(), vec!["logseq/".to_string()])].into_iter().collect());
}

#[test]
fn a_link_to_a_heading_on_the_same_page_is_listed() {
    let (_root, src, dest) = small_vault("self-heading", &[("Note.md", "See [[#Intro]].\n\n# Intro\n")]);
    let report = import(&src, &dest, false, false).unwrap();
    assert_eq!(report.links_missing, ["#Intro"], "scan names it, so the report does");
    assert!(graph::load(&dest).problems.iter().any(|p| p.contains("[[#Intro]]")));
}

#[test]
fn a_link_in_a_table_keeps_its_note() {
    let (_root, src, dest) = small_vault("table", &[("Note.md", "| what | where |\n| --- | --- |\n| soil | [[Other\\|the other page]] |\n"), ("Other.md", "Other text.\n")]);
    let report = import(&src, &dest, false, false).unwrap();
    assert!(report.links_missing.is_empty(), "{:?}", report.links_missing);
    let graph = graph::load(&dest);
    assert_eq!(jumps(&graph, "note"), ["other".to_string()].into_iter().collect());
    assert!(graph.get("note").unwrap().body.contains("| soil | [[Other]] |"));
    assert_eq!(report.shown_dropped, 1);
}

#[test]
fn a_dest_reaching_into_the_notes_through_dot_dot_is_refused() {
    let (root, src, _dest) = small_vault("dot-dot", &[("Note.md", "Text.\n")]);
    let before = snapshot(&src);
    for dry_run in [true, false] {
        let err = import(&src, &root.join("other/missing/../../vault/lib"), dry_run, false).unwrap_err();
        assert!(err.contains("inside"), "{err}");
    }
    assert_eq!(snapshot(&src), before);
    assert!(!root.join("other").exists());
}

#[cfg(unix)]
#[test]
fn a_dest_through_a_symlink_is_judged_where_it_really_lands() {
    use std::os::unix::fs::symlink;
    // Into SRC: `link` points inside the notes, then a folder still to make, then `..`.
    let (root, src, _dest) = small_vault("symlink-dest", &[("sub/deeper/Note.md", "Text.\n")]);
    fs::create_dir_all(root.join("b")).unwrap();
    symlink(src.join("sub/deeper"), root.join("b/link")).unwrap();
    let before = snapshot(&src);
    for dry_run in [true, false] {
        let err = import(&src, &root.join("b/link/missing/../../lib"), dry_run, false).unwrap_err();
        assert!(err.contains("inside"), "{err}");
    }
    assert_eq!(snapshot(&src), before);
    assert!(!src.join("sub/deeper/missing").exists() && !src.join("sub/lib").exists());
    // Out of SRC: `link` in the notes points elsewhere, so `link/../out` is outside them.
    fs::create_dir_all(root.join("elsewhere/sub")).unwrap();
    symlink(root.join("elsewhere/sub"), src.join("link")).unwrap();
    let report = import(&src, &src.join("link/../out"), false, false).unwrap();
    assert_eq!(report.notes, 1);
    assert!(root.join("elsewhere/out/pages").is_dir() && !src.join("out").exists());
}

#[test]
fn key_lines_are_text_outside_a_logseq_graph() {
    let (_root, src, dest) = small_vault("not-logseq", &[("Note.md", "Status:: draft\ntags:: a b\n\nText.\n")]);
    let report = import(&src, &dest, false, false).unwrap();
    let graph = graph::load(&dest);
    assert_eq!(graph.get("note").unwrap().body, "Status:: draft\ntags:: a b\n\nText.");
    assert!(graph.get("note").unwrap().own_subjects.is_empty());
    assert!(report.keys_dropped.is_empty(), "{:?}", report.keys_dropped);
}

#[cfg(unix)]
#[test]
fn a_symlink_is_skipped_by_that_name() {
    let (_root, src, dest) = small_vault("symlink", &[("Note.md", "Text.\n")]);
    std::os::unix::fs::symlink(src.join("Note.md"), src.join("Again.md")).unwrap();
    let report = import(&src, &dest, true, false).unwrap();
    assert_eq!(report.skipped, [("a symlink".to_string(), vec!["Again.md".to_string()])].into_iter().collect());
    assert!(report.lines().contains(&"  skipped, a symlink: Again.md".to_string()));
}

#[test]
fn default_dest_sits_beside_the_notes() {
    let root = TestDir::new("import-lib-default");
    fs::create_dir_all(root.join("My Notes")).unwrap();
    assert_eq!(default_dest(&root.join("My Notes")).unwrap(), root.join("My Notes-delve"));
}
