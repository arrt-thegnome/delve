//! HEALTH › HUNCHES' keys (step 7.7b, part 3a): one test per case of its
//! brief, on the screen's fixture (`hunches_fixture.rs`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use winit::keyboard::NamedKey;

use super::hunches::Part;
use super::hunches_fixture::*;
use super::*;
use crate::graph::What;
use delve::hunches::fixture::{followup_on, refused, request, run};
use delve::testdir::TestDir;

/// The foot's words, whole (`health_draw/hunches.rs`, `FOOT`).
const FOOT: &str = "↑↓ choose, the map goes there · H make it a hunch · Del drop or archive · 1 2 3 sort · Ctrl+I settles · Space folds a title · Enter go there · Bksp health · Esc close · Ctrl+Z undo";

/// Every file under the library's pages and the saved file, byte for byte.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for folder in ["pages", "archive"] {
        for entry in std::fs::read_dir(dir.join(folder)).into_iter().flatten().filter_map(Result::ok) {
            out.insert(entry.path(), std::fs::read(entry.path()).unwrap());
        }
    }
    out.insert(dir.join("state/hunches"), std::fs::read(dir.join("state/hunches")).unwrap_or_default());
    out
}

fn saved(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("state/hunches")).unwrap_or_default()
}

/// The hunch page titled `title`, if there is one.
fn hunch_page(scene: &Scene, title: &str) -> Option<String> {
    scene.graph.thoughts.values().find(|t| t.what == What::Hunch && t.title == title).map(|t| t.id.clone())
}

fn parents(scene: &Scene, id: &str) -> Vec<String> {
    scene.graph.neighbours(id).parents.iter().map(|n| n.id.clone()).collect()
}

fn page_text(scene: &Scene, id: &str) -> String {
    std::fs::read_to_string(scene.graph.get(id).and_then(|t| t.path.clone()).expect("a file")).unwrap()
}

/// Opens a folded section so its rows are walked.
fn open(scene: &mut Scene, part: Part) {
    if list(scene).is_folded(part) {
        walk_to(scene, Row::HunchHead(part));
        key(scene, letter(" "));
    }
}

/// Chooses the refused idea with this text.
fn to_idea(scene: &mut Scene, text: &str) {
    let at = refusal(scene, text);
    walk_to(scene, Row::Refusal(at));
}

fn undo(scene: &mut Scene) {
    ctrl(scene, letter("z"));
}

fn has_refusal(scene: &Scene, text: &str) -> bool {
    list(scene).data.refusals.iter().any(|r| r.text.contains(text))
}

/// Case 1: H on a refused idea with its own page: a hunch page under it,
/// its `settles:` from the line; the row leaves the list; the new page's
/// row is chosen and the map is on it. An old follow-up: its reason.
#[test]
fn h_makes_a_hunch_page_under_its_page() {
    let dir = library("make");
    run(&dir.join("runs"), "1796600000-extra", Some(&request("focus", DEC_6 + 40_000)), Some(&[&followup_on("Refused link: Idea six -> unread memo", "about")]));
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    on_hunches(&mut scene);
    assert_eq!(list(&scene).count(Part::CouldBe), 4);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, letter("h"));
    let new = hunch_page(&scene, "Idea one").unwrap_or_else(|| panic!("a hunch page: {}", said(&scene)));
    assert_eq!(parents(&scene, &new), ["about"]);
    let text = page_text(&scene, &new);
    assert!(text.contains("kind: hunch") && text.contains("settles: the ledger"), "{text}");
    assert!(text.contains("From a research run's refusal (Dec 6): \"Idea one\""), "{text}");
    assert!(!text.contains("from: agent"), "the user's page: {text}");
    assert!(saved(&dir).lines().any(|l| l == format!("{NEW}:1 drop")), "{}", saved(&dir));
    assert!(!has_refusal(&scene, "Idea one"), "gone from the list");
    assert_eq!(list(&scene).count(Part::CouldBe), 3, "and its count");
    let chosen = scene.health_row();
    let at = list(&scene).data.pages.iter().position(|p| p.id == new).expect("on the map");
    assert_eq!(chosen, Some(Row::Hunch(at)), "its row is chosen");
    assert_eq!(scene.focus, new, "the map is on it");
    // An old follow-up with its own page: settles: is its reason.
    to_idea(&mut scene, "Idea six");
    key(&mut scene, letter("h"));
    let six = hunch_page(&scene, "Idea six").unwrap_or_else(|| panic!("a hunch page: {}", said(&scene)));
    assert_eq!(parents(&scene, &six), ["about"]);
    assert!(page_text(&scene, &six).contains("settles: unread memo"), "{}", page_text(&scene, &six));
}

