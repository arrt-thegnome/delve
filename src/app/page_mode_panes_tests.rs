//! Page mode in every window and pane, one test per case: keys through
//! `App::key_in`, what's drawn from `scene.frame()` (and
//! `page_frame()` for the page window).

use super::page_mode_tests::{ctrl, drew_label, inside, key_with, mid, named, now, opened, order, overlaps, page_app, picture_at, typed};
use super::*;
use crate::plex::{Rect, PAGE_X};

/// The middle text drawn this frame: pieces of it in the text's place
/// (the middle column under its head), each drawn as its picture in `quads`.
fn text_drawn(app: &App, quads: &[crate::gpu::Quad]) -> bool {
    let Some((_, column)) = app.scene.page_columns() else { return false };
    let text = app.scene.text_area();
    let s = app.scene.scale;
    let shown: Vec<Rect> = app.scene.test_piece_rects().into_iter().filter(|r| r.y >= text.y && r.bottom() <= text.bottom() - 20.0).collect();
    inside(text, column) && !shown.is_empty() && shown.iter().all(|r| inside(*r, text) && picture_at(quads, *r, s))
}

/// Opens page mode on Claim in a window with no side panel (narrow, or
/// hidden), with Enter, and draws a frame.
fn opened_with(name: &str, w: f32, h: f32, cfg: impl FnOnce(&mut delve::layout::LayoutConfig)) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = page_app(name, w, h);
    let mut layout = app.scene.layout_cfg.clone();
    cfg(&mut layout);
    app.scene.apply_layout_cfg(layout);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opens page mode at {w}x{h}: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

fn ctrl_shift(app: &mut App, c: &str) {
    key_with(app, Key::Character(c.into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
}

/// A finished run on Claim, for a debrief.
fn done_card() -> crate::agents::Card {
    crate::agents::Card {
        id: "run-pm".into(),
        mode: crate::agents::RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Check the claim".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: crate::agents::State::Done,
        doing: "Done".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("The claim rests on one book.".into()),
        cost: None,
    }
}

#[test]
fn under_1180_enter_opens_the_text_with_a_links_strip() {
    let Some((mut app, _dir, gpu)) = opened_with("narrow", 1100.0, 800.0, |_| {}) else { return };
    let l = app.scene.layout.clone();
    assert!(l.side.is_none(), "no side panel under 1180 px");
    let (strip, text) = app.scene.page_columns().expect("the strip and the text");
    // The strip: one line along the top of the map's place, the text under it.
    assert!(strip.h <= 40.0 && strip.y == l.top.bottom() && strip.x == 0.0 && strip.w == 1100.0, "a one-line strip: {strip:?}");
    assert!(text.y >= strip.bottom() && text.x == 0.0 && text.w == 1100.0, "the text fills the map's place: {text:?}");
    assert!((text.bottom() - l.board.y).abs() < 0.5, "down to What's running: {text:?} {:?}", l.board);
    let quads = app.scene.frame(&gpu, now());
    assert!(text_drawn(&app, &quads), "the text drawn there");
    assert!(drew_label(&app, "PARENTS") && drew_label(&app, "BESIDE IT") && app.scene.drew("↑↓"), "the strip's words");
    assert_eq!(app.scene.drew_times("Jump"), 0, "no link chosen yet");
    // ↓ ↓ chooses the jump: the strip names it.
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, Selection::Cell(Group::Jumps, 0));
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew_times("Jump") >= 1, "the strip names the chosen link");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "jump", "Enter goes there");
    assert!(app.scene.page_mode_on(), "and stays in page mode");
}

#[test]
fn under_1180_ctrl_i_floats_properties_over_the_text() {
    let Some((mut app, _dir, gpu)) = opened_with("narrow-props", 1100.0, 800.0, |_| {}) else { return };
    assert!(!app.scene.props_open(), "no Properties until Ctrl+I: it would cover the text");
    ctrl(&mut app, "i");
    assert!(app.scene.props_active(), "Ctrl+I opens Properties with the keys");
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("PROPERTIES"));
    let (_, text) = app.scene.page_columns().unwrap();
    let r = app.scene.test_props_rect().expect("Properties drawn");
    assert!(overlaps(r, text) && r.w <= 680.0 + 0.5, "floating over the text: {r:?}");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.props_open(), "Esc closes it");
    assert!(app.scene.page_mode_on());
    let first = order(&app)[0];
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, first, "the keys are page mode's again");
}

