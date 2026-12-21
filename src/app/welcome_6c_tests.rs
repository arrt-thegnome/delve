//! The welcome screen's Try the sample and Import, and Create asking first
//! on a folder that isn't empty. One test per case, through the path
//! `welcome_tests` take (`start_on`, `App::starting`, keys through
//! `App::key_press`, the frame through `frame_of`, the words from what was
//! drawn). A child of `welcome_tests`, so it shares its helpers.

use super::*;
use crate::scene::welcome::Field;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

/// A folder dropped as a file manager sends it (winit 0.31's drop): its
/// `text/uri-list`, spaces escaped.
pub(super) fn uri_list(path: &Path) -> String {
    format!("file://{}\r\n", path.display().to_string().replace('%', "%25").replace(' ', "%20"))
}

/// Every file below `dir` (hidden ones too), by its path there: its bytes.
fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

/// Every file and folder below `dir`, each path with its bytes' hash.
fn hashed(dir: &Path) -> BTreeMap<String, u64> {
    let mut out: BTreeMap<String, u64> = files_in(dir)
        .into_iter()
        .map(|(rel, bytes)| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            bytes.hash(&mut h);
            (rel, h.finish())
        })
        .collect();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            if entry.file_type().unwrap().is_dir() {
                out.insert(format!("{}/", entry.path().strip_prefix(dir).unwrap().display()), 0);
                folders.push(entry.path());
            }
        }
    }
    out
}

/// `from` copied to `to`, every file and folder.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// 6a's fixture vault, copied into `dir`.
fn fixture_vault(dir: &Path) -> PathBuf {
    let vault = dir.join("Documents/Obsidian Vault");
    copy_tree(&Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/import-vault"), &vault);
    vault
}

/// The import the window started, finished and taken in.
fn wait_import(app: &mut App) {
    let until = Instant::now() + std::time::Duration::from_secs(60);
    while !app.poll_import() {
        assert!(Instant::now() < until, "the import never finished");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Import's box, open, from the choices.
fn open_import(app: &mut App) {
    typed(app, "4");
    named(app, NamedKey::Enter);
    assert_eq!(screen(app).box_open(), Some(Choice::Import));
}

/// The sample the binary carries is exactly `examples/sample-library`,
/// every file, byte for byte; its FORMAT.md is Delve's own, so `delve
/// scan` on a copy has nothing to warn about.
#[test]
fn the_embedded_sample_is_exactly_examples_sample_library() {
    let on_disk = files_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample-library"));
    let embedded: BTreeMap<String, Vec<u8>> = delve::sample::FILES.iter().map(|(rel, text)| (rel.to_string(), text.as_bytes().to_vec())).collect();
    assert_eq!(embedded.keys().collect::<Vec<_>>(), on_disk.keys().collect::<Vec<_>>(), "every file of examples/sample-library is embedded, and only those");
    for (rel, bytes) in &on_disk {
        assert!(embedded[rel] == *bytes, "{rel}: embedded byte for byte");
    }
    assert_eq!(on_disk.len(), 15, "README.md, FORMAT.md and thirteen pages");
    assert!(on_disk["FORMAT.md"] == graph::FORMAT.as_bytes(), "the sample's FORMAT.md is Delve's");
}

/// Try the sample copies it to `$XDG_DATA_HOME/delve/sample-library` (the
/// Create box's default folder's sibling) and opens it, centred on
/// `library`; `delve scan` on the copy finds no problems.
#[test]
fn try_the_sample_copies_it_and_opens_it_centred_on_library() {
    let home = TestDir::new("welcome-sample");
    let _state = StateHomeGuard::set(&home.join("state"));
    let copy = home.join(".local/share/delve/sample-library");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Sample));
    named(&mut app, NamedKey::ArrowRight);
    assert!(screen(&app).message().is_none(), "no message: {:?}", screen(&app).message());
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("~/.local/share/delve/sample-library"), "says where it copies to");
        assert!(app.scene.drew("Open Cybernetics"), "its button");
    }
    assert!(!copy.exists(), "nothing copied before Enter");
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "the sample opened in place");
    assert!(same(&app.scene.dir, &copy));
    assert_eq!(app.scene.focus, graph::ROOT, "centred on library");
    let on_disk = files_in(&copy);
    let embedded: BTreeMap<String, Vec<u8>> = delve::sample::FILES.iter().map(|(rel, text)| (rel.to_string(), text.as_bytes().to_vec())).collect();
    assert!(on_disk == embedded, "the copy is the sample, every file");
    // `delve scan` on the copy: no problems.
    let args: Vec<String> = ["scan", "--dir", copy.to_str().unwrap()].iter().map(|s| s.to_string()).collect();
    let options = crate::cli::parse(&args).unwrap();
    assert_eq!(crate::cli::read::scan(&options), Ok(true));
    let loaded = graph::load(&copy);
    assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
    assert_eq!(loaded.thoughts.len(), 14, "library and its thirteen pages");
    // Its root page holds wherever the copy lives: it names no repo path.
    let readme = std::fs::read_to_string(copy.join("README.md")).unwrap();
    assert!(!readme.contains("examples/sample-library"), "the copy's README names the repo's folder: {readme}");
    assert!(readme.contains("Try the sample"), "it says where it comes from: {readme}");
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    assert!(app.scene.drew("Cybernetics"), "the sample's map is drawn");
}

/// Try the sample when its folder is already there opens it as it is:
/// a page changed and a page added there stay.
#[test]
fn try_the_sample_again_opens_the_copy_as_it_is() {
    let home = TestDir::new("welcome-sample-again");
    let _state = StateHomeGuard::set(&home.join("state"));
    let copy = home.join(".local/share/delve/sample-library");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "copied and opened");
    // The user's changes to it.
    let changed = copy.join("pages/cybernetics.md");
    let mine = std::fs::read_to_string(&changed).unwrap().replace("The mid-20th-century study", "My note on the study");
    std::fs::write(&changed, &mine).unwrap();
    std::fs::write(copy.join("pages/mine.md"), "---\ntitle: Mine\nparents:\n  - library\n---\nMine.\n").unwrap();
    std::fs::remove_file(copy.join("pages/norbert-wiener.md")).unwrap();
    let before = files_in(&copy);
    // The next start: Try the sample again.
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "opened");
    assert!(same(&app.scene.dir, &copy));
    assert!(files_in(&copy) == before, "nothing overwritten, nothing put back");
    assert_eq!(std::fs::read_to_string(&changed).unwrap(), mine);
}

