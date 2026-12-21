//! Plan 9.3d: a double-click on a word in a thought's own text opens
//! writing (Ctrl+E) there, with that word selected in the raw file. One
//! test per case, each on what the scene does: presses and releases go
//! through `edit_mouse_down`/`text_mouse_down` and `edit_mouse_up`/
//! `text_mouse_up`, then `click`, in the order the app sends them.

use std::time::{Duration, Instant};

use super::*;

/// The test library with Claim's text set to `body`, focused on Claim.
fn lib(name: &str, body: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = caps::test_scene(&format!("write-at-{name}"), 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\n{body}\n"),
    )
    .unwrap();
    scene.reload();
    (scene, dir)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '’'
}

/// Where the `n`th (from 0) drawn whole-word `word` is in the notes, in
/// physical pixels of the window the notes are in (call inside `on_page`
/// for the page window): the middle of its first letter's line.
fn word_point(scene: &Scene, word: &str, n: usize) -> Option<(f32, f32)> {
    let notes = scene.notes.as_ref()?;
    let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
    let mut seen = 0;
    for p in &notes.pieces {
        for line in &p.lines {
            let text = line.text.as_str();
            for (at, _) in text.match_indices(word) {
                let before = text[..at].chars().next_back().is_some_and(is_word);
                let after = text[at + word.len()..].chars().next().is_some_and(is_word);
                if before || after {
                    continue;
                }
                if seen < n {
                    seen += 1;
                    continue;
                }
                let g = line.glyphs.iter().find(|g| g.start >= at)?;
                let x = x0 + p.x + g.x + g.w.min(4.0) / 2.0 + 0.5;
                let y = top + p.y + line.top + line.height / 2.0;
                return Some((x * s, y * s));
            }
        }
    }
    None
}

/// The shot harness's `Scene::word_point` (`--edit-word`) finds the same
/// place as this file's own helper.
#[test]
fn the_shot_harness_finds_the_same_word() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("point", "the cat and the dog");
    let _ = scene.frame(&gpu, Instant::now());
    assert_eq!(scene.word_point("the", 1), word_point(&scene, "the", 1));
    assert!(scene.word_point("the", 1).is_some());
}

fn press(scene: &mut Scene, (x, y): (f32, f32), at: Instant) -> bool {
    scene.edit_mouse_down(x, y, at) || scene.text_mouse_down(x, y, at)
}

/// The release as the app sends it: a drag or multi-click keeps it,
/// else it's a click.
fn release(scene: &mut Scene, (x, y): (f32, f32), at: Instant) {
    if !scene.edit_mouse_up() && !scene.text_mouse_up() {
        scene.click(x, y, at);
    }
}

/// Two presses and releases 120 ms apart at `p`, a frame drawn between.
fn double_click(scene: &mut Scene, gpu: &Gpu, p: (f32, f32), t0: Instant) {
    press(scene, p, t0);
    release(scene, p, t0);
    let _ = scene.frame(gpu, t0);
    let t1 = t0 + Duration::from_millis(120);
    press(scene, p, t1);
    release(scene, p, t1);
}

/// The raw text with the editor's selection (or its cursor, with none)
/// written as `§`: where writing put the click.
fn marked(scene: &mut Scene) -> String {
    scene.edit_with(|e, t| e.insert(t, "§"));
    scene.edit.as_ref().expect("writing is open").text()
}

/// Draws the notes, double-clicks the `n`th drawn `word`, and gives back
/// the raw text marked where writing selected.
fn write_at(scene: &mut Scene, gpu: &Gpu, word: &str, n: usize) -> String {
    let _ = scene.frame(gpu, Instant::now());
    let p = word_point(scene, word, n).unwrap_or_else(|| panic!("{word:?} #{n} is drawn"));
    double_click(scene, gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "a double-click on {word:?} opens writing");
    marked(scene)
}

#[test]
fn a_double_click_on_a_word_opens_writing_with_it_selected() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("main", "Alpha beta gamma.\n\nSecond paragraph here.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "beta", 0).unwrap();
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened");
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));
    assert_eq!(marked(&mut scene), "Alpha § gamma.\n\nSecond paragraph here.");
}