#[test]
fn with_the_side_panel_hidden_page_mode_draws_links_and_text_alone() {
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let Some((mut app, _dir, gpu)) = opened_with("hidden", w, h, |c| c.side_placement = delve::layout::SidePlacement::Hidden) else { return };
        assert!(app.scene.layout.side.is_none(), "{w}: no side panel");
        let (links, text) = app.scene.page_columns().expect("columns");
        assert!(links.x == 0.0 && links.h > 200.0 && text.x >= links.right() && (text.right() - w).abs() < 0.5, "{w}: the links column and the text across the window: {links:?} {text:?}");
        let quads = app.scene.frame(&gpu, now());
        assert!(text_drawn(&app, &quads), "{w}: the text drawn");
        assert!(drew_label(&app, "PARENTS"), "{w}: the links column drawn");
        assert!(!drew_label(&app, "THIS LINK") && !app.scene.drew("Select a cell"), "{w}: no side panel drawn");
        ctrl(&mut app, "i");
        assert!(app.scene.props_active(), "{w}: Ctrl+I opens Properties with the keys");
        app.scene.frame(&gpu, now());
        let r = app.scene.test_props_rect().expect("Properties drawn");
        assert!(overlaps(r, text) && r.w <= 680.0 + 0.5, "{w}: floating over the text: {r:?}");
    }
}

#[test]
fn folded_or_hidden_boards_and_bars_leave_page_mode_their_room() {
    use delve::layout::BoardMode;
    type Change = fn(&mut delve::layout::LayoutConfig);
    let cases: [(&str, Change); 4] = [
        ("board folded", |c| c.board_mode = BoardMode::Folded),
        ("board hidden", |c| c.board_mode = BoardMode::Hidden),
        ("no key bar", |c| c.show_key_bar = false),
        ("no top bar", |c| c.show_top_bar = false),
    ];
    for (w, h) in [(2560.0, 1400.0), (1100.0, 800.0)] {
        for (what, cfg) in cases {
            let Some((mut app, _dir, gpu)) = opened_with("rooms", w, h, cfg) else { return };
            let l = app.scene.layout.clone();
            let (links, text) = app.scene.page_columns().expect("columns");
            assert!((links.y - l.top.bottom()).abs() < 0.5, "{w} {what}: from the top bar's foot: {links:?} {:?}", l.top);
            let foot = if l.side.is_some() { l.panel.y } else { l.board.y };
            assert!((text.bottom() - foot).abs() < 0.5, "{w} {what}: down to {foot}: {text:?}");
            let quads = app.scene.frame(&gpu, now());
            assert!(text_drawn(&app, &quads), "{w} {what}: the text drawn in that room");
        }
    }
}

#[test]
fn resizing_across_1180_keeps_page_mode_the_link_and_the_scroll() {
    let Some((mut app, _dir, gpu)) = opened("resize", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    let sel = app.scene.selection;
    app.scene.scroll_notes(300.0);
    let scroll = app.scene.notes_scroll;
    assert!(scroll > 0.0);
    for (w, h) in [(1100.0, 800.0), (2560.0, 1400.0), (800.0, 600.0)] {
        app.scene.resize(w, h, 1.0);
        app.scene.frame(&gpu, now());
        assert!(app.scene.page_mode_on(), "{w}: page mode kept");
        assert_eq!(app.scene.selection, sel, "{w}: the chosen link kept");
        assert!((app.scene.notes_scroll - scroll).abs() < 0.5, "{w}: the text's scroll kept: {} for {scroll}", app.scene.notes_scroll);
    }
}

#[test]
fn with_the_page_window_open_enter_opens_page_mode_across_both() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("pagewin", 1440.0, 900.0);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter opens page mode: {:?}", app.scene.said_text());
    let quads = app.scene.frame(&gpu, now());
    let (links, text) = app.scene.page_columns().expect("columns");
    assert!(links.x == 0.0 && (text.right() - 1440.0).abs() < 0.5 && text.x < PAGE_X, "links and text in the main window: {links:?} {text:?}");
    assert!(text_drawn(&app, &quads), "the text drawn in the main window");
    assert!(drew_label(&app, "PARENTS") && !app.scene.drew("PROPERTIES"), "the links there, Properties not");
    app.scene.page_frame(&gpu, now());
    assert!(app.scene.drew("PROPERTIES"), "the page window's notes place draws Properties");
    assert!(app.scene.test_props_rect().is_some_and(|r| r.x >= PAGE_X), "there");
    assert!(app.scene.drew("Select a cell") && drew_label(&app, "WHAT'S RUNNING"), "then This link and What's running");
    let hits = app.scene.test_url_hits();
    assert!(!hits.is_empty() && hits.iter().all(|(r, _)| r.x < PAGE_X), "the page's text isn't drawn a second time in the page window");
}

