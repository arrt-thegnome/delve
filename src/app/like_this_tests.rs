//! Step 10.1c, LIKE THIS: its keys through the path a real key press
//! takes (`App::key_in`), on the test library of
//! `scene::like_this::testlib` with a fake-built meaning index.

use super::*;
use crate::scene::like_this::testlib::{indexed_scene, ROWS};

fn like_app(name: &str, w: f32, h: f32) -> (App, delve::testdir::TestDir) {
    let (scene, dir) = indexed_scene(name, w, h);
    app_of(scene, dir)
}

fn key(app: &mut App, k: Key) {
    app.key_in(&k, None);
}

fn letter(app: &mut App, c: &str) {
    app.modifiers = ModifiersState::empty();
    app.key_in(&Key::Character(c.into()), Some(c));
}

fn ctrl_n(app: &mut App) {
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("n".into()), None);
    app.modifiers = ModifiersState::empty();
}

fn down(app: &mut App) {
    key(app, Key::Named(NamedKey::ArrowDown));
}

fn up(app: &mut App) {
    key(app, Key::Named(NamedKey::ArrowUp));
}

/// Case 1: N on the map opens the list (the keys move into it); N again,
/// or Esc, gives them back. N while a box, the chat, writing or a view
/// in the map's place has the keys does nothing new.
#[test]
fn n_opens_the_list_and_n_or_esc_gives_the_keys_back() {
    let (mut app, _dir) = like_app("keys", 2560.0, 1400.0);
    assert!(!app.scene.like_has_keys());
    letter(&mut app, "n");
    assert!(app.scene.like_has_keys(), "N gives the list the keys");
    assert_eq!(app.scene.like_chosen().as_deref(), Some(ROWS[0]), "the first row is chosen");
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys(), "N again gives them back");
    letter(&mut app, "n");
    key(&mut app, Key::Named(NamedKey::Escape));
    assert!(!app.scene.like_has_keys(), "Esc gives them back");
    assert_eq!(app.scene.focus, "claim");

    // A box (Find): N is typed into it.
    app.scene.find = Some(crate::scene::Find::new(Mode::Go));
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys());
    assert_eq!(app.scene.find.as_ref().map(|f| f.query().to_string()).as_deref(), Some("n"));
    app.scene.find = None;
    // Writing (Ctrl+E): N is typed into the page.
    app.scene.start_edit();
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys(), "writing keeps N");
    assert!(app.scene.end_edit());
    // A view in the map's place (T, L, B): N does nothing there.
    for (open, name) in [("t", "the timeline"), ("l", "lineage"), ("b", "sides")] {
        letter(&mut app, open);
        if !app.scene.cover_open() {
            // Lineage needs influence links and sides a question with
            // sides; this page has neither, so L and B leave the map.
            assert_ne!(name, "the timeline", "the timeline opens on any page");
            continue;
        }
        letter(&mut app, "n");
        assert!(!app.scene.like_has_keys(), "{name} keeps N");
        key(&mut app, Key::Named(NamedKey::Escape));
        key(&mut app, Key::Named(NamedKey::Escape));
    }
}

/// Case 1, lineage and the sides: on libraries where L and B do open
/// (an influence link; a question with sides), N does nothing over them.
#[test]
fn n_over_lineage_and_the_sides_does_nothing() {
    // Lineage, on its fixture's page with influence links.
    let dir = delve::testdir::TestDir::unmade("like-lineage");
    delve::lineage::write_fixture(&dir).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.motion = false;
    scene.dry = Some(Default::default());
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("prop", Instant::now(), true);
    let (mut app, _dir) = app_of(scene, dir);
    letter(&mut app, "l");
    assert!(app.scene.lineage_open(), "L opens lineage here");
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys() && app.scene.lineage_open(), "lineage keeps N");

    // The sides, on the sides fixture's question.
    let dir = delve::testdir::TestDir::new("like-sides");
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sides-library");
    for sub in ["", "pages"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
        for entry in std::fs::read_dir(from.join(sub)).unwrap().flatten().filter(|e| e.path().is_file()) {
            std::fs::copy(entry.path(), dir.join(sub).join(entry.file_name())).unwrap();
        }
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.motion = false;
    scene.dry = Some(Default::default());
    scene.resize(2560.0, 1400.0, 1.0);
    scene.go("is-ai-as-god-talk-a-religion", Instant::now(), true);
    let (mut app, _dir) = app_of(scene, dir);
    letter(&mut app, "b");
    assert!(app.scene.sides_open(), "B opens the sides here: {:?}", app.scene.said_text());
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys() && app.scene.sides_open(), "the sides keep N");
}

