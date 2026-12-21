//! `delve roots`: a page's influence
//! roots from the command line, from the same code the lineage view uses
//! (`Lineage::build(...).roots`), run as the real `delve` on the lineage
//! fixture (`lineage::write_fixture`).

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::graph;
use delve::lineage::{self, Influence, Lineage};
use delve::testdir::TestDir;

mod common;

/// The lineage fixture, with a `stops:` line on each (page, reason),
/// after its `when:` line.
fn library(name: &str, stops: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::unmade(&format!("roots-{name}"));
    lineage::write_fixture(&dir).unwrap();
    for (id, reason) in stops {
        let path = dir.join(format!("pages/{id}.md"));
        let text = fs::read_to_string(&path).unwrap();
        let line = text.find("\nwhen: ").unwrap_or_else(|| panic!("{id} has no when:"));
        let end = line + 1 + text[line + 1..].find('\n').unwrap() + 1;
        fs::write(&path, format!("{}stops: {reason}\n{}", &text[..end], &text[end..])).unwrap();
    }
    dir
}

fn delve_in(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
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

/// What the lineage view finds: its roots, oldest first.
fn view_roots(dir: &Path, id: &str) -> Vec<String> {
    let graph = graph::load(dir);
    let influence = Influence::of(&graph);
    Lineage::build(&graph, &influence, id).unwrap_or_else(|| panic!("no lineage on {id}")).roots
}

/// The root lines of `delve roots`' text: indented under their heading,
/// each starting with a root's id and a " · ".
fn root_ids(text: &str, among: &[String]) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("  "))
        .map(str::trim_start)
        .filter_map(|l| l.split_once(" · ").map(|(id, _)| id.to_string()))
        .filter(|id| among.contains(id))
        .collect()
}

/// The last line, its indent trimmed.
fn last(text: &str) -> Option<&str> {
    text.lines().last().map(str::trim_start)
}

/// Every page id in the fixture.
fn every_id(dir: &Path) -> Vec<String> {
    graph::load(dir).thoughts.keys().cloned().collect()
}

/// Tests 1 and 2: on a page, exactly the view's roots, oldest first; on a
/// hub, the whole cluster's.
#[test]
fn a_pages_roots_are_the_views_roots_oldest_first() {
    let dir = library("view", &[]);
    let ids = every_id(&dir);
    // (loopkid, on a cycle, has none: test 4's.)
    for id in ["prop", "torch", "manuf", "wiener", "cpi", "gov", "hub", "hub2"] {
        let o = delve_in(&dir, &["roots", id]);
        assert!(o.status.success(), "{id}: {}{}", out(&o), err(&o));
        let want = view_roots(&dir, id);
        assert!(!want.is_empty(), "{id}");
        assert_eq!(root_ids(&out(&o), &ids), want, "{id}:\n{}", out(&o));
    }
    // Propaganda's three, oldest first; the hub's cluster is all its
    // actions' (cpi, prop, torch), as the view shows.
    assert_eq!(view_roots(&dir, "prop"), ["crowd", "hidden", "war"]);
    let hub = view_roots(&dir, "hub");
    assert!(hub.iter().any(|r| r == "war") && hub.len() >= 3, "{hub:?}");
    assert_eq!(view_roots(&dir, "hub2"), ["teleo", "gov"], "c. 350 BC before 1868");
}