#[test]
fn the_same_in_the_page_window() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("page", "Alpha beta gamma.\n\nSecond paragraph here.");
    scene.open_page_window(720.0, 1280.0, 2.0);
    let _ = scene.frame(&gpu, Instant::now());
    let _ = scene.page_frame(&gpu, Instant::now());
    let t0 = Instant::now();
    scene.on_page(|scene| {
        let p = word_point(scene, "paragraph", 0).expect("drawn in the page window");
        press(scene, p, t0);
        release(scene, p, t0);
        let t1 = t0 + Duration::from_millis(120);
        press(scene, p, t1);
        release(scene, p, t1);
    });
    assert!(scene.edit.is_some(), "writing opened from the page window");
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("paragraph"));
    assert_eq!(marked(&mut scene), "Alpha beta gamma.\n\nSecond § here.");
}

/// Ctrl+C while writing copies the editor's selection (`edit_key` in
/// `src/app.rs`, `e.selected()`; not driven through the app here, since
/// that writes the desktop's clipboard): the clicked word, and no reading
/// selection is left to copy instead.
#[test]
fn ctrl_c_right_after_copies_the_clicked_word() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("copy", "Alpha beta gamma.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "gamma", 0).unwrap();
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened");
    assert_eq!(scene.edit.as_ref().and_then(|e| e.selected()).as_deref(), Some("gamma"), "what Ctrl+C copies");
    scene.copied = None;
    assert!(!scene.copy_text_selection(), "no reading selection left behind");
}

/// Writing opens with the clicked word on the line it was clicked on, not
/// at the frame's edge (the raw text is laid out longer than reading's).
#[test]
fn the_word_stays_where_it_was_clicked() {
    let Some(gpu) = tests::gpu() else { return };
    let body: String = (0..40).map(|i| format!("- **Line {i}** of the notes, with [[Kid]] and *marks* to drop.\n")).collect();
    let (mut scene, _dir) = lib("stays", body.trim_end());
    let _ = scene.frame(&gpu, Instant::now());
    scene.scroll_notes(400.0);
    let _ = scene.frame(&gpu, Instant::now());
    let (area, s) = (scene.text_area(), scene.scale);
    let p = (0..40).filter_map(|n| word_point(&scene, "notes", n)).find(|p| p.1 / s > area.y + area.h / 2.0 && p.1 / s < area.bottom() - 40.0).expect("one in the lower half");
    double_click(&mut scene, &gpu, p, Instant::now());
    assert_eq!(scene.edit.as_ref().and_then(|e| e.selected()).as_deref(), Some("notes"));
    let s = scene.scale;
    let (_, y, line) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    let shown = scene.text_top() + (y + line / 2.0) / s;
    assert!((shown - p.1 / s).abs() <= line / s, "drawn at {shown}, clicked at {}", p.1 / s);
}

#[test]
fn esc_right_after_with_nothing_typed_leaves_the_file_alone() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, dir) = lib("esc", "Alpha beta gamma.");
    let path = dir.join("pages/claim.md");
    let bytes = std::fs::read(&path).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "gamma", 0).unwrap();
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened");
    assert!(scene.end_edit(), "Esc closes writing");
    assert!(scene.edit.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "byte for byte");
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), modified, "not written at all");
}

#[test]
fn a_third_click_selects_the_line_in_the_editor() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("triple", "First paragraph here.\n\nAlpha beta gamma.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "beta", 0).unwrap();
    let t0 = Instant::now();
    double_click(&mut scene, &gpu, p, t0);
    assert!(scene.edit.is_some(), "writing opened");
    let _ = scene.frame(&gpu, t0);
    let t2 = t0 + Duration::from_millis(240);
    assert!(press(&mut scene, p, t2), "the editor takes the third press");
    release(&mut scene, p, t2);
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("Alpha beta gamma."));
}

// ---- the mapping, each case on what the editor selects ----

#[test]
fn the_second_of_three_words_maps_to_the_second() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("second", "the cat and the dog and the bird");
    assert_eq!(write_at(&mut scene, &gpu, "the", 1), "the cat and § dog and the bird");
}

