//! The first walk (learning curve 1): Starting out's steps wait for the
//! user to do each one, and move on by themselves. Through the window's
//! own keys and clicks (`App::key_press`, `mouse_up`, `mouse_back`), on a
//! fresh copy of the sample opened by Try the sample, so the pages the
//! guide names are the sample's. One case per test.

use super::*;
use crate::plex::{Group, Selection};

/// A fresh sample, opened by Try the sample: the walk at step 1. Motion
/// off, so a move lands at once.
fn fresh(name: &str) -> (App, TestDir, StateHomeGuard) {
    let home = TestDir::new(&format!("walk-{name}"));
    let state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "the sample opened");
    app.scene.motion = false;
    (app, home, state)
}

/// The walk's step now, from 0 (the guide open at Starting out's
/// walkthrough).
fn step(app: &App) -> usize {
    let at = guide_at(app).expect("the guide is open");
    assert_eq!((at.0.as_str(), at.1), ("start", true), "at Starting out's walkthrough");
    at.2
}

/// `]` until the walk is at step `n` (from 0).
fn skip_to(app: &mut App, n: usize) {
    while step(app) < n {
        typed(app, "]");
    }
    assert_eq!(step(app), n);
}

/// Goes to the page titled `title` the way a user would: Ctrl+K, its
/// title, Enter.
fn find(app: &mut App, title: &str) {
    ctrl(app, "k");
    typed(app, title);
    named(app, NamedKey::Enter);
    let id = app.scene.graph.thoughts.values().find(|t| t.title == title).map(|t| t.id.clone()).expect("a sample page");
    assert_eq!(app.scene.focus, id, "Find went to {title}");
}

/// A click on the first card of `group`, as the window takes one.
fn click_card(app: &mut App, group: Group) {
    if let Some(gpu) = gpu() {
        frame(app, &gpu);
    }
    let cell = app.scene.layout.group(group).and_then(|g| g.cells.first().map(|(_, r)| *r)).expect("a card there");
    app.cursor = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
    app.scene.point_at(app.cursor.0, app.cursor.1);
    app.mouse_down();
    assert!(!app.mouse_up());
}

#[test]
fn go_enter_on_a_cell_moves_on() {
    let (mut app, _home, _state) = fresh("go-enter");
    assert_eq!(step(&app), 0);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(step(&app), 0, "selecting a cell isn't going there");
    named(&mut app, NamedKey::Enter);
    assert_ne!(app.scene.focus, graph::ROOT, "Enter went to the cell");
    assert_eq!(step(&app), 1, "the guide moved on by itself");
}

#[test]
fn go_a_click_on_a_cell_moves_on() {
    let (mut app, _home, _state) = fresh("go-click");
    click_card(&mut app, Group::Children);
    assert_ne!(app.scene.focus, graph::ROOT, "the click went to the cell");
    assert_eq!(step(&app), 1);
}

/// History is capped (60 pages): at the cap a move pushes one and drops
/// one, so its length stays put. Going there still moves the walk on.
#[test]
fn go_moves_on_with_a_full_history() {
    let (mut app, _home, _state) = fresh("go-full");
    let kid = app.scene.list(Group::Children).first().map(|n| n.id.clone()).expect("a child");
    app.scene.history = (0..60).map(|i| if i % 2 == 0 { kid.clone() } else { graph::ROOT.to_string() }).collect();
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.history.len(), 60, "still at the cap");
    assert_eq!(step(&app), 1, "the guide moved on at the cap");
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.focus, graph::ROOT);
    assert_eq!(step(&app), 2, "and Backspace still counts");
}

/// Going to the page you came from by Enter on its card isn't Backspace,
/// even though the page is the same one Backspace would show.
#[test]
fn back_enter_on_the_page_you_came_from_does_not_count() {
    let (mut app, _home, _state) = fresh("back-up");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(step(&app), 1);
    // Up to the parent (the root, where it came from) by its card.
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, graph::ROOT, "went up by the card");
    assert_eq!(step(&app), 1, "a card isn't Backspace");
}

/// The page step met in page mode already (Enter on the centre at step 1
/// opened it): its line says Esc first, and Esc then Enter moves on.
#[test]
fn page_step_already_in_page_mode_says_esc_first() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _home, _state) = fresh("page-already");
    assert_eq!(app.scene.selection, Selection::Center);
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opened page mode");
    skip_to(&mut app, 3);
    frame(&mut app, &gpu);
    assert!(app.scene.drew("already in page mode"), "the line says where you are");
    assert!(!app.scene.drew("Enter on the centre opens page mode"), "not the line that does nothing here");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.page_mode_on(), "Esc left page mode");
    assert_eq!(step(&app), 3, "the guide stays");
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    assert_eq!(step(&app), 4, "moved on");
}

