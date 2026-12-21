//! The welcome screen, one test per case, each through the path the real
//! start takes: `start_on` (what the window opens on), then
//! `App::starting`, keys through `App::key_press`, dictation through
//! `App::ime_commit`, the frame through `frame_of`, and the screen's
//! words read from what was drawn.

use super::*;
use super::welcome::{start_on, Start};
use crate::config::{self, LibraryFrom};
use crate::scene::welcome::{markdown_notes, Choice, Chosen, Why, MD_COUNT_CAP};
use delve::testdir::TestDir;
use winit::keyboard::{NativeKeyCode, PhysicalKey};

/// This thread's state folder (the remembered library's) is `dir` until
/// the guard drops.
struct StateHomeGuard;

impl StateHomeGuard {
    fn set(dir: &Path) -> StateHomeGuard {
        delve::state::set_home(Some(dir.to_path_buf()));
        StateHomeGuard
    }
}

impl Drop for StateHomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

/// A key as winit sends it to `key_press`, with `mods` held.
fn press(app: &mut App, key: Key, text: Option<&str>, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_press(Win::Main, &key, PhysicalKey::Unidentified(NativeKeyCode::Unidentified), text, false);
    app.modifiers = ModifiersState::empty();
}

fn named(app: &mut App, key: NamedKey) {
    press(app, Key::Named(key), None, ModifiersState::empty());
}

/// Typed, a key per character.
fn typed(app: &mut App, s: &str) {
    for ch in s.chars() {
        let one = ch.to_string();
        press(app, Key::Character(one.as_str().into()), Some(&one), ModifiersState::empty());
    }
}

fn ctrl(app: &mut App, c: &str) {
    press(app, Key::Character(c.into()), None, ModifiersState::CONTROL);
}

/// The box's text replaced by `s` (Ctrl+A, then typed).
fn retype(app: &mut App, s: &str) {
    ctrl(app, "a");
    named(app, NamedKey::Backspace);
    typed(app, s);
}

fn screen(app: &App) -> &crate::scene::welcome::Welcome {
    app.welcome().expect("the welcome screen has the window")
}

/// The window on `looked` (found by `from`), as `open` starts it, at 1440x900.
fn start(home: &Path, looked: &Path, from: LibraryFrom) -> App {
    let (start, _) = start_on(looked, from, home.join(".local/share/delve/library"), home.to_path_buf());
    let mut app = App::starting(start, true);
    app.scene.resize(1440.0, 900.0, 1.0);
    app
}

/// A frame as the window draws it.
fn frame(app: &mut App, gpu: &Gpu) -> Vec<crate::gpu::Quad> {
    frame_of(&mut app.scene, app.welcome.as_mut(), gpu, Instant::now())
}

/// A library at `dir` (pages/ with one page).
fn make_library(dir: &Path) {
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: A\nparents:\n  - library\n---\nA.\n").unwrap();
}

fn same(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
}

/// With no library found and nothing set, the window opens the welcome
/// screen, not an error, and it names the folder it looked in.
#[test]
fn no_library_opens_the_welcome_screen_naming_where_it_looked() {
    let home = TestDir::new("welcome-default");
    let _state = StateHomeGuard::set(&home.join("state"));
    let looked = home.join(".local/share/delve/library");
    let (start, _) = start_on(&looked, LibraryFrom::Default, looked.clone(), home.to_path_buf());
    let Start::Welcome(welcome) = start else { panic!("no library: the welcome screen, not an error") };
    assert_eq!(welcome.why(), Why::Default);
    assert_eq!(welcome.looked(), looked.as_path());
    let mut app = App::starting(Start::Welcome(welcome), true);
    assert!(app.welcome().is_some(), "the window's only view");
    let Some(gpu) = gpu() else { return };
    app.scene.resize(1440.0, 900.0, 1.0);
    frame(&mut app, &gpu);
    assert!(app.scene.drew("No library yet"), "it says why it stopped");
    assert!(app.scene.drew("~/.local/share/delve/library"), "and names where it looked");
    assert!(app.scene.drew("Create a new library") && app.scene.drew("Open a library"), "the choices");
    assert!(!app.scene.drew("Just changed") && !app.scene.drew("THIS LINK"), "no map, no side pane");
}

