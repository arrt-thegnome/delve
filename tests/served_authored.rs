//! `served` and `authored` (step 7.5b): the two link words that tie a
//! person into the map. `served` runs from a group (the parent) down to a
//! person (the child), sourced, with an optional span and `as ROLE`;
//! `authored` from a person down to the works and positions they wrote or
//! argued. Scan's problems and warnings for them, `delve link
//! --served|--authored`, `delve page`'s `served:` and `authored:` lines and
//! `delve show`. One test per case of the brief (numbered in the names).
//! Most run the real `delve` on a throwaway library. The This link pane's
//! line is a scene test (`src/scene/tests.rs`).

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

const PERSON: &str = "title: Edward Bernays\nkind: person\nwhen: 1891–1995\n";
const CPI: &str = "title: Committee on Public Information\nkind: group\nwhere: Washington\nwhen: 1917–1919\n";
const SERVED: &str = "cpi | served | when 1917–1919 | as head of the export service";

/// A library with these pages (id, the frontmatter lines).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("served-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// A work by `by`, from 1928.
fn work(by: &str) -> String {
    format!("title: Propaganda\nkind: work\nformat: book\nby: {by}\nwhen: 1928\n")
}

/// Bernays (one source) with these more lines, and cpi.
fn bernays_and_cpi(name: &str, more: &str) -> TestDir {
    library(name, &[("bernays", &format!("{PERSON}sources:\n  - one\n{more}")), ("cpi", CPI)])
}

/// Bernays (one source) writes `children: [propaganda-1928 | WORDS]`; the
/// work is by `by`.
fn authored(name: &str, person: &str, words: &str, by: &str) -> TestDir {
    library(name, &[("bernays", &format!("{person}sources:\n  - one\nchildren:\n  - propaganda-1928 | {words}\n")), ("propaganda-1928", &work(by))])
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

// ---- scan: served ----

/// Test 1: a sourced served line from a person up to a group is clean,
/// written on either page.
#[test]
fn t01_a_sourced_served_line_is_clean_from_either_side() {
    let dir = bernays_and_cpi("clean", &format!("parents:\n  - {SERVED} | 1\n"));
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty(), "{:?}", problems(&report));
    assert!(all_warnings(&report).is_empty(), "{:?}", all_warnings(&report));
    // Landed with the code: these name the fields this build adds.
    let read = |dir: &Path| {
        let g = delve::graph::load(dir);
        let link = g.links.iter().find(|l| l.from == "cpi" && l.to == "bernays").cloned().unwrap();
        assert_eq!((link.served, link.authored, link.when.as_deref(), link.role.as_deref()), (true, false, Some("1917–1919"), Some("head of the export service")));
        let up = &g.neighbours("bernays").parents[0];
        assert_eq!((up.id.as_str(), up.served, up.role.as_deref()), ("cpi", true, Some("head of the export service")));
        let down = &g.neighbours("cpi").children[0];
        assert_eq!((down.id.as_str(), down.served, down.when.as_deref()), ("bernays", true, Some("1917–1919")), "seen from either end");
    };
    read(&dir);
    let line = SERVED.replacen("cpi", "bernays", 1);
    let dir = library("clean-group-side", &[("bernays", PERSON), ("cpi", &format!("{CPI}sources:\n  - one\nchildren:\n  - {line} | 1\n"))]);
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
    read(&dir);
}

/// Test 2: served with no source number is a problem naming both pages.
#[test]
fn t02_served_with_no_source_is_a_problem() {
    has_problem(&bernays_and_cpi("nosource", &format!("parents:\n  - {SERVED}\n")), &["bernays", "cpi", "served needs a source number"]);
}

/// Test 3: the parent end must be a group and the child end a person: a
/// plain page or a claim above, a group below, and a person written above
/// a group are each a problem naming the page and its kind.
#[test]
fn t03_served_with_the_wrong_end_kinds_is_a_problem() {
    let dir = library("plain-parent", &[("bernays", &format!("{PERSON}sources:\n  - one\nparents:\n  - p | served | 1\n")), ("p", "title: P\n")]);
    has_problem(&dir, &["'p'", "plain page"]);
    let dir = library("claim-parent", &[("bernays", &format!("{PERSON}sources:\n  - one\nparents:\n  - c | served | 1\n")), ("c", "title: C\nkind: claim\n")]);
    has_problem(&dir, &["'c'", "claim"]);
    let dir = library("group-child", &[("g", "title: G\nkind: group\nwhere: Boston\nsources:\n  - one\nparents:\n  - cpi | served | 1\n"), ("cpi", CPI)]);
    has_problem(&dir, &["'g'", "group"]);
    let dir = bernays_and_cpi("person-above", "children:\n  - cpi | served | 1\n");
    has_problem(&dir, &["'bernays'", "person"]);
}