#[test]
fn back_backspace_moves_on_and_enter_on_a_cell_does_not() {
    let (mut app, _home, _state) = fresh("back");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(step(&app), 1);
    let here = app.scene.focus.clone();
    // Enter on a cell (the page above) isn't coming back.
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::Enter);
    assert_ne!(app.scene.focus, here, "Enter went somewhere");
    assert_eq!(step(&app), 1, "going on isn't coming back");
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.focus, here, "Backspace came back");
    assert_eq!(step(&app), 2, "the guide moved on");
}

#[test]
fn back_the_mouse_back_button_moves_on() {
    let (mut app, _home, _state) = fresh("back-mouse");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(step(&app), 1);
    app.mouse_back();
    assert_eq!(app.scene.focus, graph::ROOT, "the back button came back");
    assert_eq!(step(&app), 2);
}

#[test]
fn find_moves_on_from_ctrl_k_and_a_page_gone_to_only() {
    let (mut app, _home, _state) = fresh("find");
    skip_to(&mut app, 2);
    // Enter on a cell goes somewhere, but not by Find.
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(step(&app), 2, "a cell isn't Find");
    // Find opened and closed again: not yet.
    ctrl(&mut app, "k");
    named(&mut app, NamedKey::Escape);
    assert_eq!(step(&app), 2, "Find closed with nothing gone to");
    find(&mut app, "Claude Shannon");
    assert_eq!(step(&app), 3, "Find went to a page: moved on");
    assert!(app.scene.find.is_none(), "Find closed");
}

#[test]
fn page_moves_on_when_page_mode_opens_and_esc_leaves_it_with_the_guide_open() {
    let (mut app, _home, _state) = fresh("page");
    skip_to(&mut app, 3);
    // Find opened and closed: not page mode.
    ctrl(&mut app, "k");
    named(&mut app, NamedKey::Escape);
    assert_eq!(step(&app), 3);
    find(&mut app, "Claude Shannon");
    assert_eq!(step(&app), 3, "Find isn't page mode");
    assert_eq!(app.scene.selection, Selection::Center);
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opened page mode");
    assert_eq!(step(&app), 4, "moved on");
    // The way out works with the guide open, and the guide stays.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.page_mode_on(), "Esc left page mode");
    assert_eq!(step(&app), 4, "the guide stays where it was");
}

#[test]
fn link_moves_on_when_a_labelled_link_is_selected() {
    let (mut app, _home, _state) = fresh("link");
    skip_to(&mut app, 4);
    find(&mut app, "Claude Shannon");
    assert_eq!(step(&app), 4, "going to a page isn't selecting a link");
    named(&mut app, NamedKey::ArrowDown);
    let Selection::Cell(group, i) = app.scene.selection else { panic!("↓ selected a cell") };
    let n = &app.scene.list(group)[i];
    assert_eq!(app.scene.graph.thoughts[&n.id].title, "Feedback and information vocabularies crossed disciplines", "the claim the guide names is the first child");
    assert_eq!(n.label, graph::Label::Disputed, "its link from Claude Shannon is DISPUTED");
    assert_eq!(step(&app), 5, "moved on");
}

#[test]
fn link_selecting_the_centre_does_not_move_on() {
    let (mut app, _home, _state) = fresh("link-not");
    skip_to(&mut app, 4);
    find(&mut app, "Claude Shannon");
    named(&mut app, NamedKey::Home);
    assert_eq!(app.scene.selection, Selection::Center);
    assert_eq!(step(&app), 4);
}

#[test]
fn add_moves_on_when_ctrl_n_adds_a_page() {
    let (mut app, _home, _state) = fresh("add");
    skip_to(&mut app, 5);
    let pages = app.scene.graph.thoughts.len();
    ctrl(&mut app, "k");
    named(&mut app, NamedKey::Escape);
    assert_eq!(step(&app), 5, "Find isn't adding");
    ctrl(&mut app, "n");
    typed(&mut app, "My first page");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.graph.thoughts.len(), pages + 1, "Ctrl+N added a page");
    assert_eq!(step(&app), 6, "moved on");
    assert!(app.scene.find.is_none(), "the box closed");
}

#[test]
fn write_moves_on_from_ctrl_e_and_esc_ends_writing_with_the_guide_open() {
    let (mut app, _home, _state) = fresh("write");
    skip_to(&mut app, 6);
    find(&mut app, "Claude Shannon");
    ctrl(&mut app, "n");
    named(&mut app, NamedKey::Escape);
    assert_eq!(step(&app), 6, "the add box opened and closed: not writing");
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "Ctrl+E started writing");
    assert_eq!(step(&app), 7, "moved on");
    assert_eq!(format!("{:?}", app.scene.pane_shows()), "Notes", "the writing has the notes' place, not under the guide");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.edit.is_none(), "Esc ended writing");
    assert_eq!(step(&app), 7, "the guide is still open, where it was");
}

