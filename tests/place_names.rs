//! `delve scan --places` (step 7.4a-1): the pages at each recorded place,
//! read only. Two spellings of one place are shown together (`Washington,
//! D.C.` with `Washington, DC`, `UK` with `United Kingdom`); every other
//! `where:` is its own group, exactly as written. Run on the real `delve`
//! with invented pages in a throwaway library.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with these pages (id, frontmatter lines after the title).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("places-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Page {id}\n{lines}---\nText.\n")).unwrap();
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

/// `delve scan --places`, which must pass.
fn places(dir: &Path) -> String {
    let o = delve_in(dir, &["scan", "--places"]);
    assert_eq!(o.status.code(), Some(0), "{}{}", out(&o), err(&o));
    out(&o)
}

/// The group headings, in order: (name, the count words).
fn headings(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.starts_with(' ') && l.contains(" · "))
        .map(|l| {
            let (name, count) = l.rsplit_once(" · ").unwrap();
            (name.to_string(), count.to_string())
        })
        .collect()
}

/// The page rows under the heading `name`, in order.
fn rows<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let head = text.lines().position(|l| !l.starts_with(' ') && l.rsplit_once(" · ").is_some_and(|(n, _)| n == name)).unwrap_or_else(|| panic!("no group '{name}':\n{text}"));
    text.lines().skip(head + 1).take_while(|l| l.starts_with("  ")).collect()
}

/// The ids of the rows under `name`, in order.
fn ids(text: &str, name: &str) -> Vec<String> {
    rows(text, name).iter().map(|r| r.trim_start().split("  ").next().unwrap().to_string()).collect()
}