/// Import's first box takes the source folder: typed (or dictated), by
/// "Choose folder…" (the dialog's fake), completed by Tab, or dropped.
/// The second box starts at `<source>-delve` beside it. ↑↓ move between
/// them, Enter in the first moves to the second, Enter there runs
/// `delve::import`.
#[test]
fn import_takes_the_source_folder_and_enter_runs_delve_import() {
    let home = TestDir::new("welcome-import-boxes");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let other = home.join("Notes");
    std::fs::create_dir_all(&other).unwrap();
    let answer = std::rc::Rc::new(std::cell::RefCell::new(Chosen::Picked(vault.clone())));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    {
        let answer = answer.clone();
        app.chooser = Box::new(move |_start, done| done(answer.borrow().clone()));
    }
    open_import(&mut app);
    assert_eq!(screen(&app).field(), Field::Source, "the first box has the keys");
    assert!(screen(&app).wants_ime(), "it takes dictation");
    // Dictated, then the second box follows.
    app.ime_commit("~/Notes");
    assert_eq!(screen(&app).source_text(), "~/Notes");
    assert_eq!(screen(&app).dest_text(), "~/Notes-delve", "beside it");
    // Tab completes the source.
    retype(&mut app, "~/Documents/Obs");
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).source_text(), "~/Documents/Obsidian Vault/");
    assert_eq!(screen(&app).dest_text(), "~/Documents/Obsidian Vault-delve", "follows, without the slash");
    // Choose folder… fills it through the dialog, and imports nothing yet.
    retype(&mut app, "~/somewhere");
    ctrl(&mut app, "o");
    app.poll_chosen();
    assert_eq!(screen(&app).source_text(), "~/Documents/Obsidian Vault");
    assert_eq!(screen(&app).dest_text(), "~/Documents/Obsidian Vault-delve");
    assert_eq!(screen(&app).box_open(), Some(Choice::Import), "still the box");
    assert!(!home.join("Documents/Obsidian Vault-delve").exists(), "nothing made yet");
    // A dropped folder fills it.
    app.welcome_dropped_list(&uri_list(&other));
    assert_eq!(screen(&app).source_text(), "~/Notes");
    assert_eq!(screen(&app).dest_text(), "~/Notes-delve");
    // ↓ and ↑ move between the boxes; typing goes to the one with the keys.
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(screen(&app).field(), Field::Dest);
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(screen(&app).field(), Field::Source);
    // Back to the vault; the second box, changed by hand, stays as typed.
    retype(&mut app, vault.to_str().unwrap());
    let dest = home.join("Mine-delve");
    named(&mut app, NamedKey::ArrowDown);
    retype(&mut app, "~/Mine-delve");
    assert_eq!(screen(&app).source_text(), vault.to_str().unwrap(), "typing went to the second box");
    named(&mut app, NamedKey::ArrowUp);
    typed(&mut app, "/");
    assert_eq!(screen(&app).dest_text(), "~/Mine-delve", "a box changed by hand doesn't follow");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("Notes folder (read only, never changed)") && app.scene.drew("New library"), "both boxes' labels");
        assert!(app.scene.drew("~/Mine-delve"), "the second box drawn");
    }
    // Enter in the first box moves to the second; Enter there imports.
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).field(), Field::Dest, "Enter moves to New library");
    assert!(!dest.exists(), "nothing made yet");
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert!(screen(&app).report().is_some(), "the report shows: {:?}", screen(&app).message());
    // What the window made is what `delve::import` makes.
    let direct = home.join("direct");
    delve::import::import(&vault, &direct, false, false).unwrap();
    assert!(files_in(&dest.join("pages")) == files_in(&direct.join("pages")), "the same pages as delve::import");
    assert!(dest.join(".git").is_dir(), "with git, as `delve import`");
}

/// After an import, the screen shows its report (pages, folders, links
/// made, links missing, files skipped), and Enter opens the new library.
#[test]
fn after_an_import_the_report_shows_and_enter_opens_the_new_library() {
    let home = TestDir::new("welcome-import-report");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let dest = home.join("Documents/Obsidian Vault-delve");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    let report = screen(&app).report().expect("the report").clone();
    assert_eq!((report.pages, report.notes, report.folders, report.links_made), (14, 12, 3, 10));
    assert_eq!(screen(&app).box_open(), Some(Choice::Import), "on the welcome screen, unopened");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        for words in ["Imported", "~/Documents/Obsidian Vault-delve", "Pages", "14 from 12 notes and 3 folders", "Links made", "10 jumps", "Links to no note", "Missing Page", "Files skipped", "Reading/old-letter.md", "Open it"] {
            assert!(app.scene.drew(words), "the report says {words:?}");
        }
    }
    assert!(!screen(&app).wants_ime(), "no box takes typing under the report");
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Enter opened the new library");
    assert!(same(&app.scene.dir, &dest));
    assert_eq!(app.scene.focus, "home");
    // Esc from a report goes back, the library kept on disk, unopened.
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::ArrowDown);
    retype(&mut app, "~/second");
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    named(&mut app, NamedKey::Escape);
    assert_eq!(screen(&app).box_open(), None, "back to the choices");
    assert!(home.join("second/pages").is_dir(), "kept on disk");
}

