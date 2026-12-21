//! 10.10a-2b: Enter on the add box's LOOK UP row looks a DOI or ISBN up
//! off the loop and writes its work page in the box's role, one `Ctrl+Z`.
//! Every lookup here goes to a fake `Fetcher` (canned doi.org CSL-JSON and
//! Open Library JSON); none reaches `CurlFetcher` or the network. A fake
//! that must answer later waits on a channel the test releases; the test
//! waits for an answer with `recv_timeout`, never `sleep`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use delve::ingest::{self, Fetcher, IngestOptions};
use delve::write::{self, Role};

use super::page_mode_tests::{ctrl, named, now};
use super::*;
use crate::plex::{Group, Selection};

const DOI: &str = "10.1038/s41586-020-2649-2";
const DOI_URL: &str = "https://doi.org/10.1038/s41586-020-2649-2";
const ISBN: &str = "9780262510875";
const ISBN_URL: &str = "https://openlibrary.org/isbn/9780262510875.json";
const TITLE: &str = "Array programming with NumPy";
const WAIT: Duration = Duration::from_secs(20);

const NUMPY_CSL: &str = r#"{"type": "article-journal", "title": "Array programming with NumPy",
  "author": [{"family": "Harris", "given": "Charles R."}, {"family": "Millman", "given": "K. Jarrod"}],
  "issued": {"date-parts": [[2020, 9, 16]]}, "container-title": "Nature",
  "DOI": "10.1038/s41586-020-2649-2", "URL": "https://doi.org/10.1038/s41586-020-2649-2",
  "abstract": "<jats:p>Array programming provides a powerful syntax.</jats:p>"}"#;

/// An Open Library book that names its author itself (one URL asked).
const OL_BOOK: &str = r#"{"title": "Cybernetics", "publish_date": "1965", "publishers": ["MIT Press"], "by_statement": "Norbert Wiener"}"#;

/// One whose two authors' own pages can't be fetched (two warnings).
const OL_BOOK_AUTHORS: &str = r#"{"title": "Cybernetics", "publish_date": "1965", "publishers": ["MIT Press"],
  "authors": [{"key": "/authors/OL1A"}, {"key": "/authors/OL2A"}]}"#;

/// Answers from a table (a URL it doesn't hold: curl's 404), keeping every
/// URL it's asked and telling the test each as it comes; with a gate, it
/// holds each answer until the test releases it.
struct Fake {
    answers: HashMap<String, String>,
    asked: Mutex<Vec<String>>,
    told: Mutex<mpsc::Sender<String>>,
    gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Fetcher for Fake {
    fn fetch_json(&self, url: &str, _accept: &str) -> Result<String, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let _ = self.told.lock().unwrap().send(url.to_string());
        if let Some(gate) = self.gate.lock().unwrap().as_ref() {
            gate.recv_timeout(WAIT).expect("the test releases the answer");
        }
        self.answers.get(url).cloned().ok_or(format!("couldn't fetch {url}: curl: (22) The requested URL returned error: 404"))
    }
}

/// A fake set as `app`'s fetcher: it, what it's told, and (gated) the
/// release.
fn fake(app: &mut App, answers: &[(&str, &str)], gated: bool) -> (Arc<Fake>, mpsc::Receiver<String>, Option<mpsc::Sender<()>>) {
    let (told, heard) = mpsc::channel();
    let (release, gate) = if gated {
        let (tx, rx) = mpsc::channel();
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };
    let fake = Arc::new(Fake {
        answers: answers.iter().map(|(u, b)| (u.to_string(), b.to_string())).collect(),
        asked: Mutex::new(Vec::new()),
        told: Mutex::new(told),
        gate: Mutex::new(gate),
    });
    app.fetcher = fake.clone();
    (fake, heard, release)
}

/// The add box in `role` on the centre with `query` typed, and Enter.
fn enter(app: &mut App, role: Role, query: &str) {
    app.scene.start_add(Some(role));
    app.scene.find.as_mut().unwrap().set_query(query);
    named(app, NamedKey::Enter);
}

/// Waits for the next answer and lands it.
fn land(app: &mut App) {
    let answer = app.lookups.1.recv_timeout(WAIT).expect("a lookup answered");
    app.land_lookup(answer);
}

