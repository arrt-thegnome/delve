//! Drag-and-drop files onto pages (10.7b): map cards, page mode reading &
//! writing, detached page window, work-page PDF `file:` rule, folder refusal,
//! same-bytes reuse, long notes, and one-step Ctrl+Z undo.

use super::page_mode_tests::{ctrl, mid, named, now};
use super::*;
use crate::plex::Group;
use crate::scene::file_drop::DragTarget;

/// Centre of the first visible neighbor card in `group`, in physical pixels.
fn card_point(app: &App, group: Group, id: &str) -> (f32, f32) {
    let list = app.scene.list(group);
    let g = app.scene.layout.group(group).expect("group laid out");
    let st = g.stations.iter().find(|st| list.get(st.index).is_some_and(|n| n.id == id)).expect("card visible");
    let (x, y) = mid(st.plate);
    (x * app.scene.scale, y * app.scene.scale)
}

/// Centre of the hub card, in physical pixels.
fn hub_point(app: &App) -> (f32, f32) {
    let (x, y) = mid(app.scene.layout.hub);
    (x * app.scene.scale, y * app.scene.scale)
}

/// A point on the empty map die, not hitting any card or hub.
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

#[test]
fn map_drop_on_card_highlights_and_appends_files_in_drop_order() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-map-card", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());

    let pt = card_point(&app, Group::Children, "kid");
    assert!(app.drag_hover(Win::Main, pt), "hovering a card changes drag target");
    assert!(matches!(app.scene.drag_target(), Some(DragTarget::MapPage { id, .. }) if id == "kid"), "target is kid: {:?}", app.scene.drag_target());
    // Moving 1 px within the same card doesn't trigger a needless redraw.
    assert!(!app.drag_hover(Win::Main, (pt.0 + 1.0, pt.1)), "same card needs no redraw");

    let focus_tint = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, app.scene.theme.focus, 1.0).tint;
    let quads = app.scene.frame(&gpu, now());
    let has_highlight = quads.iter().any(|q| q.picture.is_none() && q.tint[0..3] == focus_tint[0..3] && q.tint[3] > 0.0 && q.tint[3] < 0.5);
    assert!(has_highlight, "map card drop highlight drawn in theme.focus");

    let outside = delve::testdir::TestDir::new("drop-map-src");
    let f1 = outside.join("first.png");
    let f2 = outside.join("second.txt");
    std::fs::write(&f1, b"png-bytes").unwrap();
    std::fs::write(&f2, b"txt-bytes").unwrap();

    assert!(app.apply_file_drop(Win::Main, pt, &[f1, f2]));
    assert!(app.scene.drag_target().is_none(), "drop clears drag hover");
    assert_eq!(std::fs::read(dir.join("files/first.png")).unwrap(), b"png-bytes");
    assert_eq!(std::fs::read(dir.join("files/second.txt")).unwrap(), b"txt-bytes");

    let kid_md = std::fs::read_to_string(dir.join("pages/kid.md")).unwrap();
    assert!(kid_md.ends_with("![[first.png]]\n![[second.txt]]\n"), "appended in drop order: {kid_md:?}");
    let said = app.scene.said_text().unwrap_or("");
    assert!(said.contains("2 files") && said.contains("Kid"), "Just changed names drop: {said:?}");
}

#[test]
fn folder_drop_is_refused_and_copies_nothing() {
    let (mut app, dir) = app("drop-folder", 2560.0, 1400.0);
    let before = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    let pt = hub_point(&app);

    let outside = delve::testdir::TestDir::new("drop-folder-src");
    let folder = outside.join("my-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let file = outside.join("ok.txt");
    std::fs::write(&file, b"ok").unwrap();

    // Mixed folder + file: refused calmly, nothing copied, page untouched.
    assert!(app.apply_file_drop(Win::Main, pt, &[file, folder]));
    let said = app.scene.said_text().unwrap_or("");
    assert!(said.starts_with("Not dropped:") && said.contains("folder"), "refusal mentions folder: {said:?}");
    assert!(delve::files::list(&dir).is_empty(), "nothing copied into files/");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), before, "page unchanged");
}

