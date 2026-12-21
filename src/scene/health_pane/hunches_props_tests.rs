//! HEALTH › HUNCHES' Ctrl+I (step 7.7b, part 3b): one test per case of its
//! brief (cases 1 to 5 and 10; the plate's, 6 to 9, are in
//! `settle_plate_tests.rs`).

use std::time::Instant;

use winit::keyboard::NamedKey;

use super::super::hunches::Part;
use super::super::hunches_fixture::*;
use super::super::*;
use crate::health::{Dupe, Named};
use crate::scene::caps::Bar;
use crate::scene::props::{PropsField, PropsHit};
use crate::scene::tests::gpu;
use crate::scene::SidePane;
use delve::testdir::TestDir;

/// What's dictated into the Settles field.
const SAID: &str = "The harbour ledger for 1712 in full and the clerk's letter book";

/// HUNCHES open with Hunch B (no settles) chosen, the map on it: its row.
fn on_hunch_b(scene: &mut Scene) -> Row {
    on_hunches(scene);
    let b = list(scene).data.pages.iter().position(|p| p.id == "hunch-b").expect("Hunch B listed");
    walk_to(scene, Row::Hunch(b));
    assert_eq!(scene.focus, "hunch-b", "the map follows");
    Row::Hunch(b)
}

fn ctrl_i(scene: &mut Scene) {
    ctrl(scene, letter("i"));
}

/// A key to Properties, as the window sends it while it has the keys.
fn props_press(scene: &mut Scene, k: NamedKey) {
    scene.props_key(&named(k), None, false, false, false, &|| None);
}

fn props_on(scene: &Scene) -> Option<(String, PropsField)> {
    scene.props.as_ref().map(|p| (p.page_id.clone(), p.focused))
}

/// A pair no scan finds: still listed after the return means the
/// duplicates weren't scanned again.
fn stored_pair() -> Dupe {
    let named = |id: &str, title: &str| Named { id: id.into(), title: title.into() };
    Dupe { keep: named("about", "About"), drop: named("focus", "Focus"), why: vec!["a stored pair no scan finds".into()], score: 9.0 }
}

/// HEALTH opened with the stored pair, HUNCHES with RULED OUT opened (it
/// opens folded), Hunch B chosen, Ctrl+I, SAID dictated and saved with
/// Enter. The scene, its library, Hunch B's row and the reads before Ctrl+I.
fn settled(name: &str) -> (Scene, TestDir, Row, usize) {
    let dir = library(name);
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    assert!(scene.open_health_with(Instant::now(), |s| {
        let mut report = s.health_scan();
        report.dupes.push(stored_pair());
        report
    }));
    key(&mut scene, letter("h"));
    walk_to(&mut scene, Row::HunchHead(Part::RuledOut));
    key(&mut scene, letter(" "));
    let row = on_hunch_b_from_here(&mut scene);
    let reads = scene.hunches.source.reads;
    ctrl_i(&mut scene);
    assert!(scene.props_ime(SAID));
    props_press(&mut scene, NamedKey::Enter);
    assert_eq!(scene.graph.get("hunch-b").map(|t| t.settles.as_str()), Some(SAID), "saved");
    (scene, dir, row, reads)
}

fn on_hunch_b_from_here(scene: &mut Scene) -> Row {
    let b = list(scene).data.pages.iter().position(|p| p.id == "hunch-b").expect("Hunch B listed");
    walk_to(scene, Row::Hunch(b));
    Row::Hunch(b)
}

/// Properties closed `how`: HEALTH is back on HUNCHES, on Hunch B's row
/// with the map on it, the folds it had, the list read once more and the
/// duplicates not at all.
fn assert_back(scene: &Scene, row: Row, reads: usize, how: &str) {
    assert!(scene.props.is_none(), "{how}: Properties closed");
    assert!(scene.side_pane_is_open(SidePane::Health), "{how}: HEALTH is back");
    assert_eq!(screen(scene), Screen::Hunches, "{how}: on HUNCHES");
    assert_eq!(scene.health_row(), Some(row), "{how}: on that page's row");
    assert_eq!(scene.focus, "hunch-b", "{how}: the map on it");
    let l = list(scene);
    assert!(!l.is_folded(Part::RuledOut) && l.is_folded(Part::NoRecord) && !l.is_folded(Part::OnMap), "{how}: the folds it had");
    let Row::Hunch(b) = row else { unreachable!() };
    assert_eq!(l.data.pages[b].settles.as_deref(), Some(SAID), "{how}: the list read again");
    assert_eq!(scene.hunches.source.reads, reads + 1, "{how}: read once more");
    let pane = scene.health.as_ref().expect("open");
    assert!(pane.report.dupes.iter().any(|d| d.why == stored_pair().why), "{how}: the duplicates not scanned again");
    assert!(scene.hunches.kept.is_none(), "{how}: nothing kept");
}