/// An import that fails says why on the screen, writes nothing, and keeps
/// both boxes as typed: the destination already a library, the source not
/// a folder, the source unreadable.
#[test]
fn a_failed_import_says_why_writes_nothing_and_keeps_both_boxes() {
    let home = TestDir::new("welcome-import-fails");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let lib = home.join("lib");
    make_library(&lib);
    let file = home.join("a-file.md");
    std::fs::write(&file, "# Not a folder\n").unwrap();
    let locked = home.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("note.md"), "# Note\n").unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    let run = |app: &mut App, src: &str, dest: &str| -> String {
        named(app, NamedKey::ArrowUp);
        retype(app, src);
        named(app, NamedKey::ArrowDown);
        retype(app, dest);
        named(app, NamedKey::Enter);
        wait_import(app);
        assert!(screen(app).report().is_none(), "no report");
        assert_eq!(screen(app).box_open(), Some(Choice::Import), "stays on the box");
        assert_eq!((screen(app).source_text(), screen(app).dest_text()), (src, dest), "both boxes as typed");
        assert!(screen(app).message().is_some(), "says why");
        // What it says, as drawn (the saved message when there's no GPU).
        match gpu() {
            Some(gpu) => {
                frame(app, &gpu);
                let drawn = app.scene.drawn_text();
                assert!(drawn.contains("Can't import:"), "{drawn}");
                drawn
            }
            None => screen(app).message().unwrap(),
        }
    };
    // The destination is already a library.
    let before = hashed(&lib);
    let said = run(&mut app, vault.to_str().unwrap(), lib.to_str().unwrap());
    assert!(said.contains("already has a library"), "{said}");
    assert_eq!(hashed(&lib), before, "nothing written");
    // The source isn't a folder.
    let said = run(&mut app, file.to_str().unwrap(), "~/from-file");
    assert!(said.contains("not a folder"), "{said}");
    assert!(!home.join("from-file").exists(), "nothing written");
    // The source can't be read.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&locked).is_err() {
            let said = run(&mut app, locked.to_str().unwrap(), "~/from-locked");
            assert!(said.contains("can't read"), "{said}");
            assert!(!home.join("from-locked").exists(), "nothing written");
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// The source folder is the same after an import from the window: every
/// file's bytes hashed before and after, every folder listed.
#[test]
fn the_source_folder_is_unchanged_after_an_import() {
    let home = TestDir::new("welcome-import-unchanged");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let before = hashed(&vault);
    assert!(before.len() > 15, "the whole fixture: {before:?}");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert!(screen(&app).report().is_some());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    assert_eq!(hashed(&vault), before, "the source as it was");
}

/// After Try the sample or Import, the opened library is remembered, as
/// 6b remembers a Create or Open.
#[test]
fn the_sample_and_an_import_are_remembered() {
    let home = TestDir::new("welcome-6c-remember");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    let kept = config::read_remembered(&config::remembered_file()).expect("the sample remembered");
    assert!(same(&kept, &home.join(".local/share/delve/sample-digital-gardens")), "{}", kept.display());
    let vault = fixture_vault(&home);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    let kept = config::read_remembered(&config::remembered_file()).expect("the import remembered");
    assert!(same(&kept, &home.join("Documents/Obsidian Vault-delve")), "{}", kept.display());
}

/// Neither Try the sample nor Import draws dimmed any more, and neither
/// says "Comes next"; an Open refused on a folder of notes offers Import (4).
#[test]
fn sample_and_import_are_neither_dimmed_nor_coming_next() {
    let home = TestDir::new("welcome-6c-lit");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    for digit in ["3", "4"] {
        typed(&mut app, digit);
        named(&mut app, NamedKey::Enter);
        assert!(screen(&app).message().is_none_or(|m| !m.contains("Comes next") && !m.contains("isn't built yet")), "{:?}", screen(&app).message());
        if let Some(gpu) = gpu() {
            frame(&mut app, &gpu);
            assert!(!app.scene.drew("comes next") && !app.scene.drew("Comes next"), "{digit}: nothing says it comes next");
        }
        named(&mut app, NamedKey::Escape);
    }
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(!app.scene.drew("comes next"), "the rows at rest");
    }
    // Open refused on a vault: Import is offered.
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let said = screen(&app).message().expect("refused");
    assert!(said.contains("Import (4)") && !said.contains("comes next"), "{said}");
    // ...and Import's box then starts at that folder.
    named(&mut app, NamedKey::Escape);
    open_import(&mut app);
    assert_eq!(screen(&app).source_text(), "~/Documents/Obsidian Vault");
}

/// Create on a folder that exists and isn't empty writes nothing on the
/// first Enter and says how many entries it holds and that Enter again
/// makes the library there; the second Enter makes it. Any edit to the
/// box, Esc, or another choice calls the ask off; a held Enter never
/// answers it. A new folder, and an empty one, are made on the first Enter.
#[test]
fn create_asks_first_on_a_folder_that_isnt_empty() {
    let home = TestDir::new("welcome-create-ask");
    let _state = StateHomeGuard::set(&home.join("state"));
    let full = home.join("full");
    std::fs::create_dir_all(full.join("sub")).unwrap();
    std::fs::write(full.join("a.txt"), "a").unwrap();
    std::fs::write(full.join(".hidden"), "h").unwrap();
    let before = hashed(&full);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, full.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert_eq!(hashed(&full), before, "the first Enter writes nothing");
    let said = screen(&app).message().expect("it asks");
    assert!(said.contains("2 files and 1 folder") && said.contains("Enter again"), "{said}");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("This folder has 2 files and 1 folder:"), "the ask is drawn: {}", app.scene.drawn_text());
        assert!(app.scene.drawn_text().contains("make the library inside it anyway? Enter again makes it."), "{}", app.scene.drawn_text());
    }
    assert_eq!(screen(&app).box_open(), Some(Choice::Create));
    // A held Enter doesn't answer its own ask.
    for _ in 0..3 {
        held(&mut app, Key::Named(NamedKey::Enter), ModifiersState::empty());
    }
    assert_eq!(hashed(&full), before, "a repeat doesn't answer");
    // An edit calls it off: the next Enter asks again.
    typed(&mut app, "x");
    named(&mut app, NamedKey::Backspace);
    assert!(screen(&app).message().is_none(), "the edit took the ask away");
    named(&mut app, NamedKey::Enter);
    assert_eq!(hashed(&full), before, "asked again, nothing written");
    // Esc calls it off.
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).text(), full.to_str().unwrap(), "the box kept its text");
    named(&mut app, NamedKey::Enter);
    assert_eq!(hashed(&full), before, "after Esc, Enter asks again");
    // Another choice calls it off (a click on Open's row, then back).
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        let row = screen(&app).row_rect(Choice::Open).expect("drawn");
        app.cursor = (row.x + row.w / 2.0, row.y + row.h / 2.0);
        app.mouse_down();
        app.mouse_up();
        assert_eq!(screen(&app).box_open(), Some(Choice::Open));
        named(&mut app, NamedKey::Escape);
        typed(&mut app, "1");
        named(&mut app, NamedKey::Enter);
        named(&mut app, NamedKey::Enter);
        assert_eq!(hashed(&full), before, "after another choice, Enter asks again");
    }
    // The second Enter makes it.
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "made and opened");
    assert!(full.join("README.md").is_file() && full.join("pages/getting-started.md").is_file());
    assert_eq!(std::fs::read(full.join("a.txt")).unwrap(), b"a", "what was there stays");
    // An empty folder and a new one: made on the first Enter.
    for target in [home.join("empty"), home.join("new/deeper")] {
        if target.ends_with("empty") {
            std::fs::create_dir_all(&target).unwrap();
        }
        let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
        named(&mut app, NamedKey::Enter);
        retype(&mut app, target.to_str().unwrap());
        named(&mut app, NamedKey::Enter);
        assert!(app.welcome().is_none(), "{}: made at once", target.display());
        assert!(target.join("pages").is_dir());
    }
}