#[test]
fn empty_map_drop_writes_and_copies_nothing() {
    let (mut app, dir) = app("drop-empty", 2560.0, 1400.0);
    let before = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    let pt = empty_map_point(&app);

    assert!(!app.drag_hover(Win::Main, pt));
    assert!(app.scene.drag_target().is_none());

    let outside = delve::testdir::TestDir::new("drop-empty-src");
    let f = outside.join("a.txt");
    std::fs::write(&f, b"hello").unwrap();

    assert!(!app.apply_file_drop(Win::Main, pt, &[f]));
    assert!(delve::files::list(&dir).is_empty(), "nothing copied");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), before);
}

#[test]
fn one_ctrl_z_undoes_dropped_lines_while_keeping_files() {
    let (mut app, dir) = app("drop-undo", 2560.0, 1400.0);
    let work_path = dir.join("pages/book.md");
    let work_before = "---\ntitle: Book\nkind: work\nparents:\n  - topic\n---\nNotes on the book.\n";
    std::fs::write(&work_path, work_before).unwrap();
    app.scene.reload();
    app.scene.go("book", now(), false);
    let pt = hub_point(&app);

    let outside = delve::testdir::TestDir::new("drop-undo-src");
    let pdf = outside.join("scan.pdf");
    let img = outside.join("plate.png");
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    std::fs::write(&img, b"PNG").unwrap();

    assert!(app.apply_file_drop(Win::Main, pt, &[pdf, img]));
    let after = std::fs::read_to_string(&work_path).unwrap();
    assert!(after.contains("file: scan.pdf"), "file: set: {after:?}");
    assert!(after.contains("![[plate.png]]"), "embed added: {after:?}");

    // One Ctrl+Z reverts BOTH file: and ![[plate.png]] byte-for-byte.
    ctrl(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&work_path).unwrap(), work_before, "one Ctrl+Z restores page byte-for-byte");
    assert!(dir.join("files/scan.pdf").is_file(), "copied pdf stays in files/");
    assert!(dir.join("files/plate.png").is_file(), "copied image stays in files/");
}

