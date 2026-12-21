use super::super::{read_only_may, run_in};
use crate::cli::Options;
use delve::highlights;
use delve::testdir::TestDir;
use std::fs;
use std::path::Path;

/// A library whose `files/` holds the fixture as `f.pdf`.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("cli-highlights-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    delve::pdf::fixture::write(&dir.join("files"), "f.pdf");
    dir
}

fn parsed(list: &[&str]) -> Result<Options, String> {
    crate::cli::parse(&list.iter().map(|a| a.to_string()).collect::<Vec<_>>())
}

fn run_on(dir: &Path, list: &[&str]) -> Result<Vec<String>, String> {
    let mut o = parsed(list)?;
    o.dir = dir.to_path_buf();
    run_in(&o)
}

/// Case 11: add one and see it listed, found or not, as lines and as JSON.
#[test]
fn highlight_adds_one_and_highlights_lists_them() {
    let dir = library("list");
    let none = run_on(&dir, &["pdf", "f.pdf", "highlights"]).unwrap();
    assert!(none.join("\n").contains("no highlights"), "{none:?}");
    let said = run_on(&dir, &["pdf", "f.pdf", "highlight", "--page", "2", "the", "BLACKMAIL", "letters"]).unwrap();
    assert!(said.iter().any(|l| l.contains("- p. 1 (2): The blackmail letters") && l.contains("highlights/f.pdf.md")), "{said:?}");
    // A hand-written line whose words aren't on its page, and one that can't be read.
    let file = highlights::path(&dir, "f.pdf");
    let mut text = fs::read_to_string(&file).unwrap();
    text.push_str("- p. 2 (3): Lantern keepers\n- p. what\n");
    fs::write(&file, text).unwrap();
    let lines = run_on(&dir, &["pdf", "f.pdf", "highlights"]).unwrap();
    let found = lines.iter().find(|l| l.contains("The blackmail letters")).unwrap();
    assert!(found.contains("p. 1 (2)") && found.contains("found") && !found.contains("not found"), "{lines:?}");
    let missing = lines.iter().find(|l| l.contains("Lantern keepers")).unwrap();
    assert!(missing.contains("p. 2 (3)") && missing.contains("not found"), "{lines:?}");
    let all = lines.join("\n");
    assert!(all.contains("2 highlights: 1 found, 1 not found") && all.contains("1 line"), "{all}");

    let json = run_on(&dir, &["pdf", "f.pdf", "highlights", "--json"]).unwrap().join("\n");
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let first = &value["highlights"][0];
    assert_eq!((first["page"].as_u64(), first["label"].as_str(), first["found"].as_bool(), first["quote"].as_str()), (Some(2), Some("1"), Some(true), Some("The blackmail letters")), "{json}");
    assert_eq!((value["highlights"][1]["found"].as_bool(), value["found"].as_u64(), value["not_found"].as_u64()), (Some(false), Some(1), Some(1)), "{json}");
    assert_eq!(value["unreadable"][0]["line"].as_u64(), Some(5), "{json}");
}

/// Case 11: each refusal exits non-zero with its sentence, changing nothing;
/// FILE must be a name in files/.
#[test]
fn highlight_refuses_in_words() {
    let dir = library("refuse");
    let file = highlights::path(&dir, "f.pdf");
    for (list, says) in [
        (&["pdf", "f.pdf", "highlight", "--page", "0", "Lantern"][..], "--page"),
        (&["pdf", "f.pdf", "highlight", "--page", "4", "Lantern"], "no page 4"),
        (&["pdf", "f.pdf", "highlight", "--page", "2"], "words"),
        (&["pdf", "f.pdf", "highlight", "Lantern"], "--page"),
        (&["pdf", "f.pdf", "highlight", "--page", "2", "Closing", "words"], "isn't on page 2"),
        (&["pdf", "nothere.pdf", "highlight", "--page", "2", "Lantern"], "nothere.pdf"),
        (&["pdf", "nothere.pdf", "highlights"], "nothere.pdf"),
        (&["pdf", "/some/where/x.pdf", "highlights"], "files/"),
    ] {
        let err = run_on(&dir, list).unwrap_err();
        assert!(err.contains(says), "{list:?}: {err}");
        assert!(!file.exists(), "{list:?}: nothing written");
    }
    run_on(&dir, &["pdf", "f.pdf", "highlight", "--page", "2", "Lantern", "keepers"]).unwrap();
    let before = fs::read(&file).unwrap();
    let err = run_on(&dir, &["pdf", "f.pdf", "highlight", "--page", "2", "lantern", "keepers"]).unwrap_err();
    assert!(err.contains("already highlighted"), "{err}");
    assert_eq!(fs::read(&file).unwrap(), before);
}

/// The Navigator may neither list nor add highlights.
#[test]
fn the_navigator_may_not_list_or_add_highlights() {
    for list in [&["pdf", "a.pdf", "highlights"][..], &["pdf", "a.pdf", "highlight", "--page", "1", "w"]] {
        let o = parsed(list).unwrap();
        let err = read_only_may(true, &o).unwrap_err();
        assert!(err.contains("highlight"), "{list:?}: {err}");
        assert!(read_only_may(false, &o).is_ok());
    }
}
