//! `delve relies ID [--dir FOLDER]` (step 10.11e-1): a reader's plain-text
//! trace of the pages whose for or against evidence leads back to a page,
//! hop by hop, so a fallen premise shows what to look at again. Run on the
//! real `delve` with invented pages in throwaway libraries.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;
#[path = "relies/cases.rs"]
mod cases;

/// A library holding these pages: (id, the whole file).
pub fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("relies-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, text) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

pub fn claim(title: &str, more: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - A {title} record (read: full)\n{more}---\nText of {title}.\n")
}

pub fn question(title: &str, more: &str) -> String {
    format!("---\ntitle: {title}\nkind: question\nstate: open\n{more}---\nAsks {title}.\n")
}

/// The bridge town: a toll ledger supports "the bridge opened in 1890"
/// (an agent's label), which supports a question about the town's growth;
/// a census survey supports the growth too, on its own. The ledger counts
/// against a ferry claim. A page jumps to the ledger, another has it as a
/// child with no stance, and an orchard claim stands apart.
pub fn bridge(name: &str) -> TestDir {
    library(
        name,
        &[
            ("ledger", &claim("A toll ledger for 1890", "")),
            ("bridge", "---\ntitle: The bridge opened in 1890\nkind: claim\nlabel: agent claude/claude-opus-5-5: DOCUMENTED\nfrom: agent\nsources:\n  - Opening notice (read: full)\nchildren:\n  - ledger | for | 1\n---\nThe bridge opened that spring.\n"),
            ("growth", &question("Why did the town grow?", "children:\n  - bridge | for\n  - survey | for\n")),
            ("survey", &claim("A census survey", "")),
            ("ferry", &claim("The ferry kept running", "children:\n  - ledger | against\n")),
            ("notes", &claim("Reading notes", "jumps:\n  - ledger\n")),
            ("aside", &claim("An aside", "children:\n  - ledger\n")),
            ("orchard", &claim("Apple harvest", "")),
        ],
    )
}

pub fn run(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    command.current_dir(dir);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

pub fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).expect("stdout is UTF-8")
}

pub fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// `delve relies ID --dir DIR`, which must pass; its stdout.
pub fn relies(dir: &Path, id: &str) -> String {
    let d = dir.to_string_lossy().into_owned();
    let o = run(dir, &["relies", id, "--dir", &d], &[]);
    assert_eq!(o.status.code(), Some(0), "{}{}", out(&o), err(&o));
    out(&o)
}

/// Each listed page's block, by the id in its head line ("  Title [id] · ..."):
/// the head and the indented lines under it.
pub fn blocks(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("  ") && !line.starts_with("   ") {
            let id = line.split_once(" [").and_then(|(_, rest)| rest.split_once(']')).map(|(id, _)| id.to_string()).expect("a head names its id");
            map.insert(id.clone(), format!("{line}\n"));
            current = Some(id);
        } else if line.starts_with("    ") {
            map.get_mut(current.as_ref().expect("a page above")).unwrap().push_str(&format!("{line}\n"));
        } else {
            current = None;
        }
    }
    map
}

/// The ids under each heading ("1 HOP (2)" -> "1 HOP"), in order.
pub fn sections(text: &str) -> Vec<(String, Vec<String>)> {
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if !line.starts_with(' ') && (line == "ASKED" || line.contains(" HOP")) {
            all.push((line.split(" (").next().unwrap().to_string(), Vec::new()));
        } else if line.starts_with("  ") && !line.starts_with("   ") {
            let id = line.split_once(" [").unwrap().1.split_once(']').unwrap().0.to_string();
            all.last_mut().expect("a heading above").1.push(id);
        } else if !line.starts_with(' ') {
            all.push((String::new(), Vec::new()));
        }
    }
    all.retain(|(name, _)| !name.is_empty());
    all
}

/// Every file under `dir`, with its bytes.
pub fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                map.insert(path.to_string_lossy().into_owned(), fs::read(&path).unwrap());
            }
        }
    }
    map
}