#[test]
fn same_bytes_file_in_files_is_reused() {
    let (mut app, dir) = app("drop-reuse", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/chart.png"), b"exact-same-bytes").unwrap();

    let outside = delve::testdir::TestDir::new("drop-reuse-src");
    let f = outside.join("chart.png");
    std::fs::write(&f, b"exact-same-bytes").unwrap();

    let pt = hub_point(&app);
    assert!(app.apply_file_drop(Win::Main, pt, &[f]));
    let names: Vec<String> = delve::files::list(&dir).into_iter().map(|e| e.name).collect();
    assert_eq!(names, vec!["chart.png"], "no -2 duplicate created");
    let md = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    assert!(md.contains("![[chart.png]]"), "reuses existing filename: {md:?}");
}

#[test]
fn pdf_on_work_page_sets_file_once_and_embeds_second_or_non_work() {
    let (mut app, dir) = app("drop-work-pdf", 2560.0, 1400.0);
    let work_path = dir.join("pages/work.md");
    std::fs::write(&work_path, "---\ntitle: Treatise\nkind: work\nparents:\n  - topic\n---\nSummary.\n").unwrap();
    app.scene.reload();
    app.scene.go("work", now(), false);

    let outside = delve::testdir::TestDir::new("drop-work-pdf-src");
    let pdf1 = outside.join("first.pdf");
    let pdf2 = outside.join("second.pdf");
    let pdf3 = outside.join("third.pdf");
    std::fs::write(&pdf1, b"%PDF-1").unwrap();
    std::fs::write(&pdf2, b"%PDF-2").unwrap();
    std::fs::write(&pdf3, b"%PDF-3").unwrap();

    let pt = hub_point(&app);
    // First PDF on work page with no file: sets file:.
    assert!(app.apply_file_drop(Win::Main, pt, &[pdf1]));
    let after1 = std::fs::read_to_string(&work_path).unwrap();
    assert!(after1.contains("file: first.pdf"), "first PDF sets file:: {after1:?}");
    assert!(!after1.contains("![[first.pdf]]"), "first PDF is not also embedded: {after1:?}");

    // Second PDF on same work page appends ![[second.pdf]] without overwriting file:.
    assert!(app.apply_file_drop(Win::Main, pt, &[pdf2]));
    let after2 = std::fs::read_to_string(&work_path).unwrap();
    assert!(after2.contains("file: first.pdf"), "original file: preserved: {after2:?}");
    assert!(after2.contains("![[second.pdf]]"), "second PDF embedded: {after2:?}");

    // PDF on a non-work page (kind: claim) appends ![[third.pdf]], never sets file:.
    app.scene.go("claim", now(), false);
    let pt_claim = hub_point(&app);
    assert!(app.apply_file_drop(Win::Main, pt_claim, &[pdf3]));
    let claim_after = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    assert!(!claim_after.contains("file: third.pdf"), "claim does not get file:: {claim_after:?}");
    assert!(claim_after.contains("![[third.pdf]]"), "claim embeds PDF: {claim_after:?}");
}

#[test]
fn page_mode_reading_marker_and_line_insert_and_writing_cursor() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-page-mode", 2560.0, 1400.0);
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nFirst paragraph.\n\nSecond paragraph.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());

    // Enter page mode.
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());

    // Hover in the middle text column between paragraph 1 and paragraph 2.
    let area = app.scene.text_area();
    let s = app.scene.scale;
    let hover_pt = ((area.x + area.w / 2.0) * s, (area.y + 52.0) * s);
    assert!(app.drag_hover(Win::Main, hover_pt));
    assert!(matches!(app.scene.drag_target(), Some(DragTarget::ReadingLine { .. })), "reading target: {:?}", app.scene.drag_target());

    // Frame draws the thin horizontal insertion marker in theme.focus.
    let focus_tint = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, app.scene.theme.focus, 1.0).tint;
    let quads = app.scene.frame(&gpu, now());
    let has_marker = quads.iter().any(|q| q.picture.is_none() && q.tint[0..3] == focus_tint[0..3] && q.rect[3] <= 3.0 * s && q.rect[2] > 100.0 * s);
    assert!(has_marker, "thin insertion marker drawn across reading text column");

    // DragLeft clears the marker.
    assert!(app.drag_leave());
    assert!(app.scene.drag_target().is_none());

    // Drop a file at the top of the reading column (before First paragraph).
    let outside = delve::testdir::TestDir::new("drop-pm-src");
    let f = outside.join("top.png");
    std::fs::write(&f, b"TOP").unwrap();
    let top_pt = ((area.x + area.w / 2.0) * s, (area.y + 8.0) * s);
    assert!(app.apply_file_drop(Win::Main, top_pt, &[f]));
    let md = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    let embed_pos = md.find("![[top.png]]").expect("embed inserted");
    let first_pos = md.find("First paragraph.").expect("first para kept");
    assert!(embed_pos < first_pos, "inserted before first paragraph: {md:?}");

    // Drop a file between First paragraph and Second paragraph.
    app.scene.frame(&gpu, now());
    let f_mid = outside.join("mid.png");
    std::fs::write(&f_mid, b"MID").unwrap();
    // Refresh claim to two clean paragraphs, frame, then hover between them.
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nFirst paragraph.\n\nSecond paragraph.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    let mid_pt = ((area.x + area.w / 2.0) * s, (area.y + 48.0) * s);
    assert!(app.apply_file_drop(Win::Main, mid_pt, &[f_mid]));
    let md_mid = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    let p1 = md_mid.find("First paragraph.").expect("p1");
    let pm = md_mid.find("![[mid.png]]").expect("mid");
    let p2 = md_mid.find("Second paragraph.").expect("p2");
    assert!(p1 < pm && pm < p2, "inserted between paragraphs: {md_mid:?}");

    // Switch to writing (Ctrl+E), place cursor at start, drop another file at cursor.
    app.scene.start_edit();
    assert!(app.scene.edit.is_some());
    app.scene.edit_with(|e, t| e.cursor_to(t, 0, 0));
    let f2 = outside.join("cursor.png");
    std::fs::write(&f2, b"CUR").unwrap();
    assert!(app.drag_hover(Win::Main, hover_pt));
    assert_eq!(app.scene.drag_target(), Some(&DragTarget::Writing));
    assert!(app.apply_file_drop(Win::Main, hover_pt, &[f2]));
    let edit_text = app.scene.edit.as_ref().unwrap().text();
    assert!(edit_text.starts_with("![[cursor.png]]"), "inserted at cursor: {edit_text:?}");
}