/// Tests 3 and 4: a root's reason, or `(no stops: line)`; its date as
/// written and short title; the count line.
#[test]
fn each_root_says_its_reason_and_the_last_line_counts_them() {
    let dir = library("reasons", &[("crowd", "Le Bon's own sources are not in the library"), ("war", "the CPI's records start here")]);
    let o = delve_in(&dir, &["roots", "prop"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = out(&o);
    let line = |id: &str| text.lines().map(str::trim_start).find(|l| l.starts_with(&format!("{id} · "))).unwrap_or_else(|| panic!("no line for {id}:\n{text}")).to_string();
    assert_eq!(line("crowd"), "crowd · 1895 · Crowd psychology · stops: Le Bon's own sources are not in the library");
    assert_eq!(line("hidden"), "hidden · 1900–1929 · Hidden motives · (no stops: line)");
    assert_eq!(line("war"), "war · 1917–1920 · The war of words · stops: the CPI's records start here");
    assert_eq!(last(&text), Some("3 roots, 2 with a reason"), "{text}");
    // The heading names the page.
    assert_eq!(text.lines().next(), Some("prop · Propaganda (Bernays, 1928)"), "{text}");
    // None with a reason.
    let bare = library("bare", &[]);
    let text = out(&delve_in(&bare, &["roots", "prop"]));
    assert_eq!(last(&text), Some("3 roots, 0 with a reason"), "{text}");
    // A cycle has no page without a parent: no roots at all.
    let cycle = library("cycle", &[]);
    let o = delve_in(&cycle, &["roots", "loopkid"]);
    assert!(o.status.success(), "a cycle is a lineage with no roots, not a refusal: {}{}", out(&o), err(&o));
    let text = out(&o);
    assert_eq!(view_roots(&cycle, "loopkid"), Vec::<String>::new());
    assert_eq!(last(&text), Some("0 roots, 0 with a reason"), "{text}");
    // One root: "1 root".
    let one = library("one", &[("gov", "Maxwell's own sources are not in the library")]);
    let text = out(&delve_in(&one, &["roots", "gov"]));
    assert_eq!(view_roots(&one, "gov"), ["gov"]);
    assert_eq!(last(&text), Some("1 root, 1 with a reason"), "{text}");
    // An undated root says so.
    let undated = library("undated", &[]);
    let path = undated.join("pages/crowd.md");
    fs::write(&path, fs::read_to_string(&path).unwrap().replace("when: 1895\n", "")).unwrap();
    let text = out(&delve_in(&undated, &["roots", "prop"]));
    assert!(text.lines().any(|l| l.trim_start() == "crowd · no date · Crowd psychology · (no stops: line)"), "{text}");
}

/// Test 5: no lineage, the view's refusal, exit 1; no such page, exit 1.
#[test]
fn a_page_with_no_lineage_is_refused() {
    let dir = library("refused", &[]);
    for id in ["plain", "aside", "topic"] {
        let o = delve_in(&dir, &["roots", id]);
        assert!(!o.status.success(), "{id}: {}", out(&o));
        assert!(out(&o).contains(lineage::NO_LINKS), "{id}: {}{}", out(&o), err(&o));
    }
    let o = delve_in(&dir, &["roots", "nobody"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("nobody"), "{}", err(&o));
    // Two pages is a usage error.
    assert!(!delve_in(&dir, &["roots", "prop", "torch"]).status.success());
}

/// Test 6: no ID, one heading per hub, each with its roots and count,
/// then a total line.
#[test]
fn no_id_lists_every_hubs_roots_and_a_total() {
    let dir = library("hubs", &[("crowd", "Le Bon's own sources are not in the library")]);
    let graph = graph::load(&dir);
    let hubs = Influence::of(&graph).hubs(&graph);
    assert_eq!(hubs, ["hub", "hub2"]);
    let o = delve_in(&dir, &["roots"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = out(&o);
    let ids = every_id(&dir);
    // Headings: a hub's id and short title, not indented.
    let headings: Vec<&str> = text.lines().filter(|l| !l.starts_with(' ') && !l.is_empty()).collect();
    assert_eq!(headings.len(), 3, "two headings and the total:\n{text}");
    assert_eq!(headings[0], "hub · Bernays and public relations (a hub: its whole cluster)");
    assert_eq!(headings[1], "hub2 · Feedback (a hub: its whole cluster)");
    // Each hub's roots under its heading, as the view finds them.
    let (first, second) = text.split_once(headings[1]).unwrap();
    assert_eq!(root_ids(first, &ids), view_roots(&dir, "hub"), "{text}");
    assert_eq!(root_ids(second, &ids), view_roots(&dir, "hub2"), "{text}");
    let n = view_roots(&dir, "hub").len();
    assert!(first.lines().any(|l| l.trim_start() == format!("{n} roots, 1 with a reason")), "{text}");
    assert!(second.lines().any(|l| l.trim_start() == "2 roots, 0 with a reason"), "{text}");
    assert_eq!(text.lines().last(), Some(format!("2 hubs, {} roots, 1 with a reason", n + 2).as_str()), "{text}");
}

/// Review of `delve roots`: a root under two hubs counts once in the
/// total (the count this command exists to get right), and the total
/// says how many are shared.
#[test]
fn a_root_under_two_hubs_counts_once_in_the_total() {
    let dir = library("shared", &[("teleo", "Aristotle, not read")]);
    // Teleology (hub2's root) also feeds the manufacture of consent (hub's).
    let path = dir.join("pages/manuf.md");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replacen("parents:\n  - hub\n", "parents:\n  - hub\n  - teleo | influence | inference | DISPUTED | 1\n", 1)).unwrap();
    let graph = graph::load(&dir);
    assert_eq!(Influence::of(&graph).hubs(&graph), ["hub", "hub2"]);
    let (a, b) = (view_roots(&dir, "hub"), view_roots(&dir, "hub2"));
    assert!(a.contains(&"teleo".to_string()) && b.contains(&"teleo".to_string()), "teleo under both: {a:?} {b:?}");
    let o = delve_in(&dir, &["roots"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = out(&o);
    let distinct = a.iter().chain(&b).collect::<std::collections::BTreeSet<_>>().len();
    assert_eq!(distinct, a.len() + b.len() - 1);
    assert_eq!(text.lines().last(), Some(format!("2 hubs, {distinct} roots (1 under more than one hub), 1 with a reason").as_str()), "{text}");
}

/// Test 7: `--json`, the same roots and reasons, `stops` null where
/// there's none; for one page, and a list per hub with no ID.
#[test]
fn json_has_the_same_roots_and_reasons() {
    let dir = library("json", &[("crowd", "Le Bon's own sources are not in the library")]);
    let o = delve_in(&dir, &["roots", "prop", "--json"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    assert_eq!(v["page"], "prop");
    let roots = v["roots"].as_array().unwrap();
    let ids: Vec<&str> = roots.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, view_roots(&dir, "prop"));
    assert_eq!(roots[0]["stops"], "Le Bon's own sources are not in the library");
    assert_eq!(roots[0]["when"], "1895");
    assert_eq!(roots[0]["title"], "Crowd psychology: a crowd has one mind, moved by suggestion (Le Bon, 1895)");
    assert!(roots[1]["stops"].is_null(), "{}", roots[1]);
    // No ID: one per hub.
    let o = delve_in(&dir, &["roots", "--json"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    let list = v.as_array().unwrap_or_else(|| panic!("a list: {v}"));
    let pages: Vec<&str> = list.iter().map(|h| h["page"].as_str().unwrap()).collect();
    assert_eq!(pages, ["hub", "hub2"]);
    for hub in list {
        let ids: Vec<&str> = hub["roots"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, view_roots(&dir, hub["page"].as_str().unwrap()));
    }
    // A refusal in JSON still exits 1.
    let o = delve_in(&dir, &["roots", "plain", "--json"]);
    assert!(!o.status.success());
}

/// Test 8: in `delve --help` and the reference's command list.
#[test]
fn roots_is_in_the_help_and_the_reference() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    common::isolate(&mut command);
    let o = command.arg("--help").output().unwrap();
    assert!(out(&o).contains("delve roots [ID] [--json] [--dir FOLDER]"), "{}", out(&o));
    let reference = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/reference/agents-and-cli.md")).unwrap();
    let scripts = reference.split_once("## For agents and scripts").map(|(_, rest)| rest).unwrap_or("");
    assert!(scripts.lines().any(|l| l.starts_with("delve roots")), "agents-and-cli.md's command list names delve roots");
}