#[test]
fn opening_or_closing_the_page_window_keeps_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("pagewin-toggle", 1440.0, 900.0) else { return };
    app.scene.scroll_notes(200.0);
    let scroll = app.scene.notes_scroll;
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    let quads = app.scene.frame(&gpu, now());
    assert!(app.scene.page_mode_on(), "opening it keeps page mode: {:?}", app.scene.said_text());
    assert!(app.scene.text_area().x < PAGE_X && text_drawn(&app, &quads), "the text stays in the main window");
    assert!((app.scene.notes_scroll - scroll).abs() < 0.5, "where it was");
    app.scene.close_page_window();
    let quads = app.scene.frame(&gpu, now());
    assert!(app.scene.page_mode_on(), "closing it keeps page mode");
    assert!(text_drawn(&app, &quads), "the text in the middle column");
    assert!((app.scene.notes_scroll - scroll).abs() < 0.5, "where it was");
    assert!(app.scene.drew("PROPERTIES"), "Properties back in the side panel");
}

/// One side pane opened in page mode by `open`, closed by `close`: it has
/// the side panel's notes place, the middle text stays; closing it shows
/// Properties again.
fn a_pane_leaves_the_text(name: &str, open: impl Fn(&mut App), shown: impl Fn(&App) -> bool, close: impl Fn(&mut App)) {
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let Some((mut app, _dir, gpu)) = opened(name, w, h) else { return };
        app.scene.board.agents.cards = vec![done_card()];
        open(&mut app);
        let quads = app.scene.frame(&gpu, now());
        assert!(shown(&app), "{name} {w}: open and drawn");
        assert!(app.scene.page_mode_on(), "{name} {w}: page mode stays");
        assert!(!app.scene.drew("PROPERTIES"), "{name} {w}: the pane has the notes place");
        assert!(text_drawn(&app, &quads), "{name} {w}: the middle text stays");
        close(&mut app);
        app.scene.frame(&gpu, now());
        assert!(app.scene.page_mode_on(), "{name} {w}: page mode after closing");
        assert!(app.scene.drew("PROPERTIES"), "{name} {w}: closing it shows Properties again");
    }
}

#[test]
fn the_settings_take_the_notes_place_in_page_mode() {
    a_pane_leaves_the_text("settings", |app| ctrl(app, ","), |app| app.scene.settings_open() && drew_label(app, "SETTINGS"), |app| named(app, NamedKey::Escape));
}

#[test]
fn health_takes_the_notes_place_in_page_mode() {
    a_pane_leaves_the_text("health", |app| ctrl(app, "g"), |app| app.scene.health_open() && drew_label(app, "HEALTH"), |app| named(app, NamedKey::Escape));
}

#[test]
fn the_guide_takes_the_notes_place_in_page_mode() {
    a_pane_leaves_the_text("guide", |app| named(app, NamedKey::F1), |app| app.scene.guide_open() && drew_label(app, "GUIDE"), |app| named(app, NamedKey::Escape));
}

#[test]
fn a_debrief_has_the_window_in_page_mode_and_gives_it_back() {
    a_debrief_covers_page_mode("debrief", |app| ctrl_shift(app, "A"), |app| app.scene.debrief_open() && drew_label(app, "DEBRIEF"), |app| named(app, NamedKey::Escape));
}