#[test]
fn words_after_links_map_past_their_marks() {
    let Some(gpu) = tests::gpu() else { return };
    let body = "See [[Kid]] after that. Read [the page](kid.md) later on.";
    let (mut scene, _dir) = lib("after-wiki", body);
    assert_eq!(write_at(&mut scene, &gpu, "after", 0), "See [[Kid]] § that. Read [the page](kid.md) later on.");
    let (mut scene, _dir) = lib("after-page", body);
    assert_eq!(write_at(&mut scene, &gpu, "later", 0), "See [[Kid]] after that. Read [the page](kid.md) § on.");
    // A link's own words: its first click follows it, as a single click
    // does today (`pointer.rs`, `click_note_link`), so writing doesn't open
    // here. (Where a link's words map to is tested alone, in
    // `write_at_map_tests.rs`.)
    let (mut scene, _dir) = lib("in-page", body);
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "page", 0).unwrap();
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_none(), "a double-click on a link follows it");
    assert_eq!(scene.focus, "kid");
}

#[test]
fn bold_and_italic_select_the_word_not_the_stars() {
    let Some(gpu) = tests::gpu() else { return };
    let body = "Some **bold** and *italic* and _under_ words.";
    let (mut scene, _dir) = lib("bold", body);
    assert_eq!(write_at(&mut scene, &gpu, "bold", 0), "Some **§** and *italic* and _under_ words.");
    let (mut scene, _dir) = lib("italic", body);
    assert_eq!(write_at(&mut scene, &gpu, "italic", 0), "Some **bold** and *§* and _under_ words.");
    let (mut scene, _dir) = lib("under", body);
    assert_eq!(write_at(&mut scene, &gpu, "under", 0), "Some **bold** and *italic* and _§_ words.");
}

#[test]
fn a_list_item_a_quote_and_a_heading() {
    let Some(gpu) = tests::gpu() else { return };
    let body = "## Heading word\n\n- item one\n- item two\n\n1. first step\n2. second step\n\n> quoted word here";
    let (mut scene, _dir) = lib("list", body);
    assert_eq!(write_at(&mut scene, &gpu, "two", 0), body.replace("item two", "item §"));
    let (mut scene, _dir) = lib("numbered", body);
    assert_eq!(write_at(&mut scene, &gpu, "second", 0), body.replace("second step", "§ step"));
    let (mut scene, _dir) = lib("quote", body);
    assert_eq!(write_at(&mut scene, &gpu, "quoted", 0), body.replace("quoted word", "§ word"));
    let (mut scene, _dir) = lib("heading", body);
    assert_eq!(write_at(&mut scene, &gpu, "Heading", 0), body.replace("Heading word", "§ word"));
}

#[test]
fn a_word_after_a_code_block() {
    let Some(gpu) = tests::gpu() else { return };
    let body = "```rust\nthe code\n```\n\nthe code after it.";
    let (mut scene, _dir) = lib("code", body);
    assert_eq!(write_at(&mut scene, &gpu, "code", 1), "```rust\nthe code\n```\n\nthe § after it.");
}

#[test]
fn non_ascii_text_stays_on_char_boundaries() {
    let Some(gpu) = tests::gpu() else { return };
    let body = "Un café—très bon, naïve.";
    let (mut scene, _dir) = lib("cafe", body);
    assert_eq!(write_at(&mut scene, &gpu, "très", 0), "Un café—§ bon, naïve.");
    let (mut scene, _dir) = lib("cafe2", body);
    assert_eq!(write_at(&mut scene, &gpu, "café", 0), "Un §—très bon, naïve.");
    let (mut scene, _dir) = lib("naive", body);
    assert_eq!(write_at(&mut scene, &gpu, "naïve", 0), "Un café—très bon, §.");
}

/// Reading shows Kid's title for `[kid.md](kid.md)`, and it's a link: the
/// double-click's first click follows it, as a single click does today,
/// so writing doesn't open on this page. (The mapping sends that title to
/// the whole link, `a_link_shown_as_a_title_maps_to_the_whole_link` in
/// `write_at_map_tests.rs`, but no press reaches it.)
#[test]
fn a_link_shown_as_the_other_pages_title_is_followed_on_the_first_click() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("title-link", "First line.\n\nSee [kid.md](kid.md) now.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "Kid", 0).expect("the link shows Kid's title");
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_none(), "no writing: the link was followed");
    assert_eq!(scene.focus, "kid");
}

