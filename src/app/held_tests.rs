//! Held keys: a held key writes to the library at most once per press,
//! and a repeat never answers an ask; text boxes and moving around keep
//! repeating. One test per case, each through `App::key_press` with
//! repeat events, as winit sends a held key.

use super::*;
use winit::keyboard::KeyCode;

/// One key held down, as winit sends it to `key_press`: a first press,
/// then `repeats` repeats of the same physical key, `mods` held.
fn hold(app: &mut App, key: Key, code: KeyCode, mods: ModifiersState, repeats: usize) {
    let physical = winit::keyboard::PhysicalKey::Code(code);
    let text = match &key {
        Key::Character(c) if !mods.control_key() && !mods.alt_key() => Some(c.to_string()),
        _ => None,
    };
    app.modifiers = mods;
    app.key_press(Win::Main, &key, physical, text.as_deref(), false);
    for _ in 0..repeats {
        app.key_press(Win::Main, &key, physical, text.as_deref(), true);
    }
    app.modifiers = ModifiersState::empty();
}

/// One press and let go: no repeats.
fn tap(app: &mut App, key: Key, code: KeyCode, mods: ModifiersState) {
    hold(app, key, code, mods, 0);
}

fn tap_named(app: &mut App, key: NamedKey, code: KeyCode) {
    tap(app, Key::Named(key), code, ModifiersState::empty());
}

fn tap_letter(app: &mut App, c: &str, code: KeyCode) {
    tap(app, Key::Character(c.into()), code, ModifiersState::empty());
}

fn tap_ctrl(app: &mut App, c: &str, code: KeyCode) {
    tap(app, Key::Character(c.into()), code, ModifiersState::CONTROL);
}

/// The pages in the library's archive.
fn archived(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir.join("archives")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    out.sort();
    out
}

/// Two more strays (no parents) on the test library, HEALTH open on
/// STRAYS with the map on the first.
fn strays_app(name: &str) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(name, 1440.0, 900.0);
    for id in ["stray-a", "stray-b"] {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {id}\nkind: claim\n---\nAlone.\n")).unwrap();
    }
    app.scene.reload();
    assert!(app.scene.open_health(Instant::now()));
    tap_letter(&mut app, "s", KeyCode::KeyS);
    let screen = app.scene.health.as_ref().map(|p| format!("{:?}", p.screen));
    assert_eq!(screen.as_deref(), Some("Strays"), "HEALTH is on STRAYS");
    (app, dir)
}

/// A held Delete on the map's centre arms once and archives nothing; a
/// second, separate press archives it, and its repeats archive nothing
/// more (the map went back to Topic).
#[test]
fn a_held_delete_on_the_centre_asks_once_and_a_second_press_archives_it() {
    let (mut app, dir) = app("held-delete-centre", 1440.0, 900.0);
    assert_eq!(app.scene.focus, "claim");
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir), Vec::<String>::new(), "a held Delete only asks");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("Press Delete again")), "{:?}", app.scene.said_text());
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir), ["claim.md"], "a second press archives the centre, and only it");
}

/// A held Del on one stray (asked by an earlier press) archives that one
/// page, not the next stray after it.
#[test]
fn a_held_del_on_one_stray_archives_one_page() {
    let (mut app, dir) = strays_app("held-del-stray");
    tap_named(&mut app, NamedKey::Delete, KeyCode::Delete);
    assert_eq!(archived(&dir), Vec::<String>::new(), "the first press asks");
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir).len(), 1, "one page archived: {:?}", archived(&dir));
}

/// A held Del with strays marked asks once; its repeats never answer
/// the ask, so nothing is archived.
#[test]
fn a_held_del_on_marked_strays_asks_once_and_archives_nothing() {
    let (mut app, dir) = strays_app("held-del-marked");
    tap_letter(&mut app, " ", KeyCode::Space);
    tap_named(&mut app, NamedKey::ArrowDown, KeyCode::ArrowDown);
    tap_letter(&mut app, " ", KeyCode::Space);
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir), Vec::<String>::new(), "only asked");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Del again archives 2 strays")), "{:?}", app.scene.said_text());
}

/// A moment that has passed, for an ask that ran out.
fn gone() -> Instant {
    Instant::now().checked_sub(std::time::Duration::from_secs(1)).unwrap()
}

