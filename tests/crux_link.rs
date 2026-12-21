//! The crux (step 7.6a): a `kind: question` page linked under the question
//! it splits by the link word `crux`, with no side and no label, and a
//! one-line `settles:` field saying what would settle it. Evidence joins a
//! crux as a child with no stance; its side comes from its own link to the
//! question. Scan's problems and warnings for it, `delve link --crux`,
//! `delve page`'s `crux:` and `settles:`, and `delve show`. One test per
//! case of the brief (numbered in the names). Most run the real `delve` on
//! a throwaway library. The timeline (9), the map card (10), the round
//! trip's `ORDER` (8) and the schema (15) are tested beside their code.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

const Q: &str = "title: Is AI-as-god talk a religion?\nkind: question\n";
const C: &str = "title: What counts as a religion?\nkind: question\n";

/// A library with these pages (id, the frontmatter lines).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("crux-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// Question `q` with these more lines, and crux `c` with these.
fn q_and_c(name: &str, q_more: &str, c_more: &str) -> TestDir {
    library(name, &[("q", &format!("{Q}{q_more}")), ("c", &format!("{C}{c_more}"))])
}

fn delve_in(dir: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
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
    delve_in(dir, args, None)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn page(dir: &Path, id: &str) -> String {
    fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

/// `delve scan --json`, and whether it passed.
fn scan(dir: &Path) -> (serde_json::Value, bool) {
    let o = delve(dir, &["scan", "--json"]);
    (serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("scan --json: {e}: {}{}", out(&o), err(&o))), o.status.success())
}

fn problems(report: &serde_json::Value) -> Vec<String> {
    report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
}

/// The warnings of one kind, as (page, other, text).
fn warnings(report: &serde_json::Value, kind: &str) -> Vec<(String, String, String)> {
    let s = |w: &serde_json::Value, key: &str| w[key].as_str().unwrap_or("").to_string();
    report["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == kind).map(|w| (s(w, "page"), s(w, "other"), s(w, "text"))).collect()
}

fn all_warnings(report: &serde_json::Value) -> Vec<String> {
    report["warnings"].as_array().unwrap().iter().map(|w| w.to_string()).collect()
}

/// The scan fails with a problem holding every one of `words`.
fn has_problem(dir: &Path, words: &[&str]) {
    let (report, passed) = scan(dir);
    assert!(!passed && problems(&report).iter().any(|p| words.iter().all(|w| p.contains(w))), "{words:?}: {:?}", problems(&report));
}

/// The scan is clean: no problem, no warning.
fn clean(dir: &Path) {
    let (report, passed) = scan(dir);
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
}

/// `delve show ID --json`, read.
fn show_json(dir: &Path, id: &str) -> serde_json::Value {
    let o = delve(dir, &["show", id, "--json"]);
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("show {id} --json: {e}: {}{}", out(&o), err(&o)))
}

// ---- scan ----

/// Test 1: `q | crux` on the crux's `parents:`, or `c | crux` on the
/// question's `children:`, is clean, and the graph's link from q to c says
/// crux.
#[test]
fn t01_a_crux_under_its_question_is_clean() {
    let on_parents = q_and_c("on-parents", "", "parents:\n  - q | crux\n");
    clean(&on_parents);
    let on_children = q_and_c("on-children", "children:\n  - c | crux\n", "");
    clean(&on_children);
    for dir in [&on_parents, &on_children] {
        let g = delve::graph::load(dir);
        assert!(g.neighbours("q").children.iter().any(|n| n.id == "c"), "c is q's child: {:?}", g.links);
        // Landed with the code: these name the field this build adds.
        let link = g.links.iter().find(|l| l.from == "q" && l.to == "c").unwrap();
        assert!(link.crux, "{link:?}");
        assert!(g.neighbours("q").children[0].crux && g.neighbours("c").parents[0].crux, "carried from either side");
    }
}

/// Test 2: a crux takes no side and no label.
#[test]
fn t02_a_crux_takes_no_side_and_no_label() {
    for (name, words, said) in [("for", "for", "a crux takes no side"), ("against", "against", "a crux takes no side"), ("label", "agent: DOCUMENTED", "a crux takes no label")] {
        has_problem(&q_and_c(name, &format!("children:\n  - c | crux | {words}\n"), ""), &["'c'", said]);
    }
}

/// Test 3: `crux` beside `influence`, `served` or `taught`: a problem each.
#[test]
fn t03_a_crux_line_says_nothing_else() {
    for (name, words) in [("influence", "influence | own-words"), ("served", "served | 1"), ("taught", "taught | 1")] {
        let other = name;
        let dir = q_and_c(&format!("mix-{name}"), &format!("sources:\n  - one\nchildren:\n  - c | crux | {words}\n"), "");
        has_problem(&dir, &["'c'", &format!("crux can't also say {other}")]);
    }
    // 7.6a review: influence on the other side's line of the pair.
    let dir = q_and_c("mix-influence-far", "children:\n  - c | crux\n", "parents:\n  - q | influence | own-words\n");
    has_problem(&dir, &["'c'", "influence", "a crux"]);
}

/// Test 4: `crux` on a jump: a problem, "parent/child link only". May
/// pass red (today's code refuses the word for another reason); kept as a
/// guard.
#[test]
fn t04_a_crux_goes_on_a_parent_child_link_only() {
    has_problem(&q_and_c("jump", "jumps:\n  - c | crux\n", ""), &["'c'", "crux", "parent/child link only"]);
}

/// Test 5: a crux whose child end is a plain page, a claim or a person, or
/// whose parent end isn't a question: a problem naming it and its kind.
#[test]
fn t05_both_ends_must_be_questions() {
    for (kind, lines, said) in [("plain", "title: X\n", "a plain page"), ("claim", "title: X\nkind: claim\n", "a claim"), ("person", "title: X\nkind: person\nwhen: 1900–1980\n", "a person")] {
        let child = library(&format!("child-{kind}"), &[("q", &format!("{Q}children:\n  - x | crux\n")), ("x", lines)]);
        has_problem(&child, &["'x'", said, "question"]);
        let parent = library(&format!("parent-{kind}"), &[("x", &format!("{lines}children:\n  - c | crux\n")), ("c", C)]);
        has_problem(&parent, &["'x'", said, "question"]);
    }
}

/// Test 6: evidence under a crux keeps its side on the question; with no
/// `for` or `against` link to it, `crux-no-side`, naming e, c and q, once
/// per child and question.
#[test]
fn t06_evidence_under_a_crux_needs_a_side_on_the_question() {
    let e = "title: Geraci\nkind: claim\n";
    let sided = library("sided", &[("q", &format!("{Q}children:\n  - c | crux\n  - e | for\n")), ("c", &format!("{C}children:\n  - e\n")), ("e", e)]);
    clean(&sided);
    for (name, q_lines) in [("none", "children:\n  - c | crux\n"), ("no-stance", "children:\n  - c | crux\n  - e\n")] {
        let dir = library(name, &[("q", &format!("{Q}{q_lines}")), ("c", &format!("{C}children:\n  - e\n")), ("e", e)]);
        let (report, passed) = scan(&dir);
        assert!(passed, "a warning, not a problem: {:?}", problems(&report));
        let found = warnings(&report, "crux-no-side");
        assert!(found.len() == 1 && found[0].0 == "e" && found[0].1 == "q" && found[0].2.contains("'c'"), "{name}: {found:?}");
    }
    // Under two cruxes of the same question: once.
    let two = library(
        "two-cruxes",
        &[("q", &format!("{Q}children:\n  - c | crux\n  - d | crux\n")), ("c", &format!("{C}children:\n  - e\n")), ("d", "title: D?\nkind: question\nchildren:\n  - e\n"), ("e", e)],
    );
    let (report, _) = scan(&two);
    assert_eq!(warnings(&report, "crux-no-side").len(), 1, "{report}");
}

/// Test 7: `settles:` on a crux is fine; on a plain page or a question
/// that's no crux, `settles-not-crux` each.
#[test]
fn t07_settles_goes_on_a_crux() {
    let settles = "settles: a dated record of the meeting\n";
    let ok = q_and_c("settles-ok", "", &format!("{settles}parents:\n  - q | crux\n"));
    clean(&ok);
    // Landed with the code: the graph's page says it.
    assert_eq!(delve::graph::load(&ok).get("c").unwrap().settles, "a dated record of the meeting");
    let dir = library("settles-not", &[("plain", &format!("title: Plain\n{settles}")), ("lone", &format!("title: Lone?\nkind: question\n{settles}"))]);
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    let pages: Vec<String> = warnings(&report, "settles-not-crux").into_iter().map(|(page, _, _)| page).collect();
    assert_eq!(pages, ["lone", "plain"], "{report}");
}

/// Test 8: a round trip keeps a crux line (parse, write).
#[test]
fn t08_the_words_round_trip() {
    for line in ["c | crux", "q | crux | 2"] {
        assert_eq!(delve::graph::parse_link(line).map(|w| w.line()), Ok(line.to_string()));
    }
    assert_eq!(delve::graph::parse_link("q | 2 | crux").map(|w| w.line()), Ok("q | crux | 2".to_string()), "written in order");
    let format = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("FORMAT.md")).unwrap();
    assert!(format.contains("| crux") && format.contains("settles:"), "FORMAT.md names the word, with an example line, and the field");
}