#[test]
fn a_two_hop_chain_lists_each_page_once_with_its_stances() {
    let dir = bridge("chain");
    let text = relies(&dir, "ledger");
    assert!(text.starts_with("What relies on [ledger]"), "{text}");
    assert!(text.contains("If [ledger] is wrong, these are the pages to look at again.") && text.contains("Delve changed nothing and flagged nothing."), "{text}");
    let s = sections(&text);
    assert_eq!(s[0], ("ASKED".to_string(), vec!["ledger".to_string()]), "{text}");
    assert_eq!(s[1], ("1 HOP".to_string(), vec!["bridge".to_string(), "ferry".to_string()]), "{text}");
    assert_eq!(s[2], ("2 HOPS".to_string(), vec!["growth".to_string()]), "{text}");
    assert_eq!(s.len(), 3, "{text}");
    for id in ["[bridge]", "[growth]", "[ferry]"] {
        assert_eq!(text.lines().filter(|l| l.starts_with("  ") && !l.starts_with("   ") && l.contains(id)).count(), 1, "{id} listed once:\n{text}");
    }
    let pages = blocks(&text);
    assert!(pages["ledger"].contains("A toll ledger for 1890 [ledger] · claim · DOCUMENTED"), "{text}");
    let bridge = &pages["bridge"];
    assert!(bridge.contains("The bridge opened in 1890 [bridge] · claim · agent says DOCUMENTED (claude/claude-opus-5-5) · from an agent"), "{bridge}");
    assert!(bridge.contains("hop 1: [ledger] is for [bridge] · written on bridge · cites source 1 of bridge"), "{bridge}");
    let growth = &pages["growth"];
    assert!(growth.contains("Why did the town grow? [growth] · question · open"), "{growth}");
    assert!(growth.contains("hop 1: [bridge] is for [growth] · written on growth · no source cited"), "{growth}");
    assert!(growth.contains("hop 2: [ledger] is for [bridge] · written on bridge"), "{growth}");
    assert!(growth.find("hop 1:").unwrap() < growth.find("hop 2:").unwrap(), "{growth}");
    for unrelated in ["orchard", "Apple harvest", "[survey]"] {
        assert!(!text.lines().any(|l| l.starts_with("  ") && !l.starts_with("   ") && l.contains(unrelated)), "{unrelated} listed:\n{text}");
    }
    assert!(text.contains("Totals: 3 pages listed, deepest 2 hops, 2 links not followed."), "{text}");
    assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
}

#[test]
fn against_stays_against() {
    let dir = bridge("against");
    let text = relies(&dir, "ledger");
    let ferry = &blocks(&text)["ferry"];
    assert!(ferry.contains("hop 1: [ledger] is against [ferry] · written on ferry"), "{ferry}");
    assert!(!ferry.contains("is for"), "never turned into for: {ferry}");
}

#[test]
fn a_cross_link_or_a_bare_child_is_counted_not_followed() {
    let dir = bridge("cross");
    let text = relies(&dir, "ledger");
    for left in ["[notes]", "[aside]"] {
        assert!(!text.contains(left), "{left} isn't a chain:\n{text}");
    }
    let line: Vec<&str> = text.lines().filter(|l| l.starts_with("Not followed:")).collect();
    assert_eq!(line.len(), 1, "{text}");
    assert!(line[0].contains("2 links at [ledger]") && line[0].contains("1 jump") && line[0].contains("1 child link with no stance"), "{}", line[0]);
}

#[test]
fn other_support_counts_only_for_lines_that_do_not_rest_on_the_page() {
    let dir = library(
        "support",
        &[
            ("ledger", &claim("Ledger", "")),
            ("bridge", &claim("Bridge", "children:\n  - ledger | for\n")),
            ("trade", &claim("Trade", "children:\n  - ledger | for\n")),
            ("survey", &claim("Survey", "")),
            ("growth", &question("Growth", "children:\n  - bridge | for\n  - survey | for\n")),
            ("market", &claim("Market", "children:\n  - bridge | for\n  - trade | for\n")),
        ],
    );
    let pages = blocks(&relies(&dir, "ledger"));
    assert!(pages["growth"].contains("other support: 1 for-line that doesn't rest on [ledger]"), "{}", pages["growth"]);
    assert!(pages["market"].contains("other support: none: every for-line it has rests on [ledger]"), "trade rests on the ledger too: {}", pages["market"]);
    assert!(pages["bridge"].contains("other support: none: every for-line it has rests on [ledger]"), "{}", pages["bridge"]);
}

