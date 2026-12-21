//! `funds` and `steers` between groups: the two link words that tie one
//! group to another, with an optional `when SPAN`; scan's problems and
//! warnings for them; and `delve link --funds|--steers` and `delve page`'s
//! `funds:` and `steers:` lines. One test per case (numbered in the
//! names). Most run the real `delve` on a throwaway library.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with these pages (id, frontmatter lines after the title).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("ties-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: Page {id}\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// A group page's own lines: kind and seat, then `more`.
fn group(more: &str) -> String {
    format!("kind: group\nwhere: Washington\n{more}")
}

/// group-a (two sources) writes `children: [group-b | WORDS]`; group-b is
/// a group too.
fn tied(name: &str, words: &str) -> TestDir {
    library(name, &[("group-a", &group(&format!("sources:\n  - one\n  - two\nchildren:\n  - group-b | {words}\n"))), ("group-b", &group(""))])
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

// ---- scan ----

/// Test 1: a sourced `funds` line between two groups is clean, and the
/// graph reads it as funds, span 1973–, from either end.
#[test]
fn t01_a_sourced_funds_line_between_groups_is_clean() {
    let dir = tied("clean", "funds | when 1973– | 2");
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty(), "{:?}", problems(&report));
    assert!(all_warnings(&report).is_empty(), "{:?}", all_warnings(&report));
    // Landed with the code: these name the fields this build adds.
    let g = delve::graph::load(&dir);
    let link = g.links.iter().find(|l| l.from == "group-a" && l.to == "group-b").unwrap();
    assert_eq!((link.funds, link.steers, link.when.as_deref()), (true, false, Some("1973–")));
    let down = &g.neighbours("group-a").children[0];
    assert_eq!((down.id.as_str(), down.funds, down.steers, down.when.as_deref()), ("group-b", true, false, Some("1973–")));
    let up = &g.neighbours("group-b").parents[0];
    assert_eq!((up.id.as_str(), up.funds, up.when.as_deref()), ("group-a", true, Some("1973–")), "seen from either end");
}

/// Test 2: `funds` with no source number is a problem naming both pages.
#[test]
fn t02_funds_with_no_source_is_a_problem() {
    let (report, passed) = scan(&tied("funds-nosource", "funds | when 1973–"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("group-a") && p.contains("group-b") && p.contains("funds needs a source number")), "{:?}", problems(&report));
}

/// Test 3: the same for `steers`, and a sourced `steers` line is clean.
#[test]
fn t03_steers_with_no_source_is_a_problem() {
    let (report, passed) = scan(&tied("steers-nosource", "steers | when 1973–"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("group-a") && p.contains("group-b") && p.contains("steers needs a source number")), "{:?}", problems(&report));
    let (report, passed) = scan(&tied("steers-clean", "steers | 1"));
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
}

/// Test 4: a non-group page at either end is a problem naming it (and a
/// claim's kind).
#[test]
fn t04_a_tie_with_a_non_group_end_is_a_problem() {
    let dir = library("claim-end", &[("group-a", &group("sources:\n  - one\nchildren:\n  - c | funds | 1\n")), ("c", "kind: claim\n")]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'c'") && p.contains("claim") && p.contains("group")), "{:?}", problems(&report));
    let dir = library("plain-end", &[("p", "sources:\n  - one\nchildren:\n  - group-b | funds | 1\n"), ("group-b", &group(""))]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'p'") && p.contains("group")), "{:?}", problems(&report));
}

/// Test 5: a tie can't also be an influence, or for or against.
#[test]
fn t05_a_tie_with_influence_or_a_stance_is_a_problem() {
    let (report, passed) = scan(&tied("with-influence", "funds | influence | 2"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("group-b") && p.contains("a tie can't also say influence")), "{:?}", problems(&report));
    let (report, passed) = scan(&tied("with-for", "steers | for | 2"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("group-b") && p.contains("a tie can't also say for")), "{:?}", problems(&report));
}

/// Test 6: one line may say both words, with one span.
#[test]
fn t06_both_words_on_one_line_read() {
    let dir = tied("both", "funds | steers | when 1973–1990 | 2");
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
    // Landed with the code: these name the fields this build adds.
    let words = delve::graph::parse_link("group-b | funds | steers | when 1973–1990 | 2").unwrap();
    assert_eq!((words.funds, words.steers, words.when.as_deref()), (true, true, Some("1973–1990")));
}

/// Test 7: an unreadable span is `unreadable-tie-when`; `when` on a plain
/// parent link is `when-not-tie`. Warnings: the scan still passes.
#[test]
fn t07_an_unreadable_span_and_a_span_on_a_plain_link_are_warnings() {
    let (report, passed) = scan(&tied("unreadable", "funds | when nineteen-seventies | 2"));
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "unreadable-tie-when"), [("group-a".to_string(), "group-b".to_string(), "when nineteen-seventies".to_string())], "{report}");
    let (report, passed) = scan(&tied("not-tie", "when 1973 | 2"));
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "when-not-tie"), [("group-a".to_string(), "group-b".to_string(), "when 1973".to_string())], "{report}");
}