/// Case 2: H on an idea with only its run's page: filed under the run's
/// focus, and Just changed says it's the run's page.
#[test]
fn h_files_under_the_runs_page() {
    let (mut scene, _dir) = scene("runs-page");
    on_hunches(&mut scene);
    to_idea(&mut scene, "Idea two");
    key(&mut scene, letter("h"));
    let new = hunch_page(&scene, "Idea two").unwrap_or_else(|| panic!("a hunch page: {}", said(&scene)));
    assert_eq!(parents(&scene, &new), ["focus"]);
    assert!(page_text(&scene, &new).contains("settles: unread book"));
    assert!(said(&scene).contains("the run's page"), "{}", said(&scene));
}

/// Case 3: H refuses, writing nothing, and says why: no page; a page not
/// in the library; the same idea already a hunch page under that page.
#[test]
fn h_refuses_and_writes_nothing() {
    let dir = library("refuse");
    run(&dir.join("runs"), "1796600000-gone", Some(&request("gone", DEC_6 + 40_000)), Some(&[&refused("Idea gone", "could-be", Some("gone"), None)]));
    std::fs::write(dir.join("pages/idea-one.md"), "---\ntitle: Idea one\nkind: hunch\nparents:\n  - about\n---\nText.\n").unwrap();
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    on_hunches(&mut scene);
    let before = files(&dir);
    for (idea, why) in [("Idea five", "named no page"), ("Idea gone", "isn't in the library"), ("Idea one", "Del drops this row")] {
        to_idea(&mut scene, idea);
        key(&mut scene, letter("h"));
        assert!(said(&scene).contains(why), "{idea}: {}", said(&scene));
        assert_eq!(files(&dir), before, "{idea}: nothing written");
        assert!(has_refusal(&scene, idea), "{idea}: still listed");
    }
}

/// Case 4: one Ctrl+Z after H: the page gone, the files as before, the
/// row back in its section.
#[test]
fn ctrl_z_after_h_puts_it_all_back() {
    let (mut scene, dir) = scene("undo-h");
    on_hunches(&mut scene);
    let before = files(&dir);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, letter("h"));
    assert!(hunch_page(&scene, "Idea one").is_some(), "{}", said(&scene));
    undo(&mut scene);
    assert_eq!(files(&dir), before, "byte for byte");
    assert!(hunch_page(&scene, "Idea one").is_none());
    let one = list(&scene).data.refusals.iter().find(|r| r.text == "Idea one").expect("back");
    assert_eq!(one.sort, delve::report::Sort::CouldBe);
    assert_eq!(list(&scene).count(Part::CouldBe), 3);
}

/// Case 5: Del on a refused idea drops it at once; Ctrl+Z puts it back.
#[test]
fn del_drops_a_refused_idea() {
    let (mut scene, dir) = scene("drop");
    on_hunches(&mut scene);
    let before = files(&dir);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, named(NamedKey::Delete));
    assert!(saved(&dir).lines().any(|l| l == format!("{NEW}:1 drop")), "{}", saved(&dir));
    assert!(!has_refusal(&scene, "Idea one"));
    assert_eq!(list(&scene).count(Part::CouldBe), 2);
    assert_eq!(scene.health_row(), Some(Row::Refusal(refusal(&scene, "Idea two"))), "the next row");
    assert!(scene.armed.is_none() && !said(&scene).contains("again"), "nothing asked: {}", said(&scene));
    undo(&mut scene);
    assert_eq!(files(&dir), before, "byte for byte");
    assert!(has_refusal(&scene, "Idea one"));
}

/// Case 6: a sort fix, then Del on that row, then one Ctrl+Z: the fix is
/// back.
#[test]
fn undoing_a_drop_brings_the_fix_back() {
    let (mut scene, dir) = scene("fix-drop");
    on_hunches(&mut scene);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, letter("3"));
    let fixed = saved(&dir);
    assert!(fixed.lines().any(|l| l == format!("{NEW}:1 sort ruled-out")), "{fixed}");
    open(&mut scene, Part::RuledOut);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, named(NamedKey::Delete));
    assert!(!saved(&dir).contains(&format!("{NEW}:1 sort")), "the drop replaced it: {}", saved(&dir));
    undo(&mut scene);
    assert_eq!(saved(&dir), fixed);
    let one = &list(&scene).data.refusals[refusal(&scene, "Idea one")];
    assert_eq!((one.sort, one.sorted_by), (delve::report::Sort::RuledOut, delve::hunches::SortedBy::You));
    assert!(scene.health_rows().contains(&Row::Refusal(refusal(&scene, "Idea one"))), "in its section");
}

