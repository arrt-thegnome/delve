//! Settles on hunches and sorted refusals (step 7.7a): `settles:` (what
//! would settle it) belongs on a hunch as well as a crux, written by
//! `delve settles ID TEXT`; scan warns `hunch-no-settles` on a hunch with
//! none, and `settles-not-crux` only on a page that is neither a crux nor a
//! hunch. A run reports an idea it refused for want of a source as a
//! sorted `delve report refused` line, in its `report.jsonl` only. One
//! test per case of the brief (numbered in the names), each running the
//! real `delve` on a throwaway library. Properties (4 to 7), the report's
//! round trip (11), the debrief (12, 13), the instructions (14) and
//! capture (15) are tested beside their code.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

const HUNCH: &str = "title: Flood ran the 1950 game\nkind: hunch\nwhere: Santa Monica\nstops: no earlier record\nby: someone\n";

/// A library with these pages (id, the frontmatter lines).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("hunch-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// Runs `delve ARGS --dir DIR`, with `env` set after the isolation and
/// `stdin` piped in.
fn delve_with(dir: &Path, args: &[&str], env: &[(&str, &Path)], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    {
        let mut input = child.stdin.take().unwrap();
        if let Some(text) = stdin {
            input.write_all(text.as_bytes()).unwrap();
        }
    }
    child.wait_with_output().unwrap()
}

fn delve(dir: &Path, args: &[&str]) -> Output {
    delve_with(dir, args, &[], None)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// The error's own line (the usage text follows it).
fn first_err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("").to_string()
}

