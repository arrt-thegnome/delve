//! To-read from source lines, part 1: `delve source ID N --read HOW`
//! re-tags source N in place, `wanted` is a sixth read word (unread, like
//! `summary` and `refused`), and `delve toread` lists every source still to
//! read, built from the pages. Each test runs the real `delve` on a
//! throwaway library.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with these pages (id, the frontmatter lines).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("toread-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// Runs `delve ARGS --dir DIR` with `env` set after the isolation; stdin
/// carries `stdin`.
fn delve_with(dir: &Path, args: &[&str], env: &[(&str, &Path)], stdin: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn delve(dir: &Path, args: &[&str]) -> Output {
    delve_with(dir, args, &[], "")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("").to_string()
}

fn page(dir: &Path, id: &str) -> String {
    fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

/// Every page file's text, by id: to show a command wrote nothing.
fn all_pages(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut files: Vec<(PathBuf, String)> = fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.clone(), fs::read_to_string(&p).unwrap())).collect();
    files.sort();
    files
}

const MEMO: &str = "title: The memo\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - First, a letter (read: full)\n  - \"Second: a report (read: summary)\"\n  - Third with no tag\nchildren:\n  - other\n";

/// The re-tag changes only the tag on the line: the text stays, the file's
/// other lines are byte-identical, and it says what it did.
#[test]
fn retag_changes_only_the_tag() {
    let dir = library("retag", &[("memo", MEMO), ("other", "title: Other\n")]);
    let before = page(&dir, "memo");
    let o = delve(&dir, &["source", "memo", "2", "--read", "full"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(out(&o).trim(), "Source 2 of \"The memo\": summary → full");
    let after = page(&dir, "memo");
    assert_eq!(after, before.replace("\"Second: a report (read: summary)\"", "\"Second: a report (read: full)\""));
    // Any word to any word.
    let o = delve(&dir, &["source", "memo", "1", "--read", "excerpts"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "memo").contains("  - First, a letter (read: excerpts)\n"), "{}", page(&dir, "memo"));
}

/// A source line with no `(read: …)` gets one.
#[test]
fn retag_adds_a_missing_tag() {
    let dir = library("untagged", &[("memo", MEMO), ("other", "title: Other\n")]);
    let before = page(&dir, "memo");
    let o = delve(&dir, &["source", "memo", "3", "--read", "abstract"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(out(&o).trim(), "Source 3 of \"The memo\": untagged → abstract");
    assert_eq!(page(&dir, "memo"), before.replace("  - Third with no tag\n", "  - Third with no tag (read: abstract)\n"));
}

/// Each refusal says why in words and writes nothing.
#[test]
fn retag_refusals_write_nothing() {
    let dir = library("refusals", &[("memo", MEMO), ("other", "title: Other\n")]);
    let before = all_pages(&dir);
    let cases: [(&[&str], &str); 7] = [
        (&["source", "memo", "0", "--read", "full"], "no source 0"),
        (&["source", "memo", "4", "--read", "full"], "no source 4"),
        (&["source", "memo", "3x", "--read", "full"], "'3x' isn't a source number"),
        (&["source", "memo", "2"], "--read"),
        (&["source", "memo", "2", "--read", "maybe"], "'maybe'"),
        (&["source", "memo", "2", "More text", "--read", "full"], "a source number or text, not both"),
        (&["source", "nope", "1", "--read", "full"], "nope"),
    ];
    for (args, says) in cases {
        let o = delve(&dir, args);
        assert!(!o.status.success(), "{args:?} should be refused: {}", out(&o));
        assert!(err(&o).contains(says), "{args:?}: {}", err(&o));
        assert_eq!(all_pages(&dir), before, "{args:?} wrote something");
    }
}

/// Inside an agent run the re-tag is logged like any write, and the
/// debrief's read words for the page change with it.
#[test]
fn retag_in_a_run_is_logged_and_the_debrief_sees_it() {
    let dir = library("run", &[("memo", MEMO), ("other", "title: Other\n")]);
    let agents = dir.join("agents");
    let agents_env: (&str, &Path) = ("DELVE_AGENTS", &agents);
    let o = delve_with(&dir, &["run", "start", "Check the memo", "memo"], &[agents_env], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let said = out(&o);
    let run = said.split_whitespace().nth(2).unwrap().to_string();
    let log = PathBuf::from(said.lines().find_map(|l| l.trim().strip_prefix("export DELVE_AGENT_LOG=")).expect("the run's log"));
    let o = delve_with(&dir, &["source", "memo", "2", "--read", "full"], &[agents_env, ("DELVE_AGENT_LOG", &log)], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let written = fs::read_to_string(&log).unwrap();
    assert!(written.lines().any(|l| l.starts_with("wrote\t") && l.ends_with("memo.md")), "{written}");
    let o = delve_with(&dir, &["report", "page", "memo", "Re-read source 2 in full."], &[agents_env, ("DELVE_AGENT_LOG", &log)], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    // An agent reports the re-read with `report read` (its rules say so,
    // `agents::tests`), and the debrief counts it.
    let o = delve_with(&dir, &["report", "read", "memo", "2", "full"], &[agents_env, ("DELVE_AGENT_LOG", &log)], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve_with(&dir, &["run", "finish", &run], &[agents_env], "Re-read the memo's report.\n");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve_with(&dir, &["runs", &run, "--debrief", "--stop", "1"], &[agents_env], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let debrief = out(&o);
    // It was "1 full, 1 summary, 1 not said" before the re-tag.
    assert!(debrief.contains("read: 2 full, 1 not said"), "{debrief}");
}

/// `wanted` is a read word: `--read wanted` writes it, `scan --weak` counts
/// it, and a DOCUMENTED page read only as wanted and summary is weak.
#[test]
fn wanted_is_an_unread_word() {
    let dir = library(
        "wanted",
        &[
            ("weak", "title: Weak\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - A book to borrow (read: wanted)\n  - A review (read: summary)\n"),
            ("strong", "title: Strong\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - A paper (read: full)\n"),
        ],
    );
    let o = delve(&dir, &["source", "strong", "An archive file", "--read", "wanted"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "strong").contains("  - An archive file (read: wanted)\n"), "{}", page(&dir, "strong"));
    let o = delve(&dir, &["scan", "--weak", "--json"]);
    assert!(o.status.success(), "{}", err(&o));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    let weak = json["weak"].as_array().unwrap_or_else(|| panic!("{json}"));
    let ids: Vec<&str> = weak.iter().map(|w| w["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["weak"]);
    assert_eq!(weak[0]["read_counts"]["wanted"].as_u64(), Some(1), "{json}");
    assert_eq!(weak[0]["reads"].as_str(), Some("1 summary, 1 wanted"), "{json}");
    let o = delve(&dir, &["scan", "--weak"]);
    assert!(out(&o).contains("1 summary, 1 wanted"), "{}", out(&o));
}

/// A library with sources at every read level, labelled every way.
fn mixed() -> TestDir {
    library(
        "mixed",
        &[
            ("alpha", "title: Alpha\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Alpha read (read: full)\n  - Alpha summary (read: summary)\n  - Alpha wanted (read: wanted)\n"),
            ("beta", "title: Beta\nkind: claim\nlabel: agent: DOCUMENTED\nsources:\n  - Beta refused (read: refused)\n"),
            ("gamma", "title: Gamma\nkind: claim\nlabel: DISPUTED\nsources:\n  - Gamma wanted (read: wanted)\n  - Gamma summary (read: summary)\n"),
            ("aardvark", "title: Aardvark\nsources:\n  - Aardvark refused (read: refused)\n  - Aardvark untagged\n"),
            ("delta", "title: Delta\nkind: claim\nlabel: FALSE\nsources:\n  - Delta summary (read: summary)\n  - Delta abstract (read: abstract)\n"),
        ],
    )
}

fn toread_json(dir: &Path, args: &[&str]) -> Vec<serde_json::Value> {
    let mut all = vec!["toread", "--json"];
    all.extend_from_slice(args);
    let o = delve(dir, &all);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    json.as_array().unwrap_or_else(|| panic!("not an array: {json}")).clone()
}

fn rows(list: &[serde_json::Value]) -> Vec<(String, u64, String)> {
    list.iter().map(|r| (r["page"].as_str().unwrap().to_string(), r["n"].as_u64().unwrap(), r["how"].as_str().unwrap().to_string())).collect()
}

fn row(page: &str, n: u64, how: &str) -> (String, u64, String) {
    (page.into(), n, how.into())
}

/// `toread` lists exactly the refused, summary and wanted sources:
/// DOCUMENTED pages first, then DISPUTED, then the rest; within each by
/// read word (wanted, refused, summary), then by title. A last line counts
/// them by word.
#[test]
fn toread_lists_the_unread_in_order() {
    let dir = mixed();
    let list = toread_json(&dir, &[]);
    assert_eq!(
        rows(&list),
        [
            row("alpha", 3, "wanted"),
            row("beta", 1, "refused"),
            row("alpha", 2, "summary"),
            row("gamma", 1, "wanted"),
            row("gamma", 2, "summary"),
            row("aardvark", 1, "refused"),
            row("delta", 1, "summary"),
        ]
    );
    let first = &list[0];
    assert_eq!(first["title"], "Alpha");
    assert_eq!(first["label"], "DOCUMENTED");
    assert_eq!(first["setter"], "confirmed");
    assert_eq!(first["text"], "Alpha wanted (read: wanted)");
    assert_eq!(list[1]["setter"], "agent");
    for r in &list {
        for key in ["page", "title", "label", "setter", "n", "how", "text"] {
            assert!(r.get(key).is_some(), "no {key} in {r}");
        }
    }
    let o = delve(&dir, &["toread"]);
    assert!(o.status.success(), "{}", err(&o));
    let text = out(&o);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 8, "{text}");
    assert!(lines[0].starts_with("wanted") && lines[0].contains("Alpha") && lines[0].contains("[alpha]") && lines[0].contains("DOCUMENTED"), "{text}");
    assert!(lines[5].starts_with("refused") && lines[5].contains("Aardvark"), "{text}");
    assert_eq!(lines[7], "7 to read: 2 wanted, 2 refused, 3 summary");
}

/// `--how` keeps only the words given; `--page` only that page's; an
/// unknown page or word is refused in words.
#[test]
fn toread_filters_by_word_and_page() {
    let dir = mixed();
    assert_eq!(rows(&toread_json(&dir, &["--how", "wanted"])), [row("alpha", 3, "wanted"), row("gamma", 1, "wanted")]);
    assert_eq!(rows(&toread_json(&dir, &["--how", "wanted", "--how", "refused"])).len(), 4);
    assert_eq!(rows(&toread_json(&dir, &["--page", "gamma"])), [row("gamma", 1, "wanted"), row("gamma", 2, "summary")]);
    let o = delve(&dir, &["toread", "--page", "nope"]);
    assert!(!o.status.success() && err(&o).contains("no page 'nope'"), "{}", err(&o));
    let o = delve(&dir, &["toread", "--how", "maybe"]);
    assert!(!o.status.success() && err(&o).contains("'maybe'"), "{}", err(&o));
}

/// The Navigator may run it (under `DELVE_READ_ONLY`), and it writes
/// nothing.
#[test]
fn toread_reads_only_and_the_navigator_may_run_it() {
    let dir = mixed();
    let before = all_pages(&dir);
    let flag = dir.join("read-only-flag");
    let o = delve_with(&dir, &["toread"], &[("DELVE_READ_ONLY", &flag)], "");
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(out(&o).contains("7 to read"), "{}", out(&o));
    assert_eq!(all_pages(&dir), before);
    // A writing command is still refused there.
    let o = delve_with(&dir, &["source", "alpha", "2", "--read", "full"], &[("DELVE_READ_ONLY", &flag)], "");
    assert!(!o.status.success(), "{}", out(&o));
    assert_eq!(all_pages(&dir), before);
}

/// On a real library (read only), named by `TOREAD_REAL_LIBRARY`: at least
/// the 465 refused-and-summary lines measured when this was written. Skips
/// when the variable isn't set.
#[test]
fn toread_on_the_real_library() {
    let Some(real) = std::env::var_os("TOREAD_REAL_LIBRARY") else {
        eprintln!("TOREAD_REAL_LIBRARY isn't set: skipped");
        return;
    };
    let real = PathBuf::from(real);
    let before = all_pages(&real);
    let list = toread_json(&real, &[]);
    let unread = list.iter().filter(|r| matches!(r["how"].as_str(), Some("refused" | "summary"))).count();
    eprintln!("toread on the real library: {} lines, {unread} refused or summary", list.len());
    assert!(unread >= 465, "{unread}");
    assert_eq!(all_pages(&real), before, "toread wrote to the library");
}