/// Case 7: Del on a hunch page asks first and writes nothing; any other
/// key calls it off; the second Del archives it; Ctrl+Z brings it back.
#[test]
fn del_on_a_hunch_page_asks_then_archives() {
    let (mut scene, dir) = scene("archive");
    on_hunches(&mut scene);
    let before = files(&dir);
    walk_to(&mut scene, Row::Hunch(1));
    key(&mut scene, named(NamedKey::Delete));
    assert!(said(&scene).contains("again"), "asks: {}", said(&scene));
    assert_eq!(files(&dir), before, "nothing written");
    // ↓ calls it off: the next Del asks again.
    key(&mut scene, named(NamedKey::ArrowDown));
    walk_to(&mut scene, Row::Hunch(1));
    key(&mut scene, named(NamedKey::Delete));
    assert!(scene.graph.get("hunch-b").is_some(), "asked again, not archived");
    key(&mut scene, named(NamedKey::Delete));
    assert!(scene.graph.get("hunch-b").is_none(), "archived: {}", said(&scene));
    assert_eq!(list(&scene).data.pages.len(), 1, "its row gone");
    undo(&mut scene);
    assert!(scene.graph.get("hunch-b").is_some(), "back");
    assert_eq!(files(&dir), before);
}

/// Case 8: 1 2 3 move a refused idea to could be true, no record found,
/// ruled out (folded sections too), saved as `KEY sort WORD`, its word
/// the sort's; its own sort writes nothing; Ctrl+Z puts it back.
#[test]
fn one_two_three_fix_the_sort() {
    let (mut scene, dir) = scene("sort");
    on_hunches(&mut scene);
    let idea = |scene: &Scene| list(scene).data.refusals[refusal(scene, "Idea two")].clone();
    to_idea(&mut scene, "Idea two");
    for (k, part, word) in [("3", Part::RuledOut, "ruled-out"), ("2", Part::NoRecord, "no-record"), ("1", Part::CouldBe, "could-be")] {
        let next = {
            let rows = scene.health_rows();
            let at = rows.iter().position(|r| Some(*r) == scene.health_row()).unwrap();
            rows.get(at + 1).copied()
        };
        let next_was = next.map(|r| format!("{r:?}"));
        let next_text = match next {
            Some(Row::Refusal(i)) => Some(list(&scene).data.refusals[i].text.clone()),
            _ => None,
        };
        let count = list(&scene).count(part);
        key(&mut scene, letter(k));
        assert!(saved(&dir).lines().any(|l| l == format!("{NEW}:2 sort {word}")), "{k}: {}", saved(&dir));
        let r = idea(&scene);
        assert_eq!((r.sort.word(), r.sorted_by), (word, delve::hunches::SortedBy::You), "{k}");
        assert_eq!(list(&scene).count(part), count + 1, "{k}: in its section");
        // The next row takes its place.
        if let Some(text) = next_text {
            assert_eq!(scene.health_row(), Some(Row::Refusal(refusal(&scene, &text))), "{k}: was {next_was:?}");
        }
        open(&mut scene, part);
        to_idea(&mut scene, "Idea two");
    }
    // Its own sort: nothing written, and it says so.
    let before = files(&dir);
    key(&mut scene, letter("1"));
    assert_eq!(files(&dir), before);
    assert!(said(&scene).contains("already"), "{}", said(&scene));
    // Ctrl+Z: the last fix goes, the one before is back.
    undo(&mut scene);
    assert!(saved(&dir).lines().any(|l| l == format!("{NEW}:2 sort no-record")), "{}", saved(&dir));
    assert_eq!(idea(&scene).sort.word(), "no-record");
    // Its word says the sort, not a could-be word.
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    key(&mut scene, letter("1"));
    drawn(&mut scene, &gpu);
    let words = put(&scene);
    assert!(words.iter().any(|w| w == "Idea two"), "{words:?}");
    assert!(!words.iter().any(|w| w == "UNREAD"), "sorted by you, its sort's words: {words:?}");
}