/// An explicit `--dir`, `DELVE_DIR` or `config.toml` folder that isn't a
/// library opens the welcome screen too, naming it; stderr still gets
/// today's "no library found".
#[test]
fn an_explicit_folder_that_isnt_a_library_opens_the_welcome_screen_and_says_so_on_stderr() {
    let home = TestDir::new("welcome-explicit");
    let _state = StateHomeGuard::set(&home.join("state"));
    let given = home.join("notes");
    std::fs::create_dir_all(&given).unwrap();
    for (from, word) in [(LibraryFrom::Flag, "--dir"), (LibraryFrom::Env, "DELVE_DIR"), (LibraryFrom::Config, "config.toml")] {
        let (start, said) = start_on(&given, from, home.join("default"), home.to_path_buf());
        let Start::Welcome(welcome) = start else { panic!("{word}: the welcome screen") };
        assert_eq!(welcome.why(), Why::Set(word));
        assert_eq!(welcome.looked(), given.as_path());
        let said = said.expect("stderr gets today's message");
        assert_eq!(said, check_library_dir(&given).unwrap_err());
        assert!(said.contains("no library found at"), "{said}");
    }
    let mut app = start(&home, &given, LibraryFrom::Flag);
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    assert!(app.scene.drew("No library at that folder"));
    assert!(app.scene.drew("~/notes"), "names the folder");
}

/// The CLI keeps today's error: `delve --dir NONE --dry-run` (the window's
/// command, without a window) fails with "no library found".
#[test]
fn the_cli_keeps_todays_no_library_error() {
    let home = TestDir::new("welcome-cli");
    let missing = home.join("none");
    let args: Vec<String> = ["--dir", missing.to_str().unwrap(), "--dry-run"].iter().map(|s| s.to_string()).collect();
    let options = crate::cli::parse(&args).unwrap();
    let err = super::open(&options).unwrap_err();
    assert!(err.contains("no library found at"), "{err}");
    assert!(!missing.exists(), "nothing made");
}

/// Create: the box starts at the default library folder; Enter makes the
/// library there with `init_library` (git on), then the window shows its
/// map centred on `library`.
#[test]
fn create_makes_the_library_in_the_default_folder_and_opens_its_map() {
    let home = TestDir::new("welcome-create");
    let _state = StateHomeGuard::set(&home.join("state"));
    let target = home.join(".local/share/delve/library");
    let mut app = start(&home, &target, LibraryFrom::Default);
    assert_eq!(screen(&app).picked(), Choice::Create, "Create is picked first");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Create));
    assert_eq!(screen(&app).text(), "~/.local/share/delve/library", "the box starts at the default folder");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("~/.local/share/delve/library") && app.scene.drew("Folder for the new library"));
    }
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "the library opened in place");
    assert!(target.join("README.md").is_file() && target.join("pages/home.md").is_file() && target.join("pages/getting-started.md").is_file() && target.join("FORMAT.md").is_file());
    assert!(target.join(".git").is_dir(), "git on");
    assert!(same(&app.scene.dir, &target));
    assert_eq!(app.scene.focus, "home", "centred on home");
    // And the window draws that map: the starter page as a card under it.
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    assert!(app.scene.drew("Getting started"), "the new library's map is drawn");
    assert!(!app.scene.drew("Create a new library"), "the welcome screen is gone");
}

/// Create on a folder that already holds a library refuses with init's
/// words, in the screen's message line, and writes nothing.
#[test]
fn create_on_a_library_refuses_with_inits_words_and_writes_nothing() {
    let home = TestDir::new("welcome-create-refused");
    let _state = StateHomeGuard::set(&home.join("state"));
    let existing = home.join("lib");
    std::fs::create_dir_all(&existing).unwrap();
    std::fs::write(existing.join("README.md"), "# Mine\n").unwrap();
    let listing = |d: &Path| -> Vec<String> { std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect() };
    let before = listing(&existing);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, existing.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let said = screen(&app).message().expect("a message line").to_string();
    let init = crate::cli::init::init_library(&existing, true).unwrap_err();
    assert!(said.contains(&init), "init's words: {said}");
    assert_eq!(screen(&app).box_open(), Some(Choice::Create), "stays on the screen");
    assert_eq!(listing(&existing), before, "nothing written");
    assert_eq!(std::fs::read_to_string(existing.join("README.md")).unwrap(), "# Mine\n");
}