/// An ask that ran out, asked again by a held key: the press asks afresh
/// and the repeats never answer it (9.5c review: the press left "an ask
/// waits" true, so the repeats went through and archived).
#[test]
fn a_held_delete_over_an_expired_ask_on_the_centre_asks_again_and_archives_nothing() {
    let (mut app, dir) = app("held-delete-expired", 1440.0, 900.0);
    tap_named(&mut app, NamedKey::Delete, KeyCode::Delete);
    let id = app.scene.armed.as_ref().map(|(id, _)| id.clone()).expect("the first press arms");
    app.scene.armed = Some((id, gone()));
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir), Vec::<String>::new(), "the press asks again; its repeats don't answer");
}

#[test]
fn a_held_del_over_an_expired_ask_on_marked_strays_archives_nothing() {
    let (mut app, dir) = strays_app("held-del-marked-expired");
    tap_letter(&mut app, " ", KeyCode::Space);
    tap_named(&mut app, NamedKey::ArrowDown, KeyCode::ArrowDown);
    tap_letter(&mut app, " ", KeyCode::Space);
    tap_named(&mut app, NamedKey::Delete, KeyCode::Delete);
    let pane = app.scene.health.as_mut().unwrap();
    assert!(pane.del_asked.is_some(), "the first Del asks");
    pane.del_asked = Some(gone());
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 6);
    assert_eq!(archived(&dir), Vec::<String>::new(), "the press asks again; its repeats don't answer");
}

/// A held Ctrl+S on a page that changed on disk raises "Ctrl S twice saves
/// it over the file" once; its repeats don't count as the first of the two,
/// so one more tap only asks (9.5c merge review).
#[test]
fn a_held_ctrl_s_over_a_changed_file_asks_and_one_more_tap_saves_nothing() {
    let (mut app, dir) = app("held-ctrl-s-conflict", 1440.0, 900.0);
    let path = dir.join("pages/claim.md");
    app.scene.start_edit();
    app.scene.edit_with(|e, t| e.insert(t, " Local."));
    let remote = format!("{}Remote line.\n", std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, &remote).unwrap();
    hold(&mut app, Key::Character("s".into()), KeyCode::KeyS, ModifiersState::CONTROL, 6);
    assert!(app.scene.edit.as_ref().is_some_and(|e| e.conflict), "the press finds the conflict");
    tap_ctrl(&mut app, "s", KeyCode::KeyS);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), remote, "one more tap only asks: the newer file stays");
}

/// A modifier tapped while a key is held doesn't free the held key's
/// repeats: Wayland keeps repeating Delete after a Shift press (9.5c merge
/// review).
#[test]
fn a_modifier_tapped_during_a_held_delete_doesnt_let_its_repeats_archive() {
    let (mut app, dir) = app("held-delete-shift", 1440.0, 900.0);
    let delete = (Key::Named(NamedKey::Delete), winit::keyboard::PhysicalKey::Code(KeyCode::Delete));
    hold(&mut app, delete.0.clone(), KeyCode::Delete, ModifiersState::empty(), 2);
    tap(&mut app, Key::Named(NamedKey::Shift), KeyCode::ShiftLeft, ModifiersState::SHIFT);
    for _ in 0..4 {
        app.key_press(Win::Main, &delete.0, delete.1, None, true);
    }
    assert_eq!(archived(&dir), Vec::<String>::new(), "Delete's repeats still only asked");
}

/// Repeats whose first press the window never saw (it came before Delve
/// had the keyboard) do nothing: they could arm and answer on their own
/// (9.5c merge review, Gemini).
#[test]
fn repeats_without_their_first_press_do_nothing() {
    let (mut app, dir) = app("held-unseen-press", 1440.0, 900.0);
    let delete = (Key::Named(NamedKey::Delete), winit::keyboard::PhysicalKey::Code(KeyCode::Delete));
    for _ in 0..4 {
        app.key_press(Win::Main, &delete.0, delete.1, None, true);
    }
    assert_eq!(archived(&dir), Vec::<String>::new());
    assert!(app.scene.armed.is_none(), "not even armed");
}