// ---- delve link ----

/// Test 11: `--crux` on unlinked questions writes `c | crux` on q's
/// `children:`; on a plain link written on c's `parents:` it adds the word
/// there; `--off` takes the word off and leaves the link.
#[test]
fn t11_link_crux_writes_the_word() {
    let dir = q_and_c("link-new", "", "");
    let o = delve(&dir, &["link", "q", "--crux", "c"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "q").contains("children:\n  - c | crux\n"), "{}", page(&dir, "q"));
    assert!(!page(&dir, "c").contains("parents"), "written on one side only: {}", page(&dir, "c"));
    let dir = q_and_c("link-there", "", "parents:\n  - q\n");
    let o = delve(&dir, &["link", "q", "--crux", "c"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "c").contains("parents:\n  - q | crux\n"), "{}", page(&dir, "c"));
    assert!(!page(&dir, "q").contains("children"), "{}", page(&dir, "q"));
    let o = delve(&dir, &["link", "q", "--crux", "c", "--off"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "c").contains("parents:\n  - q\n"), "the link stays: {}", page(&dir, "c"));
}

/// Test 12: refused, with nothing written: c a plain page; q and c joined
/// by a jump; the link has `for`; c is q's parent.
#[test]
fn t12_link_crux_refuses() {
    let check = |name: &str, pages: &[(&str, &str)], said: &str| {
        let dir = library(name, pages);
        let before: Vec<String> = pages.iter().map(|(id, _)| page(&dir, id)).collect();
        let o = delve(&dir, &["link", "q", "--crux", "c"]);
        assert!(!o.status.success() && err(&o).contains(said), "{name}: {}{}", out(&o), err(&o));
        assert_eq!(pages.iter().map(|(id, _)| page(&dir, id)).collect::<Vec<_>>(), before, "{name}: nothing written");
    };
    check("plain", &[("q", Q), ("c", "title: C\n")], "plain page");
    check("jump", &[("q", &format!("{Q}jumps:\n  - c\n")), ("c", C)], "jump");
    check("for", &[("q", &format!("{Q}children:\n  - c | for\n")), ("c", C)], "take `for` off first");
    check("parent", &[("q", &format!("{Q}parents:\n  - c\n")), ("c", C)], "parent");
}