/// A debrief opened in page mode by `open`, closed by `close`: it has the
/// window, nothing of page mode draws under it, and closing it puts page
/// mode, its text and Properties back as they were.
fn a_debrief_covers_page_mode(name: &str, open: impl Fn(&mut App), shown: impl Fn(&App) -> bool, close: impl Fn(&mut App)) {
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let Some((mut app, _dir, gpu)) = opened(name, w, h) else { return };
        app.scene.board.agents.cards = vec![done_card()];
        open(&mut app);
        let quads = app.scene.frame(&gpu, now());
        assert!(shown(&app), "{name} {w}: open and drawn");
        assert!(app.scene.page_view() && app.scene.debrief_screen_on(), "{name} {w}: the view stays Page");
        assert!(!app.scene.drew("PROPERTIES"), "{name} {w}: no Properties under it");
        assert!(!text_drawn(&app, &quads), "{name} {w}: nor page mode's text");
        close(&mut app);
        let quads = app.scene.frame(&gpu, now());
        assert!(app.scene.page_mode_on(), "{name} {w}: page mode after closing");
        assert!(text_drawn(&app, &quads), "{name} {w}: its text is back");
        assert!(app.scene.drew("PROPERTIES"), "{name} {w}: closing it shows Properties again");
    }
}

/// The wheel over a page stop in Page scrolls the stop, not the page's text
/// covered by it; with the debrief closed, the page's text scrolls.
#[test]
fn the_wheel_scrolls_the_stop_then_the_page_in_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("debrief-wheel", 1440.0, 900.0) else { return };
    let note = (0..60).map(|i| format!("Note sentence {i}, long enough to wrap in the pane.")).collect::<Vec<_>>().join(" ");
    let stop = crate::debrief::Stop { id: "claim".into(), title: "Claim".into(), note: Some(note), grade: crate::debrief::Grade::Weak, why: vec!["one source only".into()], followups: Vec::new(), refused: Vec::new(), reads: Vec::new() };
    let debrief = crate::debrief::Debrief { answer: "It rests on one book.".into(), stops: vec![stop], fixes: Vec::new(), followups: Vec::new(), links: Default::default() };
    app.scene.open_debrief_with(done_card(), debrief, now());
    app.scene.debrief_at(1, now());
    assert!(app.scene.page_view() && app.scene.debrief_screen_on());
    app.scene.frame(&gpu, now());
    let s = app.scene.scale;
    let (px, py) = mid(app.scene.layout.notes);
    app.scene.scroll_at(px * s, py * s, 3.0);
    let stop_at = app.scene.debrief_scrolled();
    assert!(stop_at > 0.0, "over the reader, the stop scrolls");
    assert_eq!(app.scene.notes_scroll, 0.0, "and the page under it doesn't");
    // Over the left side: neither the stop nor the page.
    app.scene.scroll_at(100.0 * s, py * s, 3.0);
    assert_eq!((app.scene.debrief_scrolled(), app.scene.notes_scroll), (stop_at, 0.0));
    app.scene.close_debrief();
    app.scene.frame(&gpu, now());
    let (tx, ty) = mid(app.scene.text_area());
    app.scene.scroll_at(tx * s, ty * s, 3.0);
    assert!(app.scene.notes_scroll > 0.0, "closed, over the text, the page scrolls");
}

#[test]
fn studio_takes_the_notes_place_in_page_mode() {
    // (Drawn docked, in the notes place: its heading, and its place.)
    a_pane_leaves_the_text("studio", |app| ctrl_shift(app, "D"), |app| app.scene.studio_open() && app.scene.drew("STUDIO") && inside(app.scene.studio_rect(), app.scene.layout.notes), |app| ctrl_shift(app, "D"));
}

#[test]
fn the_chat_with_a_debrief_has_the_window_in_page_mode() {
    a_debrief_covers_page_mode(
        "split",
        |app| {
            ctrl_shift(app, "A");
            ctrl(app, "j");
        },
        // (Beside the reader where it has the room, at 2560 x 1400; at
        // 1440 x 900 over or under the stop, as in Map.)
        |app| {
            let (debrief, chat) = (drew_label(app, "DEBRIEF"), app.scene.drew("NAVIGATOR"));
            let split = if app.scene.layout.size.0 >= 2560.0 { debrief && chat } else { debrief || chat };
            app.scene.debrief_open() && app.scene.chat_open() && split
        },
        |app| {
            ctrl(app, "j");
            named(app, NamedKey::Escape);
        },
    );
}

