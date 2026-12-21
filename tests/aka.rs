//! A page's other names (`aka:`, step 7.5f): written by `delve aka` and by
//! `aka:` in `delve page`, on a throwaway library, by the real `delve`.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A person (`p`), a plain page (`q`) and a long page (`long`).
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("aka-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/p.md"), "---\ntitle: Edward Bernays\nkind: person\nwhen: 1891–1995\n---\nA publicist.\n").unwrap();
    fs::write(dir.join("pages/q.md"), "---\ntitle: Propaganda\n---\nA book.\n").unwrap();
    fs::write(dir.join("pages/long.md"), "---\ntitle: Long\nlong: true\n---\n# Long\n\nThe user's note.\n").unwrap();
    dir
}

/// `delve` with `--dir`, or under an agent (`agent`: DELVE_AGENT and
/// DELVE_DIR on the library, no `--dir`).
fn run(dir: &Path, args: &[&str], stdin: Option<&str>, agent: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    if agent {
        command.env("DELVE_AGENT", dir).env("DELVE_DIR", dir);
    } else {
        command.arg("--dir").arg(dir);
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

fn delve_in(dir: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    run(dir, args, stdin, false)
}

fn said(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn page(dir: &Path, id: &str) -> String {
    fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap()
}

fn ok(o: &Output) {
    assert!(o.status.success(), "{}", said(o));
}

/// `delve scan` passes.
fn scan_clean(dir: &Path) {
    let o = delve_in(dir, &["scan"], None);
    assert!(o.status.success(), "scan: {}", said(&o));
}

/// Test 1: `delve aka` writes the line right after `title:`, and Ctrl+K's
/// search finds the page by an other name.
#[test]
fn delve_aka_writes_the_line_and_search_finds_the_page() {
    let dir = library("write");
    ok(&delve_in(&dir, &["aka", "p", "Bernays, Edward L. Bernays"], None));
    assert_eq!(page(&dir, "p"), "---\ntitle: Edward Bernays\naka: Bernays, Edward L. Bernays\nkind: person\nwhen: 1891–1995\n---\nA publicist.\n");
    let graph = delve::graph::load(&dir);
    let hits = delve::search::search(&graph, "Edward L. Bernays", 10);
    assert!(hits.iter().any(|h| h.id == "p"), "Ctrl+K finds it by its other name");
    scan_clean(&dir);
}

/// Tests 2 and 3: a second `delve aka` replaces the line; `""` takes it out.
#[test]
fn a_second_aka_replaces_and_empty_takes_it_out() {
    let dir = library("replace");
    ok(&delve_in(&dir, &["aka", "p", "Bernays"], None));
    ok(&delve_in(&dir, &["aka", "p", "E. L. Bernays"], None));
    let text = page(&dir, "p");
    assert!(text.contains("\naka: E. L. Bernays\n") && text.matches("aka:").count() == 1, "replaced, not appended: {text}");
    ok(&delve_in(&dir, &["aka", "p", ""], None));
    assert_eq!(page(&dir, "p"), "---\ntitle: Edward Bernays\nkind: person\nwhen: 1891–1995\n---\nA publicist.\n", "the line is out");
}

/// Test 4: names trimmed, empty ones dropped, the title (any case) dropped,
/// duplicates (any case) kept once, the first spelling kept. The comma
/// splits a name: `--help` says so.
#[test]
fn names_are_cleaned() {
    let dir = library("clean");
    ok(&delve_in(&dir, &["aka", "p", "  Bernays ,, EDWARD BERNAYS, edward l. bernays , Edward L. Bernays, bernays,  "], None));
    assert!(page(&dir, "p").contains("\naka: Bernays, edward l. bernays\n"), "{}", page(&dir, "p"));
    // Nothing left after cleaning: no line.
    ok(&delve_in(&dir, &["aka", "p", " , edward bernays ,"], None));
    assert!(!page(&dir, "p").contains("aka"), "{}", page(&dir, "p"));
    let help = said(&delve_in(&dir, &["--help"], None));
    let line = help.lines().position(|l| l.trim_start().starts_with("delve aka ID")).unwrap_or_else(|| panic!("no delve aka in --help: {help}"));
    let block = help.lines().skip(line).take(4).collect::<Vec<_>>().join(" ");
    assert!(block.contains("comma"), "--help says a comma splits a name: {block}");
}

/// Test 5: in the frontmatter's fixed order `aka:` sits right after
/// `title:`, wherever other fields are, and stays there when another field
/// is written after it.
#[test]
fn aka_sits_right_after_title() {
    let dir = library("order");
    fs::write(dir.join("pages/q.md"), "---\ntitle: Propaganda\nwhen: 1928\nkind: work\nby: Edward Bernays\n---\nA book.\n").unwrap();
    ok(&delve_in(&dir, &["aka", "q", "Propaganda (1928)"], None));
    assert!(page(&dir, "q").starts_with("---\ntitle: Propaganda\naka: Propaganda (1928)\n"), "{}", page(&dir, "q"));
    ok(&delve_in(&dir, &["where", "q", "New York"], None));
    ok(&delve_in(&dir, &["kind", "q", "work"], None));
    assert!(page(&dir, "q").starts_with("---\ntitle: Propaganda\naka: Propaganda (1928)\n"), "kept: {}", page(&dir, "q"));
}

/// Test 6: `delve page` takes `aka:` for a new page and for one that's
/// there (`id:`); given twice it's refused like `when:`, nothing written.
#[test]
fn delve_page_takes_aka() {
    let dir = library("page");
    let o = delve_in(&dir, &["page"], Some("title: Doris Fleischman\nkind: person\naka: Doris E. Fleischman, Mrs. Bernays\n---\nA publicist.\n"));
    ok(&o);
    let made = fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).find(|p| fs::read_to_string(p).unwrap().contains("title: Doris Fleischman")).expect("the new page");
    assert!(fs::read_to_string(&made).unwrap().contains("title: Doris Fleischman\naka: Doris E. Fleischman, Mrs. Bernays\n"), "{}", fs::read_to_string(&made).unwrap());
    ok(&delve_in(&dir, &["page"], Some("id: p\naka: Bernays, E. L. Bernays\n")));
    assert!(page(&dir, "p").contains("title: Edward Bernays\naka: Bernays, E. L. Bernays\n"), "{}", page(&dir, "p"));
    let before = page(&dir, "q");
    let o = delve_in(&dir, &["page"], Some("id: q\naka: One\naka: Two\n"));
    assert!(!o.status.success(), "twice is refused");
    assert!(said(&o).contains("aka: is given twice (first on line 2)"), "{}", said(&o));
    assert_eq!(page(&dir, "q"), before, "nothing written");
    scan_clean(&dir);
}

/// Test 7: an agent's `delve aka` works (it's a writing command an agent
/// may run), and on a long page it's refused, as the other agent writes are.
#[test]
fn an_agent_writes_aka_but_never_on_a_long_page() {
    let dir = library("agent");
    ok(&run(&dir, &["aka", "p", "Bernays"], None, true));
    assert!(page(&dir, "p").contains("\naka: Bernays\n"), "{}", page(&dir, "p"));
    let before = page(&dir, "long");
    let o = run(&dir, &["aka", "long", "The long one"], None, true);
    assert!(!o.status.success() && said(&o).contains("long page"), "{}", said(&o));
    let o = run(&dir, &["page"], Some("id: long\naka: The long one\n"), true);
    assert!(!o.status.success() && said(&o).contains("long page"), "{}", said(&o));
    assert_eq!(page(&dir, "long"), before, "nothing written");
}

/// Test 8: with no page, or an id that isn't there, it says so in words.
#[test]
fn no_page_or_a_missing_id_is_said_in_words() {
    let dir = library("missing");
    let o = delve_in(&dir, &["aka"], None);
    assert!(!o.status.success() && said(&o).contains("an id and the names"), "{}", said(&o));
    let o = delve_in(&dir, &["aka", "nobody", "Someone"], None);
    assert!(!o.status.success() && said(&o).contains("there's no thought 'nobody'"), "{}", said(&o));
}

/// Test 9: the change undoes as `delve where`'s does, through the same
/// `Plan`/`Change` path: the file comes back as it was.
#[test]
fn an_aka_change_undoes() {
    let dir = library("undo");
    let before = page(&dir, "p");
    let call = delve::page::Call { command: "aka".into(), words: vec!["p".into(), "Bernays".into()], ..Default::default() };
    let done = delve::page::apply(&dir, &call, false).unwrap();
    assert!(page(&dir, "p").contains("\naka: Bernays\n"));
    done.change.undo().unwrap();
    assert_eq!(page(&dir, "p"), before);
}

/// Review fix: `delve show` prints the page's other names, so an agent
/// that adds one sees the ones a second `delve aka` would replace; a page
/// with none prints no `aka:` line. The sheet tells it to give them all.
#[test]
fn delve_show_prints_the_other_names() {
    let dir = library("show");
    ok(&delve_in(&dir, &["aka", "p", "Bernays, Edward L. Bernays"], None));
    let o = delve_in(&dir, &["show", "p"], None);
    ok(&o);
    assert!(said(&o).contains("\n  aka: Bernays, Edward L. Bernays\n"), "{}", said(&o));
    let o = delve_in(&dir, &["show", "q"], None);
    ok(&o);
    assert!(!said(&o).contains("aka:"), "{}", said(&o));
    let o = delve_in(&dir, &["scan", "--json"], None);
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", said(&o)));
    let aka_of = |id: &str| json["thoughts"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap_or_else(|| panic!("no {id}: {json}"))["aka"].clone();
    assert_eq!(aka_of("p"), serde_json::json!(["Bernays", "Edward L. Bernays"]));
    assert_eq!(aka_of("q"), serde_json::json!([]));
    let sheet = delve::agents::rules(Path::new("/r/research"));
    let line = sheet.lines().find(|l| l.starts_with("- delve aka ")).unwrap_or_else(|| panic!("no aka line: {sheet}"));
    assert!(line.contains("delve show"), "{line}");
}

/// `delve find`, run before every `delve add`, matches a page's other names
/// too, as Ctrl+K does: a run adding "Eddie Bernays" finds the page titled
/// Edward Bernays, as a close match (a likely duplicate), in text and JSON.
/// A title match still comes first, and a page matched by its title isn't
/// listed twice.
#[test]
fn delve_find_matches_the_other_names() {
    let dir = library("find");
    ok(&delve_in(&dir, &["aka", "p", "Eddie Bernays, Propaganda Man"], None));
    let o = delve_in(&dir, &["find", "Eddie", "Bernays"], None);
    ok(&o);
    let text = said(&o);
    assert!(text.contains("Edward Bernays  [p]  (aka Eddie Bernays, close)"), "{text}");
    assert!(text.contains("probably the same page"), "{text}");
    let o = delve_in(&dir, &["find", "Eddie", "Bernays", "--json"], None);
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", said(&o)));
    let hit = &json["matches"][0];
    assert_eq!((hit["id"].as_str(), hit["why"].as_str(), hit["aka"].as_str(), hit["close"].as_bool()), (Some("p"), Some("aka"), Some("Eddie Bernays"), Some(true)), "{json}");
    // "Propaganda" is q's title and an aka of p: q first, by its title.
    let o = delve_in(&dir, &["find", "Propaganda"], None);
    let text = said(&o);
    let (q, p) = (text.find("[q]").unwrap_or_else(|| panic!("{text}")), text.find("[p]").unwrap_or_else(|| panic!("{text}")));
    assert!(q < p, "{text}");
    // Bernays matches p's title: listed once, by its title.
    let o = delve_in(&dir, &["find", "Bernays"], None);
    let text = said(&o);
    assert_eq!(text.matches("[p]").count(), 1, "{text}");
    assert!(text.contains("(title)"), "{text}");
    // An aka name that is the whole text makes a title match close too
    // ("H. P. Blavatsky" on Helena Petrovna Blavatsky): still listed once.
    ok(&delve_in(&dir, &["aka", "p", "Eddie Bernays, Propaganda Man, Bernays"], None));
    let o = delve_in(&dir, &["find", "Bernays"], None);
    let text = said(&o);
    assert_eq!(text.matches("[p]").count(), 1, "{text}");
    assert!(text.contains("Edward Bernays  [p]  (aka Bernays, close)"), "{text}");
}

/// A close match is never the one `--limit` cuts: more title matches than
/// the limit (26 titles hold "CIA" in the real library) still leave the
/// page whose aka is the text, whether it matched by an aka alone or by a
/// title that ranks below the others.
#[test]
fn delve_find_keeps_a_close_aka_match_past_the_limit() {
    let dir = library("limit");
    fs::write(dir.join("pages/agency.md"), "---\ntitle: Central Intelligence Agency\nkind: group\nwhere: Langley\n---\nAn agency.\n").unwrap();
    fs::write(dir.join("pages/files.md"), "---\ntitle: CIA files\n---\nFiles.\n").unwrap();
    fs::write(dir.join("pages/posters.md"), "---\ntitle: Bernays posters\n---\nPosters.\n").unwrap();
    ok(&delve_in(&dir, &["aka", "agency", "CIA"], None));
    ok(&delve_in(&dir, &["aka", "p", "Bernays"], None));
    let o = delve_in(&dir, &["find", "CIA", "--limit", "1"], None);
    let text = said(&o);
    assert!(text.contains("Central Intelligence Agency  [agency]  (aka CIA, close)") && !text.contains("[files]"), "{text}");
    let o = delve_in(&dir, &["find", "Bernays", "--limit", "1"], None);
    let text = said(&o);
    assert!(text.contains("Edward Bernays  [p]  (aka Bernays, close)") && !text.contains("[posters]"), "{text}");
}

/// Test 10: the agents' sheet offers `delve aka`, and the person line says
/// to add the other names a source gives.
#[test]
fn the_agents_sheet_offers_delve_aka() {
    let sheet = delve::agents::rules(Path::new("/r/research"));
    assert!(sheet.contains("delve aka ID \"Name, Other Name\""), "{sheet}");
    let person = sheet.lines().find(|l| l.starts_with("- person: one person.")).unwrap_or_else(|| panic!("no person line: {sheet}"));
    assert!(person.contains("delve aka") && person.contains("initials") && person.contains("birth name"), "{person}");
}
