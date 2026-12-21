//! The `group` page kind (a firm, party, agency or other body that acts;
//! `FORMAT.md`). A group
//! is a plain thing everywhere except its word, plus scan's
//! `group-no-where` warning. Run on the real `delve` with a throwaway
//! library.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with these pages (id, frontmatter lines after the title).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("group-{name}"));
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

/// Test 1: `kind: group` loads with no unknown-kind problem, and reads
/// back as `group` in `delve show` and the graph.
#[test]
fn a_group_page_loads_and_reads_back_as_group() {
    let dir = library("load", &[("g", "kind: group\nwhen: 1913\nwhere: New York\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    assert!(!problems(&report).iter().any(|p| p.contains("kind")), "{:?}", problems(&report));
    assert_eq!(what_of(&report, "g"), "group");
    let o = delve_in(&dir, &["show", "g"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("kind: group"), "{}", out(&o));
    let graph = delve::graph::load(&dir);
    assert_eq!(graph.get("g").unwrap().what.word(), "group");
    assert_eq!(delve::wording::kind_word(graph.get("g").unwrap()), "GROUP");
}

/// Test 2: `delve page` makes a group page, `delve kind ID group` sets
/// one, and `delve kind`'s usage line lists `group`.
#[test]
fn delve_page_and_kind_write_a_group() {
    let dir = library("write", &[("t", "kind: claim\nlabel: DOCUMENTED\n"), ("c", "kind: claim\n")]);
    let o = delve_in(&dir, &["page"], Some("title: Rockefeller Foundation\nchild-of: t\nkind: group\nwhere: New York\nwhen: 1913\n---\nA foundation.\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "rockefeller-foundation").contains("\nkind: group\n"), "{}", page(&dir, "rockefeller-foundation"));
    let o = delve_in(&dir, &["kind", "c", "group"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "c").contains("\nkind: group\n"), "{}", page(&dir, "c"));
    let o = delve_in(&dir, &["kind", "c"], None);
    assert!(!o.status.success());
    assert!(err(&o).contains("group"), "usage: {}{}", out(&o), err(&o));
}

/// Test 4: a group takes a label; scan raises no "takes no label" problem.
#[test]
fn a_group_takes_a_label() {
    let dir = library("label", &[("g", "kind: group\nwhere: Washington\n"), ("h", "kind: group\nwhere: Washington\nlabel: DISPUTED\n")]);
    let o = delve_in(&dir, &["label", "g", "DOCUMENTED"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "g").lines().any(|l| l.starts_with("label:") && l.ends_with("DOCUMENTED")), "{}", page(&dir, "g"));
    let (report, passed) = scan(&dir);
    assert!(passed && !problems(&report).iter().any(|p| p.contains("label")), "{:?}", problems(&report));
}

/// Test 5: `group-no-where` on a group with no `where:` or an empty one;
/// not on a group with one, nor on a plain page without one. A warning:
/// the scan still passes.
#[test]
fn a_group_with_no_where_is_a_warning() {
    let dir = library("where", &[("none", "kind: group\n"), ("empty", "kind: group\nwhere:\n"), ("seated", "kind: group\nwhere: Washington\n"), ("plain", "")]);
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    let pages: Vec<String> = warnings(&report, "group-no-where").into_iter().map(|w| w.0).collect();
    assert_eq!(pages, ["empty", "none"], "{report}");
    let o = delve_in(&dir, &["scan", "--warnings"], None);
    let listed = out(&o);
    assert!(listed.lines().any(|l| l.contains("group-no-where") && l.contains("none")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("group-no-where") && l.contains("empty")), "{listed}");
    assert!(!listed.lines().any(|l| l.contains("group-no-where") && (l.contains("seated") || l.contains("plain"))), "{listed}");
}

/// Test 6: group to claim and claim to group influence links pass when the
/// dates run forward.
#[test]
fn an_influence_between_a_group_and_a_claim_passes_when_dates_run_forward() {
    let dir = library(
        "forward",
        &[
            ("g", "kind: group\nwhere: New York\nwhen: 1913\nchildren:\n  - c | influence | own-words\n"),
            ("c", "kind: claim\nwhen: 1950\n"),
            ("d", "kind: claim\nwhen: 1900\nchildren:\n  - h | influence | own-words\n"),
            ("h", "kind: group\nwhere: Washington\nwhen: 1947\n"),
        ],
    );
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty(), "{:?}", problems(&report));
}

/// Test 7: either one the wrong way round is scan's backward problem,
/// naming both pages and both dates.
#[test]
fn an_influence_between_a_group_and_a_claim_backward_is_a_problem() {
    let dir = library("backward", &[("g", "kind: group\nwhere: New York\nwhen: 1960\nchildren:\n  - c | influence | own-words\n"), ("c", "kind: claim\nwhen: 1950\n")]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'g'") && p.contains("'c'") && p.contains("1960") && p.contains("1950")), "{:?}", problems(&report));
    let dir = library("backward-2", &[("d", "kind: claim\nwhen: 1980\nchildren:\n  - h | influence | own-words\n"), ("h", "kind: group\nwhere: Washington\nwhen: 1947\n")]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'d'") && p.contains("'h'") && p.contains("1980") && p.contains("1947")), "{:?}", problems(&report));
}

/// Test 8: `delve strays` never lists a group, as it never lists a person.
#[test]
fn strays_leaves_out_a_group() {
    let dir = library("strays", &[("g", "kind: group\nwhere: Washington\n"), ("c", "kind: claim\n")]);
    let o = delve_in(&dir, &["strays"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let listed = out(&o);
    assert!(listed.contains("[c]"), "the claim is a stray: {listed}");
    assert!(!listed.contains("[g]"), "{listed}");
}
