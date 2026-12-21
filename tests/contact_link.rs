//! The contact link (step 7.5e): a sourced, labelled jump between two
//! people with one of three words, `taught`, `worked-with` or `related`,
//! and an optional span. It says they were in reach of each other, never
//! that an idea passed. Scan's problems for it, `delve link
//! --taught|--worked-with|--related`, `delve page`'s three keys, `delve
//! show` and the review list. One test per case of the brief (numbered in
//! the names). Most run the real `delve` on a throwaway library. The This
//! link pane's line is a scene test (`src/scene/tests.rs`).

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

const BOAS: &str = "title: Franz Boas\nkind: person\nwhen: 1858–1942\n";
const SAPIR: &str = "title: Edward Sapir\nkind: person\nwhen: 1884–1939\n";
const TAUGHT: &str = "sapir | taught | when 1904–1909";

/// A library with these pages (id, the frontmatter lines).
fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("contact-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    }
    dir
}

/// Boas (one source) with these more lines, and Sapir.
fn boas_and_sapir(name: &str, more: &str) -> TestDir {
    library(name, &[("boas", &format!("{BOAS}sources:\n  - one\n{more}")), ("sapir", SAPIR)])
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

// ---- scan ----

/// Test 1: a sourced taught jump between two people is clean.
#[test]
fn t01_a_sourced_taught_jump_is_clean() {
    let dir = boas_and_sapir("clean", &format!("jumps:\n  - {TAUGHT} | 1\n"));
    clean(&dir);
    // Landed with the code: these name the fields this build adds.
    let g = delve::graph::load(&dir);
    let link = g.links.iter().find(|l| l.from == "boas" && l.to == "sapir").cloned().unwrap();
    assert_eq!((link.contact, link.when.as_deref()), (Some(delve::graph::Contact::Taught), Some("1904–1909")));
    let from_boas = &g.neighbours("boas").jumps[0];
    assert_eq!((from_boas.id.as_str(), from_boas.contact, from_boas.contact_theirs), ("sapir", Some(delve::graph::Contact::Taught), false));
    let from_sapir = &g.neighbours("sapir").jumps[0];
    assert_eq!((from_sapir.id.as_str(), from_sapir.contact, from_sapir.contact_theirs, from_sapir.when.as_deref()), ("boas", Some(delve::graph::Contact::Taught), true, Some("1904–1909")), "seen from the student's page");
}

/// Test 2: worked-with and related are clean; `worked with` (two words)
/// is a problem naming the line and saying to write `worked-with`.
#[test]
fn t02_worked_with_and_related_are_clean() {
    clean(&boas_and_sapir("worked-with", "jumps:\n  - sapir | worked-with | 1\n"));
    clean(&boas_and_sapir("related", "jumps:\n  - sapir | related | when 1910 | 1\n"));
    has_problem(&boas_and_sapir("two-words", "jumps:\n  - sapir | worked with | 1\n"), &["boas", "sapir", "worked-with"]);
}

/// Test 3: with no source number, a problem naming both pages and the
/// source rule.
#[test]
fn t03_a_contact_jump_needs_a_source() {
    has_problem(&boas_and_sapir("nosource", &format!("jumps:\n  - {TAUGHT}\n")), &["boas", "sapir", "taught needs a source number"]);
}

/// Test 4: on a child or a parent link, "goes on a jump only".
#[test]
fn t04_a_contact_word_goes_on_a_jump_only() {
    has_problem(&boas_and_sapir("child", "children:\n  - sapir | taught | 1\n"), &["sapir", "taught", "goes on a jump only"]);
    has_problem(&boas_and_sapir("parent", "parents:\n  - sapir | taught | 1\n"), &["sapir", "taught", "goes on a jump only"]);
}

/// Test 5: a plain page, a group or a work at either end is a problem
/// naming the page and its kind; the pair written on both pages is named
/// once.
#[test]
fn t05_both_ends_must_be_people() {
    let line = "jumps:\n  - x | related | 1\n";
    for (kind, lines, said) in [("plain", "title: X\n", "plain page"), ("group", "title: X\nkind: group\nwhere: Boston\n", "group"), ("work", "title: X\nkind: work\nformat: book\nby: Someone\n", "work")] {
        let dir = library(&format!("end-{kind}"), &[("boas", &format!("{BOAS}sources:\n  - one\n{line}")), ("x", lines)]);
        has_problem(&dir, &["'x'", said]);
        // The other end: x writes the line to boas.
        let dir = library(&format!("end-{kind}-first"), &[("boas", BOAS), ("x", &format!("{lines}sources:\n  - one\njumps:\n  - boas | related | 1\n"))]);
        has_problem(&dir, &["'x'", said]);
    }
    let both = library("both-sides", &[("boas", &format!("{BOAS}sources:\n  - one\n{line}")), ("x", "title: X\nsources:\n  - one\njumps:\n  - boas | related | 1\n")]);
    let (report, _) = scan(&both);
    let named = problems(&report).iter().filter(|p| p.contains("'x' is a plain page")).count();
    assert_eq!(named, 1, "named once: {:?}", problems(&report));
}

/// Test 6: with influence, for, served, funds, or a second contact word: a
/// problem each.
#[test]
fn t06_a_contact_line_says_nothing_else() {
    for (name, words, said) in [("influence", "influence | own-words", "can't also say influence"), ("for", "for", "can't also say for"), ("served", "served", "can't also say served"), ("funds", "funds", "can't also say funds"), ("two", "related", "one contact word per line")] {
        has_problem(&boas_and_sapir(&format!("mix-{name}"), &format!("jumps:\n  - sapir | taught | {words} | 1\n")), &["sapir", "taught", said]);
    }
}

/// Test 7: an unreadable span is `unreadable-tie-when`; a span is no
/// `when-not-tie`; `as ROLE` is `role-not-served`.
#[test]
fn t07_span_and_role_warnings() {
    let (report, passed) = scan(&boas_and_sapir("span-bad", "jumps:\n  - sapir | taught | when nineteen-hundreds | 1\n"));
    assert!(passed, "{:?}", problems(&report));
    assert_eq!(warnings(&report, "unreadable-tie-when"), [("boas".to_string(), "sapir".to_string(), "when nineteen-hundreds".to_string())], "{report}");
    clean(&boas_and_sapir("span-ok", "jumps:\n  - sapir | taught | when 1904 | 1\n"));
    let (report, _) = scan(&boas_and_sapir("role", "jumps:\n  - sapir | taught | as teacher | 1\n"));
    assert_eq!(warnings(&report, "role-not-served"), [("boas".to_string(), "sapir".to_string(), "as teacher".to_string())], "{report}");
}

/// Test 8: no subject passes through a contact jump.
#[test]
fn t08_no_subject_passes_through_a_contact_jump() {
    let dir = boas_and_sapir("subjects", &format!("subjects: [anthropology]\njumps:\n  - {TAUGHT} | 1\n"));
    let g = delve::graph::load(&dir);
    assert!(g.get("sapir").unwrap().subjects.is_empty(), "{:?}", g.get("sapir").unwrap().subjects);
}

/// Test 9: a round trip keeps a line (parse, write).
#[test]
fn t09_the_words_round_trip() {
    for line in ["sapir | taught | when 1904–1909 | agent: DOCUMENTED | 1, 2", "mead | worked-with | 3"] {
        assert_eq!(delve::graph::parse_link(line).map(|w| w.line()), Ok(line.to_string()));
    }
    let shuffled = "sapir | 1, 2 | agent: DOCUMENTED | when 1904–1909 | taught";
    assert_eq!(delve::graph::parse_link(shuffled).map(|w| w.line()), Ok("sapir | taught | when 1904–1909 | agent: DOCUMENTED | 1, 2".to_string()));
    let format = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("FORMAT.md")).unwrap();
    assert!(format.contains("| taught |") && format.contains("worked-with") && format.contains("related"), "FORMAT.md names the three words, with an example line");
}