/// Try the sample's mini map draws the sample as it is: Cybernetics under
/// the library, its five children with their kind words (a plain thing,
/// THING on the map, has none in the mini map).
#[test]
fn the_sample_mini_map_is_read_from_the_sample() {
    use crate::scene::welcome::{SAMPLE_CHILDREN, SAMPLE_HUB};
    let graph = graph::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample-library"));
    let hub = graph.thoughts.values().find(|t| t.title == SAMPLE_HUB).expect("the hub is in the sample");
    let around = graph.neighbours(&hub.id);
    assert_eq!(around.parents.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), [graph::ROOT], "under the library");
    let mut children: Vec<(String, String)> = around
        .children
        .iter()
        .map(|n| {
            let t = &graph.thoughts[&n.id];
            let word = crate::wording::kind_word(t);
            ((if word == "THING" { "" } else { word }).to_string(), t.title.clone())
        })
        .collect();
    let mut drawn: Vec<(String, String)> = SAMPLE_CHILDREN.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect();
    children.sort();
    drawn.sort();
    assert_eq!(drawn, children);
}

/// A 300-character notes folder at 560x480 stays inside its box, on
/// what's drawn; the new library box follows it and stays inside its own.
#[test]
fn a_300_character_source_path_stays_inside_its_box() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-import-long");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    open_import(&mut app);
    let long: String = "/folder".repeat(43)[..300].to_string();
    app.ime_commit(&long);
    assert_eq!(screen(&app).source_text().chars().count(), 300);
    assert_eq!(screen(&app).dest_text(), format!("{long}-delve"));
    let quads = frame(&mut app, &gpu);
    let input = screen(&app).input_rect().expect("the box drawn");
    assert!(input.x >= 0.0 && input.right() <= 560.0, "the box fits the window: {input:?}");
    assert!(screen(&app).input().scroll_x() > 0.0, "scrolled to the caret");
    let other = screen(&app).other_rect().expect("the new library box drawn");
    assert!(other.x >= 0.0 && other.right() <= 560.0, "it fits too: {other:?}");
    let clipped: Vec<_> = quads.iter().filter_map(|q| q.picture.as_ref().and(q.clip)).collect();
    assert!(clipped.len() >= 2, "both boxes' paths are clipped: {}", clipped.len());
    let within = |[x, y, w, h]: [f32; 4], r: crate::plex::Rect| x >= r.x - 0.5 && x + w <= r.right() + 0.5 && y >= r.y - 0.5 && y + h <= r.bottom() + 0.5;
    for clip in clipped {
        assert!(within(clip, input) || within(clip, other), "inside its box: {clip:?} vs {input:?} / {other:?}");
    }
}

/// At 560x480 a report too long for the window folds: its lists end in
/// "+N more", and its last line and both buttons show whole.
#[test]
fn a_long_report_folds_and_shows_whole_at_560x480() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-import-folds");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = home.join("Documents/Garden Vault");
    std::fs::create_dir_all(vault.join("Daily")).unwrap();
    for i in 0..15 {
        std::fs::write(vault.join(format!("Note {i}.md")), format!("See [[Lost {i}]] and [[Note {}]].\n", (i + 1) % 15)).unwrap();
        std::fs::write(vault.join(format!("Daily/2021-03-{:02}.md", i + 1)), [0xff, 0xfe, 0x00]).unwrap();
    }
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    open_import(&mut app);
    retype(&mut app, "~/Documents/Garden Vault");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    let report = screen(&app).report().expect("the report").clone();
    assert_eq!((report.links_missing.len(), report.skipped["not UTF-8"].len()), (15, 15));
    frame(&mut app, &gpu);
    assert!(app.scene.drew("+12 more"), "the missing links fold");
    assert!(app.scene.drew("+14 more"), "the skipped files fold");
    let inside = |r: crate::plex::Rect| r.x >= 0.0 && r.y >= 0.0 && r.right() <= 560.0 && r.bottom() <= 480.0;
    let button = screen(&app).button_rect().expect("Open it drawn");
    assert!(inside(button), "Open it whole: {button:?}");
    let message = screen(&app).message_rect().expect("Imported drawn");
    assert!(inside(message), "the Imported line whole: {message:?}");
}

/// A big folder (1,000 notes) imports off the window's thread: the screen
/// says "Importing…" with a count while it runs, and the report follows.
#[test]
fn a_big_import_runs_off_the_windows_thread_with_a_count() {
    let home = TestDir::new("welcome-import-big");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = home.join("big");
    for f in 0..10 {
        std::fs::create_dir_all(vault.join(format!("Folder {f}"))).unwrap();
        for i in 0..100 {
            let n = f * 100 + i;
            std::fs::write(vault.join(format!("Folder {f}/Note {n}.md")), format!("---\ntags: [t{f}]\n---\nSee [[Note {}]] and [[Missing {n}]].\n", (n + 1) % 1000)).unwrap();
        }
    }
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    let began = Instant::now();
    named(&mut app, NamedKey::Enter);
    let returned = began.elapsed();
    assert!(screen(&app).importing(), "importing, off the window's thread");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("Importing…"), "and says so");
    }
    // Keys wait while it runs.
    named(&mut app, NamedKey::Escape);
    assert_eq!(screen(&app).box_open(), Some(Choice::Import), "Esc waits for the import");
    wait_import(&mut app);
    eprintln!("1,000-note import: Enter returned in {:?}, done in {:?}", returned, began.elapsed());
    let report = screen(&app).report().expect("the report");
    assert_eq!((report.pages, report.notes, report.folders), (1010, 1000, 10));
    assert_eq!(report.links_missing.len(), 1000);
    assert!(!screen(&app).importing());
}