fn said(app: &App) -> String {
    app.scene.said_text().unwrap_or("").to_string()
}

/// The library's `kind: work` pages: (id, text), by id.
fn works(dir: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir.join("pages"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            let id = e.path().file_stem()?.to_string_lossy().into_owned();
            text.contains("\nkind: work\n").then_some((id, text))
        })
        .collect();
    found.sort();
    found
}

/// The page `delve ingest DOI [--under under]` writes on the same library.
fn ingested(under: Option<&str>) -> (String, String) {
    let (_, other) = crate::scene::caps::test_scene("lookup-cli", 1440.0, 900.0);
    let fake = Fake { answers: [(DOI_URL.to_string(), NUMPY_CSL.to_string())].into(), asked: Mutex::default(), told: Mutex::new(mpsc::channel().0), gate: Mutex::default() };
    let options = IngestOptions { under: under.map(str::to_string), ..Default::default() };
    let report = ingest::ingest_with(&other, DOI, &options, &fake).unwrap();
    let id = report.created[0].id.clone();
    let text = std::fs::read_to_string(other.join(format!("pages/{id}.md"))).unwrap();
    (id, text)
}

/// Case 3: Enter doesn't wait: the box closes, Just changed says it's
/// looking, nothing's written, only the DOI's URL is asked, and keys still
/// reach the scene while the answer is held.
#[test]
fn enter_on_look_up_asks_once_and_the_loop_keeps_running() {
    for (query, url, looking) in [(DOI, DOI_URL, "Looking up 10.1038/s41586-020-2649-2 at doi.org…"), (ISBN, ISBN_URL, "Looking up ISBN 9780262510875 at Open Library…")] {
        let (mut app, dir) = app("lookup-held", 2560.0, 1400.0);
        let (fake, heard, release) = fake(&mut app, &[(DOI_URL, NUMPY_CSL), (ISBN_URL, OL_BOOK)], true);
        enter(&mut app, Role::Child, query);
        assert!(app.scene.find.is_none(), "the box closes");
        assert_eq!(said(&app), looking);
        assert!(!app.scene.said_error(), "not an error");
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), url, "the lookup started");
        assert!(works(&dir).is_empty(), "nothing written yet");
        // The loop runs on: a key still reaches the scene.
        ctrl(&mut app, "n");
        assert!(matches!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Add(_))), "Ctrl+N opened the add box while the lookup waits");
        named(&mut app, NamedKey::Escape);
        assert_eq!(*fake.asked.lock().unwrap(), [url.to_string()], "only its URL, once");
        release.unwrap().send(()).unwrap();
        land(&mut app);
        assert_eq!(works(&dir).len(), 1);
        assert_eq!(*fake.asked.lock().unwrap(), [url.to_string()], "nothing else left");
    }
}

/// Case 4: Child: the work under the centre, as `delve ingest --under`
/// writes it; selected among the children; one Ctrl+Z takes it back.
#[test]
fn a_looked_up_child_is_written_as_ingest_writes_it() {
    let (mut app, dir) = app("lookup-child", 2560.0, 1400.0);
    fake(&mut app, &[(DOI_URL, NUMPY_CSL)], false);
    enter(&mut app, Role::Child, DOI);
    land(&mut app);
    let made = works(&dir);
    assert_eq!(made.len(), 1, "{made:?}");
    let (id, text) = &made[0];
    assert_eq!((id.clone(), text.clone()), ingested(Some("claim")), "as delve ingest --under claim writes it");
    assert!(text.contains("parents:\n  - claim\n"), "{text}");
    assert_eq!(said(&app), format!("Added \"{TITLE}\" under \"Claim\" · Ctrl+Z undoes"));
    assert!(matches!(app.scene.selection, Selection::Cell(Group::Children, _)), "{:?}", app.scene.selection);
    assert_eq!(app.scene.selected_id(app.scene.selection).as_deref(), Some(id.as_str()), "the new page is selected");
    ctrl(&mut app, "z");
    assert!(works(&dir).is_empty(), "gone from disk");
    assert!(app.scene.graph.get(id).is_none(), "gone from the graph");
}

