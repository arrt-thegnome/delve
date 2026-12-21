use super::super::layer_guard::{self, Layer};
use super::super::*;
use super::{PaneShows, SidePane, CLICKS, HINTS, KEYS, WHEEL};
use crate::agents::State;
use crate::scene::debrief_pane::tests::{by_hand, card, wide};
use std::time::Instant;
use winit::keyboard::{Key, NamedKey};

/// The side panes' fields, where each may be read directly, and why
/// (`layer_guard::scan` runs every check on the rest).
const PANES: Layer = Layer {
    seam: "a `side_pane_` method (src/scene/side_pane.rs)",
    fields: &["studio", "settings_pane", "health", "files_pane", "docs", "debrief", "chat", "guide", "player", "pdf_pane"],
    // The seam itself, and the shots (they set panes up by hand:
    // `--chat`, `--debrief`, `--player`...).
    skipped: &[("src/scene/side_pane.rs", "the seam itself"), ("src/shot.rs", "shot helpers set panes up for a picture")],
    // Whole files that may read the fields, and why. Their `*_open()`
    // calls are still checked (`opens`): the guide's file asking the
    // debrief goes through the seam.
    own_files: &[
        ("src/scene/side_pane/types.rs", "the seam's pure types and pane_shows_for table"),
        // Each pane's own module asks its own state.
        ("src/scene/studio/mod.rs", "Side Pane Studio's own"),
        ("src/scene/studio/input.rs", "Side Pane Studio's keyboard & IME input"),
        ("src/scene/studio/apply.rs", "Side Pane Studio's live preview & save"),
        ("src/scene/studio/draw.rs", "Side Pane Studio's drawing"),
        ("src/scene/studio/tabs.rs", "Side Pane Studio's tab row emitters"),
        ("src/scene/studio/controls.rs", "Studio Controls tab state & mutations"),
        ("src/scene/studio/controls_draw.rs", "Studio Controls tab drawing"),
        ("src/scene/studio/sheet.rs", "Studio Direction C Command Sheet"),
        ("src/scene/studio/export.rs", "Studio Starter Station Pack export"),
        ("src/scene/settings_pane.rs", "the settings pane's own"),
        ("src/scene/health_pane.rs", "HEALTH's own"),
        ("src/scene/health_draw.rs", "HEALTH's drawing"),
        ("src/scene/health_pane/hunches.rs", "HEALTH's HUNCHES list (7.7b-2)"),
        ("src/scene/health_draw/hunches.rs", "HEALTH's HUNCHES list drawn"),
        ("src/scene/health_pane/hunches_act.rs", "HEALTH's HUNCHES keys (7.7b-3a)"),
        ("src/scene/health_pane/hunches_props.rs", "HEALTH's HUNCHES Ctrl+I: the pane kept aside and back (7.7b-3b)"),
        ("src/scene/files_pane.rs", "the Files pane's own"),
        ("src/scene/files_pane/draw.rs", "the Files pane's drawing"),
        ("src/scene/files_pane/act.rs", "the Files pane's actions (10.2b-3)"),
        ("src/scene/files_pane/attach.rs", "the Files pane's attach box"),
        ("src/scene/files_pane/preview.rs", "the Files pane's preview (10.2b-3)"),
        ("src/scene/files_pane/shots.rs", "the Files pane's shot fixture"),
        ("src/scene/rules_pane.rs", "the Truth rules pane's own"),
        ("src/scene/rules_pane/draw.rs", "the Truth rules pane's drawing"),
        ("src/scene/doc_panes.rs", "the field Truth rules and the web reader share"),
        ("src/scene/web_pane.rs", "the web reader's own (10.10b-1b)"),
        ("src/scene/web_pane/draw.rs", "the web reader's drawing"),
        ("src/scene/web_pane/links.rs", "the web reader's links, Tab and Enter (10.10b-1c)"),
        ("src/scene/web_pane/select.rs", "the web reader's selection and copy (10.10b-1c)"),
        ("src/scene/web_pane/shots.rs", "the web reader's shot fixtures"),
        ("src/scene/web_pane/keys.rs", "the web reader's keys and scroll (10.10b-1d)"),
        ("src/scene/web_pane/again.rs", "the web reader's R try again and browser row (10.10b-1d)"),
        ("src/scene/web_pane/notes.rs", "the web reader's notes and key chips (10.10b-1d)"),
        ("src/scene/web_pane/keep.rs", "the web reader's C keeps a copy (10.10b-2d-1)"),
        ("src/scene/debrief_pane.rs", "the debrief's own"),
        ("src/scene/debrief_pane/opening.rs", "the debrief's opening, closing and R"),
        ("src/scene/debrief_pane/moving.rs", "the debrief's stepping and its card's place"),
        ("src/scene/debrief_pane/acting.rs", "the debrief's keep, doubt, question and keys"),
        ("src/scene/debrief_pane/can.rs", "the debrief's decisions, and why not"),
        ("src/scene/debrief_pane/choices.rs", "the debrief's decision bar"),
        ("src/scene/debrief_pane/scope.rs", "what the debrief's decisions do, in words"),
        ("src/scene/debrief_pane/target.rs","the page the debrief's decisions act on"),
        ("src/scene/debrief_pane/screen.rs", "the debrief's screen: its layout, header and reader"),
        ("src/scene/debrief_pane/nav.rs", "the debrief's run map and review order"),
        ("src/scene/debrief_pane/steer.rs", "the debrief screen's keys and list"),
        ("src/scene/debrief_pane/finish.rs", "the review's end: its counts and its three ways on"),
        ("src/scene/debrief_pane/focus.rs", "what has the debrief's ring, by keyboard"),
        ("src/scene/debrief_pane/body.rs", "the debrief's words drawn"),
        ("src/scene/debrief_pane/article.rs", "the debrief's column: title, status, grade and parts"),
        ("src/scene/debrief_pane/shots.rs", "the debrief's shot fixtures"),
        ("src/scene/connects.rs", "the debrief's links drawn on the map"),
        ("src/scene/chat/talking.rs", "the chat's own: talking"),
        ("src/scene/chat/picking.rs", "the chat's own: swapping its model"),
        ("src/scene/chat/draw.rs", "the chat's own: drawing the pane"),
        ("src/scene/chat/shots.rs", "the chat's own: shot fixtures"),
        ("src/scene/chat/keys.rs", "the chat's typing keys"),
        ("src/scene/chat/card.rs", "the chat's own: its run cards"),
        ("src/scene/chat/card_draw.rs", "the chat's own: drawing a run card"),
        ("src/scene/chat/check.rs", "the chat's own: the question check"),
        ("src/scene/pane_select.rs", "debrief and chat text selection helpers routed through side_pane"),
        ("src/scene/guide.rs", "the guide's own"),
        ("src/scene/guide/walk.rs", "the guide's own: the first walk"),
        ("src/scene/player_pane.rs", "the player's own"),
        ("src/scene/pdf_pane.rs", "the PDF reader's own (10.2c-2)"),
        ("src/scene/pdf_pane/column.rs", "the PDF reader's column and its pages"),
        ("src/scene/pdf_pane/draw.rs", "the PDF reader's drawing"),
        ("src/scene/pdf_pane/keys.rs", "the PDF reader's keys"),
        ("src/scene/pdf_pane/receive.rs", "the PDF reader's answers from its thread"),
        ("src/scene/pdf_pane/shots.rs", "the PDF reader's shot fixture"),
        ("src/scene/pdf_pane/goto.rs", "the PDF reader's G box (10.2c-3)"),
        ("src/scene/pdf_pane/zoom.rs", "the PDF reader's zoom (10.2c-3)"),
        ("src/scene/pdf_pane/places.rs", "the PDF reader's saved places (10.2c-3)"),
        ("src/scene/pdf_pane/select.rs", "the PDF reader's text selection (10.2e-1)"),
        ("src/scene/pdf_pane/glyphs.rs", "the PDF reader's page characters (10.2e-1)"),
        ("src/scene/pdf_pane/marks.rs", "the PDF reader's highlights and H (10.2e-2b-1)"),
        ("src/scene/pdf_pane/marks_draw.rs", "the PDF reader's highlights drawn and not found (10.2e-2b-2)"),
        ("src/scene/pdf_pane/mark_pick.rs", "the PDF reader's highlight selection, Del and margin notes (10.2e-3)"),
        ("src/scene/pdf_pane/mark_extract.rs", "the PDF reader's E Extract to Claim composer (10.2e-4a)"),
        ("src/scene/pdf_pane/cite_jump.rs", "the PDF reader's bidirectional citation jump back (10.2e-4b)"),
        ("src/scene/pdf_pane/find.rs", "the PDF reader's Ctrl+F in-PDF find state and keys (10.2c-4)"),
        ("src/scene/pdf_pane/find_draw.rs", "the PDF reader's Ctrl+F find bar and match drawing (10.2c-4)"),
        // `navigator::Chat::debrief` is the chat's loaded debrief, a
        // field of the navigator's own `Chat`, not the pane.
        ("src/navigator.rs", "its own `Chat::debrief`, not the pane"),
        // The chat's spending, summed with the cost figures: the
        // chat's state, read for the cost, not a hook.
        ("src/scene/cost.rs", "the chat's spending for the cost figures"),
    ],
    // The reader acknowledges the debrief's own page once its text shows.
    own_fields: &[("src/scene/debrief_pane/reread.rs", "debrief")],
    // (predicate, the modules that may call it: its pane's own.)
    opens: &[
        ("studio_open", &["src/scene/studio/mod.rs", "src/scene/studio/draw.rs"]),
        ("settings_open", &["src/scene/settings_pane.rs"]),
        ("health_open", &["src/scene/health_pane.rs", "src/scene/health_draw.rs"]),
        ("files_open", &["src/scene/files_pane.rs", "src/scene/files_pane/draw.rs"]),
        ("rules_open", &["src/scene/rules_pane.rs", "src/scene/rules_pane/draw.rs"]),
        ("web_open", &["src/scene/web_pane.rs", "src/scene/web_pane/draw.rs", "src/scene/web_pane/shots.rs"]),
        ("player_open", &["src/scene/player_pane.rs"]),
        ("chat_open", &["src/scene/chat/talking.rs"]),
        ("guide_open", &["src/scene/guide.rs"]),
        ("debrief_open", &["src/scene/debrief_pane/opening.rs", "src/scene/connects.rs"]),
        ("pdf_open", &["src/scene/pdf_pane.rs", "src/scene/pdf_pane/column.rs", "src/scene/pdf_pane/draw.rs", "src/scene/pdf_pane/shots.rs"]),
    ],
};