/// Open: a library opens; a folder that isn't one says why and stays; a
/// missing folder says "doesn't exist"; a bare README.md isn't enough
/// (the stricter rule), and a folder of Markdown notes says how many and
/// that importing them comes next.
#[test]
fn open_checks_the_folder_with_the_stricter_rule() {
    let home = TestDir::new("welcome-open");
    let _state = StateHomeGuard::set(&home.join("state"));
    let plain = home.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let readme_only = home.join("vault");
    std::fs::create_dir_all(readme_only.join("Daily")).unwrap();
    std::fs::write(readme_only.join("README.md"), "# Vault\n").unwrap();
    std::fs::write(readme_only.join("one.md"), "One").unwrap();
    std::fs::write(readme_only.join("Daily/two.md"), "Two").unwrap();
    std::fs::write(readme_only.join("Daily/pic.png"), "x").unwrap();
    let lib = home.join("lib");
    make_library(&lib);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Open));
    // A folder with no pages/.
    retype(&mut app, plain.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let said = screen(&app).message().expect("why").to_string();
    assert!(said.contains("Not a library") && said.contains("pages/"), "{said}");
    assert!(!said.contains("Markdown"), "no notes in it: {said}");
    // A folder that isn't there.
    retype(&mut app, home.join("gone").to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let said = screen(&app).message().expect("why").to_string();
    assert!(said.contains("doesn't exist") && !said.contains("pages/"), "{said}");
    // A vault with a root README.md and notes: refused, its notes counted.
    retype(&mut app, readme_only.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let said = screen(&app).message().expect("why").to_string();
    assert!(said.contains("Not a library"), "a bare README.md isn't a library here: {said}");
    assert!(said.contains("3 Markdown notes") && said.contains("Import (4)"), "6c offers Import: {said}");
    assert_eq!(screen(&app).box_open(), Some(Choice::Open), "stays on the screen");
    // A library opens.
    retype(&mut app, lib.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    assert!(same(&app.scene.dir, &lib));
}

/// Tab in the path box completes a folder name: a unique match fills it,
/// several list up to 5 below the box; Tab again moves the highlight;
/// Enter opens the highlighted one, or the typed path with none.
#[test]
fn tab_completes_and_enter_opens_the_highlighted_match() {
    let home = TestDir::new("welcome-tab");
    let _state = StateHomeGuard::set(&home.join("state"));
    let base = home.join("Documents");
    make_library(&base.join("Observations"));
    std::fs::create_dir_all(base.join("Obsidian Vault")).unwrap();
    std::fs::create_dir_all(base.join("Other")).unwrap();
    for i in 1..=7 {
        std::fs::create_dir_all(base.join(format!("a{i}"))).unwrap();
    }
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    // A unique match fills the box.
    retype(&mut app, "~/Documents/Oth");
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).text(), "~/Documents/Other/");
    assert!(screen(&app).completions().is_empty());
    // Up to 5 listed.
    retype(&mut app, "~/Documents/a");
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).completions().len(), 5, "{:?}", screen(&app).completions());
    // Two: the common part filled, both listed, none highlighted yet.
    retype(&mut app, "~/Documents/Ob");
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).text(), "~/Documents/Obs");
    assert_eq!(screen(&app).completions(), ["~/Documents/Observations/", "~/Documents/Obsidian Vault/"]);
    assert_eq!(screen(&app).highlighted(), None);
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("~/Documents/Obsidian Vault/"), "listed below the box");
    }
    // Enter with none highlighted opens the typed path (not there).
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).message().is_some_and(|m| m.contains("doesn't exist")), "{:?}", screen(&app).message());
    // Tab moves the highlight, round.
    retype(&mut app, "~/Documents/Ob");
    named(&mut app, NamedKey::Tab);
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).highlighted(), Some(0));
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).highlighted(), Some(1));
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).highlighted(), Some(0), "round to the first");
    // Enter opens the highlighted one.
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Observations is a library: it opened");
    assert!(same(&app.scene.dir, &base.join("Observations")));
}

