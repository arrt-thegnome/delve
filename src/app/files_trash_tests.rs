//! The Files pane's Del, Ctrl+N and Ctrl+Z after a trash (10.2b-3),
//! through `App::key_in`: a fake trash (`files_pane::fake_trash`, a TestDir
//! folder) and a fake file dialog (`App::picker`), never the real ones.

use super::files_actions_tests::{acts_app, open_pane};
use super::page_mode_tests::{ctrl, named, typed};
use super::*;
use crate::scene::files_pane::{fake_trash, Picked};

fn gone(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("files-gone.txt")).unwrap_or_default()
}

/// Del on an unlinked file asks; a second Del sends it to the trash and
/// lists it on files-gone.txt.
#[test]
fn del_asks_then_trashes_an_unlinked_file() {
    let (mut app, dir) = acts_app("del", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    named(&mut app, NamedKey::Delete);
    assert!(dir.join("files/c.txt").is_file(), "the first Del only asks");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Del again sends c.txt to the trash")), "{:?}", app.scene.said_text());
    named(&mut app, NamedKey::Delete);
    assert!(!dir.join("files/c.txt").exists() && dir.join("bin/c.txt").is_file(), "in the (fake) trash: {:?}", app.scene.said_text());
    assert!(gone(&dir).starts_with("c.txt\t"), "listed as gone: {}", gone(&dir));
    assert_eq!(app.scene.said_text(), Some("To the trash: c.txt · Ctrl+Z brings it back"));
    assert!(app.scene.files_pane.as_ref().unwrap().rows.iter().all(|r| r.name != "c.txt"), "its row went");
}

/// Any other key between the two Dels calls it off.
#[test]
fn another_key_calls_dels_ask_off() {
    let (mut app, dir) = acts_app("del-off", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::Delete);
    assert!(dir.join("files/c.txt").is_file(), "asked again, not trashed");
}

/// Review round 1: Del's ask is for the files it named. A click on another
/// row, the wheel (`side_pane_unask`) or a reload that moves the chosen
/// row calls it off, so the second Del only asks again.
#[test]
fn dels_ask_is_called_off_when_the_chosen_row_changes() {
    let (mut app, dir) = acts_app("del-moved", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    // A click on d.txt's row (a click chooses through `files_choose`).
    named(&mut app, NamedKey::Delete);
    app.scene.files_choose(1, Instant::now());
    named(&mut app, NamedKey::Delete);
    assert!(dir.join("files/d.txt").is_file(), "d.txt was never named: {:?}", app.scene.said_text());
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Del again sends d.txt")), "asked about d.txt: {:?}", app.scene.said_text());
    // The wheel.
    app.scene.side_pane_unask();
    named(&mut app, NamedKey::Delete);
    assert!(dir.join("files/d.txt").is_file(), "the wheel called it off");
    // A reload that takes the asked file away moves the chosen row.
    app.scene.files_choose(0, Instant::now());
    named(&mut app, NamedKey::Delete);
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Del again sends c.txt")));
    std::fs::remove_file(dir.join("files/c.txt")).unwrap();
    app.scene.reload();
    named(&mut app, NamedKey::Delete);
    assert!(dir.join("files/d.txt").is_file(), "nothing it didn't name goes");
    assert!(gone(&dir).is_empty() && std::fs::read_dir(dir.join("bin")).unwrap().next().is_none(), "nothing in the trash or the list");
}

/// Review round 1: a trash that can't come back (its name is in files/
/// again; a trash that doesn't restore) is said once and taken off the
/// undo stack, so the next Ctrl+Z reaches the change before it.
#[test]
fn ctrl_z_past_a_trash_that_cant_come_back_reaches_the_change_before() {
    for restores in [true, false] {
        let (mut app, dir) = acts_app(&format!("untrash-stuck-{restores}"), 2560.0, 1400.0);
        fake_trash(&dir.join("bin"), restores);
        let outside = delve::testdir::TestDir::new(&format!("fa-stuck-src-{restores}"));
        std::fs::write(outside.join("c.txt"), b"again").unwrap();
        let picked = Picked::Files(vec![outside.join("c.txt")]);
        app.picker = Box::new(move |_start, _for, done| done(picked.clone()));
        open_pane(&mut app);
        // A rename (d.txt to e.txt), then c.txt to the trash, then c.txt
        // added again.
        named(&mut app, NamedKey::ArrowDown);
        named(&mut app, NamedKey::F2);
        app.ime_commit("e.txt");
        named(&mut app, NamedKey::Enter);
        assert!(dir.join("files/e.txt").is_file());
        named(&mut app, NamedKey::Home);
        named(&mut app, NamedKey::Delete);
        named(&mut app, NamedKey::Delete);
        assert!(!dir.join("files/c.txt").exists());
        if restores {
            ctrl(&mut app, "n");
            assert_eq!(std::fs::read(dir.join("files/c.txt")).unwrap(), b"again");
        }
        ctrl(&mut app, "z");
        let said = app.scene.said_text().unwrap_or_default().to_string();
        assert!(said.contains("Ctrl+Z goes on to the change before"), "{restores}: said once, and what's next: {said}");
        if restores {
            assert_eq!(std::fs::read(dir.join("files/c.txt")).unwrap(), b"again", "the added file stays");
        }
        ctrl(&mut app, "z");
        if restores {
            // Ctrl+N took c.txt off files-gone.txt again, so the rename's
            // undo finds the list as it left it.
            assert!(dir.join("files/d.txt").is_file() && !dir.join("files/e.txt").exists(), "the rename before it is undone: {:?}", app.scene.said_text());
        } else {
            // c.txt stays on files-gone.txt (it is gone), which the rename
            // also wrote: the rename's undo is reached and refuses, as any
            // undo past a later write to its file does.
            let said = app.scene.said_text().unwrap_or_default();
            assert!(said.contains("files-gone.txt changed after this") && !said.contains("c.txt"), "the rename is reached, not the trash again: {said}");
        }
    }
}

/// Review round 1: where the trash can't give files back, Del never
/// promises that Ctrl+Z will.
#[test]
fn del_promises_ctrl_z_only_where_the_trash_restores() {
    let (mut app, dir) = acts_app("del-no-restore", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), false);
    open_pane(&mut app);
    named(&mut app, NamedKey::Delete);
    assert!(!app.scene.said_text().unwrap_or_default().contains("Ctrl+Z"), "the ask: {:?}", app.scene.said_text());
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.said_text(), Some("To the trash: c.txt"));
}