// ---- delve page ----

/// Test 13: `crux:` under `child-of:` on a question writes `q | crux` on
/// the new page's `parents:`; on a page that isn't a question it's refused
/// with its line number; `settles:` writes the field.
#[test]
fn t13_page_writes_crux_and_settles() {
    let dir = library("page", &[("q", Q)]);
    let o = delve_in(&dir, &["page"], Some("title: What counts as a religion?\nkind: question\nchild-of: q\ncrux:\nsettles: a definition both sides accept\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let made = page(&dir, "what-counts-as-a-religion");
    assert!(made.contains("parents:\n  - q | crux\n") && made.contains("settles: a definition both sides accept\n"), "{made}");
    let o = delve_in(&dir, &["page"], Some("title: A plain one\nchild-of: q\ncrux:\n"));
    assert!(!o.status.success() && err(&o).contains("line 3"), "{}{}", out(&o), err(&o));
    assert!(!dir.join("pages/a-plain-one.md").exists(), "nothing written");
}

// ---- delve show ----

/// Test 14: `delve show` names the crux from both ends and says
/// `settles:`; `--json` carries `crux: true` on the link and `settles`.
#[test]
fn t14_show_says_the_crux() {
    let dir = q_and_c("show", "", "settles: a dated record of the meeting\nparents:\n  - q | crux\n");
    let o = delve(&dir, &["show", "q"]);
    assert!(out(&o).contains("child c: crux of this question"), "{}", out(&o));
    let o = delve(&dir, &["show", "c"]);
    assert!(out(&o).contains("parent q: a crux of it") && out(&o).contains("settles: a dated record of the meeting"), "{}", out(&o));
    let q = show_json(&dir, "q");
    assert_eq!(q["children"][0]["crux"], true, "{q}");
    let c = show_json(&dir, "c");
    assert_eq!((&c["parents"][0]["crux"], &c["settles"]), (&serde_json::json!(true), &serde_json::json!("a dated record of the meeting")), "{c}");
}

// ---- Try it ----

/// Test 16: the *Try it*, all of it: `delve page` makes a question and a
/// crux under it with a `settles:` line, `delve link` hangs evidence under
/// the crux with a `for` link to the question, scan is clean, `delve show`
/// words it from both ends; then `--crux` onto a plain page is refused.
#[test]
fn t16_try_it() {
    let dir = library("try-it", &[("x", "title: X\n")]);
    let o = delve_in(&dir, &["page"], Some("title: Is AI-as-god talk a religion?\nkind: question\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let q = "is-ai-as-god-talk-a-religion";
    let o = delve_in(&dir, &["page"], Some(&format!("title: What counts as a religion?\nkind: question\nchild-of: {q}\ncrux:\nsettles: a definition both sides accept\n")));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let c = "what-counts-as-a-religion";
    let o = delve_in(&dir, &["page"], Some("title: Geraci on apocalyptic AI\nkind: claim\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let e = "geraci-on-apocalyptic-ai";
    for args in [&["link", e, "--child-of", c][..], &["link", e, "--child-of", q], &["stance", q, e, "for"]] {
        let o = delve(&dir, args);
        assert!(o.status.success(), "{args:?}: {}{}", out(&o), err(&o));
    }
    clean(&dir);
    assert!(out(&delve(&dir, &["show", q])).contains(&format!("child {c}: crux of this question")));
    let shown = out(&delve(&dir, &["show", c]));
    assert!(shown.contains(&format!("parent {q}: a crux of it")) && shown.contains("settles: a definition both sides accept"), "{shown}");
    let before = page(&dir, q);
    let o = delve(&dir, &["link", q, "--crux", "x"]);
    assert!(!o.status.success() && err(&o).contains("plain page"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, q), before, "nothing written");
}