/// The row as drawn: NOT HUNTED with its settles line, as Hunch A's.
fn assert_row_drawn(scene: &mut Scene, gpu: &crate::gpu::Gpu, how: &str) {
    drawn(scene, gpu);
    let words = put(scene);
    assert_eq!(words.iter().filter(|w| *w == "NOT HUNTED").count(), 2, "{how}: Hunch A and B: {words:?}");
    assert!(!words.iter().any(|w| w == "NO SETTLES"), "{how}: {words:?}");
    assert!(words.iter().any(|w| w.starts_with("settles: The harbour ledger")), "{how}: its settles line: {words:?}");
}

/// Case 1: Ctrl+I on a hunch page row: HEALTH gives way, Properties is
/// open on that page with Settles focused, and the map is on it.
#[test]
fn ctrl_i_on_a_hunch_opens_properties_on_settles() {
    let (mut scene, _dir) = scene("props-open");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(!scene.side_pane_is_open(SidePane::Health), "HEALTH gives way");
    assert_eq!(props_on(&scene), Some(("hunch-b".into(), PropsField::Settles)));
    assert_eq!(scene.focus, "hunch-b", "the map on it");
    assert!(scene.props_wants_ime(), "its box takes dictation");
    assert!(scene.hunches.kept.as_ref().is_some_and(|k| k.page == "hunch-b"), "HEALTH kept aside");
}

/// Case 2: an IME commit lands whole in the field; Enter writes it to
/// the page's settles line.
#[test]
fn dictation_lands_whole_and_enter_writes_it() {
    let (mut scene, dir) = scene("props-dictate");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(scene.props_ime(SAID), "the commit lands");
    assert_eq!(scene.props.as_ref().map(|p| p.settles.as_str().to_string()), Some(SAID.to_string()), "whole");
    props_press(&mut scene, NamedKey::Enter);
    assert_eq!(scene.graph.get("hunch-b").map(|t| t.settles.as_str()), Some(SAID));
    let text = std::fs::read_to_string(dir.join("pages/hunch-b.md")).unwrap();
    assert!(text.lines().any(|l| l.starts_with("settles:") && l.contains("1712 in full")), "{text}");
}

/// Case 3: Esc, Ctrl+I and × each bring HEALTH back on HUNCHES, on that
/// page's row, with its folds; the row now says NOT HUNTED with its
/// settles line; the list was read once more and the duplicates not at all.
#[test]
fn closing_properties_brings_hunches_back_on_the_row() {
    let gpu = gpu();
    let (mut scene, _esc, row, reads) = settled("back-esc");
    props_press(&mut scene, NamedKey::Escape);
    assert_back(&scene, row, reads, "Esc");
    if let Some(gpu) = &gpu {
        assert_row_drawn(&mut scene, gpu, "Esc");
    }
    let (mut scene, _ctrl, row, reads) = settled("back-ctrl-i");
    assert!(scene.toggle_properties());
    assert_back(&scene, row, reads, "Ctrl+I");
    let Some(gpu) = gpu else { return };
    let (mut scene, _x, row, reads) = settled("back-x");
    drawn(&mut scene, &gpu);
    let close = scene.props.as_ref().and_then(|p| p.hits.iter().find(|(_, h)| *h == PropsHit::Close).map(|(r, _)| *r)).expect("Properties' ×");
    let (x, y) = close.mid();
    assert!(scene.props_click(x, y));
    assert_back(&scene, row, reads, "×");
    assert_row_drawn(&mut scene, &gpu, "×");
}