#[test]
fn a_cycle_ends_and_the_asked_page_never_relies_on_itself() {
    let dir = library(
        "cycle",
        &[
            ("ledger", &claim("Ledger", "children:\n  - east | for\n")),
            ("east", &claim("East", "children:\n  - ledger | for\n  - west | for\n")),
            ("west", &claim("West", "children:\n  - east | for\n")),
        ],
    );
    let text = relies(&dir, "ledger");
    let s = sections(&text);
    assert_eq!(s[1], ("1 HOP".to_string(), vec!["east".to_string()]), "{text}");
    assert_eq!(s[2], ("2 HOPS".to_string(), vec!["west".to_string()]), "{text}");
    assert_eq!(s.len(), 3, "the ledger is never listed as relying on itself:\n{text}");
    assert!(text.contains("Not followed: 1 link at [ledger] (1 link down to its own evidence)."), "{text}");
    let east = relies(&dir, "east");
    assert!(east.contains("Not followed: 2 links at [east] (2 links down to its own evidence)."), "{east}");
    let pages = blocks(&text);
    assert!(pages["east"].contains("its other evidence pages that lead back to [ledger]: none"), "west comes back only through east: {}", pages["east"]);
    assert!(pages["west"].contains("hop 2: [ledger] is for [east]"), "{}", pages["west"]);
}

#[test]
fn two_routes_make_one_entry_with_the_shortest_chain() {
    let dir = library(
        "routes",
        &[
            ("ledger", &claim("Ledger", "")),
            ("bridge", &claim("Bridge", "children:\n  - ledger | for\n")),
            ("trade", &claim("Trade", "children:\n  - ledger | for\n")),
            ("direct", &claim("Direct", "children:\n  - bridge | for\n  - ledger | for\n")),
            ("market", &claim("Market", "children:\n  - trade | for\n  - bridge | for\n")),
        ],
    );
    let text = relies(&dir, "ledger");
    let pages = blocks(&text);
    let direct = &pages["direct"];
    assert_eq!(text.lines().filter(|l| l.starts_with("  Direct [direct] ·")).count(), 1, "{text}");
    assert!(direct.contains("hop 1: [ledger] is for [direct]") && !direct.contains("hop 2:"), "the shortest chain: {direct}");
    assert!(direct.contains("its other evidence pages that lead back to [ledger]: 1"), "{direct}");
    let market = &pages["market"];
    assert!(market.contains("hop 1: [bridge] is for [market]"), "a tie goes to the smaller id: {market}");
    assert!(market.contains("its other evidence pages that lead back to [ledger]: 1"), "{market}");
    assert_eq!(sections(&text)[1].1, ["bridge", "direct", "trade"], "{text}");
}

#[test]
fn nothing_relies_on_it() {
    let dir = bridge("nothing");
    let o = run(&dir, &["relies", "orchard", "--dir", &dir.to_string_lossy()], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let text = out(&o);
    assert_eq!(text.lines().filter(|l| l.starts_with("Nothing relies on [orchard]")).count(), 1, "{text}");
    assert!(!text.contains(" HOP"), "{text}");
}

#[test]
fn runs_repeat_exactly_and_write_nothing() {
    let dir = bridge("stable");
    let before = tree(&dir);
    let first = relies(&dir, "ledger");
    assert_eq!(first, relies(&dir, "ledger"));
    let _ = run(&dir, &["relies", "ledger"], &[("DELVE_DIR", &dir.to_string_lossy())]);
    let _ = run(&dir, &["relies", "nowhere", "--dir", &dir.to_string_lossy()], &[]);
    assert_eq!(before, tree(&dir), "nothing written");
}