/// `snake\_case` reads as one word, "snake_case", which the raw text
/// doesn't have (its `\` splits it): writing opens at the start of its
/// paragraph, saying nothing new.
#[test]
fn a_word_the_raw_text_lacks_opens_at_its_paragraph() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("fallback", "First para.\n\nSee snake\\_case here.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "snake_case", 0).expect("drawn as one word");
    let said = scene.said_text().map(str::to_string);
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened");
    assert_eq!(scene.edit.as_ref().unwrap().selected(), None, "no wrong word selected");
    assert_eq!(scene.said_text().map(str::to_string), said, "the footer says nothing new");
    assert_eq!(marked(&mut scene), "First para.\n\n§See snake\\_case here.");
}

// ---- where a double-click still only selects a word ----

/// Double-clicks the first drawn `word` and checks that it's selected in
/// reading (Ctrl+C copies it) and writing didn't open.
fn only_selects(scene: &mut Scene, gpu: &Gpu, word: &str) {
    let _ = scene.frame(gpu, Instant::now());
    let p = word_point(scene, word, 0).unwrap_or_else(|| panic!("{word:?} is drawn"));
    double_click(scene, gpu, p, Instant::now());
    assert!(scene.edit.is_none(), "a double-click on {word:?} doesn't open writing");
    scene.copied = None;
    assert!(scene.copy_text_selection(), "{word:?} is selected");
    assert_eq!(scene.copied.as_deref(), Some(word));
}

#[test]
fn a_long_note_a_topic_and_the_readme_only_select() {
    let Some(gpu) = tests::gpu() else { return };
    for kind in [Kind::Note, Kind::Topic] {
        let (mut scene, _dir) = lib(&format!("kind-{kind:?}"), "Alpha beta gamma.");
        scene.graph.thoughts.get_mut("claim").unwrap().kind = kind;
        only_selects(&mut scene, &gpu, "beta");
    }
    let (mut scene, _dir) = lib("root", "Alpha beta gamma.");
    scene.go("library", Instant::now(), true);
    assert_eq!(scene.thought().kind, Kind::Root);
    only_selects(&mut scene, &gpu, "truth");
}

#[test]
fn the_title_above_the_text_and_the_sources_below_only_select() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, dir) = lib("title", "Alpha beta gamma.");
    let long = "Claim with a title long enough that the heading has to cut it short, since it runs on and on through clause after clause, past every line the heading has room for, until it reaches somewhere quite far along at the very end";
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: {long}\nkind: claim\nparents:\n  - topic\nsources:\n  - A worn paperback.\n---\nAlpha beta gamma.\n"),
    )
    .unwrap();
    scene.reload();
    // Tall, so the sources are in view under the title.
    scene.resize(1440.0, 1400.0, 1.0);
    let _ = scene.frame(&gpu, Instant::now());
    assert!(scene.title_cut(), "precondition: the heading cuts the title, so it's drawn above the text");
    only_selects(&mut scene, &gpu, "somewhere");
    only_selects(&mut scene, &gpu, "paperback");
}

#[test]
fn a_review_note_above_the_text_only_selects() {
    let Some(gpu) = tests::gpu() else { return };
    let dir = delve::testdir::TestDir::new("write-at-review");
    let research = dir.join("research");
    std::fs::create_dir_all(research.join("thoughts")).unwrap();
    std::fs::write(research.join("README.md"), "# Research\n").unwrap();
    let path = research.join("thoughts/macy.md");
    let before = "---\ntitle: Macy\n---\nBody words.\n";
    let after = "---\ntitle: Macy\nlabel: disputed\nstatus: proposed\n---\nBody words.\n";
    std::fs::write(&path, after).unwrap();
    let agent = dir.join("agents/1");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("request.json"), serde_json::json!({ "request": "label it disputed", "research": research }).to_string()).unwrap();
    crate::agents::keep_copies(&agent, &[(path.clone(), Some(before.into()), Some(after.into()))]);
    let mut scene = Scene::new(research.clone());
    scene.dry = Some(Dry::default());
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), research.clone());
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("macy", Instant::now(), true);
    assert!(scene.review_note().is_some(), "precondition: the review note is drawn above the text");
    only_selects(&mut scene, &gpu, "label");
    // The body under it still opens writing.
    assert_eq!(write_at(&mut scene, &gpu, "words", 0), "Body §.");
}