/// Case 4: it doesn't come back when the map went to another page, or
/// Ctrl+G, the settings or the Files pane took the notes' place before
/// Properties closed. Plain Ctrl+I on the map, HEALTH never opened, opens
/// and closes Properties as before.
#[test]
fn it_stays_closed_after_another_page_or_pane() {
    let now = Instant::now();
    let fresh = |name: &str| scene(name);
    // The map went to another page.
    let (mut scene, _page) = fresh("gone-page");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    scene.go("about", now, true);
    props_press(&mut scene, NamedKey::Escape);
    assert!(scene.props.is_none(), "Properties closed");
    assert!(!scene.side_pane_is_open(SidePane::Health), "another page: HEALTH stays closed");
    assert!(scene.hunches.kept.is_none(), "dropped");
    // Ctrl+G: HEALTH opens anew, on its first screen, not the kept HUNCHES.
    let (mut scene, _health) = fresh("gone-health");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(scene.toggle_health(now));
    assert_eq!(screen(&scene), Screen::Health, "HEALTH anew");
    assert!(scene.hunches.kept.is_none(), "dropped");
    assert!(scene.toggle_health(now));
    assert!(!scene.side_pane_is_open(SidePane::Health));
    // The settings.
    let (mut scene, _settings) = fresh("gone-settings");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(scene.toggle_settings());
    assert!(scene.hunches.kept.is_none(), "dropped");
    assert!(scene.toggle_settings(), "closed");
    assert!(scene.props.is_none() && !scene.side_pane_is_open(SidePane::Health), "the settings: HEALTH stays closed");
    // The Files pane.
    let (mut scene, _files) = fresh("gone-files");
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(scene.open_files(now));
    assert!(scene.hunches.kept.is_none(), "dropped");
    assert!(scene.toggle_files(now), "closed");
    assert!(scene.props.is_none() && !scene.side_pane_is_open(SidePane::Health), "the Files pane: HEALTH stays closed");
    // Plain Ctrl+I on the map.
    let (mut scene, _plain) = fresh("plain");
    scene.go("hunch-b", now, true);
    assert!(scene.toggle_properties());
    assert_eq!(props_on(&scene), Some(("hunch-b".into(), PropsField::Kind)), "opens as before, on Kind");
    assert!(scene.toggle_properties());
    assert!(scene.props.is_none() && !scene.side_pane_is_open(SidePane::Health), "never opens HEALTH");
}

/// Page mode with a side panel (a rule of this build's own): Properties
/// lives beside the text there and Esc doesn't close it, so Ctrl+I closes
/// HEALTH, keeps nothing, and Properties takes the keys on Settles.
#[test]
fn in_page_mode_properties_takes_the_keys() {
    // Esc, then Ctrl+I, each hand Properties' keys back to the page: both
    // bring HUNCHES back on Hunch B with the folds it had.
    for how in ["Esc", "Ctrl+I", "a click on the text"] {
        let (mut scene, _dir) = scene(&format!("props-page-{}", how.to_lowercase().replace(['+', ' '], "-")));
        scene.go("hunch-b", Instant::now(), true);
        assert!(scene.open_page_mode());
        let row = on_hunch_b(&mut scene);
        let folds = list(&scene).folded;
        ctrl_i(&mut scene);
        assert!(!scene.side_pane_is_open(SidePane::Health), "{how}: HEALTH gives way");
        assert!(scene.hunches.kept.as_ref().is_some_and(|k| k.page == "hunch-b"), "{how}: HEALTH kept aside");
        assert_eq!(props_on(&scene), Some(("hunch-b".into(), PropsField::Settles)));
        assert!(scene.props_active() && scene.props_wants_ime(), "{how}: Properties has the keys and takes dictation");
        assert!(scene.props_ime(SAID));
        props_press(&mut scene, NamedKey::Enter);
        assert_eq!(scene.graph.get("hunch-b").map(|t| t.settles.as_str()), Some(SAID));
        match how {
            "Esc" => props_press(&mut scene, NamedKey::Escape),
            "Ctrl+I" => assert!(scene.toggle_properties()),
            _ => {
                let (_, text) = scene.page_columns().expect("page mode's columns");
                let (x, y) = text.mid();
                scene.click(x, y, Instant::now());
            }
        }
        assert!(scene.side_pane_is_open(SidePane::Health), "{how}: HEALTH is back");
        assert_eq!(screen(&scene), Screen::Hunches, "{how}: on HUNCHES");
        assert_eq!(scene.health_row(), Some(row), "{how}: on Hunch B's row");
        assert_eq!(scene.focus, "hunch-b", "{how}: the map on it");
        assert_eq!(list(&scene).folded, folds, "{how}: the folds it had");
        assert!(scene.hunches.kept.is_none(), "{how}: nothing kept");
    }
}

