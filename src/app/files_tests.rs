//! Library files in the window (10.2a-3), through the App: Ctrl+V while
//! writing copies a pasted file or image into `files/` (a fake clipboard,
//! never the real one), dictation types `![[`, and a chip's click reaches
//! the system app's queue (never a real app).

use super::page_mode_tests::ctrl;
use super::*;
use crate::scene::file_paste::ClipboardFiles;

/// Claim, writing, the cursor at the end of its text; an empty `files/`.
fn writing(name: &str) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(&format!("files-{name}"), 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    app.scene.start_edit();
    assert!(app.scene.edit.is_some());
    app.scene.edit_with(|e, t| e.cursor_to(t, usize::MAX, usize::MAX));
    (app, dir)
}

fn text(app: &App) -> String {
    app.scene.edit.as_ref().map(|e| e.text()).unwrap_or_default()
}

#[test]
fn pasting_a_copied_file_copies_it_into_files_and_links_it() {
    let (mut app, dir) = writing("paste-file");
    let outside = delve::testdir::TestDir::new("files-paste-src");
    std::fs::write(outside.join("x.pdf"), b"%PDF x").unwrap();
    platform::fake_clipboard(Some(ClipboardFiles::Files(vec![outside.join("x.pdf")])), None);
    ctrl(&mut app, "v");
    platform::fake_clipboard(None, None);
    assert_eq!(std::fs::read(dir.join("files/x.pdf")).ok().as_deref(), Some(&b"%PDF x"[..]), "copied into files/");
    assert!(outside.join("x.pdf").exists(), "the original stays");
    assert!(text(&app).ends_with("![[x.pdf]]"), "linked at the cursor: {:?}", text(&app));
    assert_eq!(app.scene.said_text(), Some("Pasted x.pdf: copied into files/, linked in the text"));
}

#[test]
fn a_pasted_name_already_taken_gets_a_number() {
    let (mut app, dir) = writing("paste-clash");
    std::fs::write(dir.join("files/x.pdf"), b"another file").unwrap();
    let outside = delve::testdir::TestDir::new("files-clash-src");
    std::fs::write(outside.join("x.pdf"), b"%PDF x").unwrap();
    std::fs::write(outside.join("y.txt"), b"y").unwrap();
    platform::fake_clipboard(Some(ClipboardFiles::Files(vec![outside.join("x.pdf"), outside.join("y.txt")])), None);
    ctrl(&mut app, "v");
    platform::fake_clipboard(None, None);
    assert_eq!(std::fs::read(dir.join("files/x-2.pdf")).ok().as_deref(), Some(&b"%PDF x"[..]), "a clash gets -2");
    assert_eq!(std::fs::read(dir.join("files/x.pdf")).ok().as_deref(), Some(&b"another file"[..]), "the one there stays");
    assert!(text(&app).ends_with("![[x-2.pdf]]\n![[y.txt]]"), "one per line: {:?}", text(&app));
}

#[test]
fn a_pasted_image_is_named_by_the_clock() {
    let (mut app, dir) = writing("paste-png");
    let png = b"\x89PNG\r\n\x1a\n fake".to_vec();
    platform::fake_clipboard(Some(ClipboardFiles::Png(png.clone())), None);
    ctrl(&mut app, "v");
    platform::fake_clipboard(None, None);
    let names: Vec<String> = delve::files::list(&dir).into_iter().map(|f| f.name).collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let name = &names[0];
    // pasted-YYYY-MM-DD-HHMMSS.png
    assert!(name.starts_with("pasted-") && name.ends_with(".png") && name.len() == "pasted-2026-12-11-150000.png".len(), "{name}");
    assert_eq!(std::fs::read(dir.join("files").join(name)).unwrap(), png);
    assert!(text(&app).ends_with(&format!("![[{name}]]")), "{:?}", text(&app));
}

/// A name on the trash list (`files-gone.txt`) comes off it when it's
/// pasted back, and the list goes to sync with the window's other writes.
#[test]
fn pasting_a_listed_name_takes_it_off_the_trash_list() {
    let (mut app, dir) = writing("paste-gone");
    let list = dir.join("files-gone.txt");
    std::fs::write(&list, "a.pdf\t2026-12-01\nx.pdf\t2026-12-02\n").unwrap();
    let outside = delve::testdir::TestDir::new("files-paste-gone-src");
    std::fs::write(outside.join("x.pdf"), b"%PDF x").unwrap();
    app.scene.written.clear();
    platform::fake_clipboard(Some(ClipboardFiles::Files(vec![outside.join("x.pdf")])), None);
    ctrl(&mut app, "v");
    platform::fake_clipboard(None, None);
    assert!(dir.join("files/x.pdf").is_file());
    assert_eq!(std::fs::read_to_string(&list).unwrap(), "a.pdf\t2026-12-01\n");
    assert!(app.scene.written.iter().any(|(paths, _)| paths.contains(&list)), "sync commits the list: {:?}", app.scene.written);
}

#[test]
fn plain_text_pastes_as_before() {
    let (mut app, dir) = writing("paste-text");
    platform::fake_clipboard(None, Some("Some words.".into()));
    ctrl(&mut app, "v");
    platform::fake_clipboard(None, None);
    assert!(text(&app).ends_with("Some words."), "{:?}", text(&app));
    assert!(delve::files::list(&dir).is_empty(), "nothing copied");
}

/// Dictation's commit types `![[` like keys do: the pick list opens on files.
#[test]
fn a_dictated_bang_bracket_opens_the_files_list() {
    let (mut app, dir) = writing("ime");
    std::fs::write(dir.join("files/scan.png"), b"png").unwrap();
    app.ime_commit(" ![[");
    assert!(app.scene.pick_open());
    let names: Vec<String> = app.scene.pick_results().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, vec!["scan.png".to_string()]);
    app.ime_commit("sc");
    assert_eq!(app.scene.pick_results().len(), 1);
}

/// A click on a chip, through the App: the file's full path goes to the
/// system app's queue (`open_target`), which a test only records.
#[test]
fn a_chip_click_reaches_the_open_queue() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("files-open", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/b.pdf"), b"b").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nText.\n\n![[b.pdf]]\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "b.pdf").expect("b.pdf's chip");
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    assert_eq!(app.opened_urls, vec![dir.join("files/b.pdf").display().to_string()]);
}

/// Review of 10.2a-3: a file manager's `text/uri-list`, read as paths:
/// `%20` and `%C3%A9` decoded, `file://localhost/` and `file:///` both
/// read, `#` comments and `http://` lines skipped, CRLF line ends taken,
/// and a line whose bytes aren't UTF-8 left out.
#[test]
fn a_file_managers_uri_list_reads_as_paths() {
    let list = "# copied\r\nfile:///home/a/My%20Book.pdf\r\nfile://localhost/srv/caf%C3%A9.png\r\nhttp://example.org/x.pdf\r\nfile:///tmp/bad%FF.pdf\r\n\r\n";
    assert_eq!(platform::uri_list_paths(list), vec![std::path::PathBuf::from("/home/a/My Book.pdf"), std::path::PathBuf::from("/srv/café.png")]);
    assert!(platform::uri_list_paths("").is_empty());
    assert_eq!(platform::uri_list_paths("file:///a%2"), vec![std::path::PathBuf::from("/a%2")], "a cut-short escape stays as written");
}

/// Review of 10.2a-3: in tests, no fake clipboard means an empty one,
/// never the desktop's.
#[test]
fn with_no_fake_the_clipboard_holds_no_files() {
    platform::fake_clipboard(None, None);
    assert_eq!(platform::clipboard_files(), None);
}
