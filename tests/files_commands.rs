//! `delve files` and its `add`, `rename` and `trash` (10.2a-2), run on the
//! real `delve` against throwaway libraries. Trashing a file for real is
//! tested in `src/files/tests.rs` with the trash swapped for a fake, so no
//! test here ever reaches the system trash: here only the refusals, which
//! write nothing.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

const P2: &str = "---\ntitle: Notes\n---\nOne ![[a.pdf]] and two ![[a.pdf]].\n![[a.pdf.bak]] and `![[a.pdf]]` stay.\n";
const P1: &str = "---\ntitle: The Work\nkind: work\nfile: a.pdf\nsources:\n  - The book (read: full)\n---\nIts text.\n";

/// A library: `w` (a work, `file: a.pdf`) and `e` (`![[a.pdf]]` in its
/// text) both use `a.pdf`; `stray.pdf` and `z.png` no page names.
fn listing(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("files-cmd-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/w.md"), "---\ntitle: W\nkind: work\nfile: a.pdf\n---\nThe work.\n").unwrap();
    fs::write(dir.join("pages/e.md"), "---\ntitle: E\n---\nSee ![[a.pdf]].\n").unwrap();
    fs::write(dir.join("files/a.pdf"), "bytes").unwrap();
    fs::write(dir.join("files/stray.pdf"), "123").unwrap();
    fs::write(dir.join("files/z.png"), "1").unwrap();
    dir
}

/// A library for rename and trash: `p1` (`file: a.pdf`) and `p2` (two
/// `![[a.pdf]]`, one `![[a.pdf.bak]]`, one in code); `b-taken.pdf` and
/// `a.pdf.bak` sit beside `a.pdf`, and `loose.pdf` no page names.
fn renaming(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("files-cmd-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/p1.md"), P1).unwrap();
    fs::write(dir.join("pages/p2.md"), P2).unwrap();
    for file in ["a.pdf", "b-taken.pdf", "a.pdf.bak", "loose.pdf"] {
        fs::write(dir.join("files").join(file), file).unwrap();
    }
    dir
}

fn delve_in(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
    for (k, v) in env {
        command.env(k, v);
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

/// Every file under `dir`, with its bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(path.strip_prefix(dir).unwrap().to_path_buf(), fs::read(&path).unwrap());
            }
        }
    }
    files
}