#[test]
fn the_label_line_above_the_text_opens_nothing() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("label", "Alpha beta gamma.");
    scene.resize(2560.0, 1400.0, 1.0);
    assert!(scene.open_page_mode());
    let _ = scene.frame(&gpu, Instant::now());
    // Page mode's kind, title and meta line sit just above the text. They
    // aren't selectable text today (only the notes' pieces are), so a
    // double-click there selects nothing and opens nothing.
    assert!(scene.drew("Claim"), "the title line is drawn");
    let area = scene.text_area();
    let s = scene.scale;
    let p = ((area.x + 60.0) * s, (area.y - 10.0) * s);
    assert!(scene.notes.as_ref().is_some_and(|n| n.pieces.iter().all(|piece| scene.text_top() + piece.y > area.y - 10.0)), "the press is above every notes piece");
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_none(), "no writing from above the text");
    assert!(!scene.copy_text_selection(), "nothing selected there either");
}

#[test]
fn a_single_click_and_a_drag_still_select_as_today() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("single", "Alpha beta gamma delta.");
    let _ = scene.frame(&gpu, Instant::now());
    let a = word_point(&scene, "Alpha", 0).unwrap();
    let d = word_point(&scene, "delta", 0).unwrap();
    let t0 = Instant::now();
    press(&mut scene, a, t0);
    release(&mut scene, a, t0);
    assert!(scene.edit.is_none(), "a single click doesn't open writing");
    let t1 = t0 + Duration::from_secs(2);
    assert!(press(&mut scene, a, t1));
    scene.text_mouse_drag(d.0, d.1);
    release(&mut scene, d, t1);
    assert!(scene.edit.is_none(), "a drag doesn't open writing");
    scene.copied = None;
    assert!(scene.copy_text_selection());
    assert!(scene.copied.as_deref().is_some_and(|c| c.starts_with("Alpha beta gamma")), "{:?}", scene.copied);
}

#[test]
fn a_double_click_while_writing_is_the_editors_own() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("writing", "alpha beta gamma");
    scene.start_edit();
    let _ = scene.frame(&gpu, Instant::now());
    let (body_x, _) = scene.body_column();
    let (top, s) = (scene.text_top(), scene.scale);
    scene.edit_cursor_to(0, 7);
    let (bx, by, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    let p = (body_x * s + bx, top * s + by + lh * 0.5);
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some());
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));
    assert_eq!(scene.edit.as_ref().unwrap().text(), "alpha beta gamma", "nothing typed");
}

/// Review of 9.3d: a web link (or a link to this page) leaves the page
/// where it is, so the second press of a double-click on one counted as a
/// double-click on a word: the browser opened and writing did too. A
/// double-click on any link opens no writing.
#[test]
fn a_double_click_on_a_web_link_opens_no_writing() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("web-link", "First line.\n\nSee [a site](https://example.org) now.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "site", 0).expect("the link is drawn");
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_none(), "no writing from a web link");
    assert_eq!(scene.take_open_url().as_deref(), Some("https://example.org"), "the link still opens");
}

/// Review of 9.3d: the second press can land before the next frame has
/// drawn the new page's notes; the old page's pieces then mustn't open
/// writing on the new page.
#[test]
fn a_double_click_on_notes_not_yet_redrawn_opens_no_writing() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("stale", "Alpha beta gamma.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = word_point(&scene, "beta", 0).expect("drawn");
    let t0 = Instant::now();
    press(&mut scene, p, t0);
    release(&mut scene, p, t0);
    scene.go("kid", t0, true);
    let t1 = t0 + Duration::from_millis(120);
    press(&mut scene, p, t1);
    release(&mut scene, p, t1);
    assert_eq!(scene.focus, "kid");
    assert!(scene.edit.is_none(), "no writing from the old page's notes");
}