/// Review: N then Ctrl+E: writing closes the list, so it has its place.
#[test]
fn writing_with_the_list_open_gets_the_texts_place() {
    let (mut app, _dir) = like_app("write", 2560.0, 1400.0);
    letter(&mut app, "n");
    assert!(app.scene.like_has_keys());
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("e".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit.is_some(), "writing opened");
    app.scene.relayout();
    assert!(app.scene.layout.notes.h > 100.0, "writing has room: {:?}", app.scene.layout.notes);
    assert!(app.scene.like_rect().is_none_or(|r| r.y >= app.scene.layout.notes.bottom() - 0.5), "the list isn't over the writing");
    assert!(!app.scene.like_has_keys());
}

/// Case 1, the chat: N is typed into its box.
#[test]
fn n_in_the_chat_is_typed() {
    let (mut app, _dir) = like_app("chat", 2560.0, 1400.0);
    app.scene.toggle_chat();
    letter(&mut app, "n");
    assert!(!app.scene.like_has_keys());
}

/// Case 2: ↑↓ move the choice; ↓ on the last row and ↑ on the first stay.
#[test]
fn arrows_move_the_choice_and_stop_at_the_ends() {
    let (mut app, _dir) = like_app("arrows", 2560.0, 1400.0);
    letter(&mut app, "n");
    up(&mut app);
    assert_eq!(app.scene.like_chosen().as_deref(), Some(ROWS[0]), "↑ on the first stays");
    down(&mut app);
    assert_eq!(app.scene.like_chosen().as_deref(), Some(ROWS[1]));
    for _ in 0..20 {
        down(&mut app);
    }
    assert_eq!(app.scene.like_chosen().as_deref(), Some(ROWS[9]), "↓ on the last stays");
    up(&mut app);
    assert_eq!(app.scene.like_chosen().as_deref(), Some(ROWS[8]));
    assert_eq!(app.scene.focus, "claim", "the arrows never move the map");
}

/// Case 3: Enter goes to the chosen page; Back returns.
#[test]
fn enter_goes_and_back_returns() {
    let (mut app, _dir) = like_app("enter", 2560.0, 1400.0);
    letter(&mut app, "n");
    key(&mut app, Key::Named(NamedKey::Enter));
    assert_eq!(app.scene.focus, ROWS[0], "Enter goes to Far page");
    key(&mut app, Key::Named(NamedKey::Escape));
    key(&mut app, Key::Named(NamedKey::Backspace));
    assert_eq!(app.scene.focus, "claim", "Back returns");
}

/// Case 4: Ctrl+N on a row opens the add box with its page as a LINK row;
/// nothing is written until it's confirmed there.
#[test]
fn ctrl_n_opens_the_add_box_with_the_page_filled_in() {
    let (mut app, dir) = like_app("ctrl-n", 2560.0, 1400.0);
    let before = std::fs::read(dir.join("pages/claim.md")).unwrap();
    letter(&mut app, "n");
    ctrl_n(&mut app);
    let find = app.scene.find.as_ref().expect("the add box opened");
    assert!(matches!(find.mode, Mode::Add(_)), "{:?}", find.mode);
    assert_eq!(find.query(), "Far page");
    let rows = app.scene.find_results();
    assert_eq!(rows[find.chosen].0, "far", "the page is the chosen row: {rows:?}");
    assert_eq!(std::fs::read(dir.join("pages/claim.md")).unwrap(), before, "nothing written yet");
    assert!(std::fs::read(dir.join("pages/far.md")).unwrap().windows(5).all(|w| w != b"claim"), "nothing written yet");
}

/// Case 5: a chosen row on the map selects its card; one that isn't says
/// where it is in THIS LINK.
#[test]
fn a_linked_row_selects_its_card_and_a_far_one_says_where_it_is() {
    let (mut app, _dir) = like_app("desk", 2560.0, 1400.0);
    letter(&mut app, "n");
    // Far page: no card, THIS LINK says so.
    assert_eq!(app.scene.selection, Selection::Center);
    let words = app.scene.like_desk_words().map(|(t, s, r)| format!("{t} · {s} {r}")).expect("THIS LINK's words for a far row");
    assert_eq!(words, "Far page · Like this 0.95 · not linked · far on the map (over 2 steps)");
    // Kid: its card is selected.
    down(&mut app);
    assert_eq!(app.scene.selection, Selection::Cell(Group::Children, 0));
    assert_eq!(app.scene.like_desk_words(), None, "a card's own link shows");
    // Jump, Sibling: their cards.
    down(&mut app);
    assert_eq!(app.scene.selection, Selection::Cell(Group::Jumps, 0));
    down(&mut app);
    assert!(matches!(app.scene.selection, Selection::Cell(Group::Siblings, _)), "{:?}", app.scene.selection);
    // Two steps: no card; THIS LINK says it's 2 steps.
    down(&mut app);
    assert_eq!(app.scene.selection, Selection::Center);
    let words = app.scene.like_desk_words().map(|(t, s, r)| format!("{t} · {s} {r}")).expect("words for a two-step row");
    assert_eq!(words, "Two steps · Like this 0.60 · not linked · 2 steps away on the map");
}