/// Cases 5 and 6: Parent and Jump: the work under Home, the centre's file
/// links it; one Ctrl+Z takes both back.
#[test]
fn a_looked_up_parent_or_jump_goes_under_home_and_is_linked() {
    for (role, words) in [(Role::Parent, format!("Added \"{TITLE}\" as a parent of \"Claim\" · Ctrl+Z undoes")), (Role::Jump, format!("Added \"{TITLE}\" as a jump from \"Claim\" · Ctrl+Z undoes"))] {
        let (mut app, dir) = app("lookup-parent", 2560.0, 1400.0);
        let claim = std::fs::read(dir.join("pages/claim.md")).unwrap();
        fake(&mut app, &[(DOI_URL, NUMPY_CSL)], false);
        enter(&mut app, role, DOI);
        land(&mut app);
        let made = works(&dir);
        assert_eq!(made.len(), 1, "{role:?}: {made:?}");
        let (id, text) = &made[0];
        assert_eq!((id.clone(), text.clone()), ingested(None), "{role:?}: as delve ingest writes it, under Home");
        assert_eq!(write::role_between(&app.scene.graph, "claim", id), Some(role), "linked in the box's role");
        assert_eq!(said(&app), words);
        assert_eq!(app.scene.selected_id(app.scene.selection).as_deref(), Some(id.as_str()));
        ctrl(&mut app, "z");
        assert!(works(&dir).is_empty(), "{role:?}: the work is gone");
        assert!(app.scene.graph.get(id).is_none(), "{role:?}: gone from the graph");
        assert_eq!(std::fs::read(dir.join("pages/claim.md")).unwrap(), claim, "{role:?}: the centre's file is as before");
    }
}

/// Case 7: a work already in the library is linked, not written again;
/// already linked here, it's said in the add box's words and nothing
/// changes.
#[test]
fn a_work_already_in_the_library_is_linked() {
    let (mut app, dir) = app("lookup-there", 2560.0, 1400.0);
    let cli = Fake { answers: [(DOI_URL.to_string(), NUMPY_CSL.to_string())].into(), asked: Mutex::default(), told: Mutex::new(mpsc::channel().0), gate: Mutex::default() };
    let report = ingest::ingest_with(&dir, DOI, &IngestOptions { under: Some("topic".into()), ..Default::default() }, &cli).unwrap();
    let id = report.created[0].id.clone();
    app.scene.reload();
    let claim = std::fs::read(dir.join("pages/claim.md")).unwrap();
    fake(&mut app, &[(DOI_URL, NUMPY_CSL)], false);
    enter(&mut app, Role::Jump, DOI);
    land(&mut app);
    assert_eq!(works(&dir).len(), 1, "nothing new written");
    assert_eq!(write::role_between(&app.scene.graph, "claim", &id), Some(Role::Jump));
    assert_eq!(said(&app), format!("\"{TITLE}\" was already in the library: linked as a jump · Ctrl+Z undoes"));

    // Already linked: the add box's own words; nothing changes.
    let writes = app.scene.write_count();
    let last = app.scene.last_change_text().map(str::to_string);
    enter(&mut app, Role::Child, DOI);
    land(&mut app);
    let page = app.scene.graph.get(&id).unwrap().clone();
    assert_eq!(said(&app), write::taken_words(&app.scene.graph, "claim", &page));
    assert_eq!(app.scene.write_count(), writes, "nothing on the undo stack");
    assert_eq!(app.scene.last_change_text().map(str::to_string), last, "Just changed keeps its last real change");

    ctrl(&mut app, "z");
    assert_eq!(write::role_between(&app.scene.graph, "claim", &id), None, "one Ctrl+Z takes the link back");
    assert_eq!(std::fs::read(dir.join("pages/claim.md")).unwrap(), claim);
    assert_eq!(works(&dir).len(), 1, "the work stays");
}

/// Case 8: LOCAL and a wrong check digit are refused before the fake is
/// asked anything.
#[test]
fn a_refused_lookup_asks_nothing() {
    let (mut app, dir) = app("lookup-local", 2560.0, 1400.0);
    let (fake, _, _) = fake(&mut app, &[(DOI_URL, NUMPY_CSL)], false);
    app.scene.settings.local = true;
    enter(&mut app, Role::Child, DOI);
    assert!(said(&app).starts_with("LOCAL is on (no network)"), "{}", said(&app));
    assert!(app.scene.find.as_ref().is_some_and(|f| f.query() == DOI), "the box stays open with its text");
    app.scene.settings.local = false;
    app.scene.find = None;
    enter(&mut app, Role::Child, "9780262510876");
    assert!(said(&app).contains("check digit is wrong"), "{}", said(&app));
    assert!(app.lookups.1.recv_timeout(Duration::from_millis(200)).is_err(), "no lookup started");
    assert!(fake.asked.lock().unwrap().is_empty(), "the fake was never asked");
    assert!(works(&dir).is_empty());
}