// ---- delve link ----

/// Test 10: on unlinked people `--taught --when` writes the line on the
/// teacher's `jumps:` and says the `delve cite`; on a jump that's there it
/// adds the word and keeps the label and source; `--when ""` takes the
/// span away; `--worked-with` from the other end adds to the line where
/// it's written.
#[test]
fn t10_link_taught_writes_the_line_and_keeps_what_is_there() {
    let dir = library("link-new", &[("boas", BOAS), ("sapir", SAPIR)]);
    let o = delve(&dir, &["link", "boas", "--taught", "sapir", "--when", "1904–1909"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "boas").contains(&format!("jumps:\n  - {TAUGHT}\n")), "{}", page(&dir, "boas"));
    assert!(!page(&dir, "sapir").contains("boas"), "written on one side only: {}", page(&dir, "sapir"));
    assert!(out(&o).contains("delve cite boas sapir N"), "{}", out(&o));
    let dir = boas_and_sapir("link-there", "jumps:\n  - sapir | agent: DOCUMENTED | 1\n");
    let o = delve(&dir, &["link", "boas", "--taught", "sapir", "--when", "1904–1909"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "boas").contains("  - sapir | taught | when 1904–1909 | agent: DOCUMENTED | 1\n"), "{}", page(&dir, "boas"));
    assert!(!out(&o).contains("delve cite"), "it has a source: {}", out(&o));
    let o = delve(&dir, &["link", "boas", "--taught", "sapir", "--when", ""]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "boas").contains("  - sapir | taught | agent: DOCUMENTED | 1\n"), "{}", page(&dir, "boas"));
    let dir = boas_and_sapir("mutual", "jumps:\n  - sapir | DOCUMENTED | 1\n");
    let o = delve(&dir, &["link", "sapir", "--worked-with", "boas"]);
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "boas").contains("  - sapir | worked-with | DOCUMENTED | 1\n"), "{}", page(&dir, "boas"));
    assert!(!page(&dir, "sapir").contains("boas"), "{}", page(&dir, "sapir"));
}

