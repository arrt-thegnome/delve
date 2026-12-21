//! 10.10a-2a: `.bib` and `.ris` files dropped on a page (a map card or
//! reading text) become `kind: work` pages under it, as `delve ingest`
//! makes them, with one `Ctrl+Z` for the whole drop; the Command
//! Palette's `Import references (.bib, .ris)` does the same through the
//! file dialog.

use std::path::{Path, PathBuf};

use super::page_mode_tests::{ctrl, named, now};
use super::*;
use crate::plex::Group;
use crate::scene::file_drop::DragTarget;

/// Centre of the neighbour card `id` in `group`, in physical pixels.
fn card_point(app: &App, group: Group, id: &str) -> (f32, f32) {
    let list = app.scene.list(group);
    let g = app.scene.layout.group(group).expect("group laid out");
    let st = g.stations.iter().find(|st| list.get(st.index).is_some_and(|n| n.id == id)).expect("card visible");
    let (x, y) = super::page_mode_tests::mid(st.plate);
    (x * app.scene.scale, y * app.scene.scale)
}

/// A point on the empty map die, not hitting any card or the hub.
fn empty_map_point(app: &App) -> (f32, f32) {
    let die = app.scene.layout.die;
    let s = app.scene.scale;
    for dy in [12.0, 28.0, die.h - 14.0] {
        for dx in [12.0, die.w - 14.0] {
            let (lx, ly) = (die.x + dx, die.y + dy);
            if app.scene.layout.hit(lx, ly).is_none() {
                return (lx * s, ly * s);
            }
        }
    }
    panic!("no empty spot on die")
}

/// A `.bib` at `path`, one `@article` per `(title, pdf)`, years 2001 on.
fn bib(path: &Path, entries: &[(&str, Option<&str>)]) -> PathBuf {
    let text: String = entries
        .iter()
        .enumerate()
        .map(|(n, (title, pdf))| {
            let file = pdf.map(|p| format!(",\n  file = {{{p}}}")).unwrap_or_default();
            format!("@article{{k{n},\n  title = {{{title}}},\n  year = {{{}}}{file}\n}}\n\n", 2001 + n)
        })
        .collect();
    std::fs::write(path, text).unwrap();
    path.to_path_buf()
}

/// A `.ris` at `path`, one record per `(title, year)`.
fn ris(path: &Path, entries: &[(&str, &str)]) -> PathBuf {
    let text: String = entries.iter().map(|(title, year)| format!("TY  - JOUR\nTI  - {title}\nPY  - {year}\nER  - \n\n")).collect();
    std::fs::write(path, text).unwrap();
    path.to_path_buf()
}

/// The library's `kind: work` pages: (id, text), by id.
fn works(dir: &Path) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(dir.join("pages"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            let id = e.path().file_stem()?.to_string_lossy().into_owned();
            text.contains("\nkind: work\n").then_some((id, text))
        })
        .collect();
    found.sort();
    found
}

fn said(app: &App) -> String {
    app.scene.said_text().unwrap_or("").to_string()
}