/// "Choose folder…" (Ctrl+O in the box, or its button) asks the folder
/// dialog through one platform function, here a fake: a pick fills the
/// box and opens it; a cancel leaves the box as it was; with no dialog,
/// the screen says so and the box still works.
#[test]
fn choose_folder_asks_the_dialog_and_takes_its_answer() {
    let home = TestDir::new("welcome-dialog");
    let _state = StateHomeGuard::set(&home.join("state"));
    let lib = home.join("lib");
    make_library(&lib);
    let answer = std::rc::Rc::new(std::cell::RefCell::new(Chosen::Cancelled));
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    {
        let (answer, asked) = (answer.clone(), asked.clone());
        app.chooser = Box::new(move |_start, done| {
            asked.set(asked.get() + 1);
            done(answer.borrow().clone());
        });
    }
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/somewhere");
    // Cancelled: the box as it was.
    ctrl(&mut app, "o");
    assert_eq!(asked.get(), 1, "Ctrl+O asked the dialog");
    app.poll_chosen();
    assert_eq!(screen(&app).text(), "~/somewhere");
    assert_eq!(screen(&app).box_open(), Some(Choice::Open));
    // No dialog here: said, and the box still takes typing.
    *answer.borrow_mut() = Chosen::NoDialog;
    ctrl(&mut app, "o");
    app.poll_chosen();
    assert!(screen(&app).message().is_some_and(|m| m.contains("No folder dialog")), "{:?}", screen(&app).message());
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("No folder dialog on this desktop."), "the screen says so");
        assert!(app.scene.drew("No folder dialog here"), "and so does the button");
    }
    typed(&mut app, "x");
    assert_eq!(screen(&app).text(), "~/somewherex", "the box still works");
    // The Choose folder… button asks it too, on a click.
    *answer.borrow_mut() = Chosen::Cancelled;
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        let button = screen(&app).choose_rect().expect("the Choose folder button drawn");
        app.cursor = (button.x + button.w / 2.0, button.y + button.h / 2.0);
        let before = asked.get();
        app.mouse_down();
        app.mouse_up();
        app.poll_chosen();
        assert_eq!(asked.get(), before + 1, "a click on Choose folder… asked the dialog");
        assert_eq!(screen(&app).text(), "~/somewherex", "cancelled: the box as it was");
    }
    // Picked: fills the box and opens it.
    *answer.borrow_mut() = Chosen::Picked(lib.clone());
    ctrl(&mut app, "o");
    app.poll_chosen();
    assert!(app.welcome().is_none(), "opened");
    assert!(same(&app.scene.dir, &lib));
}

/// After Create or Open, the folder is remembered: the next start with
/// nothing set opens it straight away, and the CLI's default is it too.
#[test]
fn the_picked_library_is_remembered_for_the_next_start_and_the_cli() {
    let home = TestDir::new("welcome-remember");
    let _state = StateHomeGuard::set(&home.join("state"));
    let lib = home.join("lib");
    make_library(&lib);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, lib.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    let kept = config::read_remembered(&config::remembered_file()).expect("remembered");
    assert!(same(&kept, &lib), "{}", kept.display());
    assert_eq!(config::remembered_file(), home.join("state/delve/library"), "beside settings, in the state folder");
    // The next start, nothing set, from a plain folder.
    let plain = home.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let (dir, from) = config::Config::default().library_dir_from(None, None, Some(&plain), Some(&kept), None, &home);
    assert_eq!((dir.as_path(), from), (kept.as_path(), LibraryFrom::Remembered));
    let (next, _) = start_on(&dir, from, home.join("default"), home.to_path_buf());
    assert!(matches!(next, Start::Library(ref d) if same(d, &lib)), "opens it straight away");
    assert_eq!(config::Config::default().resolve_library_dir(None, Some(&plain), Some(&kept), None, &home), kept, "the CLI's default library");
    // Create remembers too.
    let made = home.join("made");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, made.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    assert!(config::read_remembered(&config::remembered_file()).is_some_and(|k| same(&k, &made)));
}