/// Whatever the window's top and bottom edges would cut in half (a row
/// above the box, the keys line under it) isn't drawn: at 560x480 every
/// quad of Import's boxes, its long report and Create's ask is wholly in
/// the window or wholly out of it (the 6c shots had the keys line half
/// cut at the bottom and the Import row half cut at the top).
#[test]
fn nothing_drawn_is_cut_in_half_by_the_windows_edges() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-edges");
    let _state = StateHomeGuard::set(&home.join("state"));
    // bin/shots' Garden Vault: every row of the report, each list folding.
    let vault = home.join("Documents/Garden Vault");
    for dir in ["Daily", "Plants", ".obsidian"] {
        std::fs::create_dir_all(vault.join(dir)).unwrap();
    }
    let garden = "---\ntags: [garden, soil]\ncreated: 2021-03-01\naliases: [Home]\ncssclass: wide\n---\nStart at [[Plants/Tomatoes|the tomatoes]], [[Compost#Heat]] and ![[plan.png]].\n";
    std::fs::write(vault.join("Garden.md"), garden).unwrap();
    std::fs::write(vault.join("Plants/Tomatoes.md"), "Grown in [[Compost]].\n").unwrap();
    std::fs::write(vault.join("Compost.md"), "Hot in [[Ideas from the walk on the hill behind the old quarry]].\n").unwrap();
    std::fs::write(vault.join("plan.png"), "png").unwrap();
    for i in 0..15 {
        std::fs::write(vault.join(format!("Plants/Bed {i}.md")), format!("See [[Reading list 20{i:02}]] and [[Garden]].\n")).unwrap();
        std::fs::write(vault.join(format!("Daily/2021-03-{:02}.md", i + 1)), [0xff, 0xfe, b'\n']).unwrap();
    }
    std::fs::create_dir_all(home.join("Documents/Other")).unwrap();
    let cut = |quads: &[crate::gpu::Quad]| -> Vec<[f32; 4]> {
        let straddles = |top: f32, bottom: f32, edge: f32| top < edge - 0.5 && bottom > edge + 0.5;
        quads.iter().map(|q| q.rect).filter(|[_, y, _, h]| straddles(*y, y + h, 0.0) || straddles(*y, y + h, 480.0)).collect()
    };
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    open_import(&mut app);
    retype(&mut app, "~/Documents/Garden Vault");
    let quads = frame(&mut app, &gpu);
    assert_eq!(cut(&quads), Vec::<[f32; 4]>::new(), "Import's boxes");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert!(screen(&app).report().is_some(), "the report");
    let quads = frame(&mut app, &gpu);
    assert_eq!(cut(&quads), Vec::<[f32; 4]>::new(), "the report");
    // The Import row is above the top edge here: none of it is drawn, not
    // even its second line of text, which alone would fit.
    let row = screen(&app).row_rect(Choice::Import).expect("the Import row placed");
    assert!(row.y < 0.0 && row.bottom() > 0.0, "the long report pushes the Import row across the top: {row:?}");
    let in_row: Vec<_> = quads.iter().map(|q| q.rect).filter(|[_, y, _, h]| *y >= row.y - 0.5 && y + h <= row.bottom() + 0.5).collect();
    assert_eq!(in_row, Vec::<[f32; 4]>::new(), "nothing of the cut row");
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::Escape);
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Create));
    retype(&mut app, "~/Documents");
    named(&mut app, NamedKey::Enter);
    assert!(!home.join("Documents/pages").exists(), "Create asked first");
    let quads = frame(&mut app, &gpu);
    assert_eq!(cut(&quads), Vec::<[f32; 4]>::new(), "Create's ask");
}

// ---- 6c review fixes (Dec 9 2026) ----

/// Dictation as winit delivers it: only while the window's input method is on.
fn dictate(app: &mut App, text: &str) {
    if app.ime {
        app.ime_commit(text);
    }
}

/// A key, then what the window does after every event: the input method
/// set for what now takes typing (`window_event`'s last step).
fn named_then_sync(app: &mut App, key: NamedKey) {
    named(app, key);
    app.sync_ime();
}

/// A sample copy that stops partway (a full disk) leaves no half library
/// where the sample goes, and the next Try the sample copies it whole.
#[test]
fn a_sample_copy_cut_short_is_made_whole_next_time() {
    let home = TestDir::new("sample-cut-short");
    let parent = home.join("share/delve");
    let dir = parent.join("sample-library");
    let mut written = 0;
    let mut full_disk = |path: &Path, text: &str| -> Result<(), String> {
        written += 1;
        if written > 4 {
            return Err(format!("can't write {}: No space left on device", path.display()));
        }
        delve::write::save(path, text)
    };
    assert!(delve::sample::copy_with(&dir, &mut full_disk).is_err(), "the copy stopped");
    assert!(!graph::is_library(&dir), "no half library is left where the sample goes: {:?}", dir.exists().then(|| files_in(&dir).into_keys().collect::<Vec<_>>()));
    assert_eq!(delve::sample::copy_to(&dir), Ok(true), "the next try copies it");
    let embedded: BTreeMap<String, Vec<u8>> = delve::sample::FILES.iter().map(|(rel, text)| (rel.to_string(), text.as_bytes().to_vec())).collect();
    assert!(files_in(&dir) == embedded, "the whole sample, every file");
    let beside: Vec<String> = std::fs::read_dir(&parent).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(beside, ["sample-library"], "nothing left beside it");
    // An empty folder there takes the copy too.
    let empty = home.join("empty/sample-library");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(delve::sample::copy_to(&empty), Ok(true));
    assert!(files_in(&empty) == embedded);
    // A copy killed partway (no error to clean up after) leaves its scratch
    // folder; the next copy clears it.
    let killed = home.join("killed/sample-library");
    std::fs::create_dir_all(home.join("killed/.sample-library.copying/pages")).unwrap();
    std::fs::write(home.join("killed/.sample-library.copying/pages/claude-shannon.md"), "half").unwrap();
    assert_eq!(delve::sample::copy_to(&killed), Ok(true));
    assert!(files_in(&killed) == embedded);
    let beside: Vec<String> = std::fs::read_dir(home.join("killed")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(beside, ["sample-library"], "the killed copy's scratch is gone");
}

/// Try the sample on a folder that holds something but no library leaves
/// it as it is, every byte, and says why on the screen.
#[test]
fn try_the_sample_leaves_a_folder_that_isnt_a_library_alone() {
    let home = TestDir::new("welcome-sample-taken");
    let _state = StateHomeGuard::set(&home.join("state"));
    let taken = home.join(".local/share/delve/sample-digital-gardens");
    std::fs::create_dir_all(taken.join("drafts")).unwrap();
    std::fs::write(taken.join("notes.txt"), "mine").unwrap();
    let before = hashed(&taken);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_some(), "not opened");
    assert_eq!(hashed(&taken), before, "left as it is");
    let said = screen(&app).message().expect("says why");
    assert!(said.contains("holds no library"), "{said}");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        let drawn = app.scene.drawn_text();
        assert!(app.scene.drew("Can't copy the sample:") && drawn.contains("holds no library"), "{drawn}");
    }
}