/// The last line: the totals.
fn totals(text: &str) -> &str {
    text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("")
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.insert(path.strip_prefix(dir).unwrap().display().to_string(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

#[track_caller]
fn refused(dir: &Path, args: &[&str], why: &str) {
    let o = delve_in(dir, args);
    assert_eq!(o.status.code(), Some(1), "{args:?}: {}{}", out(&o), err(&o));
    assert!(err(&o).starts_with(&format!("delve: {why}\n")), "{args:?}: {}", err(&o));
    assert!(out(&o).is_empty(), "{args:?} prints nothing: {}", out(&o));
}

#[test]
fn the_two_washington_spellings_are_one_group() {
    let dir = library("washington", &[("w-dots", "where: Washington, D.C.\n"), ("w-plain", "where: Washington, DC\n"), ("w-dots-2", "where: \"Washington, D.C.\"\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("Washington, DC".to_string(), "3 pages".to_string())], "{text}");
    assert_eq!(ids(&text, "Washington, DC"), ["w-dots", "w-dots-2", "w-plain"], "{text}");
}

#[test]
fn the_two_uk_spellings_are_one_group() {
    let dir = library("uk", &[("u-short", "where: UK\n"), ("u-long", "where: United Kingdom\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("United Kingdom".to_string(), "2 pages".to_string())], "{text}");
    assert_eq!(ids(&text, "United Kingdom"), ["u-long", "u-short"], "{text}");
}

#[test]
fn a_short_spelling_alone_still_shows_under_the_long_name() {
    let dir = library("short-only", &[("u", "where: UK\n"), ("w", "where: Washington, D.C.\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("United Kingdom".to_string(), "1 page".to_string()), ("Washington, DC".to_string(), "1 page".to_string())], "{text}");
}

#[test]
fn each_row_keeps_the_place_as_written() {
    let dir = library("original", &[("u-short", "where: UK\n"), ("u-long", "where: United Kingdom\n"), ("w-dots", "where: Washington, D.C.\n")]);
    let text = places(&dir);
    assert_eq!(rows(&text, "United Kingdom"), ["  u-long  Page u-long  (where: United Kingdom)", "  u-short  Page u-short  (where: UK)"], "{text}");
    assert_eq!(rows(&text, "Washington, DC"), ["  w-dots  Page w-dots  (where: Washington, D.C.)"], "{text}");
}

#[test]
fn groups_sort_by_name_and_pages_by_id() {
    let dir = library("order", &[("zeta", "where: Athens\n"), ("alpha", "where: Rome\n"), ("mid", "where: Athens\n"), ("beta", "where: Babylon\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["Athens", "Babylon", "Rome"], "{text}");
    assert_eq!(ids(&text, "Athens"), ["mid", "zeta"], "{text}");
    assert_eq!(places(&dir), text, "the same library prints the same lines");
}

#[test]
fn totals_count_pages_with_a_place_and_distinct_groups() {
    let dir = library("totals", &[("a", "where: UK\n"), ("b", "where: United Kingdom\n"), ("c", "where: Rome\n"), ("d", "")]);
    let text = places(&dir);
    assert_eq!(totals(&text), "3 pages with a place, 2 groups.", "{text}");
    let one = library("totals-one", &[("a", "where: Rome\n")]);
    assert_eq!(totals(&places(&one)), "1 page with a place, 1 group.");
}

#[test]
fn a_group_page_and_an_ordinary_page_share_a_place() {
    let dir = library("kinds", &[("g", "kind: group\nwhere: Washington, DC\n"), ("c", "kind: claim\nwhere: Washington, D.C.\n"), ("p", "kind: person\nwhen: 1900\nwhere: Washington, DC\n")]);
    let text = places(&dir);
    assert_eq!(ids(&text, "Washington, DC"), ["c", "g", "p"], "{text}");
}

#[test]
fn an_unknown_place_is_its_own_group() {
    let dir = library("unknown", &[("a", "where: Atlantis\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("Atlantis".to_string(), "1 page".to_string())], "{text}");
}

#[test]
fn a_regional_phrase_is_its_own_group() {
    let dir = library("region", &[("a", "where: the American South\n"), ("b", "where: United States\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["United States", "the American South"], "{text}");
}

#[test]
fn a_string_naming_two_places_is_not_split() {
    let dir = library("multi", &[("a", "where: London and Paris\n"), ("b", "where: UK; France\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["London and Paris", "UK; France"], "{text}");
}

#[test]
fn washington_without_dc_stays_apart() {
    let dir = library("ambiguous", &[("a", "where: Washington\n"), ("b", "where: Washington, DC\n"), ("c", "where: Washington DC\n"), ("d", "where: washington, d.c.\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["Washington", "Washington DC", "Washington, DC", "washington, d.c."], "{text}");
    assert_eq!(ids(&text, "Washington"), ["a"], "{text}");
}

#[test]
fn cambridge_in_two_countries_stays_two_groups() {
    let dir = library("cambridge", &[("a", "where: Cambridge, UK\n"), ("b", "where: Cambridge, Massachusetts\n"), ("c", "where: Cambridge\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["Cambridge", "Cambridge, Massachusetts", "Cambridge, UK"], "{text}");
}

#[test]
fn uk_inside_a_longer_name_is_left_alone() {
    let dir = library("substring", &[("a", "where: London, UK\n"), ("b", "where: UK\n"), ("c", "where: Ukraine\n"), ("d", "where: uk\n")]);
    let text = places(&dir);
    let names: Vec<String> = headings(&text).into_iter().map(|h| h.0).collect();
    assert_eq!(names, ["London, UK", "Ukraine", "United Kingdom", "uk"], "{text}");
    assert_eq!(rows(&text, "London, UK"), ["  a  Page a  (where: London, UK)"], "{text}");
}

#[test]
fn non_ascii_places_show_as_written() {
    let dir = library("unicode", &[("a", "where: Zürich\n"), ("b", "where: 東京\n"), ("c", "where: Zürich\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("Zürich".to_string(), "2 pages".to_string()), ("東京".to_string(), "1 page".to_string())], "{text}");
}

#[test]
fn a_long_place_is_never_cut() {
    let long = format!("The {} Valley", "Very Long ".repeat(10));
    assert!(long.chars().count() > 81);
    let dir = library("long", &[("a", &format!("where: {long}\n"))]);
    let text = places(&dir);
    assert_eq!(headings(&text), [(long.clone(), "1 page".to_string())], "{text}");
    assert_eq!(rows(&text, &long), [format!("  a  Page a  (where: {long})")], "{text}");
}

#[test]
fn a_missing_or_blank_place_makes_no_group() {
    let dir = library("blank", &[("none", ""), ("empty", "where:\n"), ("spaces", "where: \"   \"\n"), ("seated", "where: Rome\n")]);
    let text = places(&dir);
    assert_eq!(headings(&text), [("Rome".to_string(), "1 page".to_string())], "{text}");
    for id in ["none", "empty", "spaces"] {
        assert!(!text.contains(&format!("  {id}  ")), "{id}: {text}");
    }
    assert_eq!(totals(&text), "1 page with a place, 1 group.", "{text}");
}

#[test]
fn the_rules_are_said_above_the_groups() {
    let dir = library("rules", &[("a", "where: Rome\n")]);
    let text = places(&dir);
    let first = text.lines().next().unwrap_or("");
    assert!(first.contains("Washington, D.C.") && first.contains("Washington, DC"), "{text}");
    assert!(text.lines().take(3).any(|l| l.contains("UK") && l.contains("United Kingdom")), "{text}");
    assert!(text.lines().take(3).any(|l| l.contains("exactly as written")), "{text}");
}

#[test]
fn an_empty_result_says_why() {
    let dir = library("empty", &[("a", ""), ("b", "where:\n")]);
    let text = places(&dir);
    assert!(headings(&text).is_empty(), "{text}");
    assert!(text.contains("No page has a place (where:) yet, so there are no groups."), "{text}");
    assert_eq!(totals(&text), "0 pages with a place, 0 groups.", "{text}");
}

#[test]
fn a_malformed_page_is_a_problem_and_the_rest_are_listed() {
    let dir = library("malformed", &[("a", "where: Rome\n")]);
    fs::write(dir.join("pages/broken.md"), "no frontmatter here\n").unwrap();
    let o = delve_in(&dir, &["scan", "--places"]);
    assert_eq!(o.status.code(), Some(1), "a problem fails the scan: {}{}", out(&o), err(&o));
    assert!(err(&o).contains("broken"), "the problem is said: {}", err(&o));
    assert_eq!(ids(&out(&o), "Rome"), ["a"], "{}", out(&o));
}

#[test]
fn terminal_controls_in_page_data_are_shown_escaped() {
    let dir = library("controls", &[("a", "where: Rome\u{1b}[2J\u{202e}\n")]);
    fs::write(dir.join("pages/b.md"), "---\ntitle: Evil\u{1b}]0;owned\u{7}\u{0d}  fake  row\nwhere: Rome\n---\nText.\n").unwrap();
    let text = places(&dir);
    assert!(!text.chars().any(|c| (c != '\n' && c.is_control()) || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')), "{text:?}");
    assert!(text.contains("Rome\\u{1b}[2J\\u{202e}"), "{text:?}");
    assert!(text.contains("\\u{1b}]0;owned\\u{7}\\u{d}"), "{text:?}");
    assert_eq!(text.lines().filter(|l| l.starts_with("  ")).count(), 2, "one row a page: {text:?}");
}

#[test]
fn scan_places_escapes_problem_text_too() {
    let dir = library("controls-error", &[("a", "kind: bad\u{1b}[2J\u{202e}kind\nwhere: Rome\n")]);
    fs::write(dir.join("pages/broken\nline.md"), "missing header").unwrap();
    let o = delve_in(&dir, &["scan", "--places"]);
    assert_eq!(o.status.code(), Some(1));
    let problems = err(&o);
    assert!(problems.contains(r"bad\u{1b}[2J\u{202e}kind"), "{problems:?}");
    assert!(problems.contains(r"broken\u{a}line"), "{problems:?}");
    assert_eq!(problems.lines().count(), 2, "{problems:?}");
    assert!(!problems.chars().any(|c| (c != '\n' && c.is_control()) || c == '\u{202e}'));
    assert_eq!(ids(&out(&o), "Rome"), ["a"]);
}

#[test]
fn scan_places_writes_nothing() {
    let dir = library("no-writes", &[("a", "where: UK\n"), ("b", "where: Washington, D.C.\n")]);
    let before = tree(&dir);
    places(&dir);
    assert_eq!(tree(&dir), before);
    assert_eq!(fs::read_to_string(dir.join("pages/a.md")).unwrap(), "---\ntitle: Page a\nwhere: UK\n---\nText.\n");
}

#[test]
fn places_refuses_json_in_both_orders() {
    let dir = library("json", &[("a", "where: UK\n")]);
    refused(&dir, &["scan", "--places", "--json"], "scan --places prints plain text only: it doesn't go with --json");
    refused(&dir, &["scan", "--json", "--places"], "scan --places prints plain text only: it doesn't go with --json");
}

#[test]
fn places_refuses_the_other_scan_modes_in_both_orders() {
    let dir = library("modes", &[("a", "where: UK\n")]);
    let why = "scan: give one of --weak, --warnings or --places";
    refused(&dir, &["scan", "--places", "--weak"], why);
    refused(&dir, &["scan", "--weak", "--places"], why);
    refused(&dir, &["scan", "--places", "--warnings"], why);
    refused(&dir, &["scan", "--warnings", "--places"], why);
    refused(&dir, &["scan", "--weak", "--warnings"], "scan: give one of --weak or --warnings");
}

#[test]
fn places_refuses_unrelated_options_in_both_orders() {
    let dir = library("unrelated", &[("a", "where: UK\n")]);
    refused(&dir, &["scan", "--places", "--focus", "a"], "scan --places takes only --dir FOLDER, not --focus");
    refused(&dir, &["scan", "--focus", "a", "--places"], "scan --places takes only --dir FOLDER, not --focus");
    refused(&dir, &["scan", "--places", "--select", "a"], "scan --places takes only --dir FOLDER, not --select");
    refused(&dir, &["scan", "--places", "extra"], "unknown argument 'extra'");
    refused(&dir, &["show", "a", "--places"], "unknown argument '--places'");
    refused(&dir, &["find", "Rome", "--places"], "unknown argument '--places'");
    refused(&dir, &["files", "--places"], "files: unknown argument '--places'");
}

#[test]
fn the_old_scan_modes_are_unchanged() {
    let dir = library("old", &[("a", "kind: group\nwhere: UK\n"), ("b", "kind: group\n")]);
    let o = delve_in(&dir, &["scan"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let plain = out(&o);
    assert!(plain.lines().any(|l| l.contains("Page a") && l.contains("[a]")), "{plain}");
    assert!(!plain.contains("United Kingdom") && !plain.contains("pages with a place"), "{plain}");
    let o = delve_in(&dir, &["scan", "--warnings"]);
    assert!(out(&o).lines().any(|l| l.contains("group-no-where") && l.contains('b')), "{}", out(&o));
    let o = delve_in(&dir, &["scan", "--weak"]);
    assert!(out(&o).contains("0 weak reads"), "{}", out(&o));
    let o = delve_in(&dir, &["scan", "--weak", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(serde_json::from_slice::<serde_json::Value>(&o.stdout).is_ok(), "{}", out(&o));
}

#[test]
fn scan_json_keeps_the_place_as_written() {
    let dir = library("json-original", &[("u", "where: UK\n"), ("w", "where: Washington, D.C.\n")]);
    let o = delve_in(&dir, &["scan", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let place = |id: &str| report["thoughts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap()["where"].as_str().unwrap().to_string();
    assert_eq!(place("u"), "UK");
    assert_eq!(place("w"), "Washington, D.C.");
    let o = delve_in(&dir, &["show", "w"]);
    assert!(out(&o).contains("Washington, D.C."), "{}", out(&o));
}

#[test]
fn files_unlinked_stays_its_own_flag() {
    let dir = library("files", &[("a", "where: UK\n")]);
    let o = delve_in(&dir, &["files", "--unlinked"]);
    assert_eq!(o.status.code(), Some(0), "{}{}", out(&o), err(&o));
    assert!(!out(&o).contains("pages with a place"), "{}", out(&o));
}

#[test]
fn the_help_names_scan_places() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.arg("--help");
    common::isolate(&mut command);
    let o = command.output().unwrap();
    let help = out(&o);
    assert!(help.contains("delve scan [--weak | --warnings] [--json] [--dir FOLDER]"), "{help}");
    assert!(help.lines().any(|l| l.trim() == "delve scan --places [--dir FOLDER]"), "{help}");
    let places = help.split_once("delve scan --places [--dir FOLDER]").unwrap().1.split("  delve home").next().unwrap();
    assert!(places.contains("United Kingdom") && places.contains("Washington, DC"), "{places}");
    assert!(places.contains("only --dir") && places.contains("plain text"), "{places}");
}