/// Test 11: refused, with nothing written: taught where the jump is on the
/// student's page; related to a plain page; worked-with between a parent
/// and its child.
#[test]
fn t11_link_refuses_the_wrong_side_kinds_and_parents() {
    let check = |name: &str, pages: &[(&str, &str)], args: &[&str], said: &str| {
        let dir = library(name, pages);
        let before: Vec<String> = pages.iter().map(|(id, _)| page(&dir, id)).collect();
        let o = delve(&dir, args);
        assert!(!o.status.success() && err(&o).contains(said), "{name}: {}{}", out(&o), err(&o));
        assert_eq!(pages.iter().map(|(id, _)| page(&dir, id)).collect::<Vec<_>>(), before, "{name}: nothing written");
    };
    let sapir_writes = format!("{SAPIR}jumps:\n  - boas\n");
    check("student-side", &[("boas", BOAS), ("sapir", &sapir_writes)], &["link", "boas", "--taught", "sapir"], "taught is written on the teacher's page");
    check("plain", &[("boas", BOAS), ("x", "title: X\n")], &["link", "boas", "--related", "x"], "plain page");
    let parent = format!("{BOAS}children:\n  - sapir\n");
    check("parent", &[("boas", &parent), ("sapir", SAPIR)], &["link", "boas", "--worked-with", "sapir"], "parent");
}

// ---- delve page ----

/// Test 12: `taught:` under `jump-to:` writes the line on the new page's
/// `jumps:`; under `child-of:` it's refused with its line number.
#[test]
fn t12_page_writes_taught_under_jump_to() {
    let dir = library("page", &[("sapir", SAPIR)]);
    let o = delve_in(&dir, &["page"], Some("title: Franz Boas\nkind: person\nwhen: 1858–1942\njump-to: sapir\ntaught: 1904–1909\ncite: 1\nsource: A letter (1905) --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    assert!(page(&dir, "franz-boas").contains(&format!("jumps:\n  - {TAUGHT} | 1\n")), "{}", page(&dir, "franz-boas"));
    let before = page(&dir, "franz-boas");
    let o = delve_in(&dir, &["page"], Some("id: franz-boas\nchild-of: sapir\ntaught:\n"));
    assert!(!o.status.success() && err(&o).contains("line 3"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, "franz-boas"), before, "nothing written");
}

// ---- delve show and the review list ----

/// Test 13: `delve show` names the line's words from both pages.
#[test]
fn t13_show_says_the_contact_words() {
    let dir = boas_and_sapir("show", &format!("jumps:\n  - {TAUGHT} | 1\n"));
    let o = delve(&dir, &["show", "boas"]);
    assert!(out(&o).contains("jump sapir: taught · when 1904–1909"), "{}", out(&o));
    let o = delve(&dir, &["show", "sapir"]);
    assert!(out(&o).contains("jump boas: taught this · when 1904–1909"), "{}", out(&o));
}

/// Test 15: the review list words a contact jump (`taught · when …`), as
/// it words `served`. It reads the line as written, so this passes on
/// today's code too; kept as a guard.
#[test]
fn t15_the_review_list_words_a_contact_jump() {
    let said = delve::review::describe("---\ntitle: A\n---\n", "---\ntitle: A\njumps:\n  - sapir | taught | when 1904–1909 | agent: DOCUMENTED | 1\n---\n", |id| id.to_uppercase()).join("\n");
    assert!(said.contains("taught · when 1904–1909, **AGENT: DOCUMENTED**, sources 1"), "{said}");
}

// ---- Try it ----

/// Test 16: the *Try it*, all of it: make two people, link taught with a
/// span, cite it, scan clean, show it from both pages; then related to a
/// plain page is refused.
#[test]
fn t16_try_it() {
    let dir = library("try-it", &[("x", "title: X\n")]);
    let o = delve_in(&dir, &["page"], Some("title: Franz Boas\nkind: person\nwhen: 1858–1942\nsource: Boas to Sapir, letter (1905) --read full\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve_in(&dir, &["page"], Some("title: Edward Sapir\nkind: person\nwhen: 1884–1939\n"));
    assert!(o.status.success(), "{}{}", out(&o), err(&o));
    let o = delve(&dir, &["link", "franz-boas", "--taught", "edward-sapir", "--when", "1904–1909"]);
    assert!(o.status.success() && out(&o).contains("delve cite franz-boas edward-sapir N"), "{}{}", out(&o), err(&o));
    assert!(delve(&dir, &["cite", "franz-boas", "edward-sapir", "1"]).status.success());
    clean(&dir);
    assert!(out(&delve(&dir, &["show", "franz-boas"])).contains("jump edward-sapir: taught · when 1904–1909"));
    assert!(out(&delve(&dir, &["show", "edward-sapir"])).contains("jump franz-boas: taught this · when 1904–1909"));
    let before = page(&dir, "franz-boas");
    let o = delve(&dir, &["link", "franz-boas", "--related", "x"]);
    assert!(!o.status.success() && err(&o).contains("plain page"), "{}{}", out(&o), err(&o));
    assert_eq!(page(&dir, "franz-boas"), before, "nothing written");
}