/// A remembered folder that's gone gives the welcome screen, naming it.
#[test]
fn a_remembered_library_thats_gone_gives_the_welcome_screen() {
    let home = TestDir::new("welcome-gone");
    let _state = StateHomeGuard::set(&home.join("state"));
    let gone = home.join("Delve library");
    let (start, _) = start_on(&gone, LibraryFrom::Remembered, home.join("default"), home.to_path_buf());
    let Start::Welcome(welcome) = start else { panic!("gone: the welcome screen, not an error") };
    assert_eq!(welcome.why(), Why::Gone);
    assert_eq!(welcome.looked(), gone.as_path());
    let mut app = App::starting(Start::Welcome(welcome), true);
    let Some(gpu) = gpu() else { return };
    app.scene.resize(1440.0, 900.0, 1.0);
    frame(&mut app, &gpu);
    assert!(app.scene.drew("Your last library isn't there"));
    assert!(app.scene.drew("~/Delve library"), "names it");
}

/// The path box takes dictation (`Ime::Commit`) and the shared
/// `TextInput` keys: the caret, Ctrl+A, Home and End, paste.
#[test]
fn the_path_box_takes_dictation_and_the_text_input_keys() {
    let home = TestDir::new("welcome-ime");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    ctrl(&mut app, "a");
    named(&mut app, NamedKey::Backspace);
    assert_eq!(screen(&app).text(), "");
    app.ime_commit("~/Documents");
    assert_eq!(screen(&app).text(), "~/Documents", "a dictation commit lands in the box");
    named(&mut app, NamedKey::Home);
    assert_eq!(screen(&app).input().cursor(), 0);
    typed(&mut app, "x");
    assert_eq!(screen(&app).text(), "x~/Documents", "typed at the caret");
    named(&mut app, NamedKey::End);
    app.ime_commit("/Notes");
    assert_eq!(screen(&app).text(), "x~/Documents/Notes");
    named(&mut app, NamedKey::ArrowLeft);
    assert_eq!(screen(&app).input().cursor(), "x~/Documents/Note".len(), "the caret moves");
    ctrl(&mut app, "a");
    typed(&mut app, "y");
    assert_eq!(screen(&app).text(), "y", "Ctrl+A then typing replaces it");
    // Paste: the shared box's Ctrl+V, from the clipboard.
    let mut welcome = app.welcome.take().unwrap();
    welcome.key(&Key::Character("v".into()), None, true, false, &|| Some("/pasted/path".to_string()));
    assert_eq!(welcome.text(), "y/pasted/path");
    app.welcome = Some(welcome);
    // Create's box takes dictation too.
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Create));
    ctrl(&mut app, "a");
    named(&mut app, NamedKey::Backspace);
    app.ime_commit("~/Research");
    assert_eq!(screen(&app).text(), "~/Research", "a dictation commit lands in Create's box");
}

/// Keys: ↑↓ or 1–4 pick a choice, Enter opens it, Esc goes back from a box
/// to the choices; a click does the same. (Sample and Import said "Comes
/// next" until 6c, which makes them work: `welcome_6c_tests.rs`.)
#[test]
fn keys_and_clicks_pick_open_and_go_back() {
    let home = TestDir::new("welcome-keys");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(screen(&app).picked(), Choice::Open);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(screen(&app).picked(), Choice::Import, "stops at the last");
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(screen(&app).picked(), Choice::Sample);
    for (digit, choice) in [("1", Choice::Create), ("2", Choice::Open), ("3", Choice::Sample), ("4", Choice::Import)] {
        typed(&mut app, digit);
        assert_eq!(screen(&app).picked(), choice);
        assert_eq!(screen(&app).box_open(), None, "a digit picks; Enter opens");
    }
    // A key the map knows does nothing here.
    let focus = app.scene.focus.clone();
    typed(&mut app, "l");
    assert_eq!(app.scene.focus, focus);
    // Import, then Sample: their boxes open, and Esc goes back.
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Import));
    named(&mut app, NamedKey::Escape);
    assert_eq!(screen(&app).box_open(), None, "Esc: back to the choices");
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Sample));
    named(&mut app, NamedKey::Escape);
    assert_eq!(screen(&app).box_open(), None);
    // Open's box, then Esc from the box.
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Open));
    typed(&mut app, "lt=");
    assert!(screen(&app).text().ends_with("lt="), "map keys type in the box");
    named(&mut app, NamedKey::Escape);
    assert_eq!(screen(&app).box_open(), None);
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    // A click on a row picks it and opens its box.
    let row = screen(&app).row_rect(Choice::Create).expect("drawn");
    app.cursor = (row.x + row.w / 2.0, row.y + row.h / 2.0);
    app.mouse_down();
    app.mouse_up();
    assert_eq!(screen(&app).box_open(), Some(Choice::Create), "a click is Enter on that row");
}