#[cfg(feature = "explainer")]
#[test]
fn the_player_plays_on_a_video_page_and_takes_the_side_panel() {
    let Some((mut app, dir, gpu)) = opened("player", 2560.0, 1400.0) else { return };
    let sheet = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/explainers/consilience/consilience.json");
    let video = format!("---\ntitle: \"Video: explain-consilience\"\nkind: work\nformat: video\npiece: explain-consilience\nsheet: {}\nparents:\n  - topic\n---\nThe explainer, with its words.\n", sheet.display());
    std::fs::write(dir.join("pages/video.md"), video).unwrap();
    app.scene.reload();
    app.scene.videos_dir = dir.join("videos");
    app.scene.go("video", now(), true);
    assert!(app.scene.page_mode_on() && app.scene.playable_sheet().is_some(), "page mode on the video page");
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.player.is_some(), "Enter on a video page's centre plays it, as today");
    assert!(app.scene.page_mode_on(), "in page mode");
    let quads = app.scene.frame(&gpu, now());
    let side = app.scene.layout.side.expect("the player's side panel");
    let (_, text) = app.scene.page_columns().expect("columns");
    assert!(text.right() <= side.x + 0.5, "the player has the side panel: {text:?} {side:?}");
    assert!(text_drawn(&app, &quads), "the middle text stays");
}

#[test]
fn the_review_list_draws_as_today_and_leaves_page_mode_as_it_was() {
    let Some((mut app, _dir, gpu)) = opened("review", 2560.0, 1400.0) else { return };
    let (cols, rows) = (app.scene.page_columns(), app.scene.page_link_rows());
    ctrl(&mut app, "r");
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == crate::scene::Mode::Review), "Ctrl+R opens the review list");
    app.scene.frame(&gpu, now());
    assert!(drew_label(&app, "REVIEW"), "drawn");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.find.is_none(), "Esc closes it");
    let quads = app.scene.frame(&gpu, now());
    assert!(app.scene.page_mode_on(), "page mode stays");
    assert_eq!((app.scene.page_columns(), app.scene.page_link_rows()), (cols, rows), "drawn as it was");
    assert!(text_drawn(&app, &quads) && app.scene.drew("PROPERTIES"));
}

#[test]
fn narrowing_while_writing_keeps_writing_in_place_and_floats_properties() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("narrow-write", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    // Properties open from before page mode.
    assert!(app.scene.open_properties());
    assert!(app.scene.open_page_mode());
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "writing: {:?}", app.scene.said_text());
    app.scene.resize(1100.0, 800.0, 1.0);
    app.scene.frame(&gpu, now());
    assert!(app.scene.page_mode_on(), "page mode kept");
    assert!(app.scene.edit.is_some(), "writing kept");
    let (_, text) = app.scene.page_columns().expect("columns");
    assert!(inside(app.scene.test_edit_frame(), text), "writing in the text's place: {:?} in {text:?}", app.scene.test_edit_frame());
    assert_eq!(app.scene.layout.hub.w, 0.0, "no map");
    let r = app.scene.test_props_rect().expect("Properties drawn");
    assert!(overlaps(r, text) && !inside(r, app.scene.layout.notes), "Properties floats, not docked: {r:?}");
}

/// (Not a Test first line: the brief's Verify asks for it.) At the
/// smallest window, Properties floating over the text shows its last row
/// whole: "+ Add" is drawn and hit inside the box.
#[test]
fn at_the_smallest_floating_properties_shows_its_last_row_whole() {
    let Some((mut app, _dir, gpu)) = opened_with("smallest-props", 560.0, 480.0, |_| {}) else { return };
    ctrl(&mut app, "i");
    app.scene.frame(&gpu, now());
    let r = app.scene.test_props_rect().expect("Properties drawn");
    let add = app.scene.test_props_add().expect("+ Add drawn");
    assert!(inside(add, r) && add.h >= 12.0, "+ Add whole inside the box: {add:?} in {r:?}");
}