/// Case 1: a `.bib` on a neighbour card makes one work page per entry under
/// that card; the `.bib` isn't copied and the card's page isn't touched.
#[test]
fn a_bib_dropped_on_a_card_makes_works_under_that_card() {
    let (mut app, dir) = app("refs-card", 2560.0, 1400.0);
    let kid_before = std::fs::read(dir.join("pages/kid.md")).unwrap();
    let outside = delve::testdir::TestDir::new("refs-card-src");
    let refs = bib(&outside.join("refs.bib"), &[("First Work", None), ("Second Work", None), ("Third Work", None)]);
    let pt = card_point(&app, Group::Children, "kid");

    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    let made = works(&dir);
    assert_eq!(made.len(), 3, "one page per entry: {made:?}");
    for (id, text) in &made {
        assert!(text.contains("parents:\n  - kid\n"), "{id} goes under the card: {text:?}");
    }
    assert!(delve::files::list(&dir).is_empty(), "the .bib isn't copied into files/");
    assert_eq!(std::fs::read(dir.join("pages/kid.md")).unwrap(), kid_before, "the card's page is byte for byte unchanged");
    assert!(said(&app).starts_with("Added 3 works under \"Kid\""), "Just changed: {:?}", said(&app));

    // One entry: its title.
    let solo = bib(&outside.join("solo.bib"), &[("Solo Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[solo]));
    assert!(said(&app).starts_with("Added \"Solo Work\" under \"Kid\""), "one work: {:?}", said(&app));
}

/// Case 2: a `.ris` on reading text (page mode) goes under the page read;
/// the drop slot is ignored and the page's text is unchanged.
#[test]
fn a_ris_dropped_on_reading_text_goes_under_the_page_read() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("refs-reading", 2560.0, 1400.0);
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nFirst paragraph.\n\nSecond paragraph.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    let claim_before = std::fs::read(dir.join("pages/claim.md")).unwrap();

    let area = app.scene.text_area();
    let s = app.scene.scale;
    let pt = ((area.x + area.w / 2.0) * s, (area.y + 52.0) * s);
    assert!(app.drag_hover(Win::Main, pt));
    assert!(matches!(app.scene.drag_target(), Some(DragTarget::ReadingLine { .. })));
    let outside = delve::testdir::TestDir::new("refs-reading-src");
    let refs = ris(&outside.join("refs.ris"), &[("Read Work", "1999"), ("Other Read Work", "2000")]);
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));

    let made = works(&dir);
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(made.iter().all(|(_, t)| t.contains("parents:\n  - claim\n")), "under the page read: {made:?}");
    assert_eq!(std::fs::read(dir.join("pages/claim.md")).unwrap(), claim_before, "the page read is unchanged");
    assert!(said(&app).starts_with("Added 2 works under \"Claim\""), "{:?}", said(&app));
}

