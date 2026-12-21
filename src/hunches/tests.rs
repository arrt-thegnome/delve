//! The hunches source (step 7.7b, part 1): one test per case of its brief.

use std::fs;
use std::path::Path;

use super::*;
use crate::testdir::TestDir;

/// A library with these pages (id, frontmatter lines), and a runs folder
/// and a saved file beside it.
struct Fixture {
    dir: TestDir,
}

impl Fixture {
    fn new(name: &str, pages: &[(&str, &str)]) -> Fixture {
        let dir = TestDir::new(&format!("hunches-{name}"));
        fs::create_dir_all(dir.join("library/pages")).unwrap();
        fs::create_dir_all(dir.join("runs")).unwrap();
        fs::write(dir.join("library/README.md"), "# Library\n").unwrap();
        for (id, lines) in pages {
            fs::write(dir.join(format!("library/pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
        }
        Fixture { dir }
    }

    /// A run folder `name`: its `request.json` (None: none written) and
    /// its `report.jsonl` lines, as written (None: no file).
    fn run(&self, name: &str, request: Option<&str>, lines: Option<&[&str]>) -> &Self {
        super::fixture::run(&self.dir.join("runs"), name, request, lines);
        self
    }

    fn saved(&self) -> std::path::PathBuf {
        self.dir.join("state/hunches")
    }

    fn read(&self) -> Hunches {
        let graph = crate::graph::load(&self.dir.join("library"));
        read(&graph, &self.dir.join("runs"), &self.saved())
    }
}

use super::fixture::{followup, followup_on, request};

fn only(h: &Hunches) -> &Refusal {
    assert_eq!(h.refusals.len(), 1, "{h:?}");
    &h.refusals[0]
}

/// Case 1: a `t: refused` line keeps its own sort, page and settles.
#[test]
fn a_refused_line_is_listed_as_the_run_sorted_it() {
    let f = Fixture::new("refused-line", &[("p", "title: P\n")]);
    let line = serde_json::json!({ "t": "refused", "text": "CIA funds Le Cercle", "sort": "no-record", "id": "p", "settles": "Alan Clark's diaries" }).to_string();
    f.run("100", Some(&request("q", 100)), Some(&[&line]));
    let h = f.read();
    let r = only(&h);
    assert_eq!(r.text, "CIA funds Le Cercle");
    assert_eq!(r.sort, Sort::NoRecord);
    assert_eq!(r.sorted_by, SortedBy::Run);
    assert_eq!(r.page.as_deref(), Some("p"));
    assert!(!r.page_is_runs);
    assert_eq!(r.settles.as_deref(), Some("Alan Clark's diaries"));
    assert_eq!(r.reason, None);
}

/// Case 2: an old follow-up is sorted by its reason, after `Rule:` or
/// else after the arrow.
#[test]
fn an_old_refusal_is_sorted_by_its_reason() {
    assert_eq!(keyword_sort("unread source, and the CIA has no group page."), Sort::CouldBe);
    assert_eq!(keyword_sort("no record that Creel read either."), Sort::NoRecord);
    assert_eq!(keyword_sort("dates run backward (Chatham House 1920, CFR 1921), so it can't be steers."), Sort::RuledOut);
    assert_eq!(old_refusal("Refused link: crowd psychology -> the CPI. Rule: no record that Creel read either.").as_deref(), Some("no record that Creel read either."));
    assert_eq!(old_refusal("Refused link: CIA -> Le Cercle — unread source, and the CIA has no group page.").as_deref(), Some("Le Cercle — unread source, and the CIA has no group page."));

    let f = Fixture::new("old", &[("p", "title: P\n")]);
    let lines = [
        followup_on("Refused link: the CIA -> Le Cercle — unread source, and the CIA has no group page.", "p"),
        followup_on("Refused link: crowd psychology -> the CPI. Rule: no record that Creel read either.", "p"),
        followup_on("Refused tie: Chatham House -> CFR — dates run backward (Chatham House 1920, CFR 1921), so not steers.", "p"),
    ];
    f.run("100", Some(&request("p", 100)), Some(&lines.iter().map(String::as_str).collect::<Vec<_>>()));
    let h = f.read();
    let sorts: Vec<Sort> = h.refusals.iter().map(|r| r.sort).collect();
    assert_eq!(sorts, [Sort::CouldBe, Sort::NoRecord, Sort::RuledOut]);
    assert!(h.refusals.iter().all(|r| r.sorted_by == SortedBy::Keyword), "{h:?}");
    assert_eq!(h.refusals[1].reason.as_deref(), Some("no record that Creel read either."));
}

/// Case 3: the could-be words win over "no record".
#[test]
fn the_could_be_words_win_over_no_record() {
    assert_eq!(keyword_sort("no record beyond Wikipedia (snippet-grade); find his army record."), Sort::CouldBe);
    for word in ["unread", "snippet", "wikipedia", "secondary", "to-read", "not read", "no primary"] {
        assert_eq!(keyword_sort(&format!("no record; {word}")), Sort::CouldBe, "{word}");
        assert_eq!(keyword_sort(&word.to_uppercase()), Sort::CouldBe, "{word} in capitals");
    }
}

/// Case 4: `Refused tie:` counts as `Refused link:`; other follow-ups are
/// not refusals, and the debrief's follow-up count is unchanged.
#[test]
fn only_refused_link_and_tie_follow_ups_are_refusals() {
    assert!(old_refusal("Refused tie: A -> B. Rule: no record.").is_some());
    assert!(old_refusal("Refused link: A -> B. Rule: no record.").is_some());
    assert_eq!(old_refusal("Ask whether Creel read Le Bon."), None);
    assert_eq!(old_refusal("Refused line: A worked-with B. Rule: no record."), None);

    let f = Fixture::new("not-refusals", &[("p", "title: P\n")]);
    let lines = [followup("Refused tie: A -> B. Rule: no record."), followup("Ask whether Creel read Le Bon.")];
    f.run("100", Some(&request("p", 100)), Some(&lines.iter().map(String::as_str).collect::<Vec<_>>()));
    let h = f.read();
    assert_eq!(only(&h).sort, Sort::NoRecord);

    let graph = crate::graph::load(&f.dir.join("library"));
    let card = crate::agents::Card {
        id: "100".into(),
        mode: crate::agents::RunMode::Free,
        model: None,
        request: "Free".into(),
        focus: "p".into(),
        started: 100,
        ended: Some(101),
        state: crate::agents::State::Done,
        doing: String::new(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: None,
        cost: None,
    };
    let debrief = crate::debrief::debrief_in(&graph, &card, &f.dir.join("runs/100"));
    assert_eq!(debrief.followups.len(), 2, "{:?}", debrief.followups);
}

/// Case 5: a refusal with no page takes its run's focus; with neither it
/// is still listed, with no page.
#[test]
fn a_refusal_with_no_page_takes_its_runs_focus() {
    let f = Fixture::new("focus", &[("p", "title: P\n")]);
    f.run("100", Some(&request("p", 100)), Some(&[&followup("Refused link: A -> B. Rule: no record.")]));
    f.run("200", None, Some(&[&followup("Refused link: C -> D. Rule: no record.")]));
    let h = f.read();
    let at = |run: &str| h.refusals.iter().find(|r| r.run == run).unwrap_or_else(|| panic!("no run {run}: {h:?}"));
    assert_eq!(at("100").page.as_deref(), Some("p"));
    assert!(at("100").page_is_runs);
    assert_eq!(at("200").page, None);
    assert!(!at("200").page_is_runs);
}

/// Case 6: a key is `RUN:LINE`, and appending leaves every key the same.
#[test]
fn a_key_is_the_run_and_line_and_holds_on_append() {
    let f = Fixture::new("keys", &[]);
    let lines = [
        serde_json::json!({ "t": "page", "id": "p", "note": "n" }).to_string(),
        followup("Refused link: A -> B. Rule: no record."),
        followup("Refused link: C -> D. Rule: no record."),
    ];
    f.run("1795480127", None, Some(&lines.iter().map(String::as_str).collect::<Vec<_>>()));
    let before: Vec<String> = f.read().refusals.iter().map(|r| r.key.clone()).collect();
    assert_eq!(before, ["1795480127:2", "1795480127:3"]);
    let path = f.dir.join("runs/1795480127").join(crate::report::FILE);
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str(&format!("{}\n", followup("Refused link: E -> F. Rule: no record.")));
    fs::write(&path, text).unwrap();
    let after: Vec<String> = f.read().refusals.iter().map(|r| r.key.clone()).collect();
    assert_eq!(after, ["1795480127:2", "1795480127:3", "1795480127:4"]);
}

/// Case 7: a saved sort fix overrides the run's or the keyword's sort.
#[test]
fn a_saved_fix_overrides_the_sort() {
    let f = Fixture::new("fix", &[]);
    let refused = serde_json::json!({ "t": "refused", "text": "X", "sort": "ruled-out" }).to_string();
    f.run("100", None, Some(&[&refused, &followup("Refused link: A -> B. Rule: no record.")]));
    save_fix(&f.saved(), "100:1", Sort::CouldBe).unwrap();
    save_fix(&f.saved(), "100:2", Sort::RuledOut).unwrap();
    let h = f.read();
    let by_key = |key: &str| h.refusals.iter().find(|r| r.key == key).unwrap_or_else(|| panic!("no {key}: {h:?}"));
    assert_eq!((by_key("100:1").sort, by_key("100:1").sorted_by), (Sort::CouldBe, SortedBy::You));
    assert_eq!((by_key("100:2").sort, by_key("100:2").sorted_by), (Sort::RuledOut, SortedBy::You));
}

/// Case 8: a drop hides its refusal; a fix or drop for a missing key is
/// ignored.
#[test]
fn a_drop_hides_and_a_missing_key_is_ignored() {
    let f = Fixture::new("drop", &[]);
    f.run("100", None, Some(&[&followup("Refused link: A -> B. Rule: no record."), &followup("Refused link: C -> D. Rule: no record.")]));
    save_drop(&f.saved(), "100:1").unwrap();
    save_drop(&f.saved(), "999:1").unwrap();
    save_fix(&f.saved(), "999:2", Sort::CouldBe).unwrap();
    let h = f.read();
    assert_eq!(only(&h).key, "100:2");
    assert_eq!(h.count(Sort::NoRecord), 1);
}

/// Case 9: the saved file skips bad lines and keeps one line per key.
#[test]
fn the_saved_file_skips_bad_lines_and_keeps_one_per_key() {
    let f = Fixture::new("saved", &[]);
    fs::create_dir_all(f.saved().parent().unwrap()).unwrap();
    fs::write(f.saved(), "\n   \nsort could-be\n1:1 sort maybe\n1:2 drop\n1:3 sort could-be\n1:4 sort no-record\n1:4 sort ruled-out\n").unwrap();
    let s = saved(&f.saved());
    assert_eq!(s.len(), 3, "{s:?}");
    assert_eq!(s.get("1:2"), Some(&Saved::Drop));
    assert_eq!(s.get("1:3"), Some(&Saved::Sort(Sort::CouldBe)));
    assert_eq!(s.get("1:4"), Some(&Saved::Sort(Sort::RuledOut)), "the newest line wins");

    save_fix(&f.saved(), "1:3", Sort::NoRecord).unwrap();
    save_drop(&f.saved(), "1:3").unwrap();
    let text = fs::read_to_string(f.saved()).unwrap();
    assert_eq!(text.lines().filter(|l| l.split_whitespace().next() == Some("1:3")).count(), 1, "{text}");
    assert!(text.lines().any(|l| l == "1:2 drop"), "{text}");
    assert_eq!(saved(&f.saved()).get("1:3"), Some(&Saved::Drop));
    assert_eq!(saved(&f.saved()).get("1:4"), Some(&Saved::Sort(Sort::RuledOut)));

    forget(&f.saved(), "1:3").unwrap();
    let text = fs::read_to_string(f.saved()).unwrap();
    assert!(!text.lines().any(|l| l.starts_with("1:3 ")), "{text}");
    assert_eq!(saved(&f.saved()).get("1:3"), None);
    assert_eq!(saved(&f.saved()).get("1:2"), Some(&Saved::Drop));
}

/// Case 9, a saved file that can't be read as text (a stray byte from a
/// hand edit): every write refuses and leaves its bytes alone, so one save
/// never wipes the other keys; reading still finds the lines that read.
#[test]
fn an_unreadable_saved_file_is_never_overwritten() {
    let f = Fixture::new("unreadable", &[]);
    fs::create_dir_all(f.saved().parent().unwrap()).unwrap();
    let bytes = b"1:1 drop\n1:2 sort \xff\n".to_vec();
    fs::write(f.saved(), &bytes).unwrap();
    assert!(save_drop(&f.saved(), "1:3").is_err(), "save_drop");
    assert!(save_fix(&f.saved(), "1:3", Sort::CouldBe).is_err(), "save_fix");
    assert!(forget(&f.saved(), "1:1").is_err(), "forget");
    assert_eq!(fs::read(f.saved()).unwrap(), bytes, "the file's bytes are unchanged");
    assert_eq!(saved(&f.saved()).get("1:1"), Some(&Saved::Drop), "the good line still reads");
}

/// Case 9, no file yet: writing makes its folder; reading finds nothing.
#[test]
fn a_missing_saved_file_reads_empty_and_writes_fresh() {
    let f = Fixture::new("fresh", &[]);
    assert!(saved(&f.saved()).is_empty());
    save_drop(&f.saved(), "1:1").unwrap();
    assert_eq!(fs::read_to_string(f.saved()).unwrap(), "1:1 drop\n");
}

/// Case 10: hunch pages, with their state; no crux, other kind or
/// archived hunch.
#[test]
fn hunch_pages_say_their_state() {
    let f = Fixture::new("pages", &[
        ("settled", "title: Settled\nkind: hunch\nsettles: Alan Clark's diaries\n"),
        ("bare", "title: Bare\nkind: hunch\n"),
        ("crux", "title: Crux\nkind: claim\nsettles: a ledger\n"),
        ("q", "title: Q\nkind: question\nstate: open\n"),
    ]);
    fs::create_dir_all(f.dir.join("library/archives")).unwrap();
    fs::write(f.dir.join("library/archives/old.md"), "---\ntitle: Old\nkind: hunch\nsettles: x\n---\nText.\n").unwrap();
    let h = f.read();
    let rows: Vec<(&str, State, Option<&str>)> = h.pages.iter().map(|p| (p.id.as_str(), p.state, p.settles.as_deref())).collect();
    assert_eq!(rows, [("bare", State::NoSettles, None), ("settled", State::NotHunted, Some("Alan Clark's diaries"))]);
    assert_eq!(State::NotHunted.word(), "NOT HUNTED");
    assert_eq!(State::NoSettles.word(), "NO SETTLES");
}

/// Case 11: pages by title, then refusals by sort, each sort newest run
/// first; counts match, drops left out.
#[test]
fn the_order_and_counts() {
    let f = Fixture::new("order", &[("b", "title: Beta\nkind: hunch\n"), ("a", "title: Alpha\nkind: hunch\n")]);
    let could = |n: &str| followup(&format!("Refused link: {n} -> X. Rule: unread source."));
    let none = |n: &str| followup(&format!("Refused link: {n} -> X. Rule: no record."));
    let out = |n: &str| followup(&format!("Refused link: {n} -> X. Rule: a rule bars it."));
    f.run("100", Some(&request("p", 100)), Some(&[&out("old-out"), &could("old-could"), &none("old-none")]));
    f.run("300", Some(&request("p", 300)), Some(&[&none("new-none"), &could("new-could"), &could("new-could-2")]));
    f.run("200", Some(&request("p", 200)), Some(&[&out("mid-out"), &out("mid-out-dropped")]));
    save_drop(&f.saved(), "200:2").unwrap();
    let h = f.read();
    let titles: Vec<&str> = h.pages.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Alpha", "Beta"]);
    let order: Vec<&str> = h.refusals.iter().map(|r| r.text.split_whitespace().nth(2).unwrap()).collect();
    assert_eq!(order, ["new-could", "new-could-2", "old-could", "new-none", "old-none", "mid-out", "old-out"]);
    assert_eq!([h.count(Sort::CouldBe), h.count(Sort::NoRecord), h.count(Sort::RuledOut)], [3, 2, 2]);
    assert_eq!(h.refusals[0].date, 300);
}

/// Case 12: a run with no report, an unreadable request or a line that
/// isn't JSON is skipped; the rest still list.
#[test]
fn bad_runs_and_lines_are_skipped() {
    let f = Fixture::new("bad", &[]);
    f.run("100", Some(&request("p", 100)), None);
    f.run("200", Some("{ not json"), Some(&[&followup("Refused link: A -> B. Rule: no record.")]));
    f.run("300", Some(&request("p", 300)), Some(&["not json at all", &followup("Refused link: C -> D. Rule: no record.")]));
    fs::write(f.dir.join("runs/a-file"), "not a folder").unwrap();
    let h = f.read();
    let keys: Vec<&str> = h.refusals.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["300:2", "200:1"]);
    let from_200 = &h.refusals[1];
    assert_eq!(from_200.page, None);
    assert_eq!(from_200.date, 200, "the folder's name gives the date when request.json doesn't");
}

/// No runs folder at all: no refusals, no error.
#[test]
fn no_runs_folder_lists_no_refusals() {
    let f = Fixture::new("no-runs", &[("h", "title: H\nkind: hunch\n")]);
    let graph = crate::graph::load(&f.dir.join("library"));
    let h = read(&graph, Path::new(&f.dir.join("nowhere")), &f.saved());
    assert_eq!(h.pages.len(), 1);
    assert!(h.refusals.is_empty());
}