/// The fold (item 1): with a box open in a 560x480 window, its button and
/// its message line are drawn whole, and the name and tagline hide.
#[test]
fn a_small_window_folds_so_the_boxs_button_and_message_show() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-small");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = home.join("Documents/Obsidian Vault");
    std::fs::create_dir_all(&vault).unwrap();
    for i in 0..4 {
        std::fs::write(vault.join(format!("n{i}.md")), "x").unwrap();
    }
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/Documents/Obsidian Vault");
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).message().is_some(), "refused, with notes counted");
    frame(&mut app, &gpu);
    let inside = |r: crate::plex::Rect| r.x >= 0.0 && r.y >= 0.0 && r.right() <= 560.0 && r.bottom() <= 480.0;
    let button = screen(&app).button_rect().expect("the box's button drawn");
    let message = screen(&app).message_rect().expect("the message line drawn");
    assert!(inside(button), "button whole: {button:?}");
    assert!(inside(message), "message whole: {message:?}");
    assert!(!app.scene.drew("Follow a research thread"), "the tagline hides");
    // Create's box too.
    named(&mut app, NamedKey::Escape);
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    frame(&mut app, &gpu);
    let button = screen(&app).button_rect().expect("Create drawn");
    assert!(inside(button), "Create whole: {button:?}");
}

/// The longest path: 300 characters in the box at 560x480 stay inside it
/// (it scrolls to the caret), on what's drawn.
#[test]
fn a_300_character_path_stays_inside_the_box() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-long");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    ctrl(&mut app, "a");
    named(&mut app, NamedKey::Backspace);
    let long: String = "folder/".repeat(43)[..300].to_string();
    app.ime_commit(&long);
    assert_eq!(screen(&app).text().chars().count(), 300);
    let quads = frame(&mut app, &gpu);
    let input = screen(&app).input_rect().expect("the box drawn");
    assert!(input.x >= 0.0 && input.right() <= 560.0, "the box fits the window: {input:?}");
    assert!(screen(&app).input().scroll_x() > 0.0, "scrolled to the caret");
    let clipped: Vec<_> = quads.iter().filter_map(|q| q.picture.as_ref().and(q.clip)).collect();
    assert!(!clipped.is_empty(), "the path's text is clipped");
    for [x, _, w, _] in clipped {
        assert!(x >= input.x - 0.5 && x + w <= input.right() + 0.5, "inside the box: {x}+{w} vs {input:?}");
    }
}

/// A repeat of a held key, as winit sends it to `key_press`.
fn held(app: &mut App, key: Key, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_press(Win::Main, &key, PhysicalKey::Unidentified(NativeKeyCode::Unidentified), None, true);
    app.modifiers = ModifiersState::empty();
}

/// A held Enter acts once: its repeats never make the library the box
/// was opened for, nor does a held Esc or Ctrl+O act again. Editing keys
/// still repeat.
#[test]
fn a_held_enter_esc_or_ctrl_o_acts_once_and_never_writes() {
    let home = TestDir::new("welcome-held");
    let _state = StateHomeGuard::set(&home.join("state"));
    let target = home.join(".local/share/delve/library");
    let mut app = start(&home, &target, LibraryFrom::Default);
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    {
        let asked = asked.clone();
        app.chooser = Box::new(move |_start, done| {
            asked.set(asked.get() + 1);
            done(Chosen::Cancelled);
        });
    }
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Create), "the press opens the box");
    for _ in 0..3 {
        held(&mut app, Key::Named(NamedKey::Enter), ModifiersState::empty());
    }
    assert!(app.welcome().is_some() && screen(&app).box_open() == Some(Choice::Create), "the repeats don't act");
    assert!(!target.exists(), "nothing written");
    held(&mut app, Key::Named(NamedKey::Escape), ModifiersState::empty());
    assert_eq!(screen(&app).box_open(), Some(Choice::Create), "a repeated Esc doesn't close the box");
    held(&mut app, Key::Character("o".into()), ModifiersState::CONTROL);
    assert_eq!(asked.get(), 0, "a repeated Ctrl+O doesn't ask the dialog");
    let len = screen(&app).text().len();
    held(&mut app, Key::Named(NamedKey::Backspace), ModifiersState::empty());
    held(&mut app, Key::Named(NamedKey::Backspace), ModifiersState::empty());
    assert_eq!(screen(&app).text().len(), len - 2, "a held Backspace still repeats");
}