/// Missing links, skipped paths and the notes folder far too long for a
/// line: each shown name ends in "…" (a path keeps its end), so at
/// 560x480 the report keeps its box behind it, the Imported line whole,
/// and so does "Already open:" in its place.
#[test]
fn long_names_in_the_report_end_in_an_ellipsis_and_keep_its_box() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-import-long-names");
    let _state = StateHomeGuard::set(&home.join("state"));
    let _ipc = IpcBaseGuard::set(&home.join("ipc"));
    // A notes folder over 300 characters as typed.
    let folder = "Research notes on cybernetics and early computing";
    let typed_path = format!("~/Documents/{}", [folder; 6].join("/"));
    assert!(typed_path.chars().count() > 300);
    let vault = home.join(typed_path.strip_prefix("~/").unwrap());
    let deep = "Archive-of-the-garden-notes-from-the-first-three-years-of-the-allotment";
    std::fs::create_dir_all(vault.join(deep)).unwrap();
    let title = |i: usize| format!("A note whose title runs on and on about the history of feedback and control, number {i}, in the years after the war");
    for i in 0..5 {
        std::fs::write(vault.join(format!("Note {i}.md")), format!("See [[{}]].\n", title(i))).unwrap();
    }
    let skipped = format!("{deep}/2021-03-01-a-morning-walk-round-the-allotment-beds-and-the-compost-heaps.md");
    std::fs::write(vault.join(&skipped), [0xff, 0xfe, b'\n']).unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    open_import(&mut app);
    retype(&mut app, &typed_path);
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert_eq!(screen(&app).report().expect("the report").links_missing.len(), 5);
    let quads = frame(&mut app, &gpu);
    let drawn = app.scene.drawn_text();
    assert!(drawn.contains("…]]"), "a long link name ends in …: {drawn}");
    assert!(!drawn.contains(&title(0)), "not whole: {drawn}");
    assert!(drawn.contains("( …") && drawn.contains(&skipped[skipped.len() - 24..]), "a long path keeps its end: {drawn}");
    assert!(!drawn.contains(deep), "not whole: {drawn}");
    let boxed = |quads: &[crate::gpu::Quad], app: &App, what: &str| {
        let message = screen(app).message_rect().expect("the message drawn");
        let button = screen(app).button_rect().expect("Open it drawn");
        assert!(message.y >= 0.0, "{what}: the message line whole: {message:?}");
        let behind = quads.iter().any(|q| {
            let [x, y, w, h] = q.rect;
            x <= message.x && y <= message.y && x + w >= button.right() && y + h >= button.bottom()
        });
        assert!(behind, "{what}: the box's backdrop is drawn behind the report");
    };
    boxed(&quads, &app, "Imported");
    assert!(!drawn.contains(&typed_path), "the notes folder isn't whole either: {drawn}");
    // Open it on a library another window has: "Already open:" in its place.
    #[cfg(unix)]
    {
        let dest = home.join(format!("{}-delve", typed_path.strip_prefix("~/").unwrap()));
        assert!(dest.join("pages").is_dir());
        let _other = ipc::IpcServer::bind_in(&home.join("ipc"), &dest, |_| {}).unwrap();
        named(&mut app, NamedKey::Enter);
        assert!(app.welcome().is_some(), "this window stays");
        let quads = frame(&mut app, &gpu);
        assert!(app.scene.drew("Already open:"), "{}", app.scene.drawn_text());
        boxed(&quads, &app, "Already open");
    }
}

/// A row the window's edge cuts isn't drawn, and a click where it was does
/// nothing: at 560x480 a click on the blank strip at the bottom of Create's
/// ask leaves the ask standing (it opened Try the sample).
#[test]
fn a_row_the_edge_cuts_cant_be_clicked() {
    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("welcome-cut-click");
    let _state = StateHomeGuard::set(&home.join("state"));
    for dir in ["Documents/Garden Vault", "Documents/Other"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    app.scene.resize(560.0, 480.0, 1.0);
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/Documents");
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).message().is_some_and(|m| m.contains("Enter again")), "Create asks");
    let quads = frame(&mut app, &gpu);
    let (x, y) = (280.0, 479.0);
    let covered = quads.iter().any(|q| {
        let [qx, qy, qw, qh] = q.rect;
        x >= qx && x < qx + qw && y >= qy && y < qy + qh
    });
    assert!(!covered, "nothing is drawn at the bottom strip");
    app.cursor = (x, y);
    app.mouse_down();
    app.mouse_up();
    assert_eq!(screen(&app).box_open(), Some(Choice::Create), "a click on nothing does nothing");
    assert!(screen(&app).message().is_some_and(|m| m.contains("Enter again")), "the ask stands");
    assert!(!home.join(".local/share/delve/sample-library").exists(), "the sample wasn't copied");
}

