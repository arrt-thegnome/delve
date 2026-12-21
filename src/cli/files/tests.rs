use super::*;
use delve::testdir::TestDir;
use std::cell::RefCell;
use std::fs;
use std::path::Path;

fn arguments(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

/// A library with `w` (`file: used.pdf`) and `loose.pdf`, which no page names.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("cli-files-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/w.md"), "---\ntitle: W\nkind: work\nfile: used.pdf\n---\nText.\n").unwrap();
    fs::write(dir.join("files/used.pdf"), "u").unwrap();
    fs::write(dir.join("files/loose.pdf"), "l").unwrap();
    dir
}

fn parsed(dir: &Path, list: &[&str]) -> Options {
    let mut o = super::super::parse(&arguments(list)).unwrap();
    o.dir = dir.to_path_buf();
    o
}

#[test]
fn trash_sends_an_unlinked_file_through_the_trasher() {
    let dir = library("trash");
    let sent = RefCell::new(Vec::new());
    // The fake moves the file out of files/, as the real trash would.
    let fake = |path: &Path| {
        sent.borrow_mut().push(path.file_name().unwrap().to_string_lossy().into_owned());
        fs::remove_file(path).map_err(|e| e.to_string())
    };
    let lines = run_in(&parsed(&dir, &["files", "trash", "loose.pdf"]), false, &fake).unwrap();
    assert_eq!(lines[0], "Sent loose.pdf to the trash");
    assert!(lines[1].starts_with("files-gone.txt now lists loose.pdf: commit it with git"), "{lines:?}");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(*sent.borrow(), ["loose.pdf"]);
    assert!(!dir.join("files/loose.pdf").exists());
    assert_eq!(delve::files::gone_names(&dir), ["loose.pdf"], "on the trash list");
    // A used one is refused, and nothing reaches the trasher.
    let err = run_in(&parsed(&dir, &["files", "trash", "used.pdf"]), false, &fake).unwrap_err();
    assert!(err.contains("W (file)") && err.contains("take it out of the page first"), "{err}");
    // An agent run: refused before anything is read.
    fs::write(dir.join("files/loose2.pdf"), "l").unwrap();
    let err = run_in(&parsed(&dir, &["files", "trash", "loose2.pdf"]), true, &fake).unwrap_err();
    assert!(err.contains("agent"), "{err}");
    assert_eq!(*sent.borrow(), ["loose.pdf"]);
    assert!(dir.join("files/loose2.pdf").exists() && dir.join("files/used.pdf").exists());
}

#[test]
fn files_parses_its_words_and_who_may_run_them() {
    let dir = library("parse");
    let o = parsed(&dir, &["files", "--unlinked", "--json"]);
    assert_eq!((o.command.as_str(), o.warnings, o.json, o.group()), ("files", true, true, super::super::Command::Files));
    assert!(o.words.is_empty());
    for bad in [&["files", "rename", "a.pdf"][..], &["files", "add"], &["files", "trash"], &["files", "move", "a"], &["files", "add", "a", "--json"], &["files", "--nope"]] {
        assert!(super::super::parse(&arguments(bad)).is_err(), "{bad:?}");
    }
    // The Navigator lists; the changing ones are refused.
    assert!(super::super::read_only_may(true, &parsed(&dir, &["files"])).is_ok());
    for sub in [&["files", "add", "x"][..], &["files", "rename", "a", "b"], &["files", "trash", "a"]] {
        assert!(super::super::read_only_may(true, &parsed(&dir, sub)).unwrap_err().contains("only reads"), "{sub:?}");
    }
    // An agent may list and add in its own folder.
    for sub in [&["files"][..], &["files", "add", "x"]] {
        let o = parsed(&dir, sub);
        assert!(super::super::agent_may_in(Some(o.dir.clone().into_os_string()), &arguments(sub), &o).is_ok(), "{sub:?}");
    }
    assert!(super::super::USAGE.contains("delve files rename OLD NEW"));
}