/// A held move after an ask still moves on every repeat: calling an ask
/// off isn't answering it (9.5c review: ↓ after ⇧Delete's ask moved once).
#[test]
fn a_held_arrow_that_calls_an_ask_off_still_moves_row_by_row() {
    let (mut app, _dir) = runs_app("held-arrow-unask", "alpha");
    let rows: Vec<String> = app.scene.review_rows().iter().map(|r| r.page.clone()).collect();
    let at = rows.iter().position(|p| p == "alpha").unwrap();
    assert!(rows.len() > at + 3, "four rows from alpha: {rows:?}");
    tap(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::SHIFT);
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("⇧Delete again puts back")), "{:?}", app.scene.said_text());
    hold(&mut app, Key::Named(NamedKey::ArrowDown), KeyCode::ArrowDown, ModifiersState::empty(), 2);
    assert_eq!(review_chosen_page(&app).as_deref(), Some(rows[at + 3].as_str()), "a press and two repeats: three rows down");
}

/// Ctrl+R's list on `runs_scene`'s runs, grouped by run (G), on `page`'s row.
fn runs_app(name: &str, page: &str) -> (App, delve::testdir::TestDir) {
    let (scene, dir) = crate::scene::tests::review_list_tests::runs_scene(name);
    let (mut app, dir) = app_of(scene, dir);
    tap_ctrl(&mut app, "r", KeyCode::KeyR);
    tap_letter(&mut app, "g", KeyCode::KeyG);
    walk_review_to(&mut app, page);
    (app, dir)
}

/// The page of the review list's chosen row.
fn review_chosen_page(app: &App) -> Option<String> {
    let chosen = app.scene.find.as_ref().filter(|f| f.mode == Mode::Review)?.chosen;
    app.scene.review_rows().get(chosen).map(|r| r.page.clone())
}

/// ↑ to the top, then ↓ to `page`'s row, one press each.
fn walk_review_to(app: &mut App, page: &str) {
    for _ in 0..40 {
        tap_named(app, NamedKey::ArrowUp, KeyCode::ArrowUp);
    }
    for _ in 0..40 {
        if review_chosen_page(app).as_deref() == Some(page) {
            return;
        }
        tap_named(app, NamedKey::ArrowDown, KeyCode::ArrowDown);
    }
    panic!("↓ never reached {page}: {:?}", app.scene.review_rows().iter().map(|r| r.page.clone()).collect::<Vec<_>>());
}

/// A held ⇧Enter in Ctrl+R keeps one run, not the next one too; a held
/// ⇧Delete asks once and puts nothing back.
#[test]
fn a_held_shift_enter_keeps_one_run_and_a_held_shift_delete_only_asks() {
    let (mut app, dir) = runs_app("held-keep-run", "alpha");
    let text = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap();
    hold(&mut app, Key::Named(NamedKey::Enter), KeyCode::Enter, ModifiersState::SHIFT, 6);
    assert!(!text("alpha").contains("agent:"), "the run on alpha is kept: {}", text("alpha"));
    assert!(text("charlie").contains("agent: DISPUTED"), "the next run is left alone: {}", text("charlie"));
    walk_review_to(&mut app, "charlie");
    let before = (text("charlie"), text("delta"), text("echo"));
    hold(&mut app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::SHIFT, 6);
    assert_eq!((text("charlie"), text("delta"), text("echo")), before, "a held ⇧Delete puts nothing back");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("⇧Delete again puts back")), "{:?}", app.scene.said_text());
}

/// A held Enter in Ctrl+R keeps one row (the user's pick, Dec 8 2026); a second,
/// separate press keeps the next.
#[test]
fn a_held_enter_in_the_review_list_keeps_one_row() {
    let (mut app, dir) = app("held-enter-review", 1440.0, 900.0);
    let ids = ["golf", "hotel", "india"];
    for id in ids {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {id}\nkind: claim\nlabel: agent: DISPUTED\nparents:\n  - topic\n---\nText.\n")).unwrap();
    }
    app.scene.reload();
    tap_ctrl(&mut app, "r", KeyCode::KeyR);
    let waiting = |dir: &Path| ids.iter().filter(|id| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap().contains("agent:")).count();
    assert_eq!(waiting(&dir), 3);
    hold(&mut app, Key::Named(NamedKey::Enter), KeyCode::Enter, ModifiersState::empty(), 6);
    assert_eq!(waiting(&dir), 2, "a held Enter keeps one row");
    tap_named(&mut app, NamedKey::Enter, KeyCode::Enter);
    assert_eq!(waiting(&dir), 1, "a second press keeps the next");
}