/// This thread's IPC sockets live in `dir` until the guard drops.
struct IpcBaseGuard;

impl IpcBaseGuard {
    fn set(dir: &Path) -> IpcBaseGuard {
        ipc::set_test_base(Some(dir.to_path_buf()));
        IpcBaseGuard
    }
}

impl Drop for IpcBaseGuard {
    fn drop(&mut self) {
        ipc::set_test_base(None);
    }
}

/// Opening a library another Delve window already has raises that
/// window, as `open` does, and this one stays on the welcome screen
/// saying so: two windows never sync the same library.
#[cfg(unix)]
#[test]
fn opening_a_library_another_window_has_raises_that_window_and_stays() {
    let home = TestDir::new("welcome-ipc");
    let _state = StateHomeGuard::set(&home.join("state"));
    let _ipc = IpcBaseGuard::set(&home.join("ipc"));
    let lib = home.join("lib");
    make_library(&lib);
    let (tx, rx) = std::sync::mpsc::channel();
    let _other = ipc::IpcServer::bind_in(&home.join("ipc"), &lib, move |req| {
        let _ = tx.send(matches!(req, ipc::IpcRequest::Raise));
    })
    .unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, lib.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true), "the other window was raised");
    assert!(app.welcome().is_some(), "this window stays on the welcome screen");
    assert!(screen(&app).message().is_some_and(|m| m.contains("already open in another Delve window")), "{:?}", screen(&app).message());
    assert!(config::read_remembered(&config::remembered_file()).is_none(), "nothing remembered from here");
}

/// A library that can't be remembered still opens, and Just changed says
/// why the next start won't find it.
#[test]
fn a_library_that_cant_be_remembered_says_so_after_opening() {
    let home = TestDir::new("welcome-unremembered");
    // The state folder is a file, so the remembered file can't be written.
    std::fs::write(home.join("state"), "").unwrap();
    let _state = StateHomeGuard::set(&home.join("state"));
    let lib = home.join("lib");
    make_library(&lib);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, lib.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "it still opens");
    let said = app.scene.said_text().unwrap_or_default().to_string();
    assert!(said.contains("won't open it next time"), "Just changed says so: {said:?}");
}

/// Tab clears a message about what the box held before.
#[test]
fn tab_clears_a_message_about_the_text_before() {
    let home = TestDir::new("welcome-tab-message");
    let _state = StateHomeGuard::set(&home.join("state"));
    std::fs::create_dir_all(home.join("Documents")).unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/Doc");
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).message().is_some_and(|m| m.contains("~/Doc")), "{:?}", screen(&app).message());
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).text(), "~/Documents/");
    assert_eq!(screen(&app).message(), None, "the old message went with the old text");
}

/// A refused folder's notes are counted, stopping at a cap.
#[test]
fn markdown_notes_are_counted_up_to_a_cap() {
    let home = TestDir::new("welcome-count");
    std::fs::create_dir_all(home.join("a/b")).unwrap();
    std::fs::create_dir_all(home.join(".obsidian")).unwrap();
    for name in ["1.md", "2.md", "a/3.md", "a/b/4.md", "a/b/5.MD", "x.txt", ".obsidian/hidden.md"] {
        std::fs::write(home.join(name), "x").unwrap();
    }
    assert_eq!(markdown_notes(&home, 100), (5, false), "every .md below, hidden folders skipped");
    assert_eq!(markdown_notes(&home, 3), (3, true), "stops at the cap");
    const { assert!(MD_COUNT_CAP >= 1000, "a cap that names a big vault") };
}

// 6c: Try the sample, Import, and Create asking first.
#[path = "welcome_6c_tests.rs"]
mod sample_import;

// 10.9c: Sample library picker (Digital Gardens default + Cybernetics).
#[path = "welcome_sample_tests.rs"]
mod welcome_sample;