/// Test 4: served on a jump, or with influence, for or funds, is a problem.
#[test]
fn t04_served_on_a_jump_or_with_other_words_is_a_problem() {
    has_problem(&bernays_and_cpi("jump", "jumps:\n  - cpi | served | 1\n"), &["cpi", "served"]);
    has_problem(&bernays_and_cpi("influence", "parents:\n  - cpi | served | influence | own-words | 1\n"), &["cpi", "served", "can't also say influence"]);
    has_problem(&bernays_and_cpi("for", "parents:\n  - cpi | served | for | 1\n"), &["cpi", "served", "can't also say for"]);
    has_problem(&bernays_and_cpi("funds", "parents:\n  - cpi | served | funds | 1\n"), &["cpi", "served", "can't also say funds"]);
}

/// Test 5: `as ROLE` on a plain link is `role-not-served`; an unreadable
/// span on a served line is `unreadable-tie-when`; a span on a served
/// line is no `when-not-tie`.
#[test]
fn t05_role_and_span_warnings() {
    let (report, passed) = scan(&bernays_and_cpi("role-plain", "parents:\n  - cpi | as director | 1\n"));
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "role-not-served"), [("bernays".to_string(), "cpi".to_string(), "as director".to_string())], "{report}");
    let (report, passed) = scan(&bernays_and_cpi("span-bad", "parents:\n  - cpi | served | when nineteen-tens | 1\n"));
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "unreadable-tie-when"), [("bernays".to_string(), "cpi".to_string(), "when nineteen-tens".to_string())], "{report}");
    let (report, passed) = scan(&bernays_and_cpi("span-ok", "parents:\n  - cpi | served | when 1917 | 1\n"));
    assert!(passed && all_warnings(&report).is_empty(), "{report}");
}

// ---- scan: authored ----

/// Test 6: a work whose `by:` names the person (title, its last word or an
/// `aka:` name, as whole words) is clean; one by someone else is
/// `authored-by-other`.
#[test]
fn t06_authored_by_someone_else_is_a_warning() {
    let (report, passed) = scan(&authored("by-him", PERSON, "authored | 1", "Edward L. Bernays"));
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
    let (report, passed) = scan(&authored("by-other", PERSON, "authored | 1", "Walter Lippmann"));
    assert!(passed, "{:?}", problems(&report));
    let found = warnings(&report, "authored-by-other");
    assert!(found.len() == 1 && found[0].0 == "bernays" && found[0].1 == "propaganda-1928" && found[0].2.contains("Walter Lippmann"), "{report}");
    let aka = format!("{PERSON}aka: Eddie Bernays\n");
    let (report, _) = scan(&authored("by-aka", &aka, "authored | 1", "Eddie Bernays"));
    assert!(all_warnings(&report).is_empty(), "{report}");
    // Whole words only: "Bernaysian" isn't Bernays.
    let (report, _) = scan(&authored("part-word", PERSON, "authored | 1", "The Bernaysian School"));
    assert_eq!(warnings(&report, "authored-by-other").len(), 1, "{report}");
}

/// Test 7: authored needs a source, a person above and a work or position
/// below.
#[test]
fn t07_authored_needs_a_source_and_the_right_ends() {
    has_problem(&authored("nosource", PERSON, "authored", "Edward L. Bernays"), &["bernays", "propaganda-1928", "authored needs a source number"]);
    let dir = library("claim-child", &[("bernays", &format!("{PERSON}sources:\n  - one\nchildren:\n  - c | authored | 1\n")), ("c", "title: C\nkind: claim\n")]);
    has_problem(&dir, &["'c'", "claim"]);
    let dir = library("group-parent", &[("cpi", &format!("{CPI}sources:\n  - one\nchildren:\n  - propaganda-1928 | authored | 1\n")), ("propaganda-1928", &work("Edward L. Bernays"))]);
    has_problem(&dir, &["'cpi'", "group"]);
    let dir = library("position-child", &[("bernays", &format!("{PERSON}sources:\n  - one\nchildren:\n  - engineering-consent | authored | 1\n")), ("engineering-consent", "title: The engineering of consent\nkind: position\n")]);
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty(), "{:?}", problems(&report));
}