/// Case 9: a failed lookup says the lookup's words as an error; nothing
/// written or undoable.
#[test]
fn a_failed_lookup_says_why() {
    let (mut app, dir) = app("lookup-404", 2560.0, 1400.0);
    fake(&mut app, &[], false);
    let writes = app.scene.write_count();
    enter(&mut app, Role::Child, DOI);
    land(&mut app);
    assert_eq!(said(&app), "doi.org has no DOI 10.1038/s41586-020-2649-2 (check it for a typo)");
    assert!(app.scene.said_error());
    assert!(works(&dir).is_empty());
    assert_eq!(app.scene.write_count(), writes);
}

/// Case 10: the answer goes to the page Enter was pressed on, in the role
/// the box had then, even when the centre has moved (nothing selected);
/// a page deleted before the answer gets nothing; two lookups from two
/// pages each land on their own.
#[test]
fn the_page_rides_with_the_request() {
    let (mut app, dir) = app("lookup-rides", 2560.0, 1400.0);
    let (_, _, release) = fake(&mut app, &[(DOI_URL, NUMPY_CSL), (ISBN_URL, OL_BOOK)], true);
    enter(&mut app, Role::Child, DOI);
    app.scene.go("kid", now(), true);
    let selection = app.scene.selection;
    release.unwrap().send(()).unwrap();
    land(&mut app);
    let made = works(&dir);
    assert_eq!(made.len(), 1);
    assert!(made[0].1.contains("parents:\n  - claim\n"), "under the page Enter was on: {}", made[0].1);
    assert_eq!(app.scene.selection, selection, "nothing selected on another centre");
    assert_eq!(said(&app), format!("Added \"{TITLE}\" under \"Claim\" · Ctrl+Z undoes"));
    ctrl(&mut app, "z");

    // Deleted before the answer.
    let (_, _, release) = fake(&mut app, &[(DOI_URL, NUMPY_CSL)], true);
    enter(&mut app, Role::Child, DOI);
    std::fs::remove_file(dir.join("pages/kid.md")).unwrap();
    release.unwrap().send(()).unwrap();
    land(&mut app);
    assert!(works(&dir).is_empty(), "nothing written");
    assert_eq!(said(&app), format!("Looked up \"{TITLE}\" but added nothing: the page kid isn't in the library any more"));

    // Two lookups from two pages.
    app.scene.reload();
    fake(&mut app, &[(DOI_URL, NUMPY_CSL), (ISBN_URL, OL_BOOK)], false);
    app.scene.go("claim", now(), true);
    enter(&mut app, Role::Child, DOI);
    app.scene.go("sib", now(), true);
    enter(&mut app, Role::Child, ISBN);
    land(&mut app);
    land(&mut app);
    let made = works(&dir);
    assert_eq!(made.len(), 2, "{made:?}");
    let text = |title: &str| made.iter().find(|(_, t)| t.contains(&format!("title: {title}\n"))).map(|(_, t)| t.clone()).unwrap();
    assert!(text(TITLE).contains("parents:\n  - claim\n"), "{}", text(TITLE));
    assert!(text("Cybernetics").contains("parents:\n  - sib\n"), "{}", text("Cybernetics"));
}

/// Merge review r1: an answer lands only in the library it was started
/// in. Another library opened while it was out (one with the same page
/// ids, as a Fresh copy has) gets nothing, and it says so.
#[test]
fn an_answer_lands_only_in_its_own_library() {
    let (mut app, dir) = app("lookup-library", 2560.0, 1400.0);
    let (_, _, release) = fake(&mut app, &[(DOI_URL, NUMPY_CSL)], true);
    enter(&mut app, Role::Child, DOI);
    let (other, other_dir) = crate::scene::caps::test_scene("lookup-other", 2560.0, 1400.0);
    assert!(other.graph.get("claim").is_some(), "the other library has the same page");
    app.scene = other;
    release.unwrap().send(()).unwrap();
    land(&mut app);
    assert!(works(&other_dir).is_empty(), "nothing written in the library opened since");
    assert!(works(&dir).is_empty(), "nor in the one it left");
    assert_eq!(said(&app), format!("Looked up \"{TITLE}\" but added nothing: another library is open now"));
    assert!(app.scene.said_error());
}