/// Test 1: outside `side_pane.rs` and each pane's own module, nothing
/// asks whether a side pane is open, or reads one to decide what a
/// key, click, wheel or frame does: every spot goes through a
/// `side_pane_` method, so a new side pane is a compile error at each.
/// The checks are `layer_guard::scan`'s, all of them.
#[test]
fn every_side_pane_check_goes_through_side_pane() {
    layer_guard::assert_guarded(&PANES);
}

/// Test 1b (3c's review): a pane's `*_open()` question is the same
/// check as reading its field, and the whole-file exceptions above hide
/// the field reads (the guide's file asking the debrief, say), not the
/// calls. Outside `side_pane.rs`, `shot.rs` and the pane's own module,
/// `.chat_open()` and the rest are asked as
/// `side_pane_is_open(SidePane::Chat)`: a new pane's variant then has to
/// decide, where a stray `.x_open()` call never would. Every pane has
/// its predicate in the table.
#[test]
fn a_pane_is_asked_if_it_is_open_only_through_the_seam() {
    assert_eq!(PANES.opens.len(), layer_guard::enum_variants(&code(), "SidePane").len(), "one `*_open` predicate per side pane");
    let wrong: Vec<String> = layer_guard::scan(&layer_guard::sources(), &PANES).into_iter().filter(|w| w.contains("(): ")).collect();
    assert!(wrong.is_empty(), "ask `side_pane_is_open(SidePane::…)` instead:\n{}", wrong.join("\n"));
}