/// Case 9: a saved file that isn't text: H, Del and 1 2 3 refuse and say
/// why; nothing is written.
#[test]
fn an_unreadable_saved_file_refuses() {
    let (mut scene, dir) = scene("unreadable");
    // Two bytes that are never UTF-8 (255, 254), then a good line.
    let mut bytes = vec![255u8, 254, b'\n'];
    bytes.extend_from_slice(format!("{NEW}:6 sort ruled-out\n").as_bytes());
    std::fs::write(dir.join("state/hunches"), &bytes).unwrap();
    on_hunches(&mut scene);
    let before = files(&dir);
    let one = refusal(&scene, "Idea one");
    walk_to(&mut scene, Row::Refusal(one));
    // (1 on this could-be idea says it's there already: 2 and 3 move it.)
    for k in [letter("h"), named(NamedKey::Delete), letter("2"), letter("3")] {
        key(&mut scene, k.clone());
        assert!(said(&scene).contains("can't read the hunches file"), "{k:?}: {}", said(&scene));
        assert_eq!(files(&dir), before, "{k:?}: nothing written");
        assert_eq!(scene.health_row(), Some(Row::Refusal(one)), "{k:?}: still chosen");
    }
    assert!(hunch_page(&scene, "Idea one").is_none());
    // 1 on a ruled-out idea would move it: it refuses the same way.
    open(&mut scene, Part::RuledOut);
    let four = refusal(&scene, "Idea four");
    walk_to(&mut scene, Row::Refusal(four));
    key(&mut scene, letter("1"));
    assert!(said(&scene).contains("can't read the hunches file"), "1: {}", said(&scene));
    assert_eq!(files(&dir), before, "1: nothing written");
    assert_eq!(scene.health_row(), Some(Row::Refusal(four)), "1: still chosen");
}

/// Review fix: a change's own line (and Ctrl+Z's "Undid: …") stays after
/// the map follows the next row, even when that row's run named no page.
#[test]
fn the_changes_line_outlasts_the_follow() {
    let (mut scene, _dir) = scene("said");
    on_hunches(&mut scene);
    to_idea(&mut scene, "Idea two");
    key(&mut scene, named(NamedKey::Delete));
    assert!(said(&scene).starts_with("Dropped \"Idea two\""), "Del: {}", said(&scene));
    undo(&mut scene);
    assert!(said(&scene).starts_with("Undid: Dropped \"Idea two\""), "Ctrl+Z: {}", said(&scene));
    to_idea(&mut scene, "Idea two");
    key(&mut scene, letter("3"));
    assert!(said(&scene).starts_with("Sorted \"Idea two\""), "3: {}", said(&scene));
    undo(&mut scene);
    assert!(said(&scene).starts_with("Undid: Sorted \"Idea two\""), "Ctrl+Z: {}", said(&scene));
    walk_to(&mut scene, Row::Hunch(1));
    key(&mut scene, named(NamedKey::Delete));
    key(&mut scene, named(NamedKey::Delete));
    assert!(said(&scene).starts_with("Archived"), "Del Del: {}", said(&scene));
}

/// Review fix: H's rollback names every file it couldn't put back, never
/// "nothing was changed" over them.
#[test]
fn a_rollback_names_what_it_couldnt_put_back() {
    let dir = TestDir::new("hunches-act-rollback");
    let (a, b) = (dir.path().join("a.md"), dir.path().join("b.md"));
    let changes = vec![
        crate::write::write_file(&a, None, "a\n".into(), "a".into()).unwrap(),
        crate::write::write_file(&b, None, "b\n".into(), "b".into()).unwrap(),
    ];
    std::fs::write(&a, "changed since\n").unwrap();
    let stuck = super::hunches_act::put_back(&changes);
    assert_eq!(stuck, vec!["a.md".to_string()]);
    assert!(!b.exists(), "b.md put back (it was new)");
    let text = super::hunches_act::rollback_said("no room", &stuck);
    assert!(text.contains("no room") && text.contains("couldn't be put back") && text.contains("a.md"), "{text}");
    assert!(!text.contains("nothing was changed"), "{text}");
    assert!(super::hunches_act::rollback_said("no room", &[]).ends_with("nothing was changed"));
}