/// A file no page names but with a highlights file is kept: `delve files`
/// says "highlights only" and doesn't count it unlinked, `--unlinked` and
/// scan's `file-unlinked` leave it out alike, and the JSON says it has
/// highlights (10.2e-2a review).
#[test]
fn a_file_with_highlights_is_not_unlinked_anywhere() {
    let dir = library("highlighted");
    fs::create_dir_all(dir.join("highlights")).unwrap();
    fs::write(dir.join("highlights/loose.pdf.md"), "# Highlights: loose.pdf\n\n- p. 1: Words.\n").unwrap();
    fs::write(dir.join("files/stray.pdf"), "s").unwrap();
    let never = |_: &Path| -> Result<(), String> { panic!("nothing is trashed") };
    let lines = run_in(&parsed(&dir, &["files"]), false, &never).unwrap();
    let loose = lines.iter().find(|l| l.starts_with("loose.pdf")).expect("loose.pdf listed");
    assert!(loose.contains("highlights only: highlights/loose.pdf.md"), "{lines:?}");
    assert!(lines[0].starts_with("stray.pdf") && lines[0].ends_with("unlinked"), "the unlinked one first: {lines:?}");
    assert!(lines.last().unwrap().ends_with(", 1 unlinked"), "{lines:?}");
    let only = run_in(&parsed(&dir, &["files", "--unlinked"]), false, &never).unwrap();
    assert!(only.iter().any(|l| l.starts_with("stray.pdf")) && !only.iter().any(|l| l.starts_with("loose.pdf")), "{only:?}");
    let scan: Vec<String> = delve::graph::load(&dir).warnings.iter().filter(|w| w.kind == "file-unlinked").map(|w| w.page.clone()).collect();
    assert_eq!(scan, ["files/stray.pdf"], "scan and the list agree");
    let json = run_in(&parsed(&dir, &["files", "--json"]), false, &never).unwrap().join("\n");
    let list: serde_json::Value = serde_json::from_str(&json).unwrap();
    let has = |name: &str| list.as_array().unwrap().iter().find(|f| f["name"] == name).map(|f| f["highlights"].clone());
    assert_eq!((has("loose.pdf"), has("stray.pdf")), (Some(true.into()), Some(false.into())), "{json}");
}

/// 10.10b-2b: a kept copy of a web link is listed with its link, isn't
/// unlinked, and the JSON carries the link; renaming or trashing one says
/// the record wants a commit too.
#[test]
fn a_kept_copy_is_listed_with_its_link() {
    let dir = library("kept");
    let link = "https://harbour.example/keepers";
    fs::write(dir.join("files-web.txt"), format!("{link}\tloose.pdf\t2026-12-19\n{link}/2\tused.pdf\t2026-12-19\n")).unwrap();
    let bin = |path: &Path| fs::remove_file(path).map_err(|e| e.to_string());
    let run = |words: &[&str]| run_in(&parsed(&dir, words), false, &bin).unwrap();
    let json = || -> serde_json::Value { serde_json::from_str(&run(&["files", "--json"]).join("\n")).unwrap() };
    assert_eq!(
        run(&["files"]),
        [format!("loose.pdf  1 B  kept copy of {link}"), format!("used.pdf  1 B  used by 1: W (file); kept copy of {link}/2"), "2 files, 2 B, 0 unlinked".to_string()]
    );
    assert_eq!(run(&["files", "--unlinked"]), ["2 files, 2 B, 0 unlinked"]);
    assert_eq!(json()[0]["kept_copy_of"], serde_json::json!([link]));
    for words in [&["files", "rename", "loose.pdf", "keepers.pdf"][..], &["files", "trash", "keepers.pdf"]] {
        let lines = run(words);
        assert!(lines.last().unwrap().contains("files-web.txt") && lines.last().unwrap().contains("commit"), "{lines:?}");
    }
    // A file that is no copy has no such key, and trashing it says nothing
    // of the record.
    fs::write(dir.join("files/plain.pdf"), "p").unwrap();
    let list = json();
    assert!(list[0]["name"] == "plain.pdf" && list[0].get("kept_copy_of").is_none(), "{list}");
    let lines = run(&["files", "trash", "plain.pdf"]);
    assert!(!lines.concat().contains("files-web.txt"), "{lines:?}");
}
