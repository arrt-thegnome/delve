//! The kept-copies record, `files-web.txt` (10.10b-2b): its text, finding
//! a copy, and what scan, a rename and a trash do with it. Recording one
//! (`web::keep::record`) is tested in `web/keep_gaps_tests.rs`.

use super::tests::library;
use super::*;
use std::fs;

const LINK: &str = "https://harbour.example/keepers";
const OTHER: &str = "https://harbour.example/log?page=2#tides";

fn record(dir: &Path) -> String {
    fs::read_to_string(dir.join("files-web.txt")).unwrap_or_default()
}

fn write_record(dir: &Path, text: &str) {
    fs::write(dir.join("files-web.txt"), text).unwrap();
}

/// A trash that only removes the file.
fn bin(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| e.to_string())
}

fn copy(link: &str, name: &str, day: &str) -> Copy {
    Copy { link: link.into(), name: name.into(), day: day.into() }
}

/// Case 1: a line comes and goes, sorted by link; nothing changed is None,
/// never a tidy-up.
#[test]
fn the_records_text_changes_only_when_a_copy_does() {
    let (a, b) = (format!("{LINK}\tkeepers.pdf\t2026-11-30\n"), format!("{OTHER}\tlog.pdf\t2026-12-01\n"));
    let (keepers, log) = (copy(LINK, "keepers.pdf", "2026-11-30"), copy(OTHER, "log.pdf", "2026-12-01"));
    assert_eq!(kept::reworked("", &[log.clone(), keepers.clone()], &[]).as_deref(), Some(format!("{a}{b}").as_str()));
    assert_eq!(kept::reworked(&b, std::slice::from_ref(&keepers), &[]).as_deref(), Some(format!("{a}{b}").as_str()));
    assert_eq!(kept::reworked(&format!("{a}{b}"), &[], &["log.pdf"]).as_deref(), Some(a.as_str()));
    let untidy = format!("{b}\n{}", a.trim_end());
    assert_eq!(kept::reworked(&untidy, &[], &[]), None);
    assert_eq!(kept::reworked(&untidy, &[], &["none.pdf"]), None);
    // One copy a link: the line there stays.
    assert_eq!(kept::reworked(&untidy, &[copy(LINK, "new.pdf", "2026-12-19")], &[]), None);
    for link in ["https://a.example/\tx", "https://a.example/\nx", "https://a.example/\rx"] {
        assert_eq!(kept::reworked(&untidy, &[copy(link, "x.pdf", "2026-12-19")], &[]), None, "{link:?}");
    }
}

/// A change keeps what it can't read (git's merge marks, a line half
/// written by hand), after the copies; of two lines for a link, the first.
#[test]
fn a_change_keeps_the_lines_it_cant_read() {
    let text = format!("<<<<<<< HEAD\n{OTHER}\tlog.pdf\n=======\n{OTHER}\tlate.pdf\t2026-12-02\n>>>>>>> theirs\n");
    let after = kept::reworked(&text, &[copy(LINK, "keepers.pdf", "2026-11-30")], &[]).unwrap();
    assert_eq!(after, format!("{LINK}\tkeepers.pdf\t2026-11-30\n{OTHER}\tlog.pdf\n<<<<<<< HEAD\n=======\n>>>>>>> theirs\n"));
    assert_eq!(kept::renamed(&text, "log.pdf", "tides.pdf").unwrap().lines().next(), Some(format!("{OTHER}\ttides.pdf").as_str()));
    assert_eq!(kept::renamed(&text, "none.pdf", "x.pdf"), None);
}

/// Case 2: a copy is found by the link as written; a line that can't be
/// one is skipped, its neighbours read.
#[test]
fn a_copy_is_found_by_its_link_as_written() {
    let dir = library("kept-find", &[], &[]);
    assert!(copies(&dir).is_empty() && copy_of(&dir, LINK).is_none(), "no record, no copies");
    write_record(
        &dir,
        &format!("{LINK}\tkeepers.pdf\t2026-11-30\r\nhttps://a.example/x\t.hidden\t2026-12-01\nftp://a.example/x\tx.pdf\t2026-12-01\n{LINK}/alone\n\n{OTHER}\tlog.pdf\t2026-12-01\n"),
    );
    assert_eq!(copies(&dir), [copy(LINK, "keepers.pdf", "2026-11-30"), copy(OTHER, "log.pdf", "2026-12-01")]);
    assert_eq!(copy_of(&dir, &format!("  {LINK} ")), Some(copy(LINK, "keepers.pdf", "2026-11-30")));
    assert_eq!(copy_of(&dir, OTHER).unwrap().name, "log.pdf");
    for link in ["http://harbour.example/keepers", "https://harbour.example/keepers/", "https://harbour.example/keepers#top", "https://harbour.example/log?page=2", "https://harbour.example/log?page=2#ebb", "https://a.example/x", "ftp://a.example/x", ""] {
        assert_eq!(copy_of(&dir, link), None, "{link}");
    }
    assert_eq!(parse_kept(&record(&dir)).unreadable.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [2, 3, 4]);
}