/// Types `s` into the open box, one key each.
fn type_in(app: &mut App, s: &str) {
    for ch in s.chars() {
        tap(app, Key::Character(ch.to_string().as_str().into()), KeyCode::KeyA, ModifiersState::empty());
    }
}

/// The open box's text.
fn query(app: &App) -> String {
    app.scene.find.as_ref().map(|f| f.query().to_string()).unwrap_or_default()
}

/// In the open box: a held Backspace, then (from the start) a held Delete,
/// each one character per repeat.
fn held_deletes_one_per_repeat(app: &mut App, place: &str) {
    type_in(app, "abcdefgh");
    assert_eq!(query(app), "abcdefgh", "{place}: typed");
    hold(app, Key::Named(NamedKey::Backspace), KeyCode::Backspace, ModifiersState::empty(), 2);
    assert_eq!(query(app), "abcde", "{place}: a press and two repeats of Backspace");
    tap_named(app, NamedKey::Home, KeyCode::Home);
    hold(app, Key::Named(NamedKey::Delete), KeyCode::Delete, ModifiersState::empty(), 2);
    assert_eq!(query(app), "de", "{place}: a press and two repeats of Delete");
}

/// In a box a held Delete and a held Backspace delete one character per
/// repeat: Ctrl+N's add box over STRAYS, and Ctrl+K's box.
#[test]
fn a_held_delete_or_backspace_in_a_box_deletes_a_character_per_repeat() {
    let (mut over_strays, _dir) = strays_app("held-box-strays");
    tap_ctrl(&mut over_strays, "n", KeyCode::KeyN);
    assert!(over_strays.scene.find.as_ref().is_some_and(|f| matches!(f.mode, Mode::Add(_))), "Ctrl+N's add box over STRAYS");
    held_deletes_one_per_repeat(&mut over_strays, "the add box over STRAYS");
    let (mut find, _dir) = app("held-box-find", 1440.0, 900.0);
    tap_ctrl(&mut find, "k", KeyCode::KeyK);
    assert!(find.scene.find.is_some(), "Ctrl+K's box");
    held_deletes_one_per_repeat(&mut find, "Ctrl+K's box");
}

/// 10.10b-2d-2: a held key that opened a link or a file does nothing more
/// until it's pressed again, outside the web reader too: Enter on a link
/// and on a file chip in the notes, Enter and O in the Files pane, and
/// Ctrl+Alt+O on the page's own file.
#[test]
fn a_held_key_that_opened_a_link_or_a_file_opens_it_once_a_press() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("held-opens", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/c.txt"), "Lights.\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nSee [the archive](https://example.org/archive).\n\n![[c.txt]]\n").unwrap();
    app.scene.reload();
    let chip = dir.join("files/c.txt").display().to_string();
    let none = ModifiersState::empty();
    let enter = |app: &mut App| hold(app, Key::Named(NamedKey::Enter), KeyCode::Enter, none, 4);

    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.keys_to_notes());
    for opens in ["https://example.org/archive", &chip] {
        assert!(app.scene.notes_step(true), "the next stop, {opens}");
        enter(&mut app);
        assert_eq!(app.opened_urls, [opens], "held in the notes");
        enter(&mut app);
        assert_eq!(app.opened_urls, [opens, opens], "let go and pressed again");
        app.opened_urls.clear();
    }

    tap(&mut app, Key::Character("F".into()), KeyCode::KeyF, ModifiersState::CONTROL | ModifiersState::SHIFT);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.side_pane_is_open(scene::SidePane::Files));
    enter(&mut app);
    assert_eq!(app.opened_urls, [chip.as_str()], "held in the Files pane");
    enter(&mut app);
    assert_eq!(app.opened_urls.len(), 2, "let go and pressed again");
    app.opened_urls.clear();
    hold(&mut app, Key::Character("o".into()), KeyCode::KeyO, none, 4);
    assert_eq!(app.opened_urls, [dir.join("files").display().to_string()], "the folder");
    app.opened_urls.clear();
    tap_named(&mut app, NamedKey::Escape, KeyCode::Escape);

    hold(&mut app, Key::Character("o".into()), KeyCode::KeyO, ModifiersState::CONTROL | ModifiersState::ALT, 4);
    assert_eq!(app.opened_urls, [dir.join("pages/claim.md").display().to_string()], "the page's own file");
}

