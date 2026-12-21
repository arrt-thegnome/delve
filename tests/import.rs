//! `delve import SRC [DEST]` makes a new library from a folder of Markdown
//! notes. Run on the real `delve` against the made-up vault in
//! `fixtures/import-vault/`, one test per case. The library function's own
//! tests are in
//! `src/import/tests.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::graph::{self, Graph, LinkKind};
use delve::testdir::TestDir;

mod common;

fn vault() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/import-vault")
}

/// `delve ARGS`, kept off the user's own setup.
fn delve(args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// The fixture imported into a fresh DEST (no git): the folder, the
/// command's output and the library loaded.
fn imported(name: &str) -> (TestDir, PathBuf, Output, Graph) {
    let root = TestDir::new(&format!("import-{name}"));
    let dest = root.join("garden");
    let o = delve(&["import", vault().to_str().unwrap(), dest.to_str().unwrap(), "--no-git"]);
    assert!(o.status.success(), "import failed:\n{}{}", out(&o), err(&o));
    let graph = graph::load(&dest);
    (root, dest, o, graph)
}

/// The one page with this title.
fn titled<'a>(graph: &'a Graph, title: &str) -> &'a str {
    let ids: Vec<&str> = graph.thoughts.values().filter(|t| t.title == title).map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), 1, "pages titled {title:?}: {ids:?}");
    ids[0]
}

fn parents(graph: &Graph, id: &str) -> Vec<String> {
    graph.links.iter().filter(|l| l.kind == LinkKind::Child && l.to == id).map(|l| l.from.clone()).collect()
}

/// The pages `id` has a jump with, either way.
fn jumps(graph: &Graph, id: &str) -> BTreeSet<String> {
    graph
        .links
        .iter()
        .filter(|l| l.kind == LinkKind::Jump && (l.from == id || l.to == id))
        .map(|l| if l.from == id { l.to.clone() } else { l.from.clone() })
        .collect()
}

/// Every file under `dir`, hidden ones too, with its bytes.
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

/// The pages the import made: every page but Home and init's starter.
fn imported_pages(graph: &Graph) -> Vec<&graph::Thought> {
    graph.thoughts.values().filter(|t| t.id != "home" && t.id != "getting-started").collect()
}

#[test]
fn import_makes_a_library_that_scans_clean() {
    let (_root, dest, o, _) = imported("library");
    assert!(dest.join("pages").is_dir());
    assert!(dest.join("pages/home.md").is_file());
    assert!(dest.join("README.md").is_file());
    assert_eq!(fs::read_to_string(dest.join("FORMAT.md")).unwrap(), graph::FORMAT);
    assert!(out(&o).trim_end().ends_with(&format!("Next: run `delve --dir {}`", dest.display())), "{}", out(&o));

    let scan = delve(&["scan", "--json", "--dir", dest.to_str().unwrap()]);
    let report: serde_json::Value = serde_json::from_slice(&scan.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", out(&scan), err(&scan)));
    // The brief says 0 problems, but scan counts a `[[Name]]` that names no
    // page as a problem, and the brief also keeps `[[Missing Page]]` as
    // written: that one, which the import reports, is all. The embedded
    // sketch.png is copied into files/, so its embed names a file there.
    let problems: Vec<&str> = report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    assert_eq!(problems, ["pages/welcome.md: [[Missing Page]] names no thought"], "scan problems");
    assert_eq!(report["warnings"].as_array().unwrap().len(), 0, "scan warnings: {}", report["warnings"]);
}

#[test]
fn import_leaves_the_source_byte_for_byte() {
    let before = snapshot(&vault());
    assert!(before.keys().any(|p| p.starts_with(".obsidian")), "the fixture has .obsidian/");
    let (_root, _dest, _o, _) = imported("source");
    assert_eq!(snapshot(&vault()), before, "the vault changed");
}

#[test]
fn import_refuses_a_folder_that_holds_a_library() {
    for (name, made) in [("pages", true), ("README.md", false), ("FORMAT.md", false)] {
        let root = TestDir::new("import-refuse");
        let dest = root.join("garden");
        fs::create_dir_all(&dest).unwrap();
        if made {
            fs::create_dir(dest.join(name)).unwrap();
        } else {
            fs::write(dest.join(name), "# Mine\n").unwrap();
        }
        let before = snapshot(&dest);
        let o = delve(&["import", vault().to_str().unwrap(), dest.to_str().unwrap(), "--no-git"]);
        assert!(!o.status.success(), "{name}: import should refuse");
        assert!(err(&o).contains("already has a library (pages/, README.md, or FORMAT.md exists); refusing to overwrite"), "{name}: {}", err(&o));
        assert_eq!(snapshot(&dest), before, "{name}: something was written");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1, "{name}: only what was there");
    }
}