/// Test 8: a work dated before the person's birth is
/// `authored-before-birth`; an undated person gives none.
#[test]
fn t08_authored_before_birth_is_a_warning() {
    let early = "title: Propaganda\nkind: work\nformat: book\nby: Edward L. Bernays\nwhen: 1885\n";
    let dir = library("early", &[("bernays", &format!("{PERSON}sources:\n  - one\nchildren:\n  - propaganda-1928 | authored | 1\n")), ("propaganda-1928", early)]);
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    let found = warnings(&report, "authored-before-birth");
    assert!(found.len() == 1 && found[0].0 == "bernays" && found[0].1 == "propaganda-1928" && found[0].2.contains("1885") && found[0].2.contains("1891–1995"), "{report}");
    let undated = "title: Edward Bernays\nkind: person\n";
    let dir = library("undated", &[("bernays", &format!("{undated}sources:\n  - one\nchildren:\n  - propaganda-1928 | authored | 1\n")), ("propaganda-1928", early)]);
    let (report, _) = scan(&dir);
    assert!(warnings(&report, "authored-before-birth").is_empty(), "{report}");
}

/// Test 9: no subject passes down served or authored; one still passes
/// down a plain parent link.
#[test]
fn t09_no_subject_passes_down_served_or_authored() {
    let dir = library(
        "subjects-served",
        &[
            ("cpi", &format!("{CPI}subjects: [politics]\nsources:\n  - one\nchildren:\n  - bernays | served | 1\n  - lippmann\n")),
            ("bernays", PERSON),
            ("lippmann", "title: Walter Lippmann\nkind: person\nwhen: 1889–1974\n"),
        ],
    );
    let g = delve::graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(g.get("bernays").unwrap().subjects.is_empty(), "served passes no subjects: {:?}", g.get("bernays").unwrap().subjects);
    assert_eq!(g.get("lippmann").unwrap().subjects, ["politics"], "a plain parent link still does");
    let dir = library(
        "subjects-authored",
        &[
            ("bernays", &format!("{PERSON}subjects: [psychology]\nsources:\n  - one\nchildren:\n  - propaganda-1928 | authored | 1\n  - crystallizing\n")),
            ("propaganda-1928", &work("Edward L. Bernays")),
            ("crystallizing", "title: Crystallizing Public Opinion\nkind: work\nformat: book\nby: Edward L. Bernays\nwhen: 1923\n"),
        ],
    );
    let g = delve::graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(g.get("propaganda-1928").unwrap().subjects.is_empty(), "authored passes no subjects: {:?}", g.get("propaganda-1928").unwrap().subjects);
    assert_eq!(g.get("crystallizing").unwrap().subjects, ["psychology"], "a plain parent link still does");
}

// ---- delve link ----

/// Test 10: on unlinked pages `--served --when --as` writes the line on the
/// person's `parents:` and says the `delve cite` to run; on a line that's
/// there it adds the word and keeps the label and source; `--as ""` takes
/// the role away.
#[test]
fn t10_link_served_writes_the_line_and_keeps_what_is_there() {
    let dir = library("link-new", &[("bernays", PERSON), ("cpi", CPI)]);
    let o = delve(&dir, &["link", "bernays", "--served", "cpi", "--when", "1917–1919", "--as", "head of the export service"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "bernays").contains(&format!("parents:\n  - {SERVED}\n")), "{}", page(&dir, "bernays"));
    assert!(!page(&dir, "cpi").contains("bernays"), "written on one side only: {}", page(&dir, "cpi"));
    assert!(out(&o).contains("delve cite bernays cpi N"), "{}", out(&o));
    let dir = bernays_and_cpi("link-there", "parents:\n  - cpi | agent: DOCUMENTED | 1\n");
    let o = delve(&dir, &["link", "bernays", "--served", "cpi", "--as", "client"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "bernays").contains("  - cpi | served | as client | agent: DOCUMENTED | 1\n"), "{}", page(&dir, "bernays"));
    assert!(!out(&o).contains("delve cite"), "it has a source: {}", out(&o));
    let o = delve(&dir, &["link", "bernays", "--served", "cpi", "--as", ""]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "bernays").contains("  - cpi | served | agent: DOCUMENTED | 1\n"), "{}", page(&dir, "bernays"));
}