/// A key pressed and let go here, then held in another window as Delve
/// gets the keyboard back: its repeats do nothing.
#[test]
fn a_key_held_in_another_window_does_nothing_here() {
    let (mut app, _dir) = app("held-elsewhere", 1440.0, 900.0);
    let (down, physical) = (Key::Named(NamedKey::ArrowDown), winit::keyboard::PhysicalKey::Code(KeyCode::ArrowDown));
    tap_named(&mut app, NamedKey::ArrowDown, KeyCode::ArrowDown);
    app.scene.selection = Selection::Center;
    app.focus_changed(false);
    app.focus_changed(true);
    app.key_press(Win::Main, &down, physical, None, true);
    assert_eq!(app.scene.selection, Selection::Center, "a repeat whose press Delve never saw");
    app.key_press(Win::Main, &down, physical, None, false);
    assert_ne!(app.scene.selection, Selection::Center, "a press moves");
}

/// The same for a PDF, which opens in Delve: a held V opens the reading
/// desk, and its repeats don't close it again once the PDF is in.
#[cfg(feature = "pdf")]
#[test]
fn a_held_v_opens_the_pdf_once() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("held-pdf", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    delve::pdf::fixture::write_book(&dir.join("files"), "book.pdf", 3);
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: work\nfile: book.pdf\nparents:\n  - topic\n---\nA book.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let v = Key::Character("v".into());
    let press = |app: &mut App, repeat: bool| app.key_press(Win::Main, &v, winit::keyboard::PhysicalKey::Code(KeyCode::KeyV), Some("v"), repeat);
    press(&mut app, false);
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(&gpu, Instant::now());
    }
    assert!(app.scene.pdf_open(), "{:?}", app.scene.said_text());
    press(&mut app, true);
    assert!(app.scene.pdf_open(), "a repeat doesn't close it");
    press(&mut app, false);
    assert!(!app.scene.pdf_open(), "a second press does");
    let openings = app.scene.pdf_openings();
    press(&mut app, true);
    assert_eq!(app.scene.pdf_openings(), openings, "and its repeat doesn't open the PDF again");

    // Open in the side pane, as its chip opens it: V takes it to the desk.
    assert!(app.scene.open_chip_for_test("book.pdf"));
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(&gpu, Instant::now());
    }
    let desk = |app: &App| app.scene.pdf_cover_view().is_some();
    assert!(app.scene.pdf_open() && !desk(&app), "{:?}", app.scene.said_text());
    press(&mut app, false);
    assert!(desk(&app), "the desk");
    press(&mut app, true);
    assert!(desk(&app), "a repeat doesn't close the desk");
}

/// A held ↓ in Ctrl+R moves row by row; a held palette toggle still
/// switches once.
#[test]
fn a_held_arrow_moves_row_by_row_and_a_held_palette_toggle_switches_once() {
    let (mut app, _dir) = runs_app("held-arrow", "alpha");
    let rows: Vec<String> = app.scene.review_rows().iter().map(|r| r.page.clone()).collect();
    walk_review_to(&mut app, &rows[0]);
    hold(&mut app, Key::Named(NamedKey::ArrowDown), KeyCode::ArrowDown, ModifiersState::empty(), 2);
    assert_eq!(review_chosen_page(&app).as_deref(), Some(rows[3].as_str()), "a press and two repeats: three rows down");
    tap_named(&mut app, NamedKey::Escape, KeyCode::Escape);
    // The press switches (or, on a theme with no pair, says why); its
    // repeats do neither again.
    let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
    let (t, physical) = (Key::Character("T".into()), winit::keyboard::PhysicalKey::Code(KeyCode::KeyT));
    let before = (app.scene.palette, app.scene.said_stamp());
    app.modifiers = ctrl_shift;
    app.key_press(Win::Main, &t, physical, None, false);
    let pressed = (app.scene.palette, app.scene.said_stamp());
    assert_ne!(pressed, before, "the press switches the palette or says why not");
    for _ in 0..3 {
        std::thread::sleep(std::time::Duration::from_millis(2));
        app.key_press(Win::Main, &t, physical, None, true);
    }
    assert_eq!((app.scene.palette, app.scene.said_stamp()), pressed, "its repeats change nothing: {:?}", app.scene.said_text());
}