/// Case 5: a file only the record names is in use; a line whose file isn't
/// here warns; a line that can't be read is a problem with its number.
#[test]
fn scan_reads_the_record() {
    let dir = library("kept-scan", &[], &["keepers.pdf", "stray.pdf"]);
    write_record(
        &dir,
        &format!("{LINK}\tkeepers.pdf\t2026-12-19\n{OTHER}\tlog.pdf\t2026-12-19\nftp://a.example/x\tx.pdf\t2026-12-19\n\nhttps://a.example/y\t../y.pdf\t2026-12-19\nhttps://a.example/z\n"),
    );
    let graph = crate::graph::load(&dir);
    let of = |kind: &str| -> Vec<(String, String)> { graph.warnings.iter().filter(|w| w.kind == kind).map(|w| (w.page.clone(), w.other.clone())).collect() };
    assert_eq!(of("file-unlinked"), [("files/stray.pdf".to_string(), String::new())]);
    assert_eq!(of("file-missing"), [("files-web.txt".to_string(), "log.pdf".to_string())]);
    assert!(graph.warnings.iter().any(|w| w.other == "log.pdf" && w.text.contains(OTHER)), "{:?}", graph.warnings);
    let said: Vec<&String> = graph.problems.iter().filter(|p| p.contains("files-web.txt")).collect();
    assert_eq!(said.len(), 3, "{said:?}");
    for (said, line) in said.iter().zip([3, 5, 6]) {
        assert!(said.starts_with(&format!("files-web.txt line {line}: ")), "{said}");
    }
}

/// Case 6: a rename takes the record along, and one undo puts the file,
/// the pages and the record back.
#[test]
fn a_rename_rewrites_the_records_line() {
    let page = "---\ntitle: W\nkind: work\nfile: keepers.pdf\n---\nText.\n";
    let dir = library("kept-rename", &[("w", page)], &["keepers.pdf"]);
    let before = format!("{LINK}\tkeepers.pdf\t2026-11-30\n{OTHER}\tlog.pdf\t2026-12-01\n");
    write_record(&dir, &before);
    let (change, titles) = rename(&crate::graph::load(&dir), &dir, "keepers.pdf", "harbour.pdf").unwrap();
    assert_eq!(titles, ["W"]);
    assert_eq!(record(&dir), before.replace("keepers.pdf", "harbour.pdf"), "its day and the other line stay");
    assert!(change.paths().contains(&dir.join("files-web.txt")), "handed to sync");
    change.undo().unwrap();
    assert_eq!(record(&dir), before);
    assert!(files_dir(&dir).join("keepers.pdf").is_file() && !files_dir(&dir).join("harbour.pdf").exists());
    assert_eq!(fs::read_to_string(dir.join("pages/w.md")).unwrap(), page);
    assert!(gone_names(&dir).is_empty());
}

/// A name a line can't hold (a tab or a line break in it) never reaches
/// the record: not added, and a kept copy isn't renamed to one, with the
/// file, the pages and the record as they were.
#[test]
fn a_name_a_line_cant_hold_never_reaches_the_record() {
    for name in ["a\tb.pdf", "a\nb.pdf", "a\rb.pdf"] {
        assert_eq!(kept::reworked("", &[copy(LINK, name, "2026-11-30")], &[]), None, "{name:?}");
        let before = format!("{LINK}\tkeepers.pdf\t2026-11-30\n");
        assert_eq!(kept::renamed(&before, "keepers.pdf", name), None, "{name:?}");
        let page = "---\ntitle: W\nkind: work\nfile: keepers.pdf\n---\nText.\n";
        let dir = library("kept-rename-tab", &[("w", page)], &["keepers.pdf"]);
        write_record(&dir, &before);
        let error = rename(&crate::graph::load(&dir), &dir, "keepers.pdf", name).unwrap_err();
        assert!(error.contains("nothing was renamed") && error.contains("files-web.txt"), "{error}");
        assert_eq!(record(&dir), before);
        assert_eq!(kept::copy_of(&dir, LINK).unwrap().name, "keepers.pdf");
        assert!(files_dir(&dir).join("keepers.pdf").is_file() && !files_dir(&dir).join(name).exists());
        assert_eq!(fs::read_to_string(dir.join("pages/w.md")).unwrap(), page);
        assert!(gone_names(&dir).is_empty());
    }
}

