//! `delve show ID` on a group that funds another group which funds it back
//! (step 7.4a-2): a "funding both ways" section keeps each direction, from
//! the funder to the funded, with its own records (the page that wrote the
//! line, its valid source numbers, its date, its label, an agent's mark and
//! model). The ordinary map and link words don't change, and neither do
//! `--json`, agents' or the Navigator's text. Run on the real `delve` with
//! invented groups in a throwaway library.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;
#[path = "funding_directions/exclusions.rs"]
mod exclusions;

const HEADER: &str = "  funding both ways (each direction keeps its own records, as written):";

/// A library with these pages (id, frontmatter lines after the title).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("funding-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Page {id}\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// A group with two sources and a place, then `more`.
fn group(more: &str) -> String {
    format!("kind: group\nwhere: Boston\nsources:\n  - First source\n  - Second source\n{more}")
}

/// The coordinator's example: North funds South in 2001 (DOCUMENTED,
/// source 1) on North's page; South funds North in 2009 (DISPUTED, source
/// 2) on South's.
fn north_south(name: &str) -> TestDir {
    library(name, &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n")), ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n"))])
}

fn run(dir: &Path, args: &[&str], env: &[(&str, &str)], with_dir: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    if with_dir {
        command.arg("--dir").arg(dir);
    }
    common::isolate(&mut command);
    command.current_dir(dir);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// `delve show ID` as a reader runs it, which must pass.
fn show(dir: &Path, id: &str) -> String {
    let o = run(dir, &["show", id], &[], true);
    assert_eq!(o.status.code(), Some(0), "{}{}", out(&o), err(&o));
    out(&o)
}

/// The section's lines, header first (None: no section).
fn section(text: &str) -> Option<Vec<String>> {
    let start = text.lines().position(|l| l == HEADER)?;
    Some(text.lines().skip(start).take_while(|l| *l == HEADER || l.starts_with("    ")).map(str::to_string).collect())
}

/// Everything before the section: the ordinary map.
fn before_section(text: &str) -> String {
    match text.find(&format!("{HEADER}\n")) {
        Some(at) => text[..at].to_string(),
        None => text.to_string(),
    }
}

/// The section's direction blocks: each "X funds Y" line with its records.
fn directions(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut blocks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = None;
    for line in section(text).unwrap_or_default() {
        if let Some(head) = line.strip_prefix("      ").filter(|l| !l.starts_with(' ')) {
            current = Some(head.to_string());
            blocks.entry(head.to_string()).or_default();
        } else if let (Some(record), Some(head)) = (line.strip_prefix("        "), &current) {
            blocks.get_mut(head).unwrap().push(record.to_string());
        }
    }
    blocks
}

fn lines(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|l| l.to_string()).collect()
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

#[test]
fn fd01_north_and_south_each_show_both_directions_with_their_own_records() {
    let dir = north_south("example");
    let north = show(&dir, "north");
    assert_eq!(
        before_section(&north),
        "Page north (north)\n  kind: group\n  where: Boston\n  link words:\n    parent south: funds · when 2009\n  parents:\n    Page south (south) [DISPUTED 1]\n",
        "the ordinary map and link words are as before:\n{north}"
    );
    assert_eq!(
        section(&north),
        Some(lines(&[
            HEADER,
            "    north and south",
            "      north funds south",
            "        on north: source 1 · when 2001 · DOCUMENTED",
            "      south funds north",
            "        on south: source 2 · when 2009 · DISPUTED",
        ])),
        "{north}"
    );
    assert!(north.ends_with("        on south: source 2 · when 2009 · DISPUTED\n"), "the section ends the output:\n{north}");
    let south = show(&dir, "south");
    assert_eq!(
        before_section(&south),
        "Page south (south)\n  kind: group\n  where: Boston\n  link words:\n    parent north: funds · when 2001\n  parents:\n    Page north (north) [DOCUMENTED 1]\n",
        "{south}"
    );
    assert_eq!(
        section(&south),
        Some(lines(&[
            HEADER,
            "    south and north",
            "      south funds north",
            "        on south: source 2 · when 2009 · DISPUTED",
            "      north funds south",
            "        on north: source 1 · when 2001 · DOCUMENTED",
        ])),
        "{south}"
    );
}

#[test]
fn fd02_the_same_two_directions_read_from_either_end() {
    let dir = north_south("either-end");
    let (north, south) = (directions(&show(&dir, "north")), directions(&show(&dir, "south")));
    assert_eq!(north.len(), 2, "{north:?}");
    assert_eq!(north, south);
}

#[test]
fn fd03_parent_spellings_record_the_same_directions() {
    // South's `parents:` says north funds south; North's says south funds north.
    let dir = library("parents", &[("north", &group("parents:\n  - south | funds | when 2009 | DISPUTED | 2\n")), ("south", &group("parents:\n  - north | funds | when 2001 | DOCUMENTED | 1\n"))]);
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on south: source 1 · when 2001 · DOCUMENTED"])), "{found:?}");
    assert_eq!(found.get("south funds north"), Some(&lines(&["on north: source 2 · when 2009 · DISPUTED"])), "{found:?}");
    assert_eq!(directions(&show(&dir, "south")), found);
}

#[test]
fn fd04_one_page_may_record_both_directions() {
    let dir = library("one-page", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\nparents:\n  - south | funds | when 2009 | DISPUTED | 2\n")), ("south", "kind: group\nwhere: Atlanta\n")]);
    let found = directions(&show(&dir, "south"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED"])), "{found:?}");
    assert_eq!(found.get("south funds north"), Some(&lines(&["on north: source 2 · when 2009 · DISPUTED"])), "{found:?}");
    assert_eq!(directions(&show(&dir, "north")), found);
}

#[test]
fn fd05_both_pages_describing_one_grant_is_one_way_and_shows_no_section() {
    let dir = library("one-grant", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n")), ("south", &group("parents:\n  - north | funds | when 2001 | DOCUMENTED | 2\n"))]);
    for id in ["north", "south"] {
        let text = show(&dir, id);
        assert_eq!(section(&text), None, "{id}:\n{text}");
        assert!(!text.contains("both ways"), "{id}:\n{text}");
    }
    assert!(show(&dir, "north").contains("    child south: funds · when 2001\n"));
}

#[test]
fn fd06_an_identical_line_written_twice_is_one_record() {
    let dir = library("duplicate", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n  - south | funds | when 2001 | DOCUMENTED | 1\n")), ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n"))]);
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED"])), "{found:?}");
}

#[test]
fn fd07_mirrored_records_in_one_direction_each_keep_their_page_span_and_label() {
    // Both pages write north -> south, with different spans and labels;
    // South also writes the way back.
    let dir = library(
        "mirrored",
        &[
            ("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n")),
            ("south", &group("parents:\n  - north | funds | when 2001–2003 | DISPUTED | 2\nchildren:\n  - north | funds | when 2009 | DOCUMENTED | 1\n")),
        ],
    );
    let found = directions(&show(&dir, "north"));
    assert_eq!(
        found.get("north funds south"),
        Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED", "on south: source 2 · when 2001–2003 · DISPUTED"])),
        "each page's record once, never merged or added up: {found:?}"
    );
    assert_eq!(found.get("south funds north"), Some(&lines(&["on south: source 1 · when 2009 · DOCUMENTED"])), "{found:?}");
}

#[test]
fn fd08_two_accounts_on_one_page_in_one_direction_are_both_kept() {
    let dir = library("accounts", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n  - south | funds | when 2004 | FALSE | 2\n")), ("south", &group("children:\n  - north | funds | when 2009 | DOCUMENTED | 2\n"))]);
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED", "on north: source 2 · when 2004 · FALSE"])), "{found:?}");
}

#[test]
fn fd09_different_labels_across_directions_stay_apart() {
    let dir = library("labels", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n")), ("south", &group("children:\n  - north | funds | when 2009 | FALSE | 1\n"))]);
    let text = show(&dir, "north");
    let found = directions(&text);
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED"])), "{found:?}");
    assert_eq!(found.get("south funds north"), Some(&lines(&["on south: source 1 · when 2009 · FALSE"])), "{found:?}");
    assert!(!section(&text).unwrap().concat().contains("DISPUTED"), "no judgement is added:\n{text}");
}

#[test]
fn fd10_agent_marks_models_and_missing_labels_and_dates_are_said() {
    let dir = library(
        "marks",
        &[
            ("north", &group("children:\n  - south | funds | when 2001 | agent claude/claude-opus-5-5: DISPUTED | 1\n  - south | funds | 2\n")),
            ("south", &group("children:\n  - north | funds | agent: DOCUMENTED | 1, 2\n")),
        ],
    );
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · agent says DISPUTED (claude/claude-opus-5-5)", "on north: source 2 · no date · no label"])), "{found:?}");
    assert_eq!(found.get("south funds north"), Some(&lines(&["on south: sources 1, 2 · no date · agent says DOCUMENTED (no model named)"])), "{found:?}");
}

#[test]
fn fd11_funds_with_steers_counts_and_says_it_also_steers() {
    let dir = library("steers", &[("north", &group("children:\n  - south | funds | steers | when 2001 | DOCUMENTED | 1\n")), ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n"))]);
    let found = directions(&show(&dir, "north"));
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED · also steers"])), "{found:?}");
}

#[test]
fn fd12_each_counterparty_is_its_own_pair_in_id_order() {
    let dir = library(
        "several",
        &[
            ("north", &group("children:\n  - west | funds | when 2003 | DOCUMENTED | 2\n  - south | funds | when 2001 | DOCUMENTED | 1\n")),
            ("south", &group("children:\n  - north | funds | when 2009 | DISPUTED | 2\n")),
            ("west", &group("children:\n  - north | funds | when 2011 | DOCUMENTED | 1\n")),
        ],
    );
    let text = show(&dir, "north");
    assert_eq!(
        section(&text),
        Some(lines(&[
            HEADER,
            "    north and south",
            "      north funds south",
            "        on north: source 1 · when 2001 · DOCUMENTED",
            "      south funds north",
            "        on south: source 2 · when 2009 · DISPUTED",
            "    north and west",
            "      north funds west",
            "        on north: source 2 · when 2003 · DOCUMENTED",
            "      west funds north",
            "        on west: source 1 · when 2011 · DOCUMENTED",
        ])),
        "{text}"
    );
    let south = section(&show(&dir, "south")).unwrap();
    assert!(!south.concat().contains("west"), "only south's own pair: {south:?}");
}

#[test]
fn fd24_a_one_way_page_prints_exactly_as_before() {
    let dir = library("one-way", &[("north", &group("children:\n  - east | funds | when 2005 | DOCUMENTED | 2\n")), ("east", "kind: group\nwhere: New York\n")]);
    assert_eq!(show(&dir, "east"), "Page east (east)\n  kind: group\n  where: New York\n  link words:\n    parent north: funds · when 2005\n  parents:\n    Page north (north) [DOCUMENTED 1]\n");
}

#[test]
fn fd25_the_order_is_stable_and_nothing_is_written() {
    let dir = library(
        "stable",
        &[
            ("north", &group("children:\n  - south | funds | when 2004 | FALSE | 2\n  - south | funds | when 2001 | DOCUMENTED | 1\n")),
            ("south", &group("parents:\n  - north | funds | when 2001 | DISPUTED | 1\nchildren:\n  - north | funds | when 2009 | DISPUTED | 2\n")),
        ],
    );
    let before = tree(&dir);
    let first = show(&dir, "north");
    assert_eq!(
        directions(&first).get("north funds south"),
        Some(&lines(&["on north: source 1 · when 2001 · DOCUMENTED", "on north: source 2 · when 2004 · FALSE", "on south: source 1 · when 2001 · DISPUTED"])),
        "by recording page, then source numbers:\n{first}"
    );
    for _ in 0..3 {
        assert_eq!(show(&dir, "north"), first);
    }
    let _ = run(&dir, &["show", "north", "--json"], &[], true);
    let _ = run(&dir, &["scan"], &[], true);
    assert_eq!(tree(&dir), before, "show reads only");
}

#[test]
fn fd26_json_is_unchanged() {
    let dir = north_south("json");
    let o = run(&dir, &["show", "north", "--json"], &[], true);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert!(!text.contains("both ways") && !text.contains("funding"), "{text}");
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let one_way = library("json-one-way", &[("north", &group("children:\n  - south | funds | when 2001 | DOCUMENTED | 1\n")), ("south", &group(""))]);
    let other: serde_json::Value = serde_json::from_slice(&run(&one_way, &["show", "north", "--json"], &[], true).stdout).unwrap();
    let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&value), keys(&other), "the same fields as a one-way page");
}

#[test]
fn fd27_agents_logged_runs_and_the_navigator_see_no_new_text() {
    let dir = north_south("callers");
    let reader = show(&dir, "north");
    assert!(section(&reader).is_some(), "{reader}");
    let plain = before_section(&reader);
    let lib = dir.to_str().unwrap();
    let log = dir.join("written.log");
    let log = log.to_str().unwrap();
    for (env, with_dir) in [(vec![("DELVE_AGENT_LOG", log)], true), (vec![("DELVE_AGENT_LOG", "")], true), (vec![("DELVE_READ_ONLY", "1")], true), (vec![("DELVE_AGENT", lib), ("DELVE_DIR", lib)], false)] {
        let o = run(&dir, &["show", "north"], &env, with_dir);
        assert_eq!(o.status.code(), Some(0), "{env:?}: {}{}", out(&o), err(&o));
        assert_eq!(out(&o), plain, "{env:?}");
    }
}

#[test]
fn fd28_new_text_escapes_terminal_controls_and_bidi() {
    let dir = library(
        "escape",
        &[
            ("north", &group("children:\n  - south | funds | when 2001\u{202E} | agent claude/opus\u{200F}x: DISPUTED | 1\n")),
            ("south", &group("children:\n  - north | funds | when 2009\\u{41} | DISPUTED | 2\n")),
        ],
    );
    let text = show(&dir, "north");
    let found = directions(&text);
    assert_eq!(found.get("north funds south"), Some(&lines(&["on north: source 1 · when 2001\\u{202e} · agent says DISPUTED (claude/opus\\u{200f}x)"])), "{text}");
    assert_eq!(found.get("south funds north"), Some(&lines(&["on south: source 2 · when 2009\\\\u{41} · DISPUTED"])), "{text}");
    let section_text = section(&text).unwrap().concat();
    assert!(!section_text.contains('\u{202E}') && !section_text.contains('\u{200F}'), "{text}");
}

#[test]
fn fd29_show_help_says_how_to_read_both_directions() {
    let o = run(Path::new(env!("CARGO_MANIFEST_DIR")), &["--help"], &[], false);
    let text = format!("{}{}", out(&o), err(&o));
    assert!(text.contains("funding both ways"), "{text}");
}
