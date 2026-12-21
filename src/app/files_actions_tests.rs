//! The Files pane's actions (10.2b-3) through the App: Space marks, F2
//! renames in its box, Ctrl+Z undoes, the preview. Keys through
//! `App::key_in`, what's drawn from `scene.frame()`. Del's trash, Ctrl+N's
//! dialog and bringing files back are in `files_trash_tests.rs`.

use super::page_mode_tests::{ctrl, key_with, named, typed};
use super::*;
use crate::plex::Rect;

/// The test library's `files/`: `c.txt` and `d.txt` (no page names them),
/// `a.png` (named in the text of Page B and Claim) and `b.pdf` (Page B's
/// `file:`). Rows: c.txt, d.txt, then a.png, b.pdf.
pub(super) fn acts_app(name: &str, w: f32, h: f32) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(&format!("fa-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/a.png"), vec![1u8; 2048]).unwrap();
    std::fs::write(dir.join("files/b.pdf"), vec![2u8; 3000]).unwrap();
    std::fs::write(dir.join("files/c.txt"), vec![3u8; 10]).unwrap();
    std::fs::write(dir.join("files/d.txt"), vec![4u8; 20]).unwrap();
    std::fs::write(dir.join("pages/pb.md"), "---\ntitle: Page B\nkind: work\nfile: b.pdf\nparents:\n  - topic\n---\nB's text.\n\n![[a.png]]\n").unwrap();
    let claim = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    std::fs::write(dir.join("pages/claim.md"), format!("{claim}\n![[a.png]]\n")).unwrap();
    app.scene.reload();
    (app, dir)
}

pub(super) fn open_pane(app: &mut App) {
    key_with(app, Key::Character("F".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(app.scene.side_pane_is_open(SidePane::Files), "the pane opened: {:?}", app.scene.said_text());
}

/// Space marks the chosen row and again unmarks it; the title counts the
/// marks; a mark on a name the folder no longer holds goes on reload.
#[test]
fn space_marks_and_the_title_counts_the_marks() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = acts_app("marks", 2560.0, 1400.0);
    open_pane(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("MARKED"), "no marks yet: {}", app.scene.drawn_text());
    typed(&mut app, " ");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("· 1 MARKED"), "{}", app.scene.drawn_text());
    named(&mut app, NamedKey::ArrowDown);
    typed(&mut app, " ");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("· 2 MARKED"), "{}", app.scene.drawn_text());
    // A marked row says so in words too.
    assert_eq!(app.scene.drew_times("marked · txt · 10 B") + app.scene.drew_times("marked · txt · 20 B"), 2, "{}", app.scene.drawn_text());
    typed(&mut app, " ");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("· 1 MARKED"), "Space again unmarks d.txt: {}", app.scene.drawn_text());
    typed(&mut app, " ");
    std::fs::remove_file(dir.join("files/d.txt")).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("· 1 MARKED"), "d.txt's mark went with it: {}", app.scene.drawn_text());
}

/// F2 opens a box on the chosen row holding its name; a dictated name and
/// Enter rename the file and every page line naming it; Ctrl+Z puts the
/// name and the lines back.
#[test]
fn f2_renames_the_file_and_its_lines_and_ctrl_z_puts_them_back() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = acts_app("rename", 2560.0, 1400.0);
    open_pane(&mut app);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("a.png"));
    named(&mut app, NamedKey::F2);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew_where(|m| m == "a.png"), "the box holds the name: {}", app.scene.drawn_text());
    app.sync_ime();
    assert!(app.ime, "dictation is on while the box is open");
    app.ime_commit("new-name.png");
    named(&mut app, NamedKey::Enter);
    let files = dir.join("files");
    assert!(files.join("new-name.png").is_file() && !files.join("a.png").exists(), "renamed in files/: {:?}", app.scene.said_text());
    for page in ["pb", "claim"] {
        let text = std::fs::read_to_string(dir.join(format!("pages/{page}.md"))).unwrap();
        assert!(text.contains("![[new-name.png]]") && !text.contains("[[a.png]]"), "{page}'s line follows: {text}");
    }
    assert_eq!(app.scene.said_text(), Some("Renamed a.png to new-name.png · 2 pages' lines follow"));
    assert_eq!(app.scene.files_chosen().map(|r| r.name.as_str()), Some("new-name.png"), "the row stays chosen under its new name");
    ctrl(&mut app, "z");
    assert!(files.join("a.png").is_file() && !files.join("new-name.png").exists(), "Ctrl+Z renames it back: {:?}", app.scene.said_text());
    for page in ["pb", "claim"] {
        let text = std::fs::read_to_string(dir.join(format!("pages/{page}.md"))).unwrap();
        assert!(text.contains("![[a.png]]") && !text.contains("new-name"), "{page}'s line is back: {text}");
    }
}