/// Test 8: no subject passes down a tie; one still passes down a plain
/// parent link.
#[test]
fn t08_no_subject_passes_down_a_tie() {
    let dir = library(
        "subjects",
        &[
            ("group-a", &group("subjects: [politics]\nsources:\n  - one\nchildren:\n  - group-b | funds | 1\n  - group-c\n")),
            ("group-b", &group("")),
            ("group-c", &group("")),
        ],
    );
    let g = delve::graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert_eq!(g.neighbours("group-b").parents.len(), 1, "the tie is read as a link");
    assert!(g.get("group-b").unwrap().subjects.is_empty(), "a tie passes no subjects: {:?}", g.get("group-b").unwrap().subjects);
    assert_eq!(g.get("group-c").unwrap().subjects, ["politics"], "a plain parent link still does");
}

// ---- delve link ----

fn two_groups(name: &str) -> TestDir {
    library(name, &[("group-a", &group("")), ("group-b", &group(""))])
}

/// Test 9: on unlinked pages, `--funds --when` writes the line on the
/// acting group's `children:` and says the `delve cite` to run.
#[test]
fn t09_link_funds_writes_the_line_and_says_to_cite() {
    let dir = two_groups("link-new");
    let o = delve(&dir, &["link", "group-a", "--funds", "group-b", "--when", "1973"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("children:\n  - group-b | funds | when 1973\n"), "{}", page(&dir, "group-a"));
    assert!(!page(&dir, "group-b").contains("group-a"), "written on one side only: {}", page(&dir, "group-b"));
    assert!(out(&o).contains("delve cite group-a group-b N"), "{}", out(&o));
}

/// Test 10: on a plain link that's there, `--steers` adds the word and
/// keeps the label and source; `--when ""` takes a span away.
#[test]
fn t10_link_steers_on_a_link_thats_there_keeps_its_label_and_source() {
    let dir = library("link-there", &[("group-a", &group("sources:\n  - one\n  - two\nchildren:\n  - group-b | agent: DOCUMENTED | 2\n")), ("group-b", &group(""))]);
    let o = delve(&dir, &["link", "group-a", "--steers", "group-b"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("  - group-b | steers | agent: DOCUMENTED | 2\n"), "{}", page(&dir, "group-a"));
    assert!(!out(&o).contains("delve cite"), "it has a source: {}", out(&o));
    let o = delve(&dir, &["link", "group-a", "--steers", "group-b", "--when", "1973–1990"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("  - group-b | steers | when 1973–1990 | agent: DOCUMENTED | 2\n"), "{}", page(&dir, "group-a"));
    let o = delve(&dir, &["link", "group-a", "--steers", "group-b", "--when", ""]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("  - group-b | steers | agent: DOCUMENTED | 2\n"), "{}", page(&dir, "group-a"));
}

/// Test 11: a tie runs down from the group that acts; OTHER already ID's
/// parent is refused, and nothing is written.
#[test]
fn t11_link_funds_up_to_a_parent_is_refused() {
    let dir = library("link-up", &[("group-a", &group("parents:\n  - group-b\n")), ("group-b", &group(""))]);
    let (a, b) = (page(&dir, "group-a"), page(&dir, "group-b"));
    let o = delve(&dir, &["link", "group-a", "--funds", "group-b"]);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("a tie runs from the group that acts down to the one it funds or steers") && err(&o).contains("parent"), "{}", err(&o));
    assert_eq!((page(&dir, "group-a"), page(&dir, "group-b")), (a, b), "nothing written");
}

/// Review of 7.1b: a link written on both pages gets the tie words on one
/// side only, the side that cites, so scan stays clean and no cite is asked.
#[test]
fn review_a_link_written_on_both_sides_gets_the_tie_on_the_cited_side() {
    let dir = library("link-both", &[("group-a", &group("sources:\n  - one\n  - two\nchildren:\n  - group-b | 2\n")), ("group-b", &group("parents:\n  - group-a\n"))]);
    let o = delve(&dir, &["link", "group-a", "--funds", "group-b"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("  - group-b | funds | 2\n"), "{}", page(&dir, "group-a"));
    assert!(page(&dir, "group-b").contains("parents:\n  - group-a\n"), "the uncited side is left alone: {}", page(&dir, "group-b"));
    assert!(!out(&o).contains("delve cite"), "{}", out(&o));
    let (report, ok) = scan(&dir);
    assert!(ok && problems(&report).is_empty(), "{:?}", problems(&report));
    // Neither side cites: the words go on the first side, and it says to cite.
    let dir = library("link-both-bare", &[("group-a", &group("children:\n  - group-b\n")), ("group-b", &group("parents:\n  - group-a\n"))]);
    let o = delve(&dir, &["link", "group-a", "--steers", "group-b"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-a").contains("  - group-b | steers\n") && page(&dir, "group-b").contains("parents:\n  - group-a\n"), "{}{}", page(&dir, "group-a"), page(&dir, "group-b"));
    assert!(out(&o).contains("delve cite group-a group-b N"), "{}", out(&o));
}

/// Review of 7.1b: a span can't carry `|` or a line break into the line.
#[test]
fn review_a_span_with_a_bar_or_line_break_is_refused() {
    for span in ["1973 | 2", "1973\nlabel: FALSE"] {
        let dir = two_groups("span-bad");
        let before = page(&dir, "group-a");
        let o = delve(&dir, &["link", "group-a", "--funds", "group-b", "--when", span]);
        assert!(!o.status.success() && err(&o).contains("span"), "{span:?}: {}{}", out(&o), err(&o));
        assert_eq!(page(&dir, "group-a"), before, "nothing written");
    }
    let dir = two_groups("span-bad-page");
    let o = delve_in(&dir, &["page"], Some("id: group-a\nparent-of: group-b\nfunds: 1973 | 2\n"));
    assert!(!o.status.success() && err(&o).contains("span"), "{}{}", out(&o), err(&o));
    assert!(!page(&dir, "group-a").contains("funds"), "{}", page(&dir, "group-a"));
}

/// Second review of 7.1b (Gemini): a tie written on one side and a plain
/// line on the other still passes no subjects; the pair is a tie.
#[test]
fn review_no_subject_passes_down_a_two_sided_tie() {
    let dir = library("subjects-both", &[("group-a", &group("subjects: [politics]\nsources:\n  - one\nchildren:\n  - group-b | funds | 1\n")), ("group-b", &group("parents:\n  - group-a\n"))]);
    let g = delve::graph::load(&dir);
    assert!(g.get("group-b").unwrap().subjects.is_empty(), "{:?}", g.get("group-b").unwrap().subjects);
}

/// Second review of 7.1b: a tie on one line and influence, for or against
/// on the other side's line of the same pair is a problem.
#[test]
fn review_a_tie_and_a_stance_or_influence_split_across_sides_is_a_problem() {
    for other in ["group-a | for", "group-a | influence | own-words"] {
        let dir = library("split-words", &[("group-a", &group("when: 1950\nsources:\n  - one\nchildren:\n  - group-b | funds | 1\n")), ("group-b", &group(&format!("when: 1960\nparents:\n  - {other}\n")))]);
        let (report, passed) = scan(&dir);
        assert!(!passed && problems(&report).iter().any(|p| p.contains("group-a") && p.contains("group-b") && p.contains("a tie can't also say")), "{other}: {:?}", problems(&report));
    }
}

/// Second review of 7.1b: `delve stance` won't put for or against on a
/// tie, and nothing is written; taking a stance off is still fine.
#[test]
fn review_stance_refuses_a_tie() {
    let dir = tied("stance", "funds | 1");
    let before = page(&dir, "group-a");
    let o = delve(&dir, &["stance", "group-a", "group-b", "for"]);
    assert!(!o.status.success() && err(&o).contains("funds"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, "group-a"), before);
    let o = delve(&dir, &["stance", "group-a", "group-b", "none"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
}

/// Second review of 7.1b: a span is read from tie lines only, so a stray
/// `when` on a plain line or a jump doesn't become the pair's span.
#[test]
fn review_a_span_comes_from_tie_lines_only() {
    let dir = library("span-from-tie", &[("group-a", &group("children:\n  - group-b | when 1973\n")), ("group-b", &group("sources:\n  - one\nparents:\n  - group-a | funds | when 1980 | 1\n"))]);
    let g = delve::graph::load(&dir);
    assert_eq!(g.neighbours("group-b").parents[0].when.as_deref(), Some("1980"));
    let dir = library("span-on-jump", &[("group-a", &group("sources:\n  - one\njumps:\n  - group-b | funds | when 1973 | 1\n")), ("group-b", &group(""))]);
    let g = delve::graph::load(&dir);
    assert_eq!(g.neighbours("group-a").jumps[0].when, None);
}

/// Second review of 7.1b: on a link written on both pages, the side that
/// cites and is already a tie takes the words; and influence on a side
/// `delve link` can't write (a long page) still refuses the tie.
#[test]
fn review_link_prefers_the_cited_tie_side_and_checks_every_side() {
    let dir = library("prefer-tie", &[("group-a", &group("sources:\n  - one\nchildren:\n  - group-b | 1\n")), ("group-b", &group("sources:\n  - one\n  - two\nparents:\n  - group-a | funds | when 1973 | 2\n"))]);
    let a = page(&dir, "group-a");
    let o = delve(&dir, &["link", "group-a", "--steers", "group-b", "--when", ""]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-b").contains("  - group-a | funds | steers | 2\n"), "{}", page(&dir, "group-b"));
    assert_eq!(page(&dir, "group-a"), a, "the other side is left alone");
    let dir = library("long-side", &[("group-a", &group("long: true\nwhen: 1950\nchildren:\n  - group-b | influence | own-words\n")), ("group-b", &group("when: 1960\nparents:\n  - group-a\n"))]);
    let b = page(&dir, "group-b");
    let o = delve(&dir, &["link", "group-a", "--funds", "group-b"]);
    assert!(!o.status.success() && err(&o).contains("influence"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, "group-b"), b);
}

/// Review of 7.1b: `delve show` lists a tie's words on both pages.
#[test]
fn review_show_says_the_tie() {
    let dir = tied("show", "funds | steers | when 1973– | 2");
    let o = delve(&dir, &["show", "group-a"]);
    assert!(out(&o).contains("child group-b: funds · steers · when 1973–"), "{}", out(&o));
    let o = delve(&dir, &["show", "group-b"]);
    assert!(out(&o).contains("parent group-a: funds · steers · when 1973–"), "{}", out(&o));
}

/// Test 12: one order, which FORMAT.md states: id, funds, steers, when
/// SPAN, label, source numbers; a round trip keeps the line.
#[test]
fn t12_the_words_have_one_order_and_round_trip() {
    let line = "group-b | funds | steers | when 1973– | agent: DOCUMENTED | 1, 2";
    assert_eq!(delve::graph::parse_link(line).unwrap().line(), line);
    assert_eq!(delve::graph::parse_link("group-b | 1, 2 | agent: DOCUMENTED | when 1973– | steers | funds").unwrap().line(), line);
    let format = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("FORMAT.md")).unwrap();
    assert!(format.contains(line), "FORMAT.md gives the example line in that order");
    // delve link and delve page write the same line.
    let by_link = library("order-link", &[("group-a", &group("sources:\n  - one\n")), ("group-b", &group(""))]);
    assert!(delve(&by_link, &["link", "group-a", "--steers", "group-b", "--funds", "group-b", "--when", "1973–"]).status.success());
    assert!(delve(&by_link, &["cite", "group-a", "group-b", "1"]).status.success());
    assert!(page(&by_link, "group-a").contains("  - group-b | funds | steers | when 1973– | 1\n"), "{}", page(&by_link, "group-a"));
    let by_page = library("order-page", &[("group-a", &group("sources:\n  - one\n")), ("group-b", &group(""))]);
    let o = delve_in(&by_page, &["page"], Some("id: group-a\nparent-of: group-b\ncite: 1\nsteers: 1973–\nfunds:\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert_eq!(page(&by_page, "group-a"), page(&by_link, "group-a"));
}

// ---- delve page ----

/// Test 13: `funds:` under `parent-of:` (this page acts), `steers:` under
/// `child-of:` (the other page acts), and `funds:` under `jump-to:` refused
/// with its line number.
#[test]
fn t13_page_writes_ties_under_its_links() {
    let dir = two_groups("page");
    let o = delve_in(&dir, &["page"], Some("title: Group new\nkind: group\nwhere: Boston\nparent-of: group-b\nfunds: 1973–\ncite: 1\nsource: A report (1974) --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-new").contains("children:\n  - group-b | funds | when 1973– | 1\n"), "{}", page(&dir, "group-new"));
    let o = delve_in(&dir, &["page"], Some("title: Group steered\nkind: group\nwhere: Boston\nchild-of: group-a\nsteers:\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "group-steered").contains("parents:\n  - group-a | steers\n"), "{}", page(&dir, "group-steered"));
    // Landed with the code: these name the fields this build adds.
    let g = delve::graph::load(&dir);
    let link = g.links.iter().find(|l| l.from == "group-a" && l.to == "group-steered").unwrap();
    assert!(link.steers && !link.funds, "group-a steers the new page: {link:?}");
    let before = fs::read_dir(dir.join("pages")).unwrap().count();
    let o = delve_in(&dir, &["page"], Some("title: Group jumped\nkind: group\njump-to: group-a\nfunds: 1980\n"));
    assert!(!o.status.success() && err(&o).contains("line 4"), "{}{}", out(&o), err(&o));
    assert_eq!(fs::read_dir(dir.join("pages")).unwrap().count(), before, "nothing written");
    let o = delve_in(&dir, &["page"], Some("id: group-a\nparent-of: group-new\nfunds:\nfunds: 1980\n"));
    assert!(!o.status.success() && err(&o).contains("line 4"), "given twice: {}{}", out(&o), err(&o));
}

/// Test 14: the plan's *Try it*: `delve page` makes a group, `delve link
/// --funds --when` writes the line, and scan flags a `steers` line with no
/// source.
#[test]
fn t14_try_it() {
    let dir = library("try-it", &[("b", &group("")), ("c", &group(""))]);
    let o = delve_in(&dir, &["page"], Some("title: A\nkind: group\nwhere: New York\nwhen: 1950\n---\nA foundation.\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "a").contains("\nkind: group\n"), "{}", page(&dir, "a"));
    let o = delve(&dir, &["link", "a", "--funds", "b", "--when", "1973"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "a").contains("  - b | funds | when 1973\n"), "{}", page(&dir, "a"));
    let o = delve(&dir, &["link", "a", "--steers", "c"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let (report, passed) = scan(&dir);
    assert!(!passed, "{report}");
    assert!(problems(&report).iter().any(|p| p.contains("'c'") && p.contains("steers needs a source number")), "{:?}", problems(&report));
}