/// Test 11: refused, with nothing written: served where the group is the
/// person's child, served to a plain page, authored to a claim.
#[test]
fn t11_link_refuses_the_wrong_way_and_the_wrong_kinds() {
    let check = |name: &str, pages: &[(&str, &str)], args: &[&str], said: &str| {
        let dir = library(name, pages);
        let before: Vec<String> = pages.iter().map(|(id, _)| page(&dir, id)).collect();
        let o = delve(&dir, args);
        assert!(!o.status.success() && err(&o).contains(said), "{name}: {}{}", out(&o), err(&o));
        assert_eq!(pages.iter().map(|(id, _)| page(&dir, id)).collect::<Vec<_>>(), before, "{name}: nothing written");
    };
    let below = format!("{PERSON}children:\n  - cpi\n");
    check("cpi-below", &[("bernays", &below), ("cpi", CPI)], &["link", "bernays", "--served", "cpi"], "a person sits below the groups they served");
    check("plain", &[("bernays", PERSON), ("cpi", "title: CPI\n")], &["link", "bernays", "--served", "cpi"], "group");
    check("claim", &[("bernays", PERSON), ("some-claim", "title: A claim\nkind: claim\n")], &["link", "bernays", "--authored", "some-claim"], "claim");
}

/// Test 12: `--authored` writes the line on the person's `children:`.
#[test]
fn t12_link_authored_writes_on_the_persons_children() {
    let dir = library("authored", &[("bernays", PERSON), ("propaganda-1928", &work("Edward L. Bernays"))]);
    let o = delve(&dir, &["link", "bernays", "--authored", "propaganda-1928"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "bernays").contains("children:\n  - propaganda-1928 | authored\n"), "{}", page(&dir, "bernays"));
    assert!(out(&o).contains("delve cite bernays propaganda-1928 N"), "{}", out(&o));
}

/// Test 13: one order, and a round trip keeps a line.
#[test]
fn t13_the_words_have_one_order_and_round_trip() {
    for line in ["cpi | served | when 1917–1919 | as client | agent: DOCUMENTED | 1, 2", "w | authored | DISPUTED | 3"] {
        assert_eq!(delve::graph::parse_link(line).unwrap().line(), line);
    }
    let shuffled = "cpi | 1, 2 | as client | agent: DOCUMENTED | when 1917–1919 | served";
    assert_eq!(delve::graph::parse_link(shuffled).unwrap().line(), "cpi | served | when 1917–1919 | as client | agent: DOCUMENTED | 1, 2");
    assert!(delve::graph::parse_link("cpi | served | as").is_err(), "`as` alone names no role");
    assert!(delve::graph::parse_link("cpi | served | as client | as director").is_err(), "one role per line");
    let format = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("FORMAT.md")).unwrap();
    assert!(format.contains("| served |") && format.contains("| authored |"), "FORMAT.md gives an example line of each");
}

// ---- delve page ----