/// In the box, a map key's letter types (never a refused cap), and Esc
/// keeps the name.
#[test]
fn the_box_takes_map_letters_and_esc_keeps_the_name() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = acts_app("box-keys", 2560.0, 1400.0);
    open_pane(&mut app);
    named(&mut app, NamedKey::F2);
    let said = app.scene.said_text().map(str::to_string);
    for c in ["l", "t", "="] {
        typed(&mut app, c);
    }
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.said_text().map(str::to_string), said, "no refusal, nothing said");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew_where(|m| m == "lt"), "the letters typed into the box: {}", app.scene.drawn_text());
    // Space (a character since winit 0.31) types a space in the box.
    typed(&mut app, " ");
    typed(&mut app, "x");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew_where(|m| m == "lt x"), "a space typed into the box: {}", app.scene.drawn_text());
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.side_pane_is_open(SidePane::Files), "Esc closed the box, not the pane");
    assert!(dir.join("files/c.txt").is_file() && !dir.join("files/lt").exists(), "nothing renamed");
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew_where(|m| m == "lt"), "the box is gone");
}

/// F2 to a name another file has, or to a name `files/` can't hold,
/// refuses and changes nothing.
#[test]
fn f2_to_a_taken_or_bad_name_refuses() {
    let (mut app, dir) = acts_app("rename-refused", 2560.0, 1400.0);
    open_pane(&mut app);
    let files = dir.join("files");
    for bad in ["d.txt", "../x.txt", "sub/x.txt"] {
        named(&mut app, NamedKey::F2);
        app.ime_commit(bad);
        named(&mut app, NamedKey::Enter);
        assert!(app.scene.said_text().is_some_and(|s| s.contains("c.txt") || s.contains(bad)), "{bad}: {:?}", app.scene.said_text());
        assert!(files.join("c.txt").is_file(), "{bad}: c.txt is still there");
        assert_eq!(std::fs::read(files.join("d.txt")).unwrap(), vec![4u8; 20], "{bad}: d.txt untouched");
        assert!(!dir.join("x.txt").exists() && !files.join("sub").exists());
        // The box stays open on a refusal, so the name can be mended; Esc leaves it.
        named(&mut app, NamedKey::Escape);
    }
    assert!(app.scene.side_pane_is_open(SidePane::Files));
}

/// The chosen file's preview: its name, type and size, when it came, and
/// who uses it; for an unlinked file, that no page does.
#[test]
fn the_preview_shows_the_chosen_file() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = acts_app("preview", 2560.0, 1400.0);
    open_pane(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Not used by any page"), "c.txt: {}", app.scene.drawn_text());
    // (When it came shares the kind and size's line.)
    assert!(app.scene.drawn_text().contains(" · Added "), "{}", app.scene.drawn_text());
    named(&mut app, NamedKey::End);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Used by 1 page, as its file"), "b.pdf: {}", app.scene.drawn_text());
    named(&mut app, NamedKey::ArrowUp);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drawn_text().contains("Used by 2 pages, in the text"), "a.png: {}", app.scene.drawn_text());
}

/// Review round 1: the preview takes the same room whichever row is
/// chosen (a picture's or a PDF's), so ↑↓ never moves the list.
#[test]
fn the_list_holds_still_whichever_row_the_preview_shows() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let (mut app, _dir) = acts_app(&format!("preview-still-{w}"), w, h);
        open_pane(&mut app);
        let first_row = |app: &App| app.scene.files_pane.as_ref().unwrap().hits.iter().find(|(_, at)| *at == 0).map(|(r, _)| r.y);
        let mut tops = Vec::new();
        // c.txt, a.png (a picture's name), b.pdf.
        for keys in [None, Some(NamedKey::ArrowDown), Some(NamedKey::ArrowDown), Some(NamedKey::ArrowDown)] {
            if let Some(k) = keys {
                named(&mut app, k);
            }
            app.scene.frame(&gpu, Instant::now());
            tops.push(first_row(&app));
        }
        assert!(tops.iter().all(|t| t.is_some() && *t == tops[0]), "{w}x{h}: c.txt's row at the same y for every chosen row: {tops:?}");
    }
}

/// The F2 box with a 300-character name at 560x480: the text stays inside
/// the box (it scrolls to the caret), on what's drawn.
#[test]
fn a_300_character_name_stays_inside_the_box() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = acts_app("rename-long", 560.0, 480.0);
    open_pane(&mut app);
    named(&mut app, NamedKey::F2);
    let long: String = "dictated-name-".repeat(30)[..300].to_string();
    app.ime_commit(&long);
    let quads = app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew(&long), "the whole name is put, then clipped: {}", app.scene.drawn_text());
    let pane: Rect = app.scene.files_pane.as_ref().and_then(|p| p.renaming.as_ref()?.hit).expect("the box drawn").rect;
    let window = Rect::new(0.0, 0.0, 560.0, 480.0);
    assert!(pane.x >= window.x && pane.right() <= window.right(), "the box fits the window: {pane:?}");
    assert!(app.scene.files_pane.as_ref().unwrap().renaming.as_ref().unwrap().input.scroll_x() > 0.0, "scrolled to the caret");
    // The name's text: a picture wider than the window, clipped.
    let clipped: Vec<_> = quads.iter().filter(|q| q.rect[2] > window.w).filter_map(|q| q.picture.as_ref().and(q.clip)).collect();
    assert!(!clipped.is_empty(), "the name's text is clipped");
    for [x, y, w, h] in clipped {
        assert!(x >= pane.x - 0.5 && x + w <= pane.right() + 0.5 && y >= pane.y - 0.5 && y + h <= pane.bottom() + 0.5, "inside the pane: {x},{y} {w}x{h} vs {pane:?}");
    }
}