/// The code of `side_pane.rs`, its test module cut off.
fn code() -> String {
    layer_guard::file_code("src/scene/side_pane.rs")
}

/// Test 2: `side_pane.rs` has the `SidePane` and `PaneShows` enums, no
/// wildcard arm, every `side_pane_` method names every side pane, and
/// every `match` on what the pane shows names every case: a new side
/// pane (or a new thing it shows) fails to compile at every spot.
#[test]
fn every_match_names_every_side_pane() {
    let code = code();
    let panes = layer_guard::enum_variants(&code, "SidePane");
    let shows = layer_guard::enum_variants(&code, "PaneShows");
    assert!(panes.len() >= 6, "SidePane's variants: {panes:?}");
    assert!(shows.len() >= 9, "PaneShows's variants: {shows:?}");
    layer_guard::assert_no_wildcard_arms(&code, "side_pane.rs");
    let hooks = layer_guard::assert_hooks_name_every_variant(&code, "side_pane_", "SidePane", &panes);
    assert!(hooks >= 12, "side_pane.rs has a `side_pane_` method per spot: {hooks}");
    // Every method that matches on what the pane shows names each case.
    for f in code.split("fn ").skip(1) {
        let name = f.split('(').next().unwrap();
        let body = f.split("\n    }\n").next().unwrap();
        if body.contains(concat!("match self.", "pane_shows()")) || body.contains(concat!("match ", "shows")) {
            for v in &shows {
                assert!(body.contains(&format!("PaneShows::{v}")), "{name} doesn't name PaneShows::{v}");
            }
        }
    }
}