#[test]
fn detached_page_window_and_long_note_and_welcome_block() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-page-win", 2560.0, 1400.0);
    // Long note (`long: true`) must accept drops normally.
    std::fs::write(dir.join("pages/longnote.md"), "---\ntitle: Long Note\nlong: true\nparents:\n  - topic\n---\nBody of a long note.\n").unwrap();
    app.scene.reload();
    app.scene.go("longnote", now(), false);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    app.scene.frame(&gpu, now());
    app.scene.page_frame(&gpu, now());

    let area = app.scene.on_page(|sc| sc.text_area());
    // Convert scene logical coordinates inside page window back to page window physical pixels.
    let pw_pt = ((area.x - crate::plex::PAGE_X + area.w / 2.0), area.y + 40.0);
    assert!(app.drag_hover(Win::Page, pw_pt));
    assert!(matches!(app.scene.drag_target(), Some(DragTarget::ReadingLine { id, .. }) if id == "longnote"), "page window target: {:?}", app.scene.drag_target());

    let outside = delve::testdir::TestDir::new("drop-pw-src");
    let f = outside.join("note-pic.png");
    std::fs::write(&f, b"LONG").unwrap();
    assert!(app.apply_file_drop(Win::Page, pw_pt, &[f]));
    let md = std::fs::read_to_string(dir.join("pages/longnote.md")).unwrap();
    assert!(md.contains("![[note-pic.png]]"), "long note accepted drop in page window: {md:?}");

    // Detached page window drags are blocked while Welcome Hub is open.
    let drag_left = WindowEvent::DragLeft { id: winit::data_transfer::DataTransferId::from_raw(0) };
    assert!(page_win::page_event_blocked_by_welcome(true, &drag_left));
    assert!(!page_win::page_event_blocked_by_welcome(false, &drag_left));
}