/// Case 3: one Ctrl+Z takes the whole drop back, off disk and out of the
/// graph; a PDF it copied stays in `files/`.
#[test]
fn one_ctrl_z_takes_the_whole_reference_drop_back() {
    let (mut app, dir) = app("refs-undo", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-undo-src");
    std::fs::write(outside.join("scan.pdf"), b"%PDF-1.4 scan").unwrap();
    let refs = bib(&outside.join("refs.bib"), &[("Scanned Work", Some("scan.pdf")), ("Plain Work", None)]);
    let pt = card_point(&app, Group::Children, "kid");

    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    let made = works(&dir);
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(made.iter().any(|(_, t)| t.contains("file: scan.pdf")), "the PDF is the page's file: {made:?}");
    assert!(dir.join("files/scan.pdf").is_file());
    for (id, _) in &made {
        assert!(app.scene.graph.get(id).is_some(), "{id} is in the graph");
    }

    ctrl(&mut app, "z");
    assert!(works(&dir).is_empty(), "every page it made is gone from disk");
    for (id, _) in &made {
        assert!(app.scene.graph.get(id).is_none(), "{id} is gone from the graph");
    }
    assert!(dir.join("files/scan.pdf").is_file(), "the copied PDF stays in files/");
}

/// Case 4: works already in the library are skipped; a drop of nothing
/// new writes nothing and pushes no undo.
#[test]
fn a_second_drop_of_the_same_references_adds_nothing() {
    let (mut app, dir) = app("refs-dupes", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-dupes-src");
    let refs = bib(&outside.join("refs.bib"), &[("First Work", None), ("Second Work", None), ("Third Work", None)]);
    let pt = card_point(&app, Group::Children, "kid");
    assert!(app.apply_file_drop(Win::Main, pt, std::slice::from_ref(&refs)));
    assert_eq!(works(&dir).len(), 3);

    let writes = app.scene.write_count();
    let before = app.scene.last_change_text().map(str::to_string);
    assert!(before.as_deref().is_some_and(|c| c.starts_with("Added 3 works under")), "{before:?}");
    assert!(app.apply_file_drop(Win::Main, pt, std::slice::from_ref(&refs)));
    assert_eq!(works(&dir).len(), 3, "nothing new written");
    assert_eq!(app.scene.write_count(), writes, "nothing pushed on the undo stack");
    assert_eq!(said(&app), "All 3 already in the library, nothing added");
    // Review r1: a drop that writes nothing isn't a change: Just changed
    // keeps the last real one, and doesn't call the words "Saved".
    assert_eq!(app.scene.last_change_text().map(str::to_string), before, "a drop that wrote nothing isn't recorded as a change");

    // One entry, already there.
    let one = bib(&outside.join("one.bib"), &[("First Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[one]));
    assert_eq!(said(&app), "\"First Work\" is already in the library, nothing added");

    // Some new: the count and how many were there.
    let some = bib(&outside.join("some.bib"), &[("First Work", None), ("Second Work", None), ("Fourth Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[some]));
    assert_eq!(works(&dir).len(), 4);
    assert!(said(&app).starts_with("Added 1 work under \"Kid\" · 2 already there"), "{:?}", said(&app));
}

/// Case 5: two reference files in one drop sharing an entry make it once,
/// and one Ctrl+Z takes back both files' pages.
#[test]
fn two_reference_files_in_one_drop_share_an_entry_once() {
    let (mut app, dir) = app("refs-two", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-two-src");
    let a = bib(&outside.join("a.bib"), &[("Alpha Work", None), ("Shared Work", None)]);
    // `bib` gives the second entry 2002.
    let b = ris(&outside.join("b.ris"), &[("Shared Work", "2002"), ("Gamma Work", "2010")]);
    let pt = card_point(&app, Group::Children, "kid");

    assert!(app.apply_file_drop(Win::Main, pt, &[a, b]));
    let made = works(&dir);
    assert_eq!(made.len(), 3, "the shared work once: {made:?}");
    assert_eq!(made.iter().filter(|(_, t)| t.contains("title: Shared Work")).count(), 1);
    assert!(said(&app).starts_with("Added 3 works under \"Kid\" · 1 already there"), "{:?}", said(&app));

    ctrl(&mut app, "z");
    assert!(works(&dir).is_empty(), "one Ctrl+Z takes back both files' pages");
}

/// Case 6: references mixed with other files are refused whole; a folder
/// is still refused with today's words.
#[test]
fn a_mixed_reference_drop_is_refused() {
    let (mut app, dir) = app("refs-mixed", 2560.0, 1400.0);
    let kid_before = std::fs::read(dir.join("pages/kid.md")).unwrap();
    let outside = delve::testdir::TestDir::new("refs-mixed-src");
    let refs = bib(&outside.join("refs.bib"), &[("Mixed Work", None)]);
    let pdf = outside.join("paper.pdf");
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    let pt = card_point(&app, Group::Children, "kid");

    assert!(app.apply_file_drop(Win::Main, pt, &[refs.clone(), pdf]));
    assert_eq!(said(&app), "Not dropped: drop .bib and .ris files on their own (they become pages; other files are attached)");
    assert!(delve::files::list(&dir).is_empty(), "nothing copied");
    assert!(works(&dir).is_empty(), "nothing written");
    assert_eq!(std::fs::read(dir.join("pages/kid.md")).unwrap(), kid_before);

    let folder = outside.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    assert!(app.apply_file_drop(Win::Main, pt, &[refs, folder]));
    assert!(said(&app).starts_with("Not dropped: folder is a folder"), "{:?}", said(&app));
    assert!(works(&dir).is_empty());
}

/// Case 7: while writing (Ctrl+E) a `.bib` is an attachment, as today.
#[test]
fn a_bib_dropped_while_writing_is_linked_at_the_cursor() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("refs-writing", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    app.scene.frame(&gpu, now());
    app.scene.start_edit();
    app.scene.edit_with(|e, t| e.cursor_to(t, 0, 0));
    let area = app.scene.text_area();
    let s = app.scene.scale;
    let pt = ((area.x + area.w / 2.0) * s, (area.y + 52.0) * s);
    assert!(app.drag_hover(Win::Main, pt));
    assert_eq!(app.scene.drag_target(), Some(&DragTarget::Writing));

    let outside = delve::testdir::TestDir::new("refs-writing-src");
    let refs = bib(&outside.join("refs.bib"), &[("Written Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    assert!(app.scene.edit.as_ref().unwrap().text().starts_with("![[refs.bib]]"), "linked at the cursor");
    assert!(dir.join("files/refs.bib").is_file(), "copied into files/");
    assert!(works(&dir).is_empty(), "no work pages");
}

/// Case 8: on empty map a reference drop says where to drop it.
#[test]
fn a_bib_dropped_on_empty_map_says_where_to_drop_it() {
    let (mut app, dir) = app("refs-empty", 2560.0, 1400.0);
    let pt = empty_map_point(&app);
    let outside = delve::testdir::TestDir::new("refs-empty-src");
    let refs = bib(&outside.join("refs.bib"), &[("Lost Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    assert_eq!(said(&app), "Drop .bib or .ris files on a page: its works go under that page");
    assert!(works(&dir).is_empty() && delve::files::list(&dir).is_empty(), "nothing written");
}

/// Merge review r1: the centre card takes a reference drop while its page
/// is open in Ctrl+E (the drop writes only new children, never the page
/// being edited), as the palette's import already does.
#[test]
fn a_bib_dropped_on_the_hub_while_writing_makes_works_under_it() {
    let (mut app, dir) = app("refs-hub-writing", 2560.0, 1400.0);
    app.scene.start_edit();
    assert!(app.scene.edit.is_some(), "writing");
    let claim_before = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    let (x, y) = super::page_mode_tests::mid(app.scene.layout.hub);
    let pt = (x * app.scene.scale, y * app.scene.scale);
    let outside = delve::testdir::TestDir::new("refs-hub-writing-src");
    let refs = bib(&outside.join("refs.bib"), &[("Hub Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    let made = works(&dir);
    assert_eq!(made.len(), 1, "{:?}", said(&app));
    assert!(made[0].1.contains("parents:\n  - claim\n"), "{}", made[0].1);
    assert_eq!(said(&app), "Added \"Hub Work\" under \"Claim\" · Ctrl+Z undoes");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), claim_before, "the page being written isn't touched");
    assert!(app.scene.edit.is_some(), "still writing");
}

/// Merge review r1: a card that takes no works (the README root) says why
/// in the palette import's words, not "drop on a page".
#[test]
fn a_bib_dropped_on_a_card_that_takes_no_works_says_why() {
    let (mut app, dir) = app("refs-root-card", 2560.0, 1400.0);
    app.scene.go("topic", now(), true);
    let root = app.scene.list(Group::Parents).first().map(|n| n.id.clone()).expect("topic's parent card");
    assert!(app.scene.graph.get(&root).is_some_and(|t| t.path.is_none() || t.kind != delve::graph::Kind::Thought), "{root} takes no drops");
    let pt = card_point(&app, Group::Parents, &root);
    let outside = delve::testdir::TestDir::new("refs-root-card-src");
    let refs = bib(&outside.join("refs.bib"), &[("Rootless Work", None)]);
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    assert_eq!(said(&app), "Not dropped: \"Library\" isn't a page of yours (works go under a page with its own file)");
    assert!(works(&dir).is_empty(), "nothing written");
}

/// Merge review r1: rule 4 in the window. A PDF taken off the trash list
/// comes off it, and Just changed has no trash-list words, only the
/// other warnings.
#[test]
fn a_pdf_off_the_trash_list_says_no_trash_words_in_the_window() {
    let (mut app, dir) = app("refs-gone", 2560.0, 1400.0);
    std::fs::write(dir.join("files-gone.txt"), "scan.pdf\t2026-01-01\n").unwrap();
    let outside = delve::testdir::TestDir::new("refs-gone-src");
    std::fs::write(outside.join("scan.pdf"), "%PDF-1.4 scan").unwrap();
    let refs = bib(&outside.join("refs.bib"), &[("Scanned Work", Some("scan.pdf")), ("Lost Work", Some("missing.pdf"))]);
    let pt = card_point(&app, Group::Children, "kid");
    assert!(app.apply_file_drop(Win::Main, pt, &[refs]));
    assert_eq!(works(&dir).len(), 2);
    let text = said(&app);
    assert!(!text.contains("trash list") && !text.contains("files-gone.txt"), "{text}");
    assert!(text.starts_with("Added 2 works under \"Kid\" · \"Lost Work\": its PDF missing.pdf isn't there, so the page has no file: line"), "{text}");
    assert!(!std::fs::read_to_string(dir.join("files-gone.txt")).unwrap().contains("scan.pdf"), "scan.pdf came off the list");
}

/// Case 9: a `.bib` with no entries says ingest's words; a missing PDF
/// still makes the page, and Just changed carries the first warning.
#[test]
fn bad_references_and_warnings_are_said() {
    let (mut app, dir) = app("refs-warn", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-warn-src");
    let pt = card_point(&app, Group::Children, "kid");

    let empty = outside.join("refs.bib");
    std::fs::write(&empty, "% nothing here\n").unwrap();
    let writes = app.scene.write_count();
    assert!(app.apply_file_drop(Win::Main, pt, &[empty]));
    assert!(said(&app).starts_with("no entries in") && said(&app).contains("refs.bib"), "{:?}", said(&app));
    assert_eq!(app.scene.write_count(), writes);
    assert!(works(&dir).is_empty());

    let one = bib(&outside.join("one.bib"), &[("Unscanned Work", Some("x.pdf"))]);
    assert!(app.apply_file_drop(Win::Main, pt, &[one]));
    assert_eq!(works(&dir).len(), 1, "the page is still made");
    assert!(
        said(&app).starts_with("Added \"Unscanned Work\" under \"Kid\" · \"Unscanned Work\": its PDF x.pdf isn't there, so the page has no file: line"),
        "{:?}",
        said(&app)
    );
    assert!(!said(&app).contains("more)"));

    let two = bib(&outside.join("two.bib"), &[("Lost One", Some("y.pdf")), ("Lost Two", Some("z.pdf"))]);
    assert!(app.apply_file_drop(Win::Main, pt, &[two]));
    assert!(said(&app).starts_with("Added 2 works under \"Kid\" · \"Lost One\": its PDF y.pdf isn't there, so the page has no file: line (+1 more)"), "{:?}", said(&app));
}

/// Case 10 (its listing half): the palette row and its search words.
#[test]
fn the_palette_lists_import_references() {
    let (app, _dir) = app("refs-palette-rows", 2560.0, 1400.0);
    for query in ["bib", "ris", "import"] {
        let rows = app.scene.command_rows(query);
        let row = rows.iter().find(|r| r.id == "core.import_references");
        assert!(row.is_some_and(|r| r.label == "Import references (.bib, .ris)"), "'{query}' finds it");
    }
    assert_eq!(app.scene.command_rows("bib").first().map(|r| r.id.as_str()), Some("core.import_references"), "first for bib");
}

type Done = Box<dyn FnOnce(crate::scene::files_pane::Picked) + Send>;

/// A fake file dialog that keeps each ask (what for, and its answer to
/// give later).
fn waiting_picker(app: &mut App) -> std::rc::Rc<std::cell::RefCell<Vec<(super::super::import_refs::PickFor, Done)>>> {
    let asks = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let kept = asks.clone();
    app.picker = Box::new(move |_start, pick_for, done| kept.borrow_mut().push((pick_for, done)));
    asks
}

/// The file dialog runs beside the window, so another library can be
/// opened before it answers (10.10a-2b's lookup had the same gap, review
/// r1). Its answer then adds nothing to either library and says why, for
/// both askers: the palette's import and the Files pane's Ctrl+N.
#[test]
fn a_dialog_answer_lands_only_in_its_own_library() {
    use super::super::import_refs::PickFor;
    use crate::scene::files_pane::Picked;
    let (mut app, dir) = app("refs-library", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-library-src");
    let refs = bib(&outside.join("refs.bib"), &[("Picked Work", None)]);
    std::fs::write(outside.join("new.txt"), b"new").unwrap();
    let asks = waiting_picker(&mut app);
    app.run_palette_action("core.import_references", now());
    app.ask_pick(PickFor::Files);
    let mut asked = std::mem::take(&mut *asks.borrow_mut());
    assert_eq!(asked.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>(), [PickFor::References { under: "claim".into() }, PickFor::Files]);
    let (other, other_dir) = crate::scene::caps::test_scene("refs-library-other", 2560.0, 1400.0);
    assert!(other.graph.get("claim").is_some(), "the other library has the same page");
    app.scene = other;

    let (_, files_done) = asked.pop().unwrap();
    let (_, refs_done) = asked.pop().unwrap();
    refs_done(Picked::Files(vec![refs]));
    assert!(app.poll_picked());
    assert!(works(&other_dir).is_empty(), "no works in the library opened since");
    assert!(works(&dir).is_empty(), "nor in the one it left");
    assert_eq!(said(&app), "Imported nothing: another library is open now");
    assert!(app.scene.said_error());

    files_done(Picked::Files(vec![outside.join("new.txt")]));
    assert!(app.poll_picked());
    assert!(!other_dir.join("files/new.txt").exists(), "no file in the library opened since");
    assert!(!dir.join("files/new.txt").exists(), "nor in the one it left");
    assert_eq!(said(&app), "Added nothing: another library is open now");
    assert!(app.scene.said_error());
}

/// Case 10: the palette's import asks the dialog for references, and the
/// works go under the page that was the centre when the row was chosen,
/// as one Ctrl+Z; a closed dialog, no dialog, a page deleted before the
/// answer and a centre a drop wouldn't take each say why.
#[test]
fn the_palette_imports_references_under_the_centre_it_was_chosen_on() {
    use super::super::import_refs::PickFor;
    use crate::scene::files_pane::Picked;
    let (mut app, dir) = app("refs-palette", 2560.0, 1400.0);
    let outside = delve::testdir::TestDir::new("refs-palette-src");
    let refs = bib(&outside.join("refs.bib"), &[("Picked Work", None), ("Other Picked Work", None)]);
    let asks = waiting_picker(&mut app);

    assert_eq!(app.scene.focus, "claim");
    app.run_palette_action("core.import_references", now());
    assert_eq!(asks.borrow().len(), 1, "the dialog was asked");
    assert_eq!(asks.borrow()[0].0, PickFor::References { under: "claim".into() }, "for references, under the centre");
    // The centre moves before the dialog answers.
    app.scene.go("kid", now(), false);
    let (_, done) = asks.borrow_mut().pop().unwrap();
    done(Picked::Files(vec![refs.clone()]));
    assert!(app.poll_picked());
    let made = works(&dir);
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(made.iter().all(|(_, t)| t.contains("parents:\n  - claim\n")), "under the page chosen on: {made:?}");
    assert!(said(&app).starts_with("Added 2 works under \"Claim\""), "{:?}", said(&app));
    ctrl(&mut app, "z");
    assert!(works(&dir).is_empty(), "one Ctrl+Z");

    // A closed dialog; no dialog.
    app.run_palette_action("core.import_references", now());
    let (_, done) = asks.borrow_mut().pop().unwrap();
    done(Picked::Cancelled);
    app.poll_picked();
    assert_eq!(said(&app), "Imported nothing: the dialog was closed");
    app.run_palette_action("core.import_references", now());
    let (_, done) = asks.borrow_mut().pop().unwrap();
    done(Picked::NoDialog);
    app.poll_picked();
    assert_eq!(said(&app), "No file dialog opens here: drop the file on a page, or run delve ingest FILE");

    // The page it was for is deleted before the answer: nothing written.
    app.run_palette_action("core.import_references", now());
    assert_eq!(asks.borrow()[0].0, PickFor::References { under: "kid".into() });
    std::fs::remove_file(dir.join("pages/kid.md")).unwrap();
    let (_, done) = asks.borrow_mut().pop().unwrap();
    done(Picked::Files(vec![refs]));
    app.poll_picked();
    assert!(works(&dir).is_empty(), "nothing written");
    assert!(said(&app).starts_with("Imported nothing: the page kid"), "{:?}", said(&app));

    // A centre a drop wouldn't take (the README root): the row is dimmed
    // with its reason, and choosing it asks no dialog.
    app.scene.go(delve::graph::ROOT, now(), false);
    let row = app.scene.command_rows("import").into_iter().find(|r| r.id == "core.import_references").unwrap();
    assert!(row.dimmed, "dimmed on the root");
    let why = app.scene.command_refusal("core.import_references").flatten().expect("a reason");
    app.run_palette_action("core.import_references", now());
    assert!(asks.borrow().is_empty(), "no dialog asked");
    assert_eq!(said(&app), why);
}
