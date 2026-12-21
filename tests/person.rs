//! The `person` page kind (step 7.5a; `FORMAT.md`). A person is a plain
//! thing everywhere except its word (PERSON), its icon and scan's
//! `person-no-when` warning; its `when:` is its life span. Run on the real
//! `delve` with a throwaway library, like `tests/group.rs`.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with these pages (id, frontmatter lines after the title).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("person-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Page {id}\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

fn delve_in(dir: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        if let Some(text) = stdin {
            input.write_all(text.as_bytes()).unwrap();
        }
    }
    child.wait_with_output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn page(dir: &Path, id: &str) -> String {
    fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

/// `delve scan --json`, and whether it passed.
fn scan(dir: &Path) -> (serde_json::Value, bool) {
    let o = delve_in(dir, &["scan", "--json"], None);
    (serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", out(&o), err(&o))), o.status.success())
}

fn problems(report: &serde_json::Value) -> Vec<String> {
    report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
}

fn warnings(report: &serde_json::Value, kind: &str) -> Vec<(String, String, String)> {
    let s = |w: &serde_json::Value, key: &str| w[key].as_str().unwrap_or("").to_string();
    report["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == kind).map(|w| (s(w, "page"), s(w, "other"), s(w, "text"))).collect()
}

/// What scan's JSON says a page is (`what`).
fn what_of(report: &serde_json::Value, id: &str) -> String {
    let t = report["thoughts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("no {id}: {report}"));
    t["what"].as_str().unwrap_or("").to_string()
}

/// Tests 1 and 3: `kind: person` loads with no unknown-kind problem,
/// reads back as `person` in `delve show` and the graph, and its card's
/// kind word is PERSON.
#[test]
fn a_person_page_loads_and_reads_back_as_person() {
    let dir = library("load", &[("p", "kind: person\nwhen: 1891–1995\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    assert!(!problems(&report).iter().any(|p| p.contains("kind")), "{:?}", problems(&report));
    assert_eq!(what_of(&report, "p"), "person");
    let o = delve_in(&dir, &["show", "p"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("kind: person"), "{}", out(&o));
    let graph = delve::graph::load(&dir);
    assert_eq!(graph.get("p").unwrap().what.word(), "person");
    assert_eq!(delve::wording::kind_word(graph.get("p").unwrap()), "PERSON");
}

/// Test 2: `delve page` makes a person page, `delve kind ID person` sets
/// one, and `delve kind`'s usage line lists `person`.
#[test]
fn delve_page_and_kind_write_a_person() {
    let dir = library("write", &[("t", "kind: claim\nlabel: DOCUMENTED\n"), ("c", "kind: claim\n")]);
    let o = delve_in(&dir, &["page"], Some("title: Edward Bernays\nchild-of: t\nkind: person\nwhen: 1891–1995\n---\nA publicist.\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "edward-bernays").contains("\nkind: person\n"), "{}", page(&dir, "edward-bernays"));
    let o = delve_in(&dir, &["kind", "c", "person"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "c").contains("\nkind: person\n"), "{}", page(&dir, "c"));
    let o = delve_in(&dir, &["kind", "c"], None);
    assert!(!o.status.success());
    assert!(
        err(&o).contains("kind needs an id and claim, question, hunch, position, work, group, person or none"),
        "usage: {}{}",
        out(&o),
        err(&o)
    );
}

/// Test 4: a person takes a label; scan raises no "label on a question,
/// hunch or position" problem for it.
#[test]
fn a_person_takes_a_label() {
    let dir = library("label", &[("p", "kind: person\nwhen: 1898-1970\n"), ("q", "kind: person\nwhen: 1946–\nlabel: DISPUTED\n")]);
    let o = delve_in(&dir, &["label", "p", "DOCUMENTED"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "p").lines().any(|l| l.starts_with("label:") && l.ends_with("DOCUMENTED")), "{}", page(&dir, "p"));
    let (report, passed) = scan(&dir);
    assert!(passed && !problems(&report).iter().any(|p| p.contains("label")), "{:?}", problems(&report));
}

/// Test 5: `person-no-when` on a person with no `when:` or an empty one;
/// not on one with a span (born to died, or still living), nor on a plain
/// page or a group without one. A warning: the scan still passes.
#[test]
fn a_person_with_no_when_is_a_warning() {
    let dir = library(
        "when",
        &[
            ("none", "kind: person\n"),
            ("empty", "kind: person\nwhen:\n"),
            ("dead", "kind: person\nwhen: 1891–1995\n"),
            ("living", "kind: person\nwhen: 1946–\n"),
            ("plain", ""),
            ("body", "kind: group\nwhere: Washington\n"),
        ],
    );
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    let pages: Vec<String> = warnings(&report, "person-no-when").into_iter().map(|w| w.0).collect();
    assert_eq!(pages, ["empty", "none"], "{report}");
    assert!(warnings(&report, "unreadable-when").is_empty(), "both spans read: {report}");
    let o = delve_in(&dir, &["scan", "--warnings"], None);
    let listed = out(&o);
    assert!(listed.lines().any(|l| l.contains("person-no-when") && l.contains("none")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("person-no-when") && l.contains("empty")), "{listed}");
    for quiet in ["dead", "living", "plain", "body"] {
        assert!(!listed.lines().any(|l| l.contains("person-no-when") && l.contains(quiet)), "{quiet}: {listed}");
    }
}

/// Test 6: `delve strays` never lists a person, though nothing is above it.
#[test]
fn strays_leaves_out_a_person() {
    let dir = library("strays", &[("p", "kind: person\nwhen: 1891–1995\n"), ("c", "kind: claim\n")]);
    let o = delve_in(&dir, &["strays"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let listed = out(&o);
    assert!(listed.contains("[c]"), "the claim is a stray: {listed}");
    assert!(!listed.contains("[p]"), "{listed}");
}