/// Where a pane sits in the lists below: an exhaustive `match`, so a new
/// `SidePane` variant won't compile until it has a place here, and the
/// next test then makes every list take it.
fn slot(p: SidePane) -> usize {
    match p {
        SidePane::Studio => 0,
        SidePane::Settings => 1,
        SidePane::Health => 2,
        SidePane::Player => 3,
        SidePane::Chat => 4,
        SidePane::Guide => 5,
        SidePane::Debrief => 6,
        SidePane::Files => 7,
        SidePane::Pdf => 8,
        SidePane::Rules => 9,
        SidePane::Web => 10,
    }
}

/// Test 2b (3c's review): the hooks walk fixed lists of panes (`KEYS`,
/// `HINTS`, `CLICKS`, `WHEEL`, each in the order that spot asks), and a
/// pane left off one still compiles, its arms never run. Each list names
/// every pane exactly once.
#[test]
fn each_list_of_panes_names_every_pane_once() {
    let n = layer_guard::enum_variants(&code(), "SidePane").len();
    for (name, list) in [("KEYS", KEYS), ("HINTS", HINTS), ("CLICKS", CLICKS), ("WHEEL", WHEEL)] {
        let slots: Vec<usize> = list.iter().map(|p| slot(*p)).collect();
        layer_guard::assert_each_once(&slots, n, name);
    }
}

// ---- test 3: what opens together stays together ----

use delve_render::shared_gpu::test_gpu as gpu;

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

/// R from a debrief keeps both open, at its answer and at a page stop:
/// the chat has its own column beside the reader.
#[test]
fn r_from_a_debrief_keeps_both_open() {
    let now = Instant::now();
    let (mut scene, _dir) = wide("side-r-answer");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
    assert!(scene.debrief_key(&ch("r"), false, false, false, now), "R is the debrief's");
    assert!(scene.chat_open() && scene.debrief_open(), "both open");
    assert_eq!(scene.pane_shows(), PaneShows::Split, "the answer splits the pane with the chat");
    let (mut scene, _dir) = wide("side-r-page");
    scene.debrief_at(1, now);
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
    assert!(scene.debrief_key(&ch("r"), false, false, false, now));
    assert!(scene.chat_open() && scene.debrief_open() && scene.chat_has_keys(), "both open, the chat with the keys");
    assert_eq!(scene.pane_shows(), PaneShows::Split, "the page stop still shows, the chat beside it");
    let (stop, chat) = (scene.debrief_pane_rect().unwrap(), scene.chat_pane_rect().unwrap());
    assert!(!stop.overlaps(&chat), "{stop:?} {chat:?}");
}

/// F1 during a debrief opens the guide over it; the debrief stays open
/// underneath, and Esc closes only the guide.
#[test]
fn f1_during_a_debrief_keeps_it_underneath() {
    let now = Instant::now();
    let (mut scene, _dir) = wide("side-f1");
    assert!(scene.guide_global_key(&Key::Named(NamedKey::F1), false, false, false, now));
    assert!(scene.guide_open() && scene.debrief_open(), "the guide opens, the debrief stays");
    assert!(scene.guide_key(&Key::Named(NamedKey::Escape), false, false, false, now), "Esc is the guide's first");
    assert!(!scene.guide_open() && scene.debrief_open(), "Esc closes only the guide");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "the debrief has the pane again");
    // And at a page stop, where the guide has the left side.
    scene.debrief_at(1, now);
    assert!(scene.guide_global_key(&Key::Named(NamedKey::F1), false, false, false, now));
    assert!(scene.guide_open() && scene.debrief_open());
    assert!(scene.guide_key(&Key::Named(NamedKey::Escape), false, false, false, now));
    assert!(!scene.guide_open() && scene.debrief_open() && scene.debrief.as_ref().unwrap().at == 1, "still at its stop");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "which is what shows");
}

