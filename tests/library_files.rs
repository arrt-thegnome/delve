//! A library's files (10.2a): one flat `files/` folder beside `pages/`,
//! named by a work's `file:` line and by `![[name]]` in a page's text,
//! checked by the real `delve scan` on a throwaway library.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library: `w` (a work, `file: w.pdf`) and `e` (`![[pic.png]]`), both
/// files there; `m1` (`file: gone.pdf`) and `m2` (`![[nothing.png]]`),
/// neither there; and `files/stray.pdf`, which no page names.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("files-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let page = |id: &str, text: &str| fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    page("w", "---\ntitle: W\nkind: work\nfile: w.pdf\nsources:\n  - The book itself (read: full)\n---\nThe work.\n");
    page("e", "---\ntitle: E\n---\nThe photo: ![[pic.png]], and [[W]].\n");
    page("m1", "---\ntitle: M1\nkind: work\nfile: gone.pdf\n---\nNo copy here.\n");
    page("m2", "---\ntitle: M2\n---\nSee ![[nothing.png]].\n");
    for file in ["w.pdf", "pic.png", "stray.pdf"] {
        fs::write(dir.join("files").join(file), "bytes").unwrap();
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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `delve scan --json`, and whether it passed.
fn scan(dir: &Path) -> (serde_json::Value, bool) {
    let o = delve_in(dir, &["scan", "--json"]);
    (serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", text(&o.stdout), text(&o.stderr))), o.status.success())
}

/// The warnings of these kinds, as (kind, page, other).
fn warned(report: &serde_json::Value, kinds: &[&str]) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = report["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| kinds.contains(&w["kind"].as_str().unwrap()))
        .map(|w| {
            assert!(w["text"].as_str().is_some_and(|t| !t.is_empty()), "{w}");
            (w["kind"].as_str().unwrap().into(), w["page"].as_str().unwrap().into(), w["other"].as_str().unwrap().into())
        })
        .collect();
    out.sort();
    out
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git").args(args).current_dir(dir).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success();
    assert!(ok, "git {args:?}");
}

const FILE_KINDS: [&str; 3] = ["file-missing", "file-unlinked", "files-not-ignored"];

#[test]
fn scan_warns_on_missing_and_unlinked_files_and_passes() {
    let dir = library("warn");
    let (report, passed) = scan(&dir);
    assert!(passed, "a missing file is a warning, not a problem: {}", report["problems"]);
    assert!(report["problems"].as_array().unwrap().is_empty(), "{}", report["problems"]);
    let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(warned(&report, &FILE_KINDS), [s("file-missing", "m1", "gone.pdf"), s("file-missing", "m2", "nothing.png"), s("file-unlinked", "files/stray.pdf", "")]);
    // The work's copy reads into the page.
    let w = report["thoughts"].as_array().unwrap().iter().find(|t| t["id"] == "w").unwrap();
    assert_eq!(w["file"], "w.pdf");
    // `--warnings` lists them one a line, and counts them.
    let o = delve_in(&dir, &["scan", "--warnings"]);
    let listed = text(&o.stdout);
    assert!(listed.lines().any(|l| l.starts_with("file-missing") && l.contains("m2") && l.contains("nothing.png")), "{listed}");
    assert!(listed.lines().any(|l| l.starts_with("file-unlinked") && l.contains("files/stray.pdf")), "{listed}");
    assert!(o.status.success());
}

#[test]
fn no_files_folder_warns_only_of_missing_files() {
    let dir = library("no-folder");
    fs::remove_dir_all(dir.join("files")).unwrap();
    let (report, passed) = scan(&dir);
    assert!(passed);
    let kinds: Vec<String> = warned(&report, &FILE_KINDS).into_iter().map(|w| w.0).collect();
    assert_eq!(kinds, ["file-missing", "file-missing", "file-missing", "file-missing"], "w.pdf, pic.png, gone.pdf, nothing.png");
}

#[test]
fn a_name_that_isnt_flat_is_a_problem() {
    let dir = library("bad");
    fs::write(dir.join("pages/b1.md"), "---\ntitle: B1\nkind: work\nfile: ../x.pdf\n---\nUp a folder.\n").unwrap();
    fs::write(dir.join("pages/b2.md"), "---\ntitle: B2\n---\nIn a folder: ![[a/b.png]].\n").unwrap();
    let (report, passed) = scan(&dir);
    assert!(!passed);
    let problems: Vec<String> = report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
    assert!(problems.iter().any(|p| p.contains("pages/b1.md") && p.contains("../x.pdf")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("pages/b2.md") && p.contains("a/b.png")), "{problems:?}");
    assert_eq!(problems.len(), 2, "{problems:?}");
    // A name that can never resolve isn't also missing.
    assert!(!warned(&report, &["file-missing"]).iter().any(|w| w.1 == "b1" || w.1 == "b2"));
}

#[test]
fn files_not_ignored_by_git_is_a_warning() {
    let dir = library("git");
    git(&dir, &["init", "-q"]);
    let (report, passed) = scan(&dir);
    assert!(passed);
    assert_eq!(warned(&report, &["files-not-ignored"]).len(), 1, "{}", report["warnings"]);
    fs::write(dir.join(".gitignore"), "files/\n").unwrap();
    let (report, _) = scan(&dir);
    assert!(warned(&report, &["files-not-ignored"]).is_empty(), "{}", report["warnings"]);
    // `delve init` ignores it already.
    let new = TestDir::unmade("files-init");
    let mut init = Command::new(env!("CARGO_BIN_EXE_delve"));
    init.arg("init").arg(&*new);
    common::isolate(&mut init);
    let o = init.output().unwrap();
    assert!(o.status.success(), "{}", text(&o.stderr));
    let (report, passed) = scan(&new);
    assert!(passed && warned(&report, &FILE_KINDS).is_empty(), "{}", report["warnings"]);
}

#[test]
fn a_write_keeps_the_file_line() {
    let dir = library("write");
    let o = delve_in(&dir, &["where", "w", "Leiden"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let after = fs::read_to_string(dir.join("pages/w.md")).unwrap();
    assert_eq!(after, "---\ntitle: W\nkind: work\nwhere: Leiden\nfile: w.pdf\nsources:\n  - The book itself (read: full)\n---\nThe work.\n");
}