/// (Not a Test first line: the narrow layout's side panes, which this
/// build lays out, checked once.)
#[test]
fn under_1180_a_side_pane_has_the_lower_part_and_the_text_stays_above() {
    let Some((mut app, _dir, gpu)) = opened_with("narrow-chat", 1100.0, 800.0, |_| {}) else { return };
    ctrl(&mut app, "j");
    assert!(app.scene.chat_open(), "Ctrl+J opens the chat");
    let quads = app.scene.frame(&gpu, now());
    let (_, text) = app.scene.page_columns().expect("columns");
    let notes = app.scene.layout.notes;
    assert!(notes.h >= crate::plex::CHAT_MIN - 0.5 && (notes.y - text.bottom()).abs() < 0.5, "the chat under the text: {text:?} {notes:?}");
    assert!(app.scene.drew("NAVIGATOR") && text_drawn(&app, &quads), "both drawn");
    ctrl(&mut app, "j");
    app.scene.frame(&gpu, now());
    assert_eq!(app.scene.layout.notes.h, 0.0, "closed: the text has the place again");
    named(&mut app, NamedKey::F1);
    assert!(app.scene.guide_open() && app.scene.page_mode_on(), "F1 opens the guide in page mode");
    let quads = app.scene.frame(&gpu, now());
    assert!(drew_label(&app, "GUIDE") && text_drawn(&app, &quads), "the guide and the text drawn");
    // (On the map a window with no side panel gives the guide the die and
    // the notes together; in page mode the text keeps its place.)
    let (_, text) = app.scene.page_columns().expect("columns");
    let guide = app.scene.guide_rect().expect("the guide's place");
    assert!(!overlaps(guide, text) && (guide.y - text.bottom()).abs() < 0.5, "the guide under the text, not over it: {guide:?} {text:?}");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.guide_open() && app.scene.page_mode_on(), "Esc closes the guide, page mode stays");
}

/// Review of the 5e merge: with the side panel hidden at full width there's
/// no lower part, so the guide can't take one: it's drawn where the map's
/// guide is, not in a 0 px place.
#[test]
fn with_the_side_panel_hidden_the_guide_is_drawn_in_page_mode() {
    let Some((mut app, _dir, gpu)) = opened_with("hidden-guide", 2560.0, 1400.0, |c| c.side_placement = delve::layout::SidePlacement::Hidden) else { return };
    named(&mut app, NamedKey::F1);
    assert!(app.scene.guide_open() && app.scene.page_mode_on(), "F1 opens the guide in page mode");
    app.scene.frame(&gpu, now());
    let guide = app.scene.guide_rect().expect("the guide's place");
    assert!(guide.h >= 200.0 && guide.w >= 400.0, "the guide has room: {guide:?}");
    assert!(drew_label(&app, "GUIDE"), "and is drawn");
}

/// Review: Ctrl+E from Properties floating over the text closes it, so
/// writing isn't under its box; docked Properties stays (5d).
#[test]
fn ctrl_e_from_floating_properties_closes_it_and_docked_stays() {
    let Some((mut app, _dir, gpu)) = opened_with("float-write", 1100.0, 800.0, |_| {}) else { return };
    ctrl(&mut app, "i");
    assert!(app.scene.props_active());
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "writing: {:?}", app.scene.said_text());
    assert!(!app.scene.props_open(), "floating Properties closed for writing");
    let Some((mut app, _dir, gpu)) = opened("docked-write", 2560.0, 1400.0) else { return };
    assert!(app.scene.props_open());
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some() && app.scene.props_open(), "docked Properties stays beside writing");
    // Under a debrief: at the answer, which is no page, Ctrl+E says so and
    // opens nothing. At the page's stop it closes the debrief, and
    // Properties is there again, not closed.
    let Some((mut app, _dir, gpu)) = opened("debrief-write", 2560.0, 1400.0) else { return };
    let stop = crate::debrief::Stop { id: "claim".into(), title: "Claim".into(), note: None, grade: crate::debrief::Grade::Weak, why: Vec::new(), followups: Vec::new(), refused: Vec::new(), reads: Vec::new() };
    let debrief = crate::debrief::Debrief { answer: "It rests on one book.".into(), stops: vec![stop], fixes: Vec::new(), followups: Vec::new(), links: Default::default() };
    app.scene.open_debrief_with(done_card(), debrief, now());
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_none() && app.scene.debrief_open(), "nothing to write at the answer");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("go to a page's stop first")), "{:?}", app.scene.said_text());
    app.scene.debrief_at(1, now());
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some() && !app.scene.debrief_open(), "writing, the debrief closed: {:?}", app.scene.said_text());
    assert!(app.scene.props_open(), "docked Properties under the debrief stays");
}