#[test]
fn each_note_is_one_page_titled_by_frontmatter_or_file_name() {
    let (_root, _dest, _o, graph) = imported("titles");
    let titles: BTreeSet<&str> = imported_pages(&graph).iter().map(|t| t.title.as_str()).collect();
    let want: BTreeSet<&str> =
        ["Welcome", "Inbox", "Projects", "Garden Plan", "Ideas", "Workshop", "Bench Build", "Tool List", "Reading", "Soil Notes", "Seed List", "Book List", "Compost"].into_iter().collect();
    assert_eq!(titles, want);
    // 12 notes and 2 folders without a note: 14 pages (two are "Ideas").
    assert_eq!(imported_pages(&graph).len(), 14);
    // `garden-plan.md` says `title: Garden Plan`.
    assert!(graph.get(titled(&graph, "Garden Plan")).unwrap().body.contains("south fence"));
}

#[test]
fn two_notes_with_one_title_get_two_pages() {
    let (_root, _dest, _o, graph) = imported("same-title");
    let ideas: Vec<&graph::Thought> = graph.thoughts.values().filter(|t| t.title == "Ideas").collect();
    assert_eq!(ideas.len(), 2);
    assert_ne!(ideas[0].id, ideas[1].id);
    let projects = titled(&graph, "Projects");
    let reading = titled(&graph, "Reading");
    let under: BTreeSet<Vec<String>> = ideas.iter().map(|t| parents(&graph, &t.id)).collect();
    assert_eq!(under, [vec![projects.to_string()], vec![reading.to_string()]].into_iter().collect());
    assert!(ideas.iter().any(|t| t.body.contains("rain barrel")) && ideas.iter().any(|t| t.body.contains("companion planting")));
}

#[test]
fn folders_become_pages_under_their_parent_folder() {
    let (_root, _dest, _o, graph) = imported("folders");
    for top in ["Projects", "Reading", "Welcome", "Inbox"] {
        assert_eq!(parents(&graph, titled(&graph, top)), ["home"], "{top}");
    }
    let workshop = titled(&graph, "Workshop");
    assert_eq!(parents(&graph, workshop), [titled(&graph, "Projects").to_string()]);
    assert_eq!(parents(&graph, titled(&graph, "Tool List")), [workshop.to_string()]);
    assert_eq!(parents(&graph, titled(&graph, "Soil Notes")), [titled(&graph, "Reading").to_string()]);
    // A folder with no notes in it (Attachments/) makes no page.
    assert!(graph.thoughts.values().all(|t| t.title != "Attachments"));
}

#[test]
fn a_folder_note_is_its_folders_page() {
    let (_root, _dest, _o, graph) = imported("folder-note");
    let projects = titled(&graph, "Projects");
    assert!(graph.get(projects).unwrap().body.contains("All the projects under way."));
    assert_eq!(parents(&graph, titled(&graph, "Garden Plan")), [projects.to_string()]);
}

#[test]
fn links_to_notes_become_jumps_and_read_as_plain_names() {
    let (_root, _dest, o, graph) = imported("links");
    let welcome = titled(&graph, "Welcome");
    let ideas: BTreeSet<String> = graph.thoughts.values().filter(|t| t.title == "Ideas").map(|t| t.id.clone()).collect();
    let mut want: BTreeSet<String> = [titled(&graph, "Garden Plan"), titled(&graph, "Soil Notes")].into_iter().map(String::from).collect();
    want.extend(ideas.iter().cloned());
    assert_eq!(jumps(&graph, welcome), want, "[[Note]], [[Note|shown]], [[Note#Heading]] and [[Folder/Note]]");
    let body = &graph.get(welcome).unwrap().body;
    assert!(body.contains("read [[Soil Notes]] and its [[Soil Notes]] part"), "{body}");
    assert!(!body.contains("|the soil page") && !body.contains("#Testing") && !body.contains("|reading ideas"), "{body}");
    // Each link names its page the way Delve reads it: both "Ideas" pages.
    let named: BTreeSet<String> = delve::wiki::targets(&graph, body).into_iter().collect();
    assert!(ideas.is_subset(&named), "{named:?}");

    let tool_list = titled(&graph, "Tool List");
    assert_eq!(jumps(&graph, tool_list), [titled(&graph, "Bench Build").to_string()].into_iter().collect());
    assert!(graph.get(tool_list).unwrap().body.contains("All for [[Bench Build]]."));
    let report = out(&o);
    assert!(report.contains("3 shown texts") && report.contains("1 heading"), "{report}");
}

#[test]
fn a_missing_link_stays_as_written_and_is_reported() {
    let (_root, _dest, o, graph) = imported("missing");
    let welcome = graph.get(titled(&graph, "Welcome")).unwrap();
    assert!(welcome.body.contains("Still to write: [[Missing Page]]."));
    assert!(graph.thoughts.values().all(|t| t.title != "Missing Page"));
    assert_eq!(jumps(&graph, &welcome.id).len(), 4, "no jump for the missing one");
    let report = out(&o);
    assert!(report.lines().any(|l| l.contains("names no note") && l.contains("Missing Page")), "{report}");
}