fn page(dir: &Path, id: &str) -> String {
    fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

/// `delve scan --json`.
fn scan(dir: &Path) -> serde_json::Value {
    let o = delve(dir, &["scan", "--json"]);
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", out(&o), first_err(&o)))
}

/// The pages with a warning of `kind`, sorted.
fn warned(report: &serde_json::Value, kind: &str) -> Vec<String> {
    let mut pages: Vec<String> = report["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == kind).map(|w| w["page"].as_str().unwrap_or("").to_string()).collect();
    pages.sort();
    pages
}

fn warning_count(report: &serde_json::Value) -> usize {
    report["warnings"].as_array().unwrap().len()
}

/// Test 1: `delve settles ID TEXT` writes `settles:` right after `stops:`;
/// `""` takes it out; a missing page and a missing text are refused; under
/// `DELVE_READ_ONLY` it's refused like `stops`.
#[test]
fn t01_settles_writes_the_line() {
    let dir = library("settles-cmd", &[("h", HUNCH)]);
    let o = delve(&dir, &["settles", "h", "a letter from Flood naming the 1950 game"]);
    assert!(o.status.success(), "{}{}", out(&o), first_err(&o));
    assert!(page(&dir, "h").contains("stops: no earlier record\nsettles: a letter from Flood naming the 1950 game\nby: someone\n"), "{}", page(&dir, "h"));
    let o = delve(&dir, &["settles", "h", ""]);
    assert!(o.status.success(), "{}", first_err(&o));
    assert!(!page(&dir, "h").contains("settles:"), "{}", page(&dir, "h"));
    let before = page(&dir, "h");
    let o = delve(&dir, &["settles", "nope", "x"]);
    assert!(!o.status.success() && first_err(&o).contains("nope"), "{}", first_err(&o));
    let o = delve(&dir, &["settles", "h"]);
    assert!(!o.status.success() && first_err(&o).contains("an id and the text"), "{}", first_err(&o));
    // Read only: refused the same way `stops` is.
    let flag = dir.join("read-only-flag");
    let stops = delve_with(&dir, &["stops", "h", "x"], &[("DELVE_READ_ONLY", &flag)], None);
    let settles = delve_with(&dir, &["settles", "h", "x"], &[("DELVE_READ_ONLY", &flag)], None);
    assert!(!stops.status.success() && !settles.status.success(), "{}", first_err(&settles));
    assert_eq!(first_err(&settles).replace("settles", "stops"), first_err(&stops));
    assert_eq!(page(&dir, "h"), before, "nothing refused is written");
}

/// Test 2: a hunch with no `settles:` warns `hunch-no-settles`; with one it
/// doesn't, and gets no `settles-not-crux`. A crux with `settles:` is fine.
/// A plain page, a claim and a question that's no crux, each with
/// `settles:`: `settles-not-crux` each.
#[test]
fn t02_scan_warns_on_hunches_and_widens_settles_not_crux() {
    let settles = "settles: a dated record\n";
    let dir = library(
        "scan",
        &[
            ("h", "title: Bare hunch\nkind: hunch\n"),
            ("hs", &format!("title: Settled hunch\nkind: hunch\n{settles}")),
            ("q", "title: Question?\nkind: question\nchildren:\n  - c | crux\n"),
            ("c", &format!("title: Crux?\nkind: question\n{settles}")),
            ("plain", &format!("title: Plain\n{settles}")),
            ("claim", &format!("title: Claim\nkind: claim\n{settles}")),
            ("lone", &format!("title: Lone?\nkind: question\n{settles}")),
        ],
    );
    let report = scan(&dir);
    assert_eq!(warned(&report, "hunch-no-settles"), ["h"], "{report}");
    assert_eq!(warned(&report, "settles-not-crux"), ["claim", "lone", "plain"], "{report}");
    assert_eq!(warning_count(&report), 4, "{report}");
}

/// Test 3: `WARNING_KINDS` holds `hunch-no-settles` with its words; scan's
/// count line words it from them; the help text names it.
#[test]
fn t03_the_kind_is_named_and_counted() {
    let words = delve::graph::WARNING_KINDS.iter().find(|(kind, _)| *kind == "hunch-no-settles").map(|(_, words)| *words);
    assert_eq!(words, Some("hunches with no settles: line (what would settle it)"));
    let settles_not_crux = delve::graph::WARNING_KINDS.iter().find(|(kind, _)| *kind == "settles-not-crux").map(|(_, words)| *words);
    assert_eq!(settles_not_crux, Some("settles: lines on a page that is neither a question's crux nor a hunch"));
    let dir = library("count", &[("a", "title: A\nkind: hunch\n"), ("b", "title: B\nkind: hunch\n")]);
    let o = delve(&dir, &["scan"]);
    assert!(out(&o).contains("2 warnings: 2 hunches with no settles: line (what would settle it)"), "{}", out(&o));
    let help = delve(&dir, &["--help"]);
    let kinds = out(&help).lines().find(|l| l.trim_start().starts_with("Warning kinds:")).unwrap_or("").to_string();
    assert!(kinds.contains("hunch-no-settles"), "{kinds}");
    assert!(out(&help).contains("delve settles ID TEXT"), "the help names the command");
}

// ---- delve report refused ----

/// A library with page `p`, and a run folder for `DELVE_AGENT_LOG`.
fn run_library(name: &str) -> (TestDir, std::path::PathBuf) {
    let dir = library(name, &[("p", "title: Engineering of consent\nkind: claim\n")]);
    fs::create_dir_all(dir.join("run")).unwrap();
    let log = dir.join("run/log.jsonl");
    (dir, log)
}

fn report_lines(dir: &Path) -> Vec<serde_json::Value> {
    let text = fs::read_to_string(dir.join("run/report.jsonl")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// Test 8: each sort writes its word; `--page` and `--settles` add `id`
/// and `settles`, left out when not given.
#[test]
fn t08_report_refused_writes_a_sorted_line() {
    let (dir, log) = run_library("refused");
    let env = [("DELVE_AGENT_LOG", log.as_path())];
    let text = "Lewin to engineering of consent: no record Bernays used Lewin";
    let runs = [
        vec!["report", "refused", text, "--no-record", "--page", "p"],
        vec!["report", "refused", text, "--could-be", "--settles", "Bernays's papers, 1940s"],
        vec!["report", "refused", text, "--page", "p", "--ruled-out"],
    ];
    for args in &runs {
        let o = delve_with(&dir, args, &env, None);
        assert!(o.status.success(), "{args:?}: {}", first_err(&o));
    }
    assert_eq!(
        report_lines(&dir),
        [
            serde_json::json!({"t":"refused","text":text,"sort":"no-record","id":"p"}),
            serde_json::json!({"t":"refused","text":text,"sort":"could-be","settles":"Bernays's papers, 1940s"}),
            serde_json::json!({"t":"refused","text":text,"sort":"ruled-out","id":"p"}),
        ]
    );
}

/// Test 9: refused, nothing appended: no sort flag, two, an unknown one,
/// empty text, a missing page, `--page` or `--settles` with no value, and
/// outside a run.
#[test]
fn t09_report_refused_refusals() {
    let (dir, log) = run_library("refusals");
    let env = [("DELVE_AGENT_LOG", log.as_path())];
    let bad: [&[&str]; 7] = [
        &["report", "refused", "an idea"],
        &["report", "refused", "an idea", "--could-be", "--ruled-out"],
        &["report", "refused", "an idea", "--maybe"],
        &["report", "refused", "", "--no-record"],
        &["report", "refused", "an idea", "--no-record", "--page", "nope"],
        &["report", "refused", "an idea", "--no-record", "--page"],
        &["report", "refused", "an idea", "--no-record", "--settles"],
    ];
    for args in bad {
        let o = delve_with(&dir, args, &env, None);
        assert!(!o.status.success(), "{args:?} should be refused: {}", out(&o));
        assert!(!dir.join("run/report.jsonl").exists(), "{args:?} wrote a line");
    }
    let o = delve(&dir, &["report", "refused", "an idea", "--no-record"]);
    assert!(!o.status.success() && first_err(&o).contains("no run"), "{}", first_err(&o));
    assert!(!dir.join("run/report.jsonl").exists());
}

/// Test 10: the here-document: a `refused` line among the others writes
/// all of them; a bad `refused` line refuses the whole call, naming it.
#[test]
fn t10_report_refused_in_the_heredoc() {
    let (dir, log) = run_library("heredoc");
    let env = [("DELVE_AGENT_LOG", log.as_path())];
    let good = "page p \"Why it matters.\"\nfollowup \"Check the quotes.\" p\nrefused \"Lewin to engineering of consent\" --ruled-out --page p\n";
    let o = delve_with(&dir, &["report"], &env, Some(good));
    assert!(o.status.success(), "{}", first_err(&o));
    let lines = report_lines(&dir);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[2], serde_json::json!({"t":"refused","text":"Lewin to engineering of consent","sort":"ruled-out","id":"p"}));
    let bad = "page p \"Fine.\"\nrefused \"Lewin\" --page p\n";
    let o = delve_with(&dir, &["report"], &env, Some(bad));
    assert!(!o.status.success() && first_err(&o).contains("line 2 (refused"), "{}", first_err(&o));
    assert_eq!(report_lines(&dir).len(), 3, "nothing more is written");
}

/// Test 16, the *Try it*: `delve page` makes a hunch with no `settles:`,
/// scan warns `hunch-no-settles`, `delve settles` fixes it and scan is
/// clean; `delve settles` on a plain page makes scan warn
/// `settles-not-crux`.
#[test]
fn t16_try_it() {
    let dir = library("try-it", &[("plain", "title: A plain page\n")]);
    let o = delve_with(&dir, &["page"], &[], Some("title: Flood ran the 1950 game\nkind: hunch\nchild-of: plain\n"));
    assert!(o.status.success(), "{}{}", out(&o), first_err(&o));
    let id = "flood-ran-the-1950-game";
    assert!(!page(&dir, id).contains("settles:"));
    assert_eq!(warned(&scan(&dir), "hunch-no-settles"), [id]);
    let o = delve(&dir, &["settles", id, "a letter from Flood naming the 1950 game"]);
    assert!(o.status.success(), "{}", first_err(&o));
    let report = scan(&dir);
    assert_eq!(warning_count(&report), 0, "{report}");
    let o = delve(&dir, &["settles", "plain", "a dated record"]);
    assert!(o.status.success(), "{}", first_err(&o));
    assert_eq!(warned(&scan(&dir), "settles-not-crux"), ["plain"]);
}