/// Import into a New library folder that isn't empty asks first, like
/// Create (decided Dec 9 2026): the first Enter writes nothing and asks in
/// Create's words; an edit, Esc or a held Enter never answers; the second
/// Enter imports. An empty folder imports on the first Enter.
#[test]
fn import_into_a_folder_that_isnt_empty_asks_first() {
    let home = TestDir::new("welcome-import-ask");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let full = home.join("Full");
    std::fs::create_dir_all(full.join("sub")).unwrap();
    std::fs::write(full.join("a.txt"), "a").unwrap();
    let before = hashed(&full);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/Full");
    named(&mut app, NamedKey::Enter);
    assert!(!screen(&app).importing(), "the first Enter doesn't import");
    assert_eq!(hashed(&full), before, "nothing written");
    let said = screen(&app).message().expect("it asks");
    assert_eq!(said, "This folder has 1 file and 1 folder: make the library inside it anyway? Enter again makes it.", "Create's words");
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("This folder has 1 file and 1 folder:"), "drawn: {}", app.scene.drawn_text());
        assert!(app.scene.drawn_text().contains("Enter again makes it."), "{}", app.scene.drawn_text());
    }
    // A held Enter doesn't answer its own ask.
    for _ in 0..3 {
        held(&mut app, Key::Named(NamedKey::Enter), ModifiersState::empty());
    }
    assert!(!screen(&app).importing(), "a repeat doesn't answer");
    // An edit calls it off: the next Enter asks again.
    typed(&mut app, "x");
    named(&mut app, NamedKey::Backspace);
    assert!(screen(&app).message().is_none(), "the edit took the ask away");
    named(&mut app, NamedKey::Enter);
    assert!(!screen(&app).importing(), "asked again");
    // Esc calls it off.
    named(&mut app, NamedKey::Escape);
    open_import(&mut app);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(screen(&app).dest_text(), "~/Full");
    named(&mut app, NamedKey::Enter);
    assert!(!screen(&app).importing(), "after Esc, Enter asks again");
    assert_eq!(hashed(&full), before, "still nothing written");
    // The second Enter imports.
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).importing(), "the second Enter imports");
    wait_import(&mut app);
    assert!(screen(&app).report().is_some(), "{:?}", screen(&app).message());
    assert!(full.join("pages").is_dir());
    assert_eq!(std::fs::read(full.join("a.txt")).unwrap(), b"a", "what was there stays");
    // An empty folder imports on the first Enter.
    let empty = home.join("Empty");
    std::fs::create_dir_all(&empty).unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    retype(&mut app, "~/Empty");
    named(&mut app, NamedKey::Enter);
    assert!(screen(&app).importing(), "an empty folder imports at once");
    wait_import(&mut app);
    assert!(empty.join("pages").is_dir());
}

/// Dictation works again once a failed import gives the boxes back, and
/// after a folder dropped on the screen at rest opens Open's box: the
/// window's input method is turned back on, so the commit lands.
#[test]
fn dictation_lands_after_a_failed_import_and_after_a_drop() {
    let home = TestDir::new("welcome-ime-after");
    let _state = StateHomeGuard::set(&home.join("state"));
    let file = home.join("a-file.md");
    std::fs::write(&file, "# Not a folder\n").unwrap();
    let notes = home.join("Notes");
    std::fs::create_dir_all(&notes).unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    app.sync_ime();
    assert!(app.ime, "Import's box takes dictation");
    retype(&mut app, file.to_str().unwrap());
    named(&mut app, NamedKey::ArrowDown);
    retype(&mut app, "~/from-file");
    named_then_sync(&mut app, NamedKey::Enter);
    assert!(!app.ime, "off while the import runs");
    // The import's end comes to the loop (`poll_import`), not as a window event.
    wait_import(&mut app);
    assert!(screen(&app).message().is_some_and(|m| m.contains("Can't import")), "{:?}", screen(&app).message());
    dictate(&mut app, "-x");
    assert_eq!(screen(&app).dest_text(), "~/from-file-x", "the dictation landed in the box");
    // A folder dropped on the screen at rest.
    named_then_sync(&mut app, NamedKey::Escape);
    assert!(!app.ime, "off at rest");
    app.welcome_dropped_list(&uri_list(&notes));
    assert_eq!(screen(&app).box_open(), Some(Choice::Open));
    dictate(&mut app, "/sub");
    assert_eq!(screen(&app).text(), "~/Notes/sub", "the dictation landed in Open's box");
}

/// Open it on a library another Delve window already has raises that
/// window and says so on the report, where the Imported line was.
#[cfg(unix)]
#[test]
fn already_open_shows_on_the_report() {
    let home = TestDir::new("welcome-import-ipc");
    let _state = StateHomeGuard::set(&home.join("state"));
    let _ipc = IpcBaseGuard::set(&home.join("ipc"));
    let vault = fixture_vault(&home);
    let dest = home.join("Documents/Obsidian Vault-delve");
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert!(screen(&app).report().is_some());
    let (tx, rx) = std::sync::mpsc::channel();
    let _other = ipc::IpcServer::bind_in(&home.join("ipc"), &dest, move |req| {
        let _ = tx.send(matches!(req, ipc::IpcRequest::Raise));
    })
    .unwrap();
    named(&mut app, NamedKey::Enter);
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(true), "the other window was raised");
    assert!(app.welcome().is_some(), "this window stays");
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    let drawn = app.scene.drawn_text();
    assert!(app.scene.drew("Already open:"), "{drawn}");
    assert!(drawn.contains("already open in another Delve window"), "{drawn}");
}