/// A drag across the page's word "Text" (from its first letter on): true
/// when the press was the text's; then whether a selection was left.
fn drag_the_word(scene: &mut Scene) -> (bool, bool) {
    let (x, y) = scene.word_point("Text", 0).expect("the page's word on screen");
    let pressed = scene.text_mouse_down(x, y, Instant::now());
    scene.text_mouse_drag(x + 200.0, y);
    scene.text_mouse_up();
    (pressed, scene.copy_text_selection())
}

/// Step 7.7b-3b (its third review round): in page mode the
/// text keeps its own column while HEALTH shows in the side panel, so a
/// drag on it selects and Ctrl+C copies, HEALTH open or not.
#[test]
fn in_page_mode_the_text_selects_while_health_shows() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("page-select-health");
    scene.go("hunch-b", Instant::now(), true);
    assert!(scene.open_page_mode());
    let row = on_hunch_b(&mut scene);
    drawn(&mut scene, &gpu);
    assert_eq!(drag_the_word(&mut scene), (true, true), "HUNCHES open: the press is the text's and it selects");
    assert!(scene.side_pane_is_open(SidePane::Health), "HEALTH stays");
    assert_eq!(scene.health_row(), Some(row), "on its row");
}

/// Review fix (round 3): in page mode, the first drag on the text after
/// Ctrl+I from HUNCHES both brings HUNCHES back on the row and selects
/// what it crossed (the press's anchor survives the return).
#[test]
fn in_page_mode_the_first_drag_selects_and_brings_hunches_back() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("props-page-drag");
    scene.go("hunch-b", Instant::now(), true);
    assert!(scene.open_page_mode());
    let row = on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    drawn(&mut scene, &gpu);
    assert_eq!(drag_the_word(&mut scene), (true, true), "the press is the text's and it selects");
    assert!(scene.side_pane_is_open(SidePane::Health), "HUNCHES is back");
    assert_eq!(scene.health_row(), Some(row));
}

/// Review fix: in page mode, a click on the links column takes the keys
/// to the list and its link: HUNCHES kept aside is dropped, never brought
/// back later by an Esc that leaves page mode.
#[test]
fn in_page_mode_a_click_on_the_links_drops_hunches() {
    let (mut scene, _dir) = scene("props-page-links");
    scene.go("hunch-b", Instant::now(), true);
    assert!(scene.open_page_mode());
    on_hunch_b(&mut scene);
    ctrl_i(&mut scene);
    assert!(scene.hunches.kept.is_some());
    let (links, _) = scene.page_columns().expect("page mode's columns");
    let (x, y) = links.mid();
    scene.click(x, y, Instant::now());
    assert!(scene.hunches.kept.is_none(), "dropped");
    assert!(!scene.side_pane_is_open(SidePane::Health), "HEALTH stays closed");
}

/// Review fix: in page mode, Properties' × on a page that stopped being a
/// hunch: HUNCHES comes back and Properties stays shut, under it and
/// after it closes.
#[test]
fn in_page_mode_the_x_keeps_properties_shut() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("props-page-x");
    scene.go("hunch-a", Instant::now(), true);
    assert!(scene.open_page_mode());
    on_hunches(&mut scene);
    let a = list(&scene).data.pages.iter().position(|p| p.id == "hunch-a").expect("Hunch A listed");
    walk_to(&mut scene, Row::Hunch(a));
    ctrl_i(&mut scene);
    crate::write::set_what(&scene.graph, "hunch-a", crate::graph::What::Claim).expect("kind changed");
    scene.reload();
    drawn(&mut scene, &gpu);
    let close = scene.props.as_ref().and_then(|p| p.hits.iter().find(|(_, h)| *h == PropsHit::Close).map(|(r, _)| *r)).expect("Properties' ×");
    let (x, y) = close.mid();
    assert!(scene.props_click(x, y));
    assert!(scene.side_pane_is_open(SidePane::Health), "HUNCHES is back");
    assert!(scene.props.is_none(), "× shut it: {:?}", props_on(&scene));
    key(&mut scene, named(NamedKey::Escape));
    assert!(scene.props.is_none(), "still shut after HEALTH closes: {:?}", props_on(&scene));
}