/// Del on a file a page uses trashes nothing and says why; with two
/// marked, one used, nothing goes and the used one is named.
#[test]
fn del_refuses_a_used_file_and_a_marked_set_with_one() {
    let (mut app, dir) = acts_app("del-used", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    named(&mut app, NamedKey::End);
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("b.pdf"));
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.said_text(), Some("b.pdf is used by 1 page: take it out of the page first"));
    assert!(dir.join("files/b.pdf").is_file() && gone(&dir).is_empty());
    // c.txt (unlinked) and a.png (used by 2) marked.
    named(&mut app, NamedKey::Home);
    typed(&mut app, " ");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    typed(&mut app, " ");
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.said_text(), Some("a.png is used by 2 pages: take it out of the page first · nothing was trashed"));
    assert!(dir.join("files/c.txt").is_file() && dir.join("files/a.png").is_file() && gone(&dir).is_empty());
    assert!(std::fs::read_dir(dir.join("bin")).unwrap().next().is_none(), "nothing in the trash");
}

/// Two marked, both unlinked: Del, Del sends both; Ctrl+Z brings both back
/// from the trash and takes them off files-gone.txt.
#[test]
fn ctrl_z_brings_the_last_trashed_files_back() {
    let (mut app, dir) = acts_app("untrash", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    typed(&mut app, " ");
    named(&mut app, NamedKey::ArrowDown);
    typed(&mut app, " ");
    named(&mut app, NamedKey::Delete);
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Del again sends 2 files to the trash: c.txt and d.txt")), "{:?}", app.scene.said_text());
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.said_text(), Some("To the trash: c.txt and d.txt · Ctrl+Z brings them back"));
    assert!(!dir.join("files/c.txt").exists() && !dir.join("files/d.txt").exists());
    assert!(gone(&dir).contains("c.txt\t") && gone(&dir).contains("d.txt\t"));
    ctrl(&mut app, "z");
    assert!(dir.join("files/c.txt").is_file() && dir.join("files/d.txt").is_file(), "back: {:?}", app.scene.said_text());
    assert!(!gone(&dir).contains("c.txt") && !gone(&dir).contains("d.txt"), "off the list: {}", gone(&dir));
    assert_eq!(app.scene.said_text(), Some("Brought c.txt and d.txt back from the trash"));
    assert_eq!(std::fs::read(dir.join("files/d.txt")).unwrap(), vec![4u8; 20]);
}