#[test]
fn tags_become_subjects() {
    let (_root, _dest, _o, graph) = imported("tags");
    let own = |title: &str| graph.get(titled(&graph, title)).unwrap().own_subjects.clone();
    // Delve sorts a page's subjects as it loads them.
    assert_eq!(own("Welcome"), ["home", "start"], "a list");
    assert_eq!(own("Garden Plan"), ["garden", "planning"], "a string with spaces");
    assert_eq!(own("Soil Notes"), ["soil", "soil-science"], "a string with commas");
    assert_eq!(own("Bench Build"), ["outdoors", "woodwork"], "a list of lines, # dropped");
    assert!(graph.get(titled(&graph, "Welcome")).unwrap().body.contains("#draft stays as text."));
}

#[test]
fn other_frontmatter_is_left_out_and_counted() {
    let (_root, dest, o, _) = imported("frontmatter");
    for entry in fs::read_dir(dest.join("pages")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        for key in ["aliases:", "created:", "cssclass:", "tags:"] {
            assert!(!text.lines().any(|l| l.starts_with(key)), "{key} in:\n{text}");
        }
    }
    let report = out(&o);
    for counted in ["aliases (2)", "created (3)", "cssclass (1)"] {
        assert!(report.contains(counted), "{counted}: {report}");
    }
}

#[test]
fn embeds_other_files_and_hidden_folders_are_not_copied() {
    let (_root, dest, o, graph) = imported("not-copied");
    let copied: Vec<String> = snapshot(&dest).keys().map(|p| p.display().to_string()).collect();
    // The embedded sketch.png is the one file copied, into files/.
    assert!(copied.iter().all(|p| p == "README.md" || p == "FORMAT.md" || p == ".gitignore" || p == "files/sketch.png" || (p.starts_with("pages/") && p.ends_with(".md"))), "{copied:?}");
    assert!(copied.contains(&"files/sketch.png".to_string()), "{copied:?}");
    assert!(graph.thoughts.values().all(|t| t.title != "Old Draft"), ".trash is skipped");
    let report = out(&o);
    assert!(report.contains("1 file copied") && report.contains("1 file no note uses was left out"), "{report}");
}

#[test]
fn imported_pages_carry_no_label_or_agent_mark() {
    let (_root, dest, _o, graph) = imported("marks");
    for page in imported_pages(&graph) {
        assert!(!page.proposed && !page.label_by_agent && page.label == graph::Label::None, "{}", page.id);
        let text = fs::read_to_string(dest.join(format!("pages/{}.md", page.id))).unwrap();
        assert!(!text.lines().any(|l| l.starts_with("from:") || l.starts_with("label:") || l.contains("agent")), "{text}");
    }
}

#[test]
fn a_file_that_isnt_utf8_is_skipped_and_named() {
    let (_root, _dest, o, graph) = imported("utf8");
    let report = out(&o);
    assert!(report.lines().any(|l| l.contains("not UTF-8") && l.contains("Reading/old-letter.md")), "{report}");
    assert!(graph.thoughts.values().all(|t| t.title != "old-letter"));
    assert_eq!(imported_pages(&graph).len(), 14, "the rest still import");
}

#[test]
fn dry_run_prints_the_report_and_writes_nothing() {
    let root = TestDir::new("import-dry");
    let dest = root.join("garden");
    let dry = delve(&["import", vault().to_str().unwrap(), dest.to_str().unwrap(), "--no-git", "--dry-run"]);
    assert!(dry.status.success(), "{}{}", out(&dry), err(&dry));
    assert!(!dest.exists(), "--dry-run wrote {}", dest.display());
    let (_root, _real_dest, real, _) = imported("dry-real");
    // The same report between the first line (where to) and the last.
    let middle = |o: &Output| {
        let text = out(o);
        let lines: Vec<String> = text.lines().map(String::from).collect();
        lines[1..lines.len() - 1].to_vec()
    };
    assert!(middle(&real).len() >= 6, "{}", out(&real));
    assert_eq!(middle(&dry), middle(&real));
}

#[test]
fn dest_defaults_to_the_folder_name_with_delve_beside_it() {
    let root = TestDir::new("import-default");
    let notes = root.join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(notes.join("First.md"), "A first note.\n").unwrap();
    let o = delve(&["import", notes.to_str().unwrap(), "--no-git"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let dest = root.join("notes-delve");
    assert!(dest.join("pages").is_dir() && dest.join("README.md").is_file());
    assert!(out(&o).trim_end().ends_with(&format!("Next: run `delve --dir {}`", dest.display())));
    assert!(out(&delve(&["--help"])).contains("delve import SRC [DEST]"), "delve --help names it");
}
