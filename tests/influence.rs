//! Step 6.1: the influence-link words (how it's known, carrier, pushed or
//! pulled), scan's two new problems and its warnings, and the commands that
//! write the words. One assertion per case the brief names. Most run the
//! real `delve` on a throwaway library, as the user and agents do.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::graph::{self, Known, Label, Push};
use delve::testdir::TestDir;

mod common;

/// A throwaway library: a README, and each (id, frontmatter lines) as
/// `pages/ID.md` with that id as its title.
fn library(pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new("influence");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {id}\n{lines}---\n")).unwrap();
    }
    dir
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

/// The warnings of one kind, as (page, other, text).
fn warnings(report: &serde_json::Value, kind: &str) -> Vec<(String, String, String)> {
    let s = |w: &serde_json::Value, key: &str| w[key].as_str().unwrap_or("").to_string();
    report["warnings"].as_array().unwrap_or_else(|| panic!("no warnings array: {report}")).iter().filter(|w| w["kind"] == kind).map(|w| (s(w, "page"), s(w, "other"), s(w, "text"))).collect()
}

fn problems(report: &serde_json::Value) -> Vec<String> {
    report["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
}

fn no_warnings(report: &serde_json::Value) -> bool {
    report["warnings"].as_array().is_some_and(|w| w.is_empty())
}

// ---- scan ----

#[test]
fn an_unreadable_when_is_a_warning_naming_the_page_and_scan_still_passes() {
    let dir = library(&[("verse", "when: Psalm 139 to 2026\n")]);
    let (report, passed) = scan(&dir);
    assert_eq!(warnings(&report, "unreadable-when"), [("verse".to_string(), String::new(), "Psalm 139 to 2026".to_string())]);
    assert!(passed, "a warning doesn't change the exit code: {:?}", problems(&report));
}

#[test]
fn an_influence_parent_that_starts_after_the_child_is_a_problem() {
    let dir = library(&[("p", "when: 1960\n"), ("x", "when: 1950\nparents:\n  - p | influence | own-words\n")]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'p'") && p.contains("'x'") && p.contains("1960") && p.contains("1950")), "{:?}", problems(&report));
}

#[test]
fn an_influence_child_older_than_the_page_is_a_problem() {
    let dir = library(&[("x", "when: 1960\nchildren:\n  - c | influence | own-words\n"), ("c", "when: c. 375 BC\n")]);
    let (report, passed) = scan(&dir);
    assert!(!passed && problems(&report).iter().any(|p| p.contains("'x'") && p.contains("'c'") && p.contains("375 BC")), "{:?}", problems(&report));
}

#[test]
fn an_influence_link_with_the_same_start_year_is_clean() {
    let dir = library(&[("p", "when: 1948\n"), ("x", "when: 1948–1953\nparents:\n  - p | influence | own-words\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && no_warnings(&report), "{report}");
}

#[test]
fn an_influence_link_with_an_undated_end_is_a_warning() {
    let dir = library(&[("p", ""), ("x", "when: 1950\nparents:\n  - p | influence | own-words\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && warnings(&report, "undated-end").iter().any(|(page, other, _)| page == "x" && other == "p"), "{report}");
}

#[test]
fn an_influence_link_with_an_unreadable_end_is_a_warning() {
    let dir = library(&[("p", "when: the Renaissance\n"), ("x", "when: 1950\nparents:\n  - p | influence | own-words\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && warnings(&report, "unreadable-end").iter().any(|(page, other, _)| page == "x" && other == "p"), "{report}");
}

#[test]
fn an_influence_link_with_no_how_its_known_word_is_a_warning() {
    let dir = library(&[("p", "when: 1940\n"), ("x", "when: 1950\nparents:\n  - p | influence\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && warnings(&report, "no-known") == [("x".to_string(), "p".to_string(), "p | influence".to_string())], "{report}");
}

/// p (1940) led to x (1950), the link written on x with these words.
fn dated_pair(words: &str) -> TestDir {
    library(&[("p", "when: 1940\n"), ("x", &format!("when: 1950\nsources:\n  - one\nparents:\n  - p | {words}\n"))])
}

#[test]
fn exposure_with_documented_is_a_problem() {
    let (report, passed) = scan(&dated_pair("influence | exposure | DOCUMENTED"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("exposure link can't be DOCUMENTED")), "{:?}", problems(&report));
}

#[test]
fn exposure_with_an_agents_documented_is_a_problem() {
    let (report, passed) = scan(&dated_pair("influence | exposure | agent: DOCUMENTED"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("exposure link can't be DOCUMENTED")), "{:?}", problems(&report));
}

#[test]
fn inference_with_documented_is_a_problem() {
    let (report, passed) = scan(&dated_pair("influence | inference | DOCUMENTED"));
    assert!(!passed && problems(&report).iter().any(|p| p.contains("inference link can't be DOCUMENTED")), "{:?}", problems(&report));
}

#[test]
fn own_words_with_documented_is_clean() {
    let (report, passed) = scan(&dated_pair("influence | own-words | DOCUMENTED | 1"));
    assert!(passed && no_warnings(&report), "{report}");
}

#[test]
fn an_unknown_carrier_is_a_warning() {
    let (report, passed) = scan(&dated_pair("influence | own-words | via radio"));
    assert!(passed && warnings(&report, "unknown-via") == [("x".to_string(), "p".to_string(), "via radio".to_string())], "{report}");
}

#[test]
fn two_known_carriers_are_clean() {
    let (report, passed) = scan(&dated_pair("influence | own-words | via book | via meeting"));
    assert!(passed && no_warnings(&report), "{report}");
}

#[test]
fn pushed_with_no_source_number_is_a_warning() {
    let (report, passed) = scan(&dated_pair("influence | own-words | pushed"));
    assert!(passed && warnings(&report, "pushed-no-source").iter().any(|(page, other, _)| page == "x" && other == "p"), "{report}");
}

#[test]
fn pushed_with_a_source_number_is_clean() {
    let (report, passed) = scan(&dated_pair("influence | own-words | pushed | 1"));
    assert!(passed && no_warnings(&report), "{report}");
}

#[test]
fn own_words_on_a_link_that_isnt_an_influence_link_is_a_warning() {
    let (report, _) = scan(&dated_pair("own-words"));
    assert_eq!(warnings(&report, "not-influence").len(), 1, "{report}");
}

#[test]
fn a_carrier_on_a_link_that_isnt_an_influence_link_is_a_warning() {
    let (report, _) = scan(&dated_pair("via book"));
    assert_eq!(warnings(&report, "not-influence").len(), 1, "{report}");
}

#[test]
fn pulled_on_a_link_that_isnt_an_influence_link_is_a_warning() {
    let (report, _) = scan(&dated_pair("pulled"));
    assert_eq!(warnings(&report, "not-influence").len(), 1, "{report}");
}

#[test]
fn both_pushed_and_pulled_is_a_warning() {
    let (report, passed) = scan(&dated_pair("influence | own-words | pushed | pulled | 1"));
    assert!(passed && warnings(&report, "pushed-and-pulled").len() == 1, "{report}");
}

#[test]
fn scan_warnings_lists_them_and_json_has_them() {
    let dir = library(&[("verse", "when: Psalm 139 to 2026\n"), ("p", "when: 1940\n"), ("x", "when: 1950\nparents:\n  - p | influence | via radio\n")]);
    let o = delve(&dir, &["scan", "--warnings"]);
    let listed = out(&o);
    assert!(o.status.success(), "{}", err(&o));
    assert!(listed.lines().any(|l| l.contains("verse") && l.contains("Psalm 139 to 2026")), "{listed}");
    assert!(listed.lines().any(|l| l.contains("x") && l.contains("p") && l.contains("via radio")), "{listed}");
    let (report, _) = scan(&dir);
    assert_eq!(report["warnings"].as_array().map(Vec::len), Some(3), "unreadable when, no how-it's-known word, via radio: {report}");
    let summary = out(&delve(&dir, &["scan"]));
    assert!(summary.lines().last().is_some_and(|l| l.contains("3 warnings") && l.contains("delve scan --warnings")), "{summary}");
}

// ---- reading and writing back ----

#[test]
fn todays_link_lines_write_back_byte_for_byte() {
    for line in [
        "josiah-macy-jr-foundation | DOCUMENTED | 1",
        "first-lsd-conferences-1959 | for | DOCUMENTED | 1",
        "some-counter-claim | against | agent claude/claude-opus-5-5: DISPUTED | 2",
        "abramson-cia-study | DISPUTED | 2",
        "b | for | agent claude/claude-opus-5-5: DISPUTED | 1",
        "macy-conferences | influence | agent: DOCUMENTED | 2, 1",
        "x | influence",
        "x",
    ] {
        assert_eq!(graph::parse_link(line).unwrap().line(), line);
    }
}

#[test]
fn the_example_line_reads_every_word_and_writes_back() {
    let line = "macy-conferences | influence | own-words | via meeting | pulled | agent: DOCUMENTED | 1, 2";
    let w = graph::parse_link(line).unwrap();
    assert_eq!((w.influence, w.known, w.via.clone(), w.push.clone()), (true, Some(Known::OwnWords), vec!["meeting".to_string()], vec![Push::Pulled]));
    assert_eq!((w.label, w.by_agent, w.numbers.clone()), (Label::Documented, true, vec![1, 2]));
    assert_eq!(w.line(), line);
}

#[test]
fn two_ways_known_on_one_link_is_a_parse_error() {
    assert!(graph::parse_link("p | influence | own-words | exposure").is_err());
}

/// a (1940) led to b (1950), written on a with all three words.
fn written_pair(words: &str) -> TestDir {
    library(&[("a", &format!("when: 1940\nsources:\n  - one\n  - two\nchildren:\n  - b | {words}\n")), ("b", "when: 1950\n")])
}

#[test]
fn confirming_keeps_the_words() {
    let dir = written_pair("influence | own-words | via meeting | pulled | agent: DOCUMENTED | 1");
    let o = delve(&dir, &["confirm", "a", "b"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | influence | own-words | via meeting | pulled | DOCUMENTED | 1\n"), "{}", page(&dir, "a"));
}

#[test]
fn citing_keeps_the_words() {
    let dir = written_pair("influence | own-words | via meeting | pulled | 1");
    let o = delve(&dir, &["cite", "a", "b", "1, 2"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | influence | own-words | via meeting | pulled | 1, 2\n"), "{}", page(&dir, "a"));
}

#[test]
fn a_merge_renumbers_and_keeps_the_words() {
    let dir = library(&[
        ("keep", "kind: claim\nsources:\n  - kept source\n"),
        ("drop", "kind: claim\nwhen: 1940\nsources:\n  - dropped source\nchildren:\n  - c | influence | exposure | via book | pushed | 1\n"),
        ("c", "when: 1950\n"),
    ]);
    let o = delve(&dir, &["merge", "drop", "keep"]);
    assert!(o.status.success(), "{}", err(&o));
    let o = delve(&dir, &["confirm", "drop", "--merge"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "keep").contains("  - c | influence | exposure | via book | pushed | 2\n"), "{}", page(&dir, "keep"));
}

// ---- writing ----

#[test]
fn link_writes_the_influence_words() {
    let dir = library(&[("a", "when: 1940\n"), ("b", "when: 1950\n")]);
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "exposure", "--via", "book"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("children:\n  - b | influence | exposure | via book\n"), "{}", page(&dir, "a"));
}

#[test]
fn influence_without_known_is_refused() {
    let dir = library(&[("a", ""), ("b", "")]);
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence"]);
    assert!(!o.status.success() && err(&o).contains("--known"), "{}", err(&o));
}

#[test]
fn known_without_influence_is_refused() {
    let dir = library(&[("a", ""), ("b", "")]);
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--known", "exposure"]);
    assert!(!o.status.success() && err(&o).contains("--influence"), "{}", err(&o));
}

#[test]
fn an_unknown_carrier_is_refused_naming_the_six() {
    let dir = library(&[("a", ""), ("b", "")]);
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "exposure", "--via", "radio"]);
    assert!(!o.status.success() && err(&o).contains("book, teacher, meeting, money, institution or media"), "{}", err(&o));
    assert!(!page(&dir, "a").contains("children"), "nothing written");
}

#[test]
fn documented_on_an_exposure_link_is_refused_and_disputed_is_written() {
    let dir = library(&[("a", "when: 1940\n"), ("b", "when: 1950\n")]);
    assert!(delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "exposure", "--via", "book"]).status.success());
    let o = delve(&dir, &["label", "b", "a", "documented"]);
    assert!(!o.status.success() && err(&o).contains("an exposure link can't be DOCUMENTED: that it moved them is DISPUTED without their own words"), "{}", err(&o));
    assert!(!page(&dir, "a").contains("DOCUMENTED"));
    let o = delve(&dir, &["label", "b", "a", "disputed"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | influence | exposure | via book | agent: DISPUTED\n"), "{}", page(&dir, "a"));
}

#[test]
fn the_windows_label_key_is_refused_too() {
    let dir = written_pair("influence | exposure");
    let g = graph::load(&dir);
    let refused = delve::write::set_link_label(&g, "a", "b", Label::Documented);
    assert!(refused.as_ref().is_err_and(|e| e.contains("an exposure link can't be DOCUMENTED")), "{:?}", refused.map(|c| c.what));
}

#[test]
fn confirming_an_agents_documented_on_an_inference_link_is_refused() {
    let dir = written_pair("influence | inference | agent: DOCUMENTED | 1");
    let o = delve(&dir, &["confirm", "a", "b"]);
    assert!(!o.status.success() && err(&o).contains("an inference link can't be DOCUMENTED"), "{}", err(&o));
    assert!(page(&dir, "a").contains("agent: DOCUMENTED"), "not confirmed");
}

#[test]
fn setting_exposure_on_a_documented_link_is_refused() {
    let dir = written_pair("influence | own-words | DOCUMENTED | 1");
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "exposure"]);
    assert!(!o.status.success() && err(&o).contains("an exposure link can't be DOCUMENTED"), "{}", err(&o));
}

#[test]
fn link_on_a_link_thats_there_sets_the_words_and_keeps_the_rest() {
    let dir = written_pair("for | agent: DISPUTED | 1");
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "inference", "--via", "media", "--pulled"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | for | influence | inference | via media | pulled | agent: DISPUTED | 1\n"), "{}", page(&dir, "a"));
}

#[test]
fn pushed_with_no_source_writes_the_link_and_says_to_cite() {
    let dir = library(&[("a", "when: 1940\n"), ("b", "when: 1950\n")]);
    let o = delve(&dir, &["link", "a", "--parent-of", "b", "--influence", "--known", "own-words", "--pushed"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | influence | own-words | pushed\n"), "{}", page(&dir, "a"));
    assert!(out(&o).contains("pushed needs a source: delve cite a b N"), "{}", out(&o));
}

#[test]
fn page_takes_the_same_words_as_link() {
    let by_link = library(&[("a", "when: 1940\n"), ("b", "when: 1950\n")]);
    assert!(delve(&by_link, &["link", "a", "--parent-of", "b", "--influence", "--known", "exposure", "--via", "book", "--pulled"]).status.success());
    let by_page = library(&[("a", "when: 1940\n"), ("b", "when: 1950\n")]);
    let o = delve_in(&by_page, &["page"], Some("id: a\nparent-of: b\ninfluence: exposure via book pulled\n"));
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(page(&by_page, "a"), page(&by_link, "a"));
}

#[test]
fn a_bad_influence_word_in_a_page_refuses_the_whole_page() {
    let dir = library(&[("a", ""), ("b", "")]);
    let before = page(&dir, "a");
    let o = delve_in(&dir, &["page"], Some("id: a\nwhen: 1940\nparent-of: b\ninfluence: exposure via radio\n"));
    assert!(!o.status.success() && err(&o).contains("line 4"), "{}", err(&o));
    assert_eq!(page(&dir, "a"), before, "nothing written");
}

#[test]
fn accepting_a_page_leaves_an_agents_documented_on_an_exposure_link_waiting() {
    let dir = library(&[
        ("a", "from: agent\nwhen: 1940\nsources:\n  - one\nchildren:\n  - b | influence | exposure | agent: DOCUMENTED | 1\n  - c | agent: DISPUTED\n"),
        ("b", "when: 1950\n"),
        ("c", ""),
    ]);
    delve::write::accept(&graph::load(&dir), "a").unwrap();
    let text = page(&dir, "a");
    assert!(text.contains("  - b | influence | exposure | agent: DOCUMENTED | 1\n"), "stays the agent's: {text}");
    assert!(text.contains("  - c | DISPUTED\n") && !text.contains("from: agent"), "the rest is accepted: {text}");
}

#[test]
fn a_page_that_cites_its_pushed_link_gets_no_cite_reminder() {
    let dir = library(&[("a", "when: 1940\nsources:\n  - one\n"), ("b", "when: 1950\n")]);
    let o = delve_in(&dir, &["page"], Some("id: a\nparent-of: b\ncite: 1\ninfluence: own-words pushed\n"));
    assert!(o.status.success(), "{}", err(&o));
    assert!(page(&dir, "a").contains("  - b | influence | own-words | pushed | 1\n"), "{}", page(&dir, "a"));
    assert!(!out(&o).contains("pushed needs a source"), "{}", out(&o));
}

#[test]
fn show_prints_the_words() {
    let dir = written_pair("influence | exposure | via book | pulled");
    let o = delve(&dir, &["show", "b"]);
    assert!(out(&o).contains("parent a: influence: came from · exposure · via book · pulled"), "{}", out(&o));
}

// The coordinator's review round (Dec 2 2026): a link written on both pages,
// how it's known on one line and the agent's DOCUMENTED on the other.

fn split_pair() -> TestDir {
    library(&[
        ("a", "when: 1940\nchildren:\n  - b | influence | exposure\n"),
        ("b", "when: 1950\nsources:\n  - one\nparents:\n  - a | influence | agent: DOCUMENTED | 1\n"),
    ])
}

#[test]
fn documented_and_exposure_on_the_two_sides_is_a_problem() {
    let (report, passed) = scan(&split_pair());
    assert!(!passed && problems(&report).iter().any(|p| p.contains("exposure link can't be DOCUMENTED")), "{:?}", problems(&report));
}

#[test]
fn confirming_documented_when_the_other_side_says_exposure_is_refused() {
    let dir = split_pair();
    let o = delve(&dir, &["confirm", "b", "a"]);
    assert!(!o.status.success() && err(&o).contains("an exposure link can't be DOCUMENTED"), "{}", err(&o));
    assert!(page(&dir, "b").contains("agent: DOCUMENTED"), "not confirmed");
}

#[test]
fn the_graph_says_a_held_mark_cant_be_confirmed() {
    let g = graph::load(&split_pair());
    assert!(g.held("b", Some("a")).is_some_and(|why| why.contains("exposure link can't be DOCUMENTED")));
    assert!(g.held("b", None).is_none());
}

#[test]
fn accepting_a_page_whose_only_mark_is_held_says_why() {
    let dir = written_pair("influence | exposure | agent: DOCUMENTED | 1");
    let refused = delve::write::accept(&graph::load(&dir), "a");
    assert!(refused.as_ref().is_err_and(|e| e.contains("an exposure link can't be DOCUMENTED")), "{:?}", refused.map(|c| c.what));
}