/// Review: Properties floating with the keys under 1180 keeps them when
/// the window widens and it docks.
#[test]
fn widening_keeps_floating_properties_keys() {
    let Some((mut app, _dir, gpu)) = opened_with("widen-keys", 1100.0, 800.0, |_| {}) else { return };
    ctrl(&mut app, "i");
    assert!(app.scene.props_active());
    app.scene.frame(&gpu, now());
    app.scene.resize(1440.0, 900.0, 1.0);
    app.scene.frame(&gpu, now());
    assert!(app.scene.layout.side.is_some() && app.scene.props_open(), "docked");
    assert!(app.scene.props_active(), "and still has the keys");
    typed(&mut app, "t");
    assert!(app.scene.page_mode_on() && !app.scene.cover_open(), "T went to Properties, not the timeline");
}

/// Review: narrowing never drops a typed, unsaved Properties field: it
/// floats instead.
#[test]
fn narrowing_keeps_properties_with_an_unsaved_field() {
    let Some((mut app, _dir, gpu)) = opened("narrow-dirty", 2560.0, 1400.0) else { return };
    let field = app.scene.test_props_where().expect("the Where field");
    let (x, y) = mid(field);
    let s = app.scene.scale;
    app.scene.input_mouse_down(x * s, y * s);
    app.scene.input_mouse_up();
    app.scene.click(x * s, y * s, now());
    assert!(app.scene.props_active());
    app.ime_commit("Paris");
    // A press on the text gives the keys back; the field stays unsaved.
    let text = app.scene.text_area();
    let piece = app.scene.test_piece_rects().into_iter().find(|r| inside(*r, text)).expect("a piece of text");
    app.scene.text_mouse_down((piece.x + 2.0) * s, (piece.y + piece.h / 2.0) * s, now());
    app.scene.text_mouse_up();
    assert!(!app.scene.props_active(), "the text has the keys");
    app.scene.resize(1100.0, 800.0, 1.0);
    app.scene.frame(&gpu, now());
    assert!(app.scene.props_open(), "Properties kept, floating");
    assert_eq!(app.scene.test_props_where_text().as_deref(), Some("Paris"), "with what was typed");
}

/// Review: a click on the chosen group's word in the strip doesn't go
/// anywhere; on another group's word it chooses that group's first link.
#[test]
fn a_click_on_the_strips_chosen_group_word_stays() {
    let Some((mut app, _dir, gpu)) = opened_with("strip-word", 1100.0, 800.0, |_| {}) else { return };
    let word = |app: &App, g: Group| app.scene.page_link_rows().into_iter().find(|(sel, _)| *sel == Selection::Cell(g, 0)).map(|(_, r)| r).expect("the group's word");
    let parents = word(&app, Group::Parents);
    let s = app.scene.scale;
    let (x, y) = mid(parents);
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.selection, Selection::Cell(Group::Parents, 0), "a click on the word chooses the first link");
    app.scene.frame(&gpu, now());
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.focus, "claim", "a click on the chosen group's word stays: {:?}", app.scene.said_text());
    assert!(app.scene.page_mode_on());
}

/// Review: a link chosen in the strip is brought into view in the links
/// column when the window widens.
#[test]
fn a_link_chosen_in_the_strip_shows_in_the_column_after_widening() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("strip-follow", 800.0, 600.0);
    for i in 0..24 {
        std::fs::write(dir.join(format!("pages/many{i:02}.md")), format!("---\ntitle: Many {i:02}\nparents:\n  - topic\n---\nOne of many.\n")).unwrap();
    }
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    for _ in 0..30 {
        named(&mut app, NamedKey::ArrowDown);
        app.scene.frame(&gpu, now());
    }
    let sel = app.scene.selection;
    assert!(matches!(sel, Selection::Cell(Group::Siblings, i) if i >= 20), "far down the siblings: {sel:?}");
    app.scene.resize(1440.0, 900.0, 1.0);
    app.scene.frame(&gpu, now());
    let (links, _) = app.scene.page_columns().expect("columns");
    let row = app.scene.page_link_rows().into_iter().find(|(s, _)| *s == sel).map(|(_, r)| r);
    assert!(row.is_some_and(|r| r.y >= links.y && r.bottom() <= links.bottom()), "the chosen row shows in the column: {row:?} in {links:?}");
}