/// Case 6: a file the record doesn't name leaves it alone, untidy or not,
/// and never makes one.
#[test]
fn a_rename_of_another_file_leaves_the_record() {
    let dir = library("kept-rename-other", &[], &["a.pdf"]);
    let untidy = format!("{OTHER}\tlog.pdf\t2026-12-01\r\n\n{LINK}\tkeepers.pdf\t2026-11-30");
    write_record(&dir, &untidy);
    let (change, _) = rename(&crate::graph::load(&dir), &dir, "a.pdf", "b.pdf").unwrap();
    assert_eq!(record(&dir), untidy);
    assert!(!change.paths().contains(&dir.join("files-web.txt")));
    let dir = library("kept-rename-none", &[], &["a.pdf"]);
    rename(&crate::graph::load(&dir), &dir, "a.pdf", "b.pdf").unwrap();
    assert!(!dir.join("files-web.txt").exists());
}

/// Case 6: a file only the record names can go, its line with it in one
/// change.
#[test]
fn trash_takes_the_records_line_off() {
    let dir = library("kept-trash", &[], &["keepers.pdf", "log.pdf"]);
    let before = format!("{LINK}\tkeepers.pdf\t2026-11-30\n{OTHER}\tlog.pdf\t2026-12-01\n");
    write_record(&dir, &before);
    let change = trash_unused(&crate::graph::load(&dir), &dir, &["keepers.pdf".into()], &bin).unwrap().expect("the lists changed");
    assert_eq!(record(&dir), format!("{OTHER}\tlog.pdf\t2026-12-01\n"));
    assert_eq!(gone_names(&dir), ["keepers.pdf"]);
    assert_eq!(change.paths().len(), 2, "{:?}", change.paths());
    change.undo().unwrap();
    assert_eq!(record(&dir), before);
    assert!(gone_names(&dir).is_empty());
}

/// Case 6: a page's file is refused as today, though the record names it.
#[test]
fn trash_still_refuses_a_pages_file_the_record_names() {
    let dir = library("kept-trash-used", &[("w", "---\ntitle: W\nkind: work\nfile: keepers.pdf\n---\n")], &["keepers.pdf"]);
    let before = format!("{LINK}\tkeepers.pdf\t2026-11-30\n");
    write_record(&dir, &before);
    let error = trash_unused(&crate::graph::load(&dir), &dir, &["keepers.pdf".into()], &bin).unwrap_err();
    assert_eq!(error, "nothing was trashed: keepers.pdf is used by W (file): take it out of the page first");
    assert_eq!(record(&dir), before);
    assert!(files_dir(&dir).join("keepers.pdf").is_file() && gone_names(&dir).is_empty());
}

/// 10.10b-2d-3, case 3: with only a kept copy's file missing, scan's
/// summary line for it reads right, and the copy's own warning is as it was.
#[test]
fn scans_summary_reads_right_for_a_missing_copy() {
    let dir = library("kept-summary", &[], &["here.pdf"]);
    write_record(&dir, &format!("{LINK}\tkeepers.pdf\t2026-12-19\n{OTHER}\there.pdf\t2026-12-19\n"));
    let graph = crate::graph::load(&dir);
    let said: Vec<(&str, &str)> = graph.warnings.iter().filter(|w| w.kind.starts_with("file-")).map(|w| (w.kind, w.text.as_str())).collect();
    assert_eq!(said, [("file-missing", format!("the copy of {LINK} isn't in files/ on this machine").as_str())]);
    let summary = crate::graph::WARNING_KINDS.iter().find(|(kind, _)| *kind == "file-missing").unwrap().1;
    assert_eq!(summary, "names with no file in files/ here (file:, ![[ ]] or files-web.txt)");
}