#[test]
fn review_moves_on_from_ctrl_r_and_esc_closes_the_list_with_the_guide_open() {
    let (mut app, _home, _state) = fresh("review");
    skip_to(&mut app, 7);
    ctrl(&mut app, "k");
    named(&mut app, NamedKey::Escape);
    assert_eq!(step(&app), 7, "Find isn't the review list");
    ctrl(&mut app, "r");
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == crate::scene::Mode::Review), "Ctrl+R opened the review list");
    assert!(!app.scene.review_rows().is_empty(), "it lists the sample's agent work");
    assert_eq!(step(&app), 8, "moved on");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.find.is_none(), "Esc closed the list");
    assert_eq!(step(&app), 8, "the guide stays");
}

/// A waiting step says so in words, and `]` still skips it; the last step
/// doesn't wait.
#[test]
fn a_waiting_step_says_its_your_turn_and_the_last_one_doesnt() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _home, _state) = fresh("waiting");
    frame(&mut app, &gpu);
    assert!(app.scene.drew("Your turn"), "step 1 says it waits for you");
    typed(&mut app, "]");
    assert_eq!(step(&app), 1, "] skips it");
    let last = crate::guide::get().chapter_by("start").unwrap().steps.len() - 1;
    skip_to(&mut app, last);
    frame(&mut app, &gpu);
    assert!(!app.scene.drew("Your turn"), "the last step doesn't wait");
}

/// Find e, on what's drawn: at Claude Shannon, the claim's card says its
/// label is the link's, whole ("link · disputed", not cut), in both looks,
/// at Delve's largest and smallest windows; centred, the claim's own
/// DOCUMENTED is drawn with no "link" in it, so the two read apart.
#[test]
fn a_cards_label_is_drawn_as_the_links_and_the_pages_own_apart() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _home, _state) = fresh("link-label-drawn");
    named(&mut app, NamedKey::Escape);
    find(&mut app, "Claude Shannon");
    for style in [crate::looks::Style::Default, crate::looks::Style::SiliconRig] {
        for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
            app.scene.settings.style = style;
            app.scene.resize(w, h, 1.0);
            frame(&mut app, &gpu);
            if w >= 1440.0 {
                assert!(app.scene.drew("link · disputed"), "{style:?} at {w}x{h}: the claim's card says link · disputed, whole: {}", app.scene.drawn_text());
            } else {
                // Too small for "link ·": the label itself, never cut.
                assert!(app.scene.drew("· disputed"), "{style:?} at {w}x{h}: the label whole: {}", app.scene.drawn_text());
                assert!(!app.scene.drew("disput…") && !app.scene.drew("lin…"), "{style:?} at {w}x{h}: nothing cut: {}", app.scene.drawn_text());
            }
        }
    }
    app.scene.settings.style = crate::looks::Style::Default;
    app.scene.resize(2560.0, 1400.0, 1.0);
    find(&mut app, "Feedback and information vocabularies crossed disciplines");
    frame(&mut app, &gpu);
    assert!(app.scene.drew("link · disputed"), "Shannon's card, from the claim");
    assert!(app.scene.drew_where(|m| m.to_lowercase().contains("documented") && !m.to_lowercase().contains("link")), "the page's own DOCUMENTED, not the link's");
}

/// Find e: a card's link words are picked for the room they're drawn in,
/// so none is cut ("link · document…") where a shorter one fits. Every
/// sample page with links, both looks, each size.
#[test]
fn no_cards_link_words_are_cut() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _home, _state) = fresh("link-words-cut");
    named(&mut app, NamedKey::Escape);
    let titles: Vec<String> = app.scene.graph.thoughts.values().filter(|t| t.id != graph::ROOT).map(|t| t.title.clone()).collect();
    for title in &titles {
        find(&mut app, title);
        for style in [crate::looks::Style::Default, crate::looks::Style::SiliconRig] {
            for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1100.0, 900.0), (560.0, 480.0)] {
                app.scene.settings.style = style;
                app.scene.resize(w, h, 1.0);
                frame(&mut app, &gpu);
                assert!(
                    !app.scene.drew_where(|m| m.to_lowercase().contains("link ·") && m.ends_with('…')),
                    "{title}, {style:?} at {w}x{h}: a link's words cut: {}",
                    app.scene.drawn_text()
                );
            }
        }
    }
}

/// The guide opened by F1 at another chapter behaves as before: nothing
/// waits, nothing moves on by itself.
#[test]
fn f1_at_another_chapter_doesnt_wait_or_move_on() {
    let (mut app, _home, _state) = fresh("other-chapter");
    named(&mut app, NamedKey::Escape);
    assert_eq!(guide_at(&app), None, "Esc closed the guide");
    named(&mut app, NamedKey::F1);
    let (id, _, _) = guide_at(&app).expect("F1 opened it");
    assert_ne!(id, "start");
    typed(&mut app, "w");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_ne!(app.scene.focus, graph::ROOT, "Enter went to a cell");
    assert_eq!(guide_at(&app).map(|g| g.2), Some(0), "the step didn't move");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(!app.scene.drew("Your turn"), "nothing waits");
    }
}