/// Where the right part of the last letter of the first drawn `word` is:
/// a press there rounds to the gap after the word.
fn last_letter_point(scene: &Scene, word: &str) -> Option<(f32, f32)> {
    let notes = scene.notes.as_ref()?;
    let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
    for p in &notes.pieces {
        for line in &p.lines {
            let text = line.text.as_str();
            let whole = |&(at, _): &(usize, &str)| {
                !text[..at].chars().next_back().is_some_and(is_word) && !text[at + word.len()..].chars().next().is_some_and(is_word)
            };
            if let Some((at, _)) = text.match_indices(word).find(whole) {
                let last = at + word.len() - word.chars().next_back()?.len_utf8();
                let g = line.glyphs.iter().find(|g| g.start == last)?;
                let (x, y) = (x0 + p.x + g.x + g.w * 0.8, top + p.y + line.top + line.height / 2.0);
                return Some((x * s, y * s));
            }
        }
    }
    None
}

/// Dec 10 2026: a double-click on the right half of a word's last letter
/// selected the space after it, so writing didn't open, and it took a
/// third click. The letter under the pointer picks the word.
#[test]
fn a_double_click_on_a_words_last_letter_opens_writing_on_it() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("last-letter", "Alpha beta gamma.\n\nTaken a bit of a setup.");
    scene.resize(2548.0, 1402.0, 1.0);
    assert!(scene.open_page_mode());
    let _ = scene.frame(&gpu, Instant::now());
    let p = last_letter_point(&scene, "beta").expect("beta is drawn");
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened on the second click");
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));
    scene.end_edit();
    let _ = scene.frame(&gpu, Instant::now() + Duration::from_secs(1));
    let p = last_letter_point(&scene, "a").expect("the lone a is drawn");
    double_click(&mut scene, &gpu, p, Instant::now() + Duration::from_secs(2));
    assert!(scene.edit.is_some(), "a one-letter word opens writing too");
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("a"));
}

/// A point in the empty notes `below` logical px under everything drawn,
/// level with the text's left edge, in physical pixels.
fn below_text(scene: &Scene, below: f32) -> (f32, f32) {
    let notes = scene.notes.as_ref().expect("notes are drawn");
    let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
    let first = notes.pieces.first().expect("a piece is drawn");
    let bottom = notes.pieces.iter().map(|p| p.y + p.shown.h).fold(0.0, f32::max);
    ((x0 + first.x + 20.0) * s, (top + bottom + below) * s)
}

/// Dec 12 2026: a double-click in the empty notes under a thought's text
/// only selected the last line's nearest word. It opens writing with the
/// cursor at the end of the text, as a text editor's does.
#[test]
fn a_double_click_below_the_text_opens_writing_at_its_end() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("below", "Alpha beta gamma.\n\nTaken a bit of a setup.");
    scene.resize(2548.0, 1402.0, 1.0);
    assert!(scene.open_page_mode());
    let _ = scene.frame(&gpu, Instant::now());
    let p = below_text(&scene, 120.0);
    double_click(&mut scene, &gpu, p, Instant::now());
    assert!(scene.edit.is_some(), "writing opened on the second click");
    assert_eq!(scene.edit.as_ref().unwrap().selected(), None, "nothing is selected");
    assert_eq!(marked(&mut scene), "Alpha beta gamma.\n\nTaken a bit of a setup.§");
}

