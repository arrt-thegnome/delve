//! Why a line stops. A root page's own reason, a one-line `stops:` field,
//! written and read by the real `delve` on a throwaway library.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A root (`p`, 1895) and a page it influenced (`c`, 1922); `extra` adds
/// lines to a page's frontmatter, by id.
fn library(name: &str, extra: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("stops-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let more = |id: &str| extra.iter().filter(|(i, _)| *i == id).map(|(_, l)| *l).collect::<String>();
    fs::write(dir.join("pages/p.md"), format!("---\ntitle: Crowd psychology\nkind: position\nwhen: 1895\nwhere: Paris\n{}---\nA root.\n", more("p"))).unwrap();
    fs::write(dir.join("pages/c.md"), format!("---\ntitle: The manufacture of consent\nkind: position\nwhen: 1922\n{}parents:\n  - p | influence | exposure | via book | DISPUTED\n---\nLater.\n", more("c"))).unwrap();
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

/// The `stops:` scan reads for a page.
fn stops_read(report: &serde_json::Value, id: &str) -> String {
    let t = report["thoughts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("no {id}: {report}"));
    t["stops"].as_str().unwrap_or("").to_string()
}

fn warnings(report: &serde_json::Value, kind: &str) -> Vec<(String, String, String)> {
    let s = |w: &serde_json::Value, key: &str| w[key].as_str().unwrap_or("").to_string();
    report["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == kind).map(|w| (s(w, "page"), s(w, "other"), s(w, "text"))).collect()
}

/// Test 1: a page's `stops:` reads back; Delve writes it after `where:`
/// and keeps it through a round trip (another field written after it).
#[test]
fn a_stops_line_reads_back_and_is_written_after_where() {
    let dir = library("read", &[]);
    let o = delve_in(&dir, &["page"], Some("id: p\nstops: Le Bon names no source\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = page(&dir, "p");
    assert!(text.contains("\nwhere: Paris\nstops: Le Bon names no source\n"), "after where:: {text}");
    let (report, _) = scan(&dir);
    assert_eq!(stops_read(&report, "p"), "Le Bon names no source");
    // A round trip: another field written keeps it, in its place.
    let o = delve_in(&dir, &["where", "p", "Paris, France"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = page(&dir, "p");
    assert!(text.contains("\nwhere: Paris, France\nstops: Le Bon names no source\n"), "kept: {text}");
    // Written by hand anywhere in the frontmatter, it reads the same.
    let dir = library("read-hand", &[("p", "stops: Le Bon names no source\n")]);
    let (report, _) = scan(&dir);
    assert_eq!(stops_read(&report, "p"), "Le Bon names no source");
    assert_eq!(stops_read(&report, "c"), "", "no stops: line reads empty");
}

/// Test 2: `delve page` with `id:` sets `stops:`, and `stops: ""` clears it.
#[test]
fn delve_page_sets_stops_and_clears_it() {
    let dir = library("page", &[]);
    let o = delve_in(&dir, &["page"], Some("id: p\nstops: at Le Bon; he names no source\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "p").contains("\nstops: at Le Bon; he names no source\n"), "{}", page(&dir, "p"));
    let o = delve_in(&dir, &["page"], Some("id: p\nstops: \"\"\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(!page(&dir, "p").contains("stops"), "cleared: {}", page(&dir, "p"));
    assert_eq!(page(&dir, "p"), "---\ntitle: Crowd psychology\nkind: position\nwhen: 1895\nwhere: Paris\n---\nA root.\n", "nothing else changed");
}

/// Test 8: `stops:` on a page with an earlier influence parent is a
/// warning, `stops-not-root`, naming both pages, listed by `--warnings`
/// and in `--json`; the exit code stays. On a root, no warning.
#[test]
fn stops_on_a_page_that_isnt_a_root_is_a_warning() {
    let dir = library("warn", &[("c", "stops: Wallas wasn't read\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed, "a warning, not a problem: {report}");
    let found = warnings(&report, "stops-not-root");
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!((found[0].0.as_str(), found[0].1.as_str()), ("c", "p"), "the page and its earliest influence parent");
    let o = delve_in(&dir, &["scan", "--warnings"], None);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let listed = out(&o);
    let line = listed.lines().find(|l| l.starts_with("stops-not-root")).unwrap_or_else(|| panic!("not listed: {listed}"));
    assert!(line.contains(" c ") && line.contains(" p "), "{line}");
    assert!(delve_in(&dir, &["scan"], None).status.success(), "the plain scan still passes");
    // The same line on the root: no warning.
    let dir = library("root", &[("p", "stops: Le Bon names no source\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && warnings(&report, "stops-not-root").is_empty(), "{report}");
}