/// Merge review r2: on Home (a page of its own with `home: true`) a
/// looked-up work can only be a child (as a parent or jump it would go
/// under Home and link to it twice). Parent and Jump are refused on Enter
/// before anything is asked, the box open with its text; and on the
/// answer, when that page became Home while the lookup was out. Child on
/// Home still works.
#[test]
fn on_home_a_lookup_is_a_child_only() {
    const WORDS: &str = "On Home a looked-up work goes in as a child: Tab to Child";
    let (mut app, dir) = app("lookup-home", 2560.0, 1400.0);
    // Started as a parent of Claim; Claim is made Home before the answer.
    let (_, _, release) = fake(&mut app, &[(DOI_URL, NUMPY_CSL)], true);
    app.scene.go("claim", now(), true);
    enter(&mut app, Role::Parent, DOI);
    crate::scene::caps::make_home(&mut app.scene, "claim");
    assert_eq!(app.scene.graph.home_id(), "claim", "Claim is Home now");
    let before = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    release.unwrap().send(()).unwrap();
    land(&mut app);
    assert!(works(&dir).is_empty(), "nothing written");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), before, "Home's file unchanged");
    assert_eq!(said(&app), WORDS);
    assert!(app.scene.said_error());

    // On Home now: Parent and Jump refused on Enter, nothing asked.
    let (fake, _, _) = fake(&mut app, &[(DOI_URL, NUMPY_CSL)], false);
    app.scene.go("claim", now(), true);
    for role in [Role::Parent, Role::Jump] {
        enter(&mut app, role, DOI);
        assert_eq!(said(&app), WORDS, "{role:?}");
        assert!(app.scene.find.as_ref().is_some_and(|f| f.query() == DOI && f.mode == Mode::Add(role)), "{role:?}: the box stays open with its text");
        app.scene.find = None;
    }
    assert!(app.lookups.1.recv_timeout(Duration::from_millis(200)).is_err(), "no lookup started");
    assert!(fake.asked.lock().unwrap().is_empty(), "the fake was never asked");

    // Child on Home is written under it.
    enter(&mut app, Role::Child, DOI);
    land(&mut app);
    let made = works(&dir);
    assert_eq!(made.len(), 1, "{made:?}");
    assert!(made[0].1.contains("parents:\n  - claim\n"), "{}", made[0].1);
}

/// Case 11: an ISBN's warnings end Just changed's words.
#[test]
fn an_isbns_warnings_end_the_words() {
    let (mut app, _dir) = app("lookup-warn", 2560.0, 1400.0);
    fake(&mut app, &[(ISBN_URL, OL_BOOK_AUTHORS)], false);
    enter(&mut app, Role::Child, ISBN);
    land(&mut app);
    assert_eq!(said(&app), "Added \"Cybernetics\" under \"Claim\" · couldn't fetch the author /authors/OL1A from Open Library (+1 more) · Ctrl+Z undoes");
}

/// Case 12: the palette row opens the add box (Child, empty) and says what
/// to type; under LOCAL it says why not and opens nothing.
#[test]
fn the_palette_row_opens_the_add_box() {
    let (mut app, _dir) = app("lookup-palette-app", 2560.0, 1400.0);
    app.run_palette_action("core.look_up_work", now());
    let find = app.scene.find.as_ref().expect("the add box opened");
    assert_eq!((find.mode, find.query()), (Mode::Add(Role::Child), ""));
    assert_eq!(said(&app), "Type or paste a DOI or ISBN, then Enter");
    app.scene.find = None;
    app.scene.settings.local = true;
    let why = app.scene.command_refusal("core.look_up_work").flatten().expect("dimmed under LOCAL");
    app.run_palette_action("core.look_up_work", now());
    assert!(app.scene.find.is_none(), "no box");
    assert_eq!(said(&app), why);
}