#[test]
fn drop_unlists_from_trash_list_and_ignores_modals_covers_and_root() {
    let (mut app, dir) = app("drop-guards", 2560.0, 1400.0);
    let gone = dir.join("files-gone.txt");
    std::fs::write(&gone, "a.pdf\t2026-12-01\nback.png\t2026-12-02\n").unwrap();

    let outside = delve::testdir::TestDir::new("drop-guards-src");
    let f = outside.join("back.png");
    std::fs::write(&f, b"BACK").unwrap();
    let pt = hub_point(&app);

    // Dropping a name on files-gone.txt removes it from the trash list, and Ctrl+Z restores it.
    assert!(app.apply_file_drop(Win::Main, pt, std::slice::from_ref(&f)));
    assert_eq!(std::fs::read_to_string(&gone).unwrap(), "a.pdf\t2026-12-01\n");
    ctrl(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&gone).unwrap(), "a.pdf\t2026-12-01\nback.png\t2026-12-02\n");

    // Modal open (Find Ctrl+K): drag hover and drop are ignored.
    ctrl(&mut app, "k");
    assert!(!app.drag_hover(Win::Main, pt));
    assert!(!app.apply_file_drop(Win::Main, pt, std::slice::from_ref(&f)));
    named(&mut app, NamedKey::Escape);

    // Cover open (Timeline T): drag hover and drop are ignored.
    super::page_mode_tests::typed(&mut app, "t");
    assert!(app.scene.cover_open());
    assert!(!app.drag_hover(Win::Main, pt));
    assert!(!app.apply_file_drop(Win::Main, pt, std::slice::from_ref(&f)));
    named(&mut app, NamedKey::Escape);

    // Root page (README.md): read-only, drag hover and drop are ignored.
    app.scene.go(delve::graph::ROOT, now(), false);
    let root_pt = hub_point(&app);
    assert!(!app.drag_hover(Win::Main, root_pt));
    assert!(!app.apply_file_drop(Win::Main, root_pt, &[f]));
}

/// Review r1 (Blocking #1): leading blank line after `---` must not shift
/// reading-mode insertion offsets into the middle of a sentence.
#[test]
fn reading_drop_with_leading_blank_line_keeps_clean_paragraph_boundary() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-leading-blank", 2560.0, 1400.0);
    std::fs::write(
        dir.join("pages/blank.md"),
        "---\ntitle: Blank Lead\nparents:\n  - topic\n---\n\nFirst paragraph.\n\nSecond paragraph.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("blank", now(), false);
    assert!(app.scene.open_page_mode());
    app.scene.frame(&gpu, now());

    let area = app.scene.text_area();
    // Sweep y across the reading area to find slot 1 (between First and Second paragraph).
    let mut mid_pt = None;
    for step in 0..40 {
        let y = area.y + 10.0 + step as f32 * 8.0;
        app.drag_hover(Win::Main, (area.x + area.w / 2.0, y));
        if matches!(app.scene.drag_target(), Some(DragTarget::ReadingLine { slot: 1, total_slots: 2, .. })) {
            mid_pt = Some((area.x + area.w / 2.0, y));
            break;
        }
    }
    let mid_pt = mid_pt.expect("found slot 1 between the two paragraphs");
    let outside = delve::testdir::TestDir::new("drop-blank-src");
    let f = outside.join("mid.png");
    std::fs::write(&f, b"MID").unwrap();
    assert!(app.apply_file_drop(Win::Main, mid_pt, &[f]));

    let md = std::fs::read_to_string(dir.join("pages/blank.md")).unwrap();
    assert!(md.contains("First paragraph.\n\n![[mid.png]]\n\nSecond paragraph."), "clean boundary, no split punctuation: {md:?}");
}