/// The report says what happens to a link to no note: the new library
/// lists it as a problem (`delve scan` and the map's Problems), in its one
/// and many forms; it doesn't say it "stays as text".
#[test]
fn the_report_says_a_link_to_no_note_is_listed_as_a_problem() {
    let home = TestDir::new("welcome-import-missing");
    let _state = StateHomeGuard::set(&home.join("state"));
    let vault = fixture_vault(&home);
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    assert_eq!(screen(&app).report().unwrap().links_missing, ["Missing Page"]);
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        let drawn = app.scene.drawn_text();
        assert!(drawn.contains("[[Missing Page]] · Delve lists it as a problem"), "{drawn}");
        assert!(!drawn.contains("stays as text"), "{drawn}");
    }
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "opened");
    assert!(app.scene.graph.problems.iter().any(|p| p.contains("[[Missing Page]] names no thought")), "what the report said happens: {:?}", app.scene.graph.problems);
    // Two: the many form.
    let two = home.join("Two");
    std::fs::create_dir_all(&two).unwrap();
    std::fs::write(two.join("Start.md"), "See [[Lost One]] and [[Lost Two]].\n").unwrap();
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, "~/Two");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    let Some(gpu) = gpu() else { return };
    frame(&mut app, &gpu);
    let drawn = app.scene.drawn_text();
    assert!(drawn.contains("Delve lists them as problems"), "{drawn}");
    assert!(!drawn.contains("stay as text"), "{drawn}");
}

// ---- Learning curve 1: the first walk on a fresh sample, and the sample's fixes ----

/// The guide as it stands: (chapter id, walkthrough shown, step from 0),
/// or None when it's closed.
pub(super) fn guide_at(app: &App) -> Option<(String, bool, usize)> {
    let g = app.scene.guide.as_ref()?;
    let id = app.scene.guide_chapter().map(|c| c.id.clone()).unwrap_or_default();
    Some((id, format!("{:?}", g.view) == "Steps", g.step))
}

/// Try the sample that copies a fresh sample opens it with the guide at
/// Starting out's walkthrough, step 1.
#[test]
fn a_fresh_sample_opens_with_the_guide_at_starting_out_step_1() {
    let home = TestDir::new("walk-fresh");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "the sample opened");
    assert_eq!(guide_at(&app), Some(("start".to_string(), true, 0)), "the guide at Starting out's walkthrough, step 1");
}

/// Try the sample with a copy already there opens it with no guide.
#[test]
fn a_sample_copy_already_there_opens_with_no_guide() {
    let home = TestDir::new("walk-again");
    let _state = StateHomeGuard::set(&home.join("state"));
    assert_eq!(delve::sample::SampleKind::DigitalGardens.copy_to(&home.join(".local/share/delve/sample-digital-gardens")), Ok(true));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "the copy opened");
    assert_eq!(guide_at(&app), None, "no guide");
}

/// Create, Open and Import open their library with no guide.
#[test]
fn create_open_and_import_open_with_no_guide() {
    let home = TestDir::new("walk-others");
    let _state = StateHomeGuard::set(&home.join("state"));
    // Create.
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Create opened it");
    assert_eq!(guide_at(&app), None, "Create: no guide");
    // Open.
    let lib = home.join("lib");
    make_library(&lib);
    let mut app = start(&home, &home.join("nowhere"), LibraryFrom::Default);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    retype(&mut app, lib.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Open opened it");
    assert_eq!(guide_at(&app), None, "Open: no guide");
    // Import.
    let vault = fixture_vault(&home);
    let mut app = start(&home, &home.join("nowhere"), LibraryFrom::Default);
    open_import(&mut app);
    retype(&mut app, vault.to_str().unwrap());
    named(&mut app, NamedKey::Enter);
    named(&mut app, NamedKey::Enter);
    wait_import(&mut app);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Import opened it");
    assert_eq!(guide_at(&app), None, "Import: no guide");
}

/// The sample has one or two pages an agent made, and at least one label an
/// agent set on a link that waits for you; `delve scan` on a fresh copy
/// finds no problems, and the review list (Ctrl+R) lists them.
#[test]
fn the_sample_has_agent_work_waiting_in_the_review_list() {
    let home = TestDir::new("sample-agent-work");
    let copy = home.join("sample-library");
    assert_eq!(delve::sample::copy_to(&copy), Ok(true));
    let graph = graph::load(&copy);
    let agents: Vec<&str> = graph.thoughts.values().filter(|t| t.proposed).map(|t| t.id.as_str()).collect();
    assert!((1..=2).contains(&agents.len()), "one or two pages from an agent: {agents:?}");
    assert!(graph.links.iter().any(|l| l.label_by_agent && l.label != graph::Label::None), "an agent's label on a link, unconfirmed");
    let args: Vec<String> = ["scan", "--dir", copy.to_str().unwrap()].iter().map(|s| s.to_string()).collect();
    assert_eq!(crate::cli::read::scan(&crate::cli::parse(&args).unwrap()), Ok(true), "delve scan: no problems");
    assert!(graph.problems.is_empty(), "{:?}", graph.problems);
    let rows = crate::review::rows(&graph);
    for id in &agents {
        assert!(rows.iter().any(|r| r.page == *id || r.other.as_deref() == Some(*id)), "the review list lists {id}: {rows:?}");
    }
    assert!(rows.iter().any(|r| r.other.is_some() && !r.merge), "a link's label is on the review list: {rows:?}");
}

/// The sample's root's first child is the Start here page, and it names a
/// real sample page in each of the map's four directions (from Claude
/// Shannon: above, below, left and beside it).
#[test]
fn the_samples_first_page_is_start_here_with_the_four_directions() {
    let graph = graph::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample-library"));
    let root = graph.neighbours(graph::ROOT);
    let first = root.children.first().map(|n| &graph.thoughts[&n.id]).expect("the root has children");
    assert!(first.title.to_lowercase().contains("start here"), "the first child is Start here: {}", first.title);
    // What its text links to, by title.
    let named: Vec<&str> = first.body.split("[[").skip(1).filter_map(|s| s.split("]]").next()).collect();
    let shannon = graph.thoughts.values().find(|t| t.title == "Claude Shannon").expect("Claude Shannon");
    assert!(named.contains(&"Claude Shannon"), "it names Claude Shannon: {named:?}");
    let around = graph.neighbours(&shannon.id);
    let title = |id: &str| graph.thoughts[id].title.clone();
    for (side, group) in [("above", &around.parents), ("below", &around.children), ("left", &around.jumps), ("beside it", &around.siblings)] {
        assert!(group.iter().any(|n| named.contains(&title(&n.id).as_str())), "Start here names a page {side} Claude Shannon: {named:?}");
    }
    for title in &named {
        assert!(graph.thoughts.values().any(|t| t.title == *title), "[[{title}]] is a sample page");
    }
}

// The first walk itself, step by step through the window's keys.
#[path = "walk_tests.rs"]
mod walk;