/// `notes_have_keys` and `board_has_keys` are false while any pane
/// but the notes has the keys: the settings, HEALTH, the chat, a
/// debrief, or writing.
#[test]
fn no_notes_or_board_keys_under_a_side_pane() {
    let now = Instant::now();
    let (mut scene, _dir) = super::super::caps::test_scene("side-keys", 2560.0, 1400.0);
    scene.board.agents.cards = vec![card("1", State::Done, Some("Answer."))];
    type Opens = fn(&mut Scene);
    let open: [(&str, Opens); 6] = [
        ("Studio", |s| assert!(s.toggle_studio())),
        ("the settings", |s| assert!(s.toggle_settings())),
        ("HEALTH", |s| assert!(s.toggle_health(Instant::now()))),
        ("the chat", |s| s.toggle_chat()),
        ("a debrief", |s| assert!(s.open_debrief_with(card("1", State::Done, Some("Answer.")), by_hand(), Instant::now()))),
        ("writing", |s| s.start_edit()),
    ];
    let close = |s: &mut Scene| {
        s.close_studio();
        s.close_settings();
        if s.health_open() {
            s.toggle_health(Instant::now());
        }
        if s.chat_open() {
            s.toggle_chat();
        }
        s.close_debrief();
        s.end_edit();
        s.keys_to_map();
    };
    scene.go("claim", now, true);
    for (what, opens) in open {
        assert!(scene.keys_to_notes(), "{what}: the notes take the keys");
        assert!(scene.notes_have_keys());
        opens(&mut scene);
        assert!(!scene.notes_have_keys(), "{what}: the notes have no keys under it");
        close(&mut scene);
        // What's running's title (Tab from the notes).
        assert!(scene.keys_to_notes());
        assert!(scene.reading_key(&Key::Named(NamedKey::Tab), false, false, now));
        assert!(scene.board_has_keys(), "{what}: the board's title has the keys");
        opens(&mut scene);
        assert!(!scene.board_has_keys(), "{what}: the board's title has no keys under it");
        close(&mut scene);
    }
}

/// The page window draws what has the notes' place, as the main window
/// would (the chat here); while the player has the side panel in the
/// main window, it says so instead, and the main window draws the
/// player.
#[cfg(feature = "explainer")]
#[test]
fn the_page_window_draws_the_side_pane_or_says_the_player_has_it() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = super::super::player_pane::tests::scene("side-page", 2560.0, 1400.0);
    scene.open_page_window(720.0, 1280.0, 1.0);
    scene.toggle_chat();
    scene.frame(&gpu, now);
    assert!(!scene.drew("NAVIGATOR"), "the chat isn't in the main window");
    scene.page_frame(&gpu, now);
    assert!(scene.drew("NAVIGATOR"), "the chat in the page window");
    scene.toggle_chat();
    assert!(scene.open_player(now));
    scene.page_frame(&gpu, now);
    assert!(scene.drew("The explainer player has the side panel"), "the page window says the player has it");
    scene.close_page_window();
}

/// Retro 2026-12-08 (Steps 9.3b–9.4): `Scene::scrim_covers` is the single seam
/// covering both expanded Command Studio Sheet and floating Properties modal.
#[test]
fn scrim_covers_unifies_floating_studio_sheet_and_floating_properties() {
    let dir = delve::testdir::TestDir::new("scrim-covers-seam");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\n- [[t]]\n").unwrap();
    std::fs::write(dir.join("pages/t.md"), "---\ntitle: Thought\nparents:\n  - library\n---\nBody.\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    let now = Instant::now();
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("t", now, false);

    let above = (100.0, 20.0);
    let below = (100.0, scene.layout.panel.y + 10.0);
    assert!(!scene.scrim_covers(above.0, above.1), "idle: no scrim");

    // 1. Expanded Command Studio Sheet activates scrim_covers above panel.y only.
    assert!(scene.open_studio());
    assert!(!scene.scrim_covers(above.0, above.1), "docked Studio has no scrim");
    scene.studio_toggle_expanded();
    assert!(scene.scrim_covers(above.0, above.1), "expanded Studio sheet activates scrim_covers");
    assert!(!scene.scrim_covers(below.0, below.1), "scrim_covers stays false below panel.y");
    scene.right_click(scene.layout.die.mid().0 * scene.scale, scene.layout.die.mid().1 * scene.scale, now + std::time::Duration::from_secs(5));
    assert!(!scene.menu_open(), "expanded Studio scrim blocks right-click context menu");
    scene.close_studio();

    // 2. Floating Properties (1440x900 @ 160% UI scale where notes.h < 140) activates scrim_covers above panel.y only.
    scene.settings.ui_size = 160;
    scene.resize(1440.0, 900.0, 1.0);
    scene.apply_sizes();
    assert!(scene.open_properties());
    assert!(scene.props_is_floating(), "1440x900 @ 160% puts layout.notes.h < 140 so Properties floats (notes.h={})", scene.layout.notes.h);
    let below_small = (100.0, scene.layout.panel.y + 10.0);
    assert!(scene.scrim_covers(above.0, above.1), "floating Properties activates scrim_covers");
    assert!(!scene.scrim_covers(below_small.0, below_small.1), "scrim_covers stays false below panel.y");
    scene.close_properties();
    assert!(!scene.scrim_covers(above.0, above.1), "closed: no scrim");
}