/// Review of the Dec 12 fix: on a thought with sources, the gap between
/// its last paragraph and "Sources" opens writing too, as does the space
/// under the last source.
#[test]
fn with_sources_above_and_below_them_open_writing_at_the_end() {
    let Some(gpu) = tests::gpu() else { return };
    for under_the_sources in [false, true] {
        let (mut scene, dir) = lib(&format!("below-sources-{under_the_sources}"), "Alpha beta gamma.");
        std::fs::write(
            dir.join("pages/claim.md"),
            "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nsources:\n  - A worn paperback.\n---\nAlpha beta gamma.\n",
        )
        .unwrap();
        scene.reload();
        scene.resize(1440.0, 1400.0, 1.0);
        let _ = scene.frame(&gpu, Instant::now());
        let p = if under_the_sources {
            below_text(&scene, 60.0)
        } else {
            let notes = scene.notes.as_ref().unwrap();
            let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
            let at = notes.pieces.iter().position(|p| p.lines.iter().any(|l| l.text.contains("Alpha"))).expect("the body is drawn");
            let (body, next) = (&notes.pieces[at], &notes.pieces[at + 1]);
            let (y0, y1) = (body.y + body.shown.h, next.y);
            assert!(y1 - y0 > 2.0, "precondition: a gap under the body ({y0} to {y1})");
            ((x0 + body.x + 20.0) * s, (top + (y0 + y1) / 2.0) * s)
        };
        double_click(&mut scene, &gpu, p, Instant::now());
        assert!(scene.edit.is_some(), "under the sources {under_the_sources}: writing opened");
        assert_eq!(marked(&mut scene), "Alpha beta gamma.§", "under the sources {under_the_sources}");
    }
}

/// Recheck of the Dec 12 fix: a source's number and the gap between two
/// sources are the source's (its hover row covers them), not empty space.
#[test]
fn a_sources_number_and_the_gap_between_sources_open_nothing() {
    let Some(gpu) = tests::gpu() else { return };
    type Spot = fn(&Scene) -> (f32, f32);
    let spots: [Spot; 2] = [
        // Left of the first source's text: its "1.".
        |scene| {
            let notes = scene.notes.as_ref().unwrap();
            let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
            let p = notes.pieces.iter().find(|p| p.lines.iter().any(|l| l.text.contains("paperback"))).expect("source 1 is drawn");
            ((x0 + p.x - 6.0) * s, (top + p.y + p.shown.h / 2.0) * s)
        },
        // Between the two sources' rows.
        |scene| {
            let notes = scene.notes.as_ref().unwrap();
            let (x0, top, s) = (scene.body_column().0, scene.text_top(), scene.scale);
            let at = notes.pieces.iter().position(|p| p.lines.iter().any(|l| l.text.contains("paperback"))).expect("source 1 is drawn");
            let (one, two) = (&notes.pieces[at], &notes.pieces[at + 1]);
            ((x0 + one.x + 20.0) * s, (top + (one.y + one.shown.h + two.y) / 2.0) * s)
        },
    ];
    for (n, spot) in spots.into_iter().enumerate() {
        let (mut scene, dir) = lib(&format!("source-spot-{n}"), "Alpha beta gamma.");
        std::fs::write(
            dir.join("pages/claim.md"),
            "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nsources:\n  - A worn paperback.\n  - A second edition.\n---\nAlpha beta gamma.\n",
        )
        .unwrap();
        scene.reload();
        scene.resize(1440.0, 1400.0, 1.0);
        let _ = scene.frame(&gpu, Instant::now());
        let p = spot(&scene);
        double_click(&mut scene, &gpu, p, Instant::now());
        assert!(scene.edit.is_none(), "spot #{n} on the sources doesn't open writing");
    }
}

#[test]
fn a_single_click_below_the_text_opens_nothing() {
    let Some(gpu) = tests::gpu() else { return };
    let (mut scene, _dir) = lib("below-single", "Alpha beta gamma.");
    let _ = scene.frame(&gpu, Instant::now());
    let p = below_text(&scene, 120.0);
    let t0 = Instant::now();
    press(&mut scene, p, t0);
    release(&mut scene, p, t0);
    assert!(scene.edit.is_none(), "a single click below the text doesn't open writing");
}

#[test]
fn below_a_long_note_or_a_topic_a_double_click_opens_nothing() {
    let Some(gpu) = tests::gpu() else { return };
    for kind in [Kind::Note, Kind::Topic] {
        let (mut scene, _dir) = lib(&format!("below-{kind:?}"), "Alpha beta gamma.");
        scene.graph.thoughts.get_mut("claim").unwrap().kind = kind;
        let _ = scene.frame(&gpu, Instant::now());
        let p = below_text(&scene, 120.0);
        double_click(&mut scene, &gpu, p, Instant::now());
        assert!(scene.edit.is_none(), "{kind:?}: a double-click below the text doesn't open writing");
        assert!(scene.copy_text_selection(), "{kind:?}: the press reached the notes and selected, as today");
    }
}