/// 10.10b-2b: Ctrl+Z after trashing a kept copy puts its line back in the
/// record, with the day it had, beside a line written since.
#[test]
fn ctrl_z_puts_a_trashed_copys_record_back() {
    let (mut app, dir) = acts_app("untrash-kept", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    let record = dir.join("files-web.txt");
    let line = "https://harbour.example/keepers\tc.txt\t2026-11-30\n";
    std::fs::write(&record, line).unwrap();
    open_pane(&mut app);
    // (10.10b-2d-3: c.txt is a kept copy, so it's the last of the used ones.)
    named(&mut app, NamedKey::End);
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("c.txt"));
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    assert!(!dir.join("files/c.txt").exists() && gone(&dir).contains("c.txt\t"));
    assert_eq!(std::fs::read_to_string(&record).unwrap(), "");
    let since = "https://harbour.example/log\td.txt\t2026-12-01\n";
    std::fs::write(&record, since).unwrap();
    ctrl(&mut app, "z");
    assert!(dir.join("files/c.txt").is_file() && gone(&dir).is_empty(), "{:?}", app.scene.said_text());
    assert_eq!(std::fs::read_to_string(&record).unwrap(), format!("{line}{since}"));
}

/// Where the trash can't give files back (the macOS bin, faked), Ctrl+Z
/// says so and changes nothing.
#[test]
fn ctrl_z_with_no_restore_says_so_and_changes_nothing() {
    let (mut app, dir) = acts_app("untrash-mac", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), false);
    open_pane(&mut app);
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    let listed = gone(&dir);
    assert!(listed.contains("c.txt\t"));
    ctrl(&mut app, "z");
    assert_eq!(app.scene.said_text(), Some("c.txt is in the bin: Delve can't bring it back from there · nothing was changed · Ctrl+Z goes on to the change before"));
    assert!(!dir.join("files/c.txt").exists() && dir.join("bin/c.txt").is_file());
    assert_eq!(gone(&dir), listed, "the list is as it was");
}

/// A rename after a trash: Ctrl+Z undoes the rename first, then brings the
/// trashed file back (the last change first).
#[test]
fn ctrl_z_undoes_the_newest_first() {
    let (mut app, dir) = acts_app("undo-order", 2560.0, 1400.0);
    fake_trash(&dir.join("bin"), true);
    open_pane(&mut app);
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("d.txt"));
    named(&mut app, NamedKey::F2);
    app.ime_commit("e.txt");
    named(&mut app, NamedKey::Enter);
    assert!(dir.join("files/e.txt").is_file());
    ctrl(&mut app, "z");
    assert!(dir.join("files/d.txt").is_file() && !dir.join("files/c.txt").exists(), "the rename first");
    ctrl(&mut app, "z");
    assert!(dir.join("files/c.txt").is_file(), "then the trash");
}

/// Ctrl+N opens the file dialog (a fake); the picked file is copied into
/// files/ and its row chosen; a name taken by other bytes gets -2; a
/// closed dialog changes nothing.
#[test]
fn ctrl_n_adds_the_picked_files() {
    let (mut app, dir) = acts_app("add", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("fa-add-src");
    std::fs::write(outside.join("new.txt"), b"new").unwrap();
    std::fs::write(outside.join("c.txt"), b"other bytes").unwrap();
    let answer = std::rc::Rc::new(std::cell::RefCell::new(Picked::Files(vec![outside.join("new.txt")])));
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    {
        let (answer, asked) = (answer.clone(), asked.clone());
        app.picker = Box::new(move |_start, pick_for, done| {
            assert_eq!(pick_for, super::super::import_refs::PickFor::Files, "Ctrl+N asks for files");
            asked.set(asked.get() + 1);
            done(answer.borrow().clone());
        });
    }
    open_pane(&mut app);
    ctrl(&mut app, "n");
    assert_eq!(asked.get(), 1, "the dialog was asked once");
    assert_eq!(std::fs::read(dir.join("files/new.txt")).unwrap(), b"new");
    assert!(outside.join("new.txt").is_file(), "a copy: the original stays");
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("new.txt"));
    assert_eq!(app.scene.said_text(), Some("Added new.txt to files/"));
    *answer.borrow_mut() = Picked::Files(vec![outside.join("c.txt")]);
    ctrl(&mut app, "n");
    assert_eq!(std::fs::read(dir.join("files/c-2.txt")).unwrap(), b"other bytes", "a clash gets -2");
    assert_eq!(std::fs::read(dir.join("files/c.txt")).unwrap(), vec![3u8; 10]);
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("c-2.txt"));
    let before: Vec<String> = app.scene.files_pane.as_ref().unwrap().rows.iter().map(|r| r.name.clone()).collect();
    *answer.borrow_mut() = Picked::Cancelled;
    ctrl(&mut app, "n");
    let after: Vec<String> = app.scene.files_pane.as_ref().unwrap().rows.iter().map(|r| r.name.clone()).collect();
    assert_eq!(before, after, "a closed dialog changes nothing");
    assert_eq!(app.scene.said_text(), Some("Added nothing: the dialog was closed"));
}