/// Review r1 (Blocking #1 & #2): `long: true` page with `# Heading` and
/// `## Sources` keeps map drops before `## Sources` and top reading drops
/// below `# Heading`.
#[test]
fn long_note_drops_stay_between_heading_and_sources() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-long-sections", 2560.0, 1400.0);
    std::fs::write(
        dir.join("pages/essay.md"),
        "---\ntitle: Essay\nlong: true\nparents:\n  - topic\n---\n# Essay Heading\n\nBody paragraph.\n\n## Sources\n- Source one\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("essay", now(), false);
    app.scene.frame(&gpu, now());

    let outside = delve::testdir::TestDir::new("drop-long-src");
    let f_end = outside.join("end.png");
    let f_top = outside.join("top.png");
    std::fs::write(&f_end, b"END").unwrap();
    std::fs::write(&f_top, b"TOP").unwrap();

    // Map drop appends before `## Sources`, never inside it.
    let pt = hub_point(&app);
    assert!(app.apply_file_drop(Win::Main, pt, &[f_end]));
    let md = std::fs::read_to_string(dir.join("pages/essay.md")).unwrap();
    let end_idx = md.find("![[end.png]]").expect("end.png written");
    let src_idx = md.find("## Sources").expect("## Sources preserved");
    assert!(end_idx < src_idx, "map drop must land before ## Sources: {md:?}");

    // Top reading drop (`slot == 0`) lands below `# Essay Heading`, never above it.
    assert!(app.scene.open_page_mode());
    app.scene.frame(&gpu, now());
    let area = app.scene.text_area();
    let top_pt = (area.x + area.w / 2.0, area.y + 4.0);
    assert!(app.apply_file_drop(Win::Main, top_pt, &[f_top]));
    let md2 = std::fs::read_to_string(dir.join("pages/essay.md")).unwrap();
    let head_idx = md2.find("# Essay Heading").expect("# Essay Heading preserved");
    let top_idx = md2.find("![[top.png]]").expect("top.png written");
    let body_idx = md2.find("Body paragraph.").expect("Body paragraph preserved");
    assert!(head_idx < top_idx && top_idx < body_idx, "top drop must land between heading and body: {md2:?}");
}

/// Review r1 (Blocking #1): reading drop after an existing 2-file `![[a]]\n![[b]]`
/// block maps pieces accurately instead of falling back to byte 0.
#[test]
fn reading_drop_after_multi_file_embed_block_does_not_jump_to_top() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-after-embeds", 2560.0, 1400.0);
    std::fs::write(
        dir.join("pages/embeds.md"),
        "---\ntitle: Embeds\nparents:\n  - topic\n---\nIntro paragraph.\n\n![[a.pdf]]\n![[b.pdf]]\n\nClosing paragraph.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("embeds", now(), false);
    assert!(app.scene.open_page_mode());
    app.scene.frame(&gpu, now());

    let area = app.scene.text_area();
    let mut slot1 = None;
    for step in 0..50 {
        let y = area.y + 8.0 + step as f32 * 8.0;
        app.drag_hover(Win::Main, (area.x + area.w / 2.0, y));
        if matches!(app.scene.drag_target(), Some(DragTarget::ReadingLine { slot: 1, .. })) {
            slot1 = Some((area.x + area.w / 2.0, y));
            break;
        }
    }
    let slot1 = slot1.expect("found slot 1 after Intro paragraph");
    let outside = delve::testdir::TestDir::new("drop-embeds-src");
    let f = outside.join("c.pdf");
    std::fs::write(&f, b"C").unwrap();
    assert!(app.apply_file_drop(Win::Main, slot1, &[f]));

    let md = std::fs::read_to_string(dir.join("pages/embeds.md")).unwrap();
    let intro_idx = md.find("Intro paragraph.").unwrap();
    let c_idx = md.find("![[c.pdf]]").unwrap();
    assert!(c_idx > intro_idx, "slot 1 drop must land after Intro paragraph, not at byte 0: {md:?}");
}

/// Review r1 (Blocking #3): dragging over docked Properties (`Ctrl+I`) does not
/// resolve a ReadingLine or mutate the page.
#[test]
fn drag_over_docked_properties_is_ignored() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("drop-props-block", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "i");
    app.scene.frame(&gpu, now());

    let full = app.scene.text_area();
    let props_pt = (full.x + full.w / 2.0, full.y + 16.0);
    assert!(!app.drag_hover(Win::Main, props_pt), "hover over docked Properties must be ignored");
    assert_eq!(app.scene.drag_target(), None);

    let outside = delve::testdir::TestDir::new("drop-props-src");
    let f = outside.join("nope.png");
    std::fs::write(&f, b"NOPE").unwrap();
    assert!(!app.apply_file_drop(Win::Main, props_pt, &[f]));
    assert!(!dir.join("files/nope.png").exists(), "dropping on Properties copies nothing");
}