#[test]
fn files_lists_unlinked_first_then_by_name() {
    let dir = listing("list");
    let o = delve_in(&dir, &["files"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = out(&o);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert!(lines[0].starts_with("stray.pdf") && lines[0].contains("unlinked"), "{text}");
    assert!(lines[1].starts_with("z.png") && lines[1].contains("unlinked"), "{text}");
    assert!(lines[2].starts_with("a.pdf") && lines[2].contains("used by 2: ") && lines[2].contains("W (file)") && lines[2].contains("E (in text)"), "{text}");
    assert!(lines[3].starts_with("3 files") && lines[3].contains("2 unlinked"), "{text}");
}

#[test]
fn files_unlinked_lists_only_those() {
    let dir = listing("unlinked");
    let o = delve_in(&dir, &["files", "--unlinked"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let text = out(&o);
    assert!(text.contains("stray.pdf") && text.contains("z.png"), "{text}");
    assert!(!text.contains("a.pdf"), "{text}");
}

#[test]
fn files_json_names_who_uses_each() {
    let dir = listing("json");
    let o = delve_in(&dir, &["files", "--json"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let list: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    let list = list.as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["stray.pdf", "z.png", "a.pdf"]);
    assert_eq!(list[0]["size"], 3);
    assert_eq!(list[0]["used_by"], serde_json::json!([]));
    assert_eq!(list[2]["size"], 5);
    let mut used: Vec<(String, String, String)> = list[2]["used_by"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| (u["page"].as_str().unwrap().into(), u["title"].as_str().unwrap().into(), u["how"].as_str().unwrap().into()))
        .collect();
    used.sort();
    let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(used, [s("e", "E", "in text"), s("w", "W", "file")]);
}

#[test]
fn files_is_read_only_and_the_navigator_may_run_it() {
    let dir = listing("read-only");
    let before = snapshot(&dir);
    let o = delve_in(&dir, &["files"], &[("DELVE_READ_ONLY", "1")]);
    assert!(o.status.success(), "the Navigator may list files: {}", err(&o));
    let o = delve_in(&dir, &["files", "--json"], &[("DELVE_READ_ONLY", "1")]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(snapshot(&dir), before, "files writes nothing");
    // The changing ones aren't the Navigator's.
    let src = TestDir::new("files-cmd-ro-src");
    fs::write(src.join("new.pdf"), "new").unwrap();
    for args in [vec!["files", "add", src.join("new.pdf").to_str().unwrap()], vec!["files", "rename", "a.pdf", "b.pdf"], vec!["files", "trash", "stray.pdf"]] {
        let o = delve_in(&dir, &args, &[("DELVE_READ_ONLY", "1")]);
        assert!(!o.status.success(), "{args:?} under the Navigator");
        assert!(err(&o).contains("only reads"), "{args:?}: {}", err(&o));
    }
    assert_eq!(snapshot(&dir), before);
}

#[test]
fn files_add_copies_and_never_moves() {
    let dir = listing("add");
    let src = TestDir::new("files-cmd-add-src");
    fs::create_dir_all(src.join("in/sub")).unwrap();
    fs::create_dir_all(src.join("other")).unwrap();
    fs::write(src.join("in/report.pdf"), "first").unwrap();
    fs::write(src.join("other/report.pdf"), "second, different").unwrap();
    fs::write(src.join("in/x.pdf"), "x").unwrap();
    fs::write(src.join("in/.dot.pdf"), "dot").unwrap();
    let path = |p: &str| src.join(p).to_str().unwrap().to_string();

    let o = delve_in(&dir, &["files", "add", &path("in/report.pdf")], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("report.pdf"), "{}", out(&o));
    assert_eq!(fs::read(dir.join("files/report.pdf")).unwrap(), b"first");
    assert!(src.join("in/report.pdf").is_file(), "the original stays");

    let o = delve_in(&dir, &["files", "add", &path("in/report.pdf")], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("already there"), "{}", out(&o));
    assert!(!dir.join("files/report-2.pdf").exists());

    let o = delve_in(&dir, &["files", "add", &path("other/report.pdf")], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("report-2.pdf"), "{}", out(&o));
    assert_eq!(fs::read(dir.join("files/report-2.pdf")).unwrap(), b"second, different");
    assert_eq!(fs::read(dir.join("files/report.pdf")).unwrap(), b"first");

    // Path parts are dropped; a leading dot too.
    let o = delve_in(&dir, &["files", "add", &path("in/sub/../x.pdf"), &path("in/.dot.pdf")], &[]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(fs::read(dir.join("files/x.pdf")).unwrap(), b"x");
    assert_eq!(fs::read(dir.join("files/dot.pdf")).unwrap(), b"dot");

    let before = snapshot(&dir);
    let o = delve_in(&dir, &["files", "add", &path("in/missing.pdf")], &[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("missing.pdf"), "named in words: {}", err(&o));
    assert_eq!(snapshot(&dir), before, "a missing PATH writes nothing");
}

#[test]
fn files_rename_rewrites_every_line_naming_it() {
    let dir = renaming("rename");
    let o = delve_in(&dir, &["files", "rename", "a.pdf", "b.pdf"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(!dir.join("files/a.pdf").exists());
    assert_eq!(fs::read_to_string(dir.join("files/b.pdf")).unwrap(), "a.pdf");
    assert_eq!(fs::read_to_string(dir.join("pages/p1.md")).unwrap(), P1.replace("file: a.pdf", "file: b.pdf"));
    assert_eq!(fs::read_to_string(dir.join("pages/p2.md")).unwrap(), "---\ntitle: Notes\n---\nOne ![[b.pdf]] and two ![[b.pdf]].\n![[a.pdf.bak]] and `![[a.pdf]]` stay.\n");
    let said = out(&o);
    assert!(said.contains("The Work") && said.contains("Notes"), "names the pages it rewrote: {said}");
}

#[test]
fn files_rename_refusals_write_nothing() {
    let dir = renaming("rename-refused");
    let before = snapshot(&dir);
    let log = TestDir::new("files-cmd-agent-log");
    let log = log.join("written.log");
    type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)], &'a str);
    let cases: [Case; 5] = [
        (&["nope.pdf", "x.pdf"], &[], "nope.pdf"),
        (&["a.pdf", "b-taken.pdf"], &[], "b-taken.pdf"),
        (&["a.pdf", "../c.pdf"], &[], "../c.pdf"),
        (&["a.pdf", "a.pdf"], &[], "a.pdf"),
        (&["a.pdf", "c.pdf"], &[("DELVE_AGENT_LOG", log.to_str().unwrap())], "agent"),
    ];
    for (words, env, named) in cases {
        let mut args = vec!["files", "rename"];
        args.extend_from_slice(words);
        let o = delve_in(&dir, &args, env);
        assert!(!o.status.success(), "{words:?} should be refused");
        assert!(err(&o).contains(named), "{words:?}: {}", err(&o));
        assert_eq!(snapshot(&dir), before, "{words:?} wrote something");
    }
}

#[test]
fn files_trash_refuses_a_used_file_and_an_agent_run() {
    let dir = renaming("trash-refused");
    let before = snapshot(&dir);
    let o = delve_in(&dir, &["files", "trash", "a.pdf"], &[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("The Work") && err(&o).contains("take it out of the page first"), "{}", err(&o));
    assert_eq!(snapshot(&dir), before);
    let log = TestDir::new("files-cmd-trash-log");
    let log = log.join("written.log");
    let o = delve_in(&dir, &["files", "trash", "loose.pdf"], &[("DELVE_AGENT_LOG", log.to_str().unwrap())]);
    assert!(!o.status.success());
    assert!(err(&o).contains("agent"), "{}", err(&o));
    assert_eq!(snapshot(&dir), before);
}

// ---- part 2: the trash list (files-gone.txt), rename's other forms ----

/// The trash list's names, checking each line is NAME<TAB>YYYY-MM-DD and
/// the file ends with a newline.
fn gone_names(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join("files-gone.txt")).unwrap_or_default();
    assert!(text.is_empty() || text.ends_with('\n'), "the list ends with a newline: {text:?}");
    text.lines()
        .map(|l| {
            let (name, day) = l.split_once('\t').unwrap_or_else(|| panic!("NAME<TAB>DAY: {l:?}"));
            let shaped = day.len() == 10 && day.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
            assert!(shaped, "a day: {day:?}");
            name.to_string()
        })
        .collect()
}

#[test]
fn files_rename_lists_the_old_name_and_a_rename_back_takes_it_off() {
    let dir = renaming("rename-gone");
    let o = delve_in(&dir, &["files", "rename", "a.pdf", "b.pdf"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(gone_names(&dir), ["a.pdf"], "the old name goes on the list");
    let o = delve_in(&dir, &["files", "rename", "b.pdf", "a.pdf"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(gone_names(&dir), ["b.pdf"], "renaming back to a listed name takes it off");
}

#[test]
fn files_add_takes_a_listed_name_off_and_an_agent_run_commits_the_list() {
    let dir = listing("add-gone");
    fs::write(dir.join("files-gone.txt"), "keep.pdf\t2026-12-01\nx.pdf\t2026-12-02\n").unwrap();
    let src = TestDir::new("files-cmd-add-gone-src");
    fs::write(src.join("x.pdf"), "x back").unwrap();
    fs::write(src.join("y.pdf"), "y").unwrap();
    let log = TestDir::new("files-cmd-add-gone-log");
    fs::write(log.join("request.json"), r#"{"mode":"free"}"#).unwrap();
    let log = log.join("written.log");
    let agent = [("DELVE_AGENT_LOG", log.to_str().unwrap())];

    // A name not on the list leaves the list alone.
    let o = delve_in(&dir, &["files", "add", src.join("y.pdf").to_str().unwrap()], &agent);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(fs::read_to_string(dir.join("files-gone.txt")).unwrap(), "keep.pdf\t2026-12-01\nx.pdf\t2026-12-02\n");
    assert!(!fs::read_to_string(&log).unwrap_or_default().contains("files-gone.txt"));

    // Bringing a listed name back is deliberate: it comes off the list, and
    // the run's log names the list so Delve commits it with the pages.
    let o = delve_in(&dir, &["files", "add", src.join("x.pdf").to_str().unwrap()], &agent);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(fs::read(dir.join("files/x.pdf")).unwrap(), b"x back");
    assert_eq!(fs::read_to_string(dir.join("files-gone.txt")).unwrap(), "keep.pdf\t2026-12-01\n");
    let logged = fs::read_to_string(&log).unwrap_or_default();
    assert!(logged.lines().any(|l| l == format!("wrote\t{}", dir.join("files-gone.txt").display())), "{logged}");
}

/// Parent's review of 10.2a-2: by hand, an add that takes a name off the
/// list says to commit the list, or other machines keep trashing the file.
#[test]
fn files_add_by_hand_says_to_commit_the_list() {
    let dir = listing("add-gone-hand");
    fs::write(dir.join("files-gone.txt"), "x.pdf\t2026-12-02\n").unwrap();
    let src = TestDir::new("files-cmd-add-gone-hand-src");
    fs::write(src.join("x.pdf"), "x back").unwrap();
    let o = delve_in(&dir, &["files", "add", src.join("x.pdf").to_str().unwrap()], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("commit it with git"), "{}", out(&o));
}

#[test]
fn files_rename_rewrites_quoted_and_indented_file_lines() {
    let dir = renaming("rename-quoted");
    let pages = [
        ("q1", "---\ntitle: Double\nfile: \"a.pdf\"\n---\nx\n", "---\ntitle: Double\nfile: \"b.pdf\"\n---\nx\n"),
        ("q2", "---\ntitle: Single\nfile: 'a.pdf'\n---\nx\n", "---\ntitle: Single\nfile: 'b.pdf'\n---\nx\n"),
        ("q3", "---\ntitle: Indented\n  file:   a.pdf  \n---\nx\n", "---\ntitle: Indented\n  file: b.pdf\n---\nx\n"),
    ];
    for (id, before, _) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), before).unwrap();
    }
    let o = delve_in(&dir, &["files", "rename", "a.pdf", "b.pdf"], &[]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    for (id, _, after) in pages {
        assert_eq!(fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap(), after, "{id}");
    }
    assert!(dir.join("files/b.pdf").is_file());
}

#[test]
fn files_rename_is_refused_when_a_page_using_it_cant_be_rewritten() {
    let dir = renaming("rename-unwritable");
    // Read as file: a.pdf, but not a line rename knows how to rewrite.
    fs::write(dir.join("pages/odd.md"), "---\ntitle: Odd One\nfile: [a.pdf]\n---\nx\n").unwrap();
    let before = snapshot(&dir);
    let o = delve_in(&dir, &["files", "rename", "a.pdf", "b.pdf"], &[]);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("Odd One"), "names the page: {}", err(&o));
    assert_eq!(snapshot(&dir), before, "nothing renamed or rewritten, no list written");
}