/// Test 14: `served:` under `child-of:` writes on the new page's
/// `parents:`; `authored:` under `parent-of:` on its `children:`; under
/// `jump-to:` it's refused with its line number.
#[test]
fn t14_page_writes_served_and_authored_under_its_links() {
    let dir = library("page", &[("cpi", CPI), ("w", &work("Edward L. Bernays")), ("x", "title: X\n")]);
    let o = delve_in(&dir, &["page"], Some("title: Edward Bernays\nkind: person\nwhen: 1891–1995\nchild-of: cpi\nserved: 1917–1919 as head of the export service\ncite: 1\nsource: A memoir (1965) --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "edward-bernays").contains(&format!("parents:\n  - {SERVED} | 1\n")), "{}", page(&dir, "edward-bernays"));
    let o = delve_in(&dir, &["page"], Some("id: edward-bernays\nparent-of: w\nauthored:\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "edward-bernays").contains("children:\n  - w | authored\n"), "{}", page(&dir, "edward-bernays"));
    let before = page(&dir, "edward-bernays");
    let o = delve_in(&dir, &["page"], Some("id: edward-bernays\njump-to: x\nserved:\n"));
    assert!(!o.status.success() && err(&o).contains("line 3"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, "edward-bernays"), before, "nothing written");
    let o = delve_in(&dir, &["page"], Some("id: edward-bernays\nchild-of: x\nserved:\nfunds:\n"));
    assert!(!o.status.success() && err(&o).contains("line 4"), "beside funds: {}{}", out(&o), err(&o));
    // A stray `as` with no role is refused, never written into the span
    // (review of 7.5b: `served: 1917 as` wrote `when 1917 as`).
    for (value, n) in [("as", 1), ("1917 as", 2), ("1917–1919  as ", 3), ("1917 AS", 4)] {
        let before = page(&dir, "edward-bernays");
        let o = delve_in(&dir, &["page"], Some(&format!("id: edward-bernays\nchild-of: x\nserved: {value}\n")));
        assert!(!o.status.success() && err(&o).contains("line 3") && err(&o).contains("needs a role"), "served: {value} ({n}): {}{}", out(&o), err(&o));
        assert_eq!(page(&dir, "edward-bernays"), before, "served: {value}: nothing written");
    }
    // A role alone and a span with a role still write.
    let o = delve_in(&dir, &["page"], Some("title: Ivy Lee\nkind: person\nwhen: 1877–1934\nchild-of: cpi\nserved: as client\ncite: 1\nsource: A memoir --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "ivy-lee").contains("  - cpi | served | as client | 1\n"), "{}", page(&dir, "ivy-lee"));
    // `As` in any case, as the link line reads it: never part of the span.
    let o = delve_in(&dir, &["page"], Some("title: Carl Byoir\nkind: person\nwhen: 1888–1957\nchild-of: cpi\nserved: 1917–1919 As director\ncite: 1\nsource: A memoir --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "carl-byoir").contains("  - cpi | served | when 1917–1919 | as director | 1\n"), "{}", page(&dir, "carl-byoir"));
}

// ---- delve show ----

/// Test 15: `delve show` names both lines' words.
#[test]
fn t15_show_says_served_and_authored() {
    let more = format!("parents:\n  - {SERVED} | 1\nchildren:\n  - propaganda-1928 | authored | 1\n");
    let dir = library("show", &[("bernays", &format!("{PERSON}sources:\n  - one\n{more}")), ("cpi", CPI), ("propaganda-1928", &work("Edward L. Bernays"))]);
    let o = delve(&dir, &["show", "bernays"]);
    assert!(out(&o).contains("parent cpi: served · when 1917–1919 · as head of the export service"), "{}", out(&o));
    assert!(out(&o).contains("child propaganda-1928: authored"), "{}", out(&o));
}

// ---- Try it ----

/// Test 17: the plan's *Try it*, all of it: make a person and a group,
/// link served with a span and a role, cite it, scan clean; then authored
/// to a work by someone else, and scan warns `authored-by-other`.
#[test]
fn t17_try_it() {
    let dir = library("try-it", &[("w", &work("Walter Lippmann"))]);
    let o = delve_in(&dir, &["page"], Some("title: Edward Bernays\nkind: person\nwhen: 1891–1995\nsource: Bernays, Biography of an Idea (1965) --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve_in(&dir, &["page"], Some("title: CPI\nkind: group\nwhere: Washington\nwhen: 1917–1919\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve(&dir, &["link", "edward-bernays", "--served", "cpi", "--when", "1917–1919", "--as", "head of the export service"]);
    assert!(o.status.success() && out(&o).contains("delve cite edward-bernays cpi N"), "{}{}", out(&o), err(&o));
    assert!(delve(&dir, &["cite", "edward-bernays", "cpi", "1"]).status.success());
    let (report, passed) = scan(&dir);
    assert!(passed && problems(&report).is_empty() && all_warnings(&report).is_empty(), "{report}");
    let o = delve(&dir, &["link", "edward-bernays", "--authored", "w"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(delve(&dir, &["cite", "edward-bernays", "w", "1"]).status.success());
    let (report, passed) = scan(&dir);
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "authored-by-other").len(), 1, "{report}");
}