/// Review fix: the page stopped being a hunch while Properties was open
/// (its kind changed): HEALTH comes back with the chosen row and the map
/// on the same page, never a row on one page and the map on another.
#[test]
fn a_page_no_longer_a_hunch_comes_back_with_the_map_on_the_row() {
    // Hunch A, with Hunch B after it: its row's place is Hunch B's after.
    let (mut scene, _dir) = scene("props-kind");
    on_hunches(&mut scene);
    let a = list(&scene).data.pages.iter().position(|p| p.id == "hunch-a").expect("Hunch A listed");
    walk_to(&mut scene, Row::Hunch(a));
    assert_eq!(scene.focus, "hunch-a");
    ctrl_i(&mut scene);
    crate::write::set_what(&scene.graph, "hunch-a", crate::graph::What::Claim).expect("kind changed");
    scene.reload();
    props_press(&mut scene, NamedKey::Escape);
    assert!(scene.side_pane_is_open(SidePane::Health), "HEALTH is back");
    let l = list(&scene);
    assert!(!l.data.pages.iter().any(|p| p.id == "hunch-a"), "not a hunch now");
    match scene.health_row() {
        Some(Row::Hunch(i)) => assert_eq!(scene.focus, l.data.pages[i].id, "the map on the chosen row's page"),
        Some(Row::Refusal(i)) => assert_eq!(Some(scene.focus.clone()), l.data.refusals[i].page, "the map on the chosen row's page"),
        other => assert_eq!(scene.focus, "hunch-a", "a title row: the map stays ({other:?})"),
    }
}

/// Case 5: Ctrl+I on a refused idea, a section's title and the empty
/// list says why, opens nothing, and HEALTH stays on the same row.
#[test]
fn ctrl_i_elsewhere_says_why() {
    let (mut scene, _dir) = scene("props-elsewhere");
    on_hunches(&mut scene);
    let one = Row::Refusal(refusal(&scene, "Idea one"));
    walk_to(&mut scene, one);
    ctrl_i(&mut scene);
    assert_eq!(said(&scene), "Ctrl+I edits a hunch page's settles: line · H makes this one a hunch page first");
    assert!(scene.props.is_none(), "nothing opens");
    assert_eq!((screen(&scene), scene.health_row()), (Screen::Hunches, Some(one)), "HEALTH stays");
    let head = Row::HunchHead(Part::CouldBe);
    walk_to(&mut scene, head);
    ctrl_i(&mut scene);
    assert_eq!(said(&scene), "Ctrl+I edits a hunch page: ↓ to one first");
    assert!(scene.props.is_none());
    assert_eq!((screen(&scene), scene.health_row()), (Screen::Hunches, Some(head)));
    // The empty list: its titles only.
    let dir = TestDir::new("hunches-props-empty");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::create_dir_all(dir.join("runs")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\n---\nText.\n").unwrap();
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    on_hunches(&mut scene);
    ctrl_i(&mut scene);
    assert_eq!(said(&scene), "Ctrl+I edits a hunch page: ↓ to one first");
    assert!(scene.props.is_none());
    assert_eq!((screen(&scene), scene.health_row()), (Screen::Hunches, Some(Row::HunchHead(Part::OnMap))));
}

/// Case 10: on HUNCHES the keys bar shows exactly the hint line's keys,
/// `Ctrl+I settles` among them (after `1 2 3 sort`), and the foot names it.
#[test]
fn the_keys_bar_and_the_foot_name_ctrl_i() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("props-bar");
    on_hunches(&mut scene);
    drawn(&mut scene, &gpu);
    let (tag, hints) = scene.side_pane_hints().expect("HUNCHES' hints");
    assert_eq!(tag, "HUNCHES");
    let (sort, settles) = (hints.find("1 2 3 sort").expect("1 2 3 sort"), hints.find("Ctrl+I settles").expect("Ctrl+I settles"));
    assert!(sort < settles && hints[sort..settles].matches(" · ").count() == 1, "right after 1 2 3 sort: {hints}");
    let mut want: Vec<String> = crate::scene::bar::mode_group(tag, &hints).buttons().flat_map(|b| b.keys.clone()).collect();
    let mut have = scene.cap_labels(Bar::Bottom);
    want.sort();
    have.sort();
    assert_eq!(have, want, "the bar shows its hint line's keys");
    assert!(have.iter().any(|k| k == "Ctrl+I"), "{have:?}");
    let words = put(&scene).join(" ");
    assert!(words.contains("Ctrl+I settles"), "the foot names it: {words}");
}