/// Case 10: sync is handed only the library's files: none after Del, a
/// sort fix and their undos; the page's after H, never the saved file;
/// a stray's F still hands it its file.
#[test]
fn sync_gets_only_the_librarys_files() {
    let (mut scene, dir) = scene("sync");
    let saved_file = dir.join("state/hunches");
    on_hunches(&mut scene);
    scene.written.clear();
    to_idea(&mut scene, "Idea one");
    key(&mut scene, named(NamedKey::Delete));
    undo(&mut scene);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, letter("2"));
    undo(&mut scene);
    assert!(scene.written.is_empty(), "nothing for sync: {:?}", scene.written);
    to_idea(&mut scene, "Idea one");
    key(&mut scene, letter("h"));
    let new = hunch_page(&scene, "Idea one").expect("made");
    let page = scene.graph.get(&new).and_then(|t| t.path.clone()).unwrap();
    undo(&mut scene);
    assert_eq!(scene.written.len(), 2, "the change and its undo: {:?}", scene.written);
    for (paths, what) in &scene.written {
        assert!(paths.contains(&page), "{what}: the page: {paths:?}");
        assert!(paths.iter().all(|p| p.starts_with(dir.join("pages")) && *p != saved_file), "{what}: the library's only: {paths:?}");
    }
    // A stray's F still hands sync its file.
    scene.written.clear();
    key(&mut scene, named(NamedKey::Backspace));
    key(&mut scene, letter("s"));
    key(&mut scene, letter("f"));
    assert_eq!(scene.written.len(), 1, "{}", said(&scene));
    assert!(scene.written[0].0.iter().any(|p| p.starts_with(dir.join("pages"))), "{:?}", scene.written);
}

/// Case 11: each key the hint line names on each kind of row: it acts,
/// or says why and writes nothing. H on a hunch page: one already.
#[test]
fn each_key_on_each_kind_of_row() {
    let (mut scene, dir) = scene("each");
    on_hunches(&mut scene);
    let keys = || [letter("h"), named(NamedKey::Delete), letter("1"), letter("2"), letter("3")];
    // A section's title and a hunch page: each says why, nothing written.
    for row in [Row::HunchHead(Part::OnMap), Row::HunchHead(Part::CouldBe), Row::Hunch(0)] {
        for k in keys() {
            walk_to(&mut scene, row);
            let before = files(&dir);
            scene.said = None;
            key(&mut scene, k.clone());
            assert!(!said(&scene).is_empty(), "{row:?} {k:?}: says why");
            assert_eq!(files(&dir), before, "{row:?} {k:?}: nothing written");
            assert_eq!(list(&scene).data.pages.len(), 2, "{row:?} {k:?}");
        }
    }
    walk_to(&mut scene, Row::Hunch(0));
    key(&mut scene, letter("h"));
    assert!(said(&scene).contains("is a hunch page already"), "{}", said(&scene));
    // A refused idea: each acts (one Ctrl+Z puts it back).
    for k in [letter("h"), named(NamedKey::Delete), letter("2"), letter("3")] {
        to_idea(&mut scene, "Idea one");
        let before = files(&dir);
        key(&mut scene, k.clone());
        assert_ne!(files(&dir), before, "{k:?} acts: {}", said(&scene));
        undo(&mut scene);
        assert_eq!(files(&dir), before, "{k:?} undone");
    }
    // The empty list: only titles, each key says why.
    let empty = TestDir::new("hunches-act-empty");
    std::fs::create_dir_all(empty.join("pages")).unwrap();
    std::fs::create_dir_all(empty.join("runs")).unwrap();
    std::fs::write(empty.join("README.md"), "# Library\n").unwrap();
    std::fs::write(empty.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\n---\nText.\n").unwrap();
    let mut scene = scene_on(&empty, 2560.0, 1400.0);
    on_hunches(&mut scene);
    for k in keys() {
        scene.said = None;
        let before = files(&empty);
        key(&mut scene, k.clone());
        assert!(!said(&scene).is_empty(), "empty {k:?}: says why");
        assert_eq!(files(&empty), before, "empty {k:?}");
    }
}

/// Case 12: the foot's words whole at 560×480 and 2548×1402.
#[test]
fn the_foot_shows_whole() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let dir = library("foot");
    for (w, h) in [(560.0, 480.0), (2548.0, 1402.0)] {
        let mut scene = scene_on(&dir, w, h);
        on_hunches(&mut scene);
        drawn(&mut scene, &gpu);
        let words = put(&scene);
        let start = words.iter().position(|w| w.starts_with("↑↓ choose, the map")).unwrap_or_else(|| panic!("{w}: the foot: {words:?}"));
        let foot: Vec<&str> = words[start..].iter().map(String::as_str).take_while(|l| !l.is_empty()).collect();
        let joined = foot.join(" ");
        assert!(joined.starts_with(FOOT), "{w}: whole: {foot:?}");
        assert!(!foot.iter().any(|l| l.ends_with('…')), "{w}: not cut: {foot:?}");
    }
}
