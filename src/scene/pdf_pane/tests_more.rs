//! The PDF reader (10.2c-3): zoom's widths, centring and place, the
//! across scroll, new pixels on a zoom, the reader in the page window,
//! the read progress line, the place kept across restarts (`pdf-places`),
//! the box over the map's contrast, and `pdf_wait`'s ceiling. What's
//! drawn comes from `scene.frame()`. (G and the zoom keys through
//! `App::key_in`: `src/app/pdf_reader_tests.rs`.)

use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::{KeyAt, PanePress, SidePane};
use super::super::tests::gpu;
use super::super::*;
use super::column::HEAD_H;
use super::tests::{key, reader_scene, said, settled};
use crate::gpu::{Gpu, Quad};

/// A typed key (its text too) to the panes at `UnderBoxes`.
fn typed(scene: &mut Scene, c: &str) -> bool {
    let paste = || None;
    let k = Key::Character(c.into());
    let press = PanePress { key: &k, text: Some(c), ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &paste, add: |s: &mut String, t: &str| s.push_str(t) };
    scene.side_pane_key(KeyAt::UnderBoxes, &press).is_some()
}

/// Zoom to `want` from wherever it is: `0`, then `=` or `-` steps.
fn zoom_to(scene: &mut Scene, gpu: &Gpu, want: u32) {
    typed(scene, "0");
    for _ in 0..8 {
        if scene.pdf_zoom() == want {
            break;
        }
        typed(scene, if want > 100 { "=" } else { "-" });
    }
    assert_eq!(scene.pdf_zoom(), want);
    scene.frame(gpu, Instant::now());
}

/// The pages drawn in the column, physical px: their paper, or their
/// pixels (a picture wider than any page label's), each `[x, y, w, h]`
/// (unclipped; their clip is the column).
fn page_rects(scene: &Scene, quads: &[Quad]) -> Vec<[f32; 4]> {
    let col = scene.pdf_column().expect("the column");
    let s = scene.scale;
    let clip = [(col.x * s).round(), (col.y * s).round()];
    let paper = |q: &&Quad| q.picture.is_none() && q.shape[1] == 0.0 && q.tint[0] > 0.99 && q.tint[1] > 0.99 && q.tint[2] > 0.99;
    quads
        .iter()
        .filter(|q| q.clip.is_some_and(|c| (c[0] - clip[0]).abs() <= 1.0 && (c[1] - clip[1]).abs() <= 1.0))
        .filter(|q| paper(q) || (q.picture.is_some() && q.rect[2] > 120.0 * s))
        .map(|q| q.rect)
        .collect()
}

/// The head line's place words drawn exactly (not Just changed's line).
fn head(scene: &Scene, words: &str) -> bool {
    scene.drew_where(|m| m == words)
}

// ---- 3: zoom's widths and centring ----

#[test]
fn each_zoom_draws_the_pages_at_its_width_centred_under_100() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("zoom-w", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    scene.pdf_hold(true);
    let s = scene.scale;
    for zoom in [50, 67, 80, 100, 125, 150, 200, 300] {
        zoom_to(&mut scene, &gpu, zoom);
        let quads = scene.frame(&gpu, Instant::now());
        let col = scene.pdf_column().unwrap();
        let fit = (col.w - 2.0 * super::column::MARGIN) * s;
        let rects = page_rects(&scene, &quads);
        assert!(!rects.is_empty(), "{zoom}%: pages drawn");
        for r in &rects {
            let want = (fit * zoom as f32 / 100.0).round();
            assert!((r[2] - want).abs() <= 1.0, "{zoom}%: drawn {} wide, the column's text width {fit} × {zoom}% is {want}", r[2]);
            if zoom < 100 {
                let (left, right) = (r[0] - col.x * s, col.right() * s - (r[0] + r[2]));
                assert!((left - right).abs() <= 1.0, "{zoom}%: centred, {left} and {right} each side");
            }
        }
    }
}

// ---- 4: zoom keeps the place; across ----

#[test]
fn a_zoom_keeps_the_page_and_how_far_down_it() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("zoom-place", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    let (t5, t6) = (scene.pdf_page_top(5).unwrap(), scene.pdf_page_top(6).unwrap());
    scene.pdf_scroll_to((t5 + t6) / 2.0);
    for _ in 0..3 {
        typed(&mut scene, "=");
        scene.frame(&gpu, Instant::now());
        let (t5, t6) = (scene.pdf_page_top(5).unwrap(), scene.pdf_page_top(6).unwrap());
        assert!((scene.pdf_scroll_y() - (t5 + t6) / 2.0).abs() <= 1.0, "{}%: page 5 halfway down: {} not {}", scene.pdf_zoom(), scene.pdf_scroll_y(), (t5 + t6) / 2.0);
    }
    typed(&mut scene, "0");
    scene.frame(&gpu, Instant::now());
    let (t5, t6) = (scene.pdf_page_top(5).unwrap(), scene.pdf_page_top(6).unwrap());
    assert!((scene.pdf_scroll_y() - (t5 + t6) / 2.0).abs() <= 1.0, "back at 100: page 5 halfway down");
}

#[test]
fn over_100_the_arrows_and_shift_wheel_move_across_within_the_page() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("across", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    // At 100: ← → do nothing and say nothing; Shift+wheel isn't taken.
    let before = said(&scene);
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowRight), false));
    assert_eq!(scene.pdf_across(), 0.0);
    assert_eq!(said(&scene), before);
    let r = scene.pdf_rect().unwrap();
    let s = scene.scale;
    let (mx, my) = ((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s);
    assert!(!scene.scroll_across_at(mx, my, 1.0), "at 100 the wheel across passes on");
    assert_eq!(scene.pdf_across(), 0.0);
    // At 150: the middle stays the middle (across starts halfway).
    zoom_to(&mut scene, &gpu, 150);
    let most = scene.pdf_across_max();
    assert!(most > 100.0, "room to move across: {most}");
    assert!((scene.pdf_across() - most / 2.0).abs() <= 1.0, "the view's middle kept: {} of {most}", scene.pdf_across());
    assert!(key(&mut scene, Key::Named(NamedKey::Home), false));
    let at = scene.pdf_across();
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowRight), false));
    assert!((scene.pdf_across() - (at + 48.0).min(most)).abs() < 0.5, "→ 48 px: {}", scene.pdf_across());
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowLeft), false));
    assert!((scene.pdf_across() - at).abs() < 0.5, "← back");
    for _ in 0..60 {
        key(&mut scene, Key::Named(NamedKey::ArrowLeft), false);
    }
    assert_eq!(scene.pdf_across(), 0.0, "not past the left edge");
    for _ in 0..60 {
        key(&mut scene, Key::Named(NamedKey::ArrowRight), false);
    }
    assert!((scene.pdf_across() - most).abs() < 0.5, "not past the right edge");
    // The page's right edge at the column's text edge there.
    let quads = scene.frame(&gpu, Instant::now());
    let col = scene.pdf_column().unwrap();
    let right = (col.right() - super::column::MARGIN) * s;
    assert!(page_rects(&scene, &quads).iter().all(|q| (q[0] + q[2] - right).abs() <= 1.5), "the right edge in at the margin");
    // Shift+wheel (and a sideways wheel) over the pane moves across.
    assert!(scene.scroll_across_at(mx, my, -1.0));
    assert!((scene.pdf_across() - (most - 48.0)).abs() < 0.5, "a notch back: {}", scene.pdf_across());
    // Over the map it isn't the reader's.
    let die = scene.layout.die;
    assert!(!scene.scroll_across_at((die.x + 20.0) * s, (die.y + die.h / 2.0) * s, 1.0));
}

// ---- 5: a zoom asks for new pixels and stretches the old ----

#[test]
fn a_zoom_asks_for_new_pixels_and_stretches_the_old_meanwhile() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("zoom-px", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    let old = scene.pdf_kept().iter().find(|(p, _)| *p == 1).map(|(_, w)| *w).expect("page 1 kept");
    scene.pdf_hold(true);
    typed(&mut scene, "=");
    let quads = scene.frame(&gpu, Instant::now());
    let pixels: Vec<[f32; 4]> = quads.iter().filter(|q| q.picture.is_some()).map(|q| q.rect).filter(|r| r[2] > 200.0).collect();
    assert!(pixels.iter().any(|p| (p[2] - old as f32 * 1.25).abs() <= 2.0), "the old pixels stretched to 125%: {pixels:?}, kept {old}");
    let want = scene.pdf_asked();
    assert!(want.iter().any(|(p, w)| *p == 1 && (*w as f32 - old as f32 * 1.25).abs() <= 2.0), "page 1 asked at the new width: {want:?}");
    assert_eq!(scene.pdf_kept().iter().find(|(p, _)| *p == 1).map(|(_, w)| *w), Some(old), "the old pixels kept meanwhile");
}

// ---- 7: the page window ----

#[test]
fn the_reader_moves_to_the_page_window_and_back() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("page-window", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "book.pdf");
    scene.open_page_window(720.0, 1280.0, 1.0);
    assert!(scene.layout.pane_out, "the page window has the side panel");
    scene.frame(&gpu, Instant::now());
    assert!(!head(&scene, "p. i · 1 of 3"), "no reader in the main window: {}", scene.drawn_text());
    scene.page_frame(&gpu, Instant::now());
    scene.page_frame(&gpu, Instant::now());
    assert!(head(&scene, "p. i · 1 of 3"), "the reader in the page window: {}", scene.drawn_text());
    assert!(!scene.drew("has the side panel"), "no waiting line: {}", scene.drawn_text());
    // A key from either window moves the page.
    assert!(key(&mut scene, Key::Character("]".into()), false));
    scene.page_frame(&gpu, Instant::now());
    assert!(head(&scene, "p. 1 · 2 of 3"), "{}", scene.drawn_text());
    // Ctrl+Shift+P again: back, the same page at the top.
    scene.close_page_window();
    scene.frame(&gpu, Instant::now());
    assert!(head(&scene, "p. 1 · 2 of 3"), "back in the main window on page 2: {}", scene.drawn_text());
    // Esc in the page window closes it there; the notes come back there.
    scene.open_page_window(720.0, 1280.0, 1.0);
    scene.page_frame(&gpu, Instant::now());
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    scene.page_frame(&gpu, Instant::now());
    assert!(scene.layout.pane_out && scene.notes.is_some(), "the notes back in the page window");
    scene.close_page_window();
}

// ---- 9: the read progress line ----

/// The fill's quad along the head band's foot (physical px), if any.
fn progress_fill(scene: &Scene, quads: &[Quad]) -> Option<[f32; 4]> {
    let r = scene.pdf_rect()?;
    let s = scene.scale;
    let (fill, _) = super::draw::progress_colours(&scene.theme);
    let tint = Quad::solid(0.0, 0.0, 1.0, 1.0, fill, 1.0).tint;
    let y = ((r.y + HEAD_H - 2.0) * s).round();
    quads.iter().find(|q| q.tint == tint && (q.rect[1] - y).abs() <= 1.0 && (q.rect[3] - 2.0 * s).abs() <= 1.0).map(|q| q.rect)
}

#[test]
fn the_progress_line_fills_as_far_as_the_view_has_read() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("progress", 2560.0, 1400.0);
    let quads = settled(&mut scene, &gpu, "long.pdf");
    let r = scene.pdf_rect().unwrap();
    let s = scene.scale;
    assert!(progress_fill(&scene, &quads).is_none_or(|q| q[2] < 0.5), "at Home: none filled");
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    let quads = scene.frame(&gpu, Instant::now());
    let q = progress_fill(&scene, &quads).expect("the fill at End");
    assert!((q[0] - r.x * s).abs() <= 1.0 && (q[2] - r.w * s).abs() <= 1.0, "at End the whole line: {q:?} of {}", r.w * s);
    let most = scene.pdf_page_top(24).unwrap();
    scene.pdf_scroll_to(most / 2.0);
    let quads = scene.frame(&gpu, Instant::now());
    let q = progress_fill(&scene, &quads).expect("the fill halfway");
    assert!((q[2] - r.w * s / 2.0).abs() <= 2.0, "halfway: {} of {}", q[2], r.w * s);
}

#[test]
fn the_progress_line_and_the_box_over_the_map_read_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        for (which, list) in [("the reader", super::contrasts(&t)), ("the Files pane", super::super::files_pane::contrasts(&t))] {
            assert!(list.iter().any(|(what, _, need)| what.contains("box over the map") && *need >= 4.5), "{name}: {which}'s words on the box over the map are checked: {list:?}");
            let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
            assert!(low.is_empty(), "{name}, {which}: {low:#?}");
        }
        let reader = super::contrasts(&t);
        for ground in ["bench", "screen", "box over the map"] {
            for part in ["the read progress", "the progress line's rest"] {
                assert!(reader.iter().any(|(what, _, need)| what.contains(part) && what.contains(ground) && *need >= 3.0), "{name}: {part} on {ground} checked: {reader:?}");
            }
        }
    }
}

// ---- 10: the place kept across restarts ----

/// The state folder on a test folder for this test's thread.
struct State(delve::testdir::TestDir);

impl State {
    fn new(name: &str) -> State {
        let dir = delve::testdir::TestDir::new(name);
        delve_base::state::set_home(Some(dir.to_path_buf()));
        State(dir)
    }
    fn places(&self) -> String {
        std::fs::read_to_string(self.0.join("delve/pdf-places")).unwrap_or_default()
    }
}

impl Drop for State {
    fn drop(&mut self) {
        delve_base::state::set_home(None);
    }
}

#[test]
fn the_place_and_zoom_come_back_after_a_restart() {
    let Some(gpu) = gpu() else { return };
    let state = State::new("pdf-places");
    let (mut scene, dir) = reader_scene("places-1", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    scene.pdf_scroll_to(scene.pdf_page_top(7).unwrap());
    zoom_to(&mut scene, &gpu, 150);
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    let file = state.places();
    assert!(file.starts_with("long.pdf\t7\t"), "one line by its name: {file:?}");
    assert!(file.ends_with("\t150\n"), "{file:?}");
    assert!(!file.contains('/'), "no path but the name: {file:?}");
    drop(scene);
    // A new Delve on the same state folder.
    let (mut scene, dir2) = reader_scene("places-2", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert_eq!(scene.pdf_zoom(), 150, "the zoom came back");
    assert!((scene.pdf_scroll_y() - scene.pdf_page_top(7).unwrap()).abs() <= 1.0, "page 7 at the top: {}", scene.pdf_scroll_y());
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    settled(&mut scene, &gpu, "book.pdf");
    assert_eq!((scene.pdf_zoom(), scene.pdf_scroll_y()), (100, 0.0), "another PDF: page 1 at 100%");
    // Quitting with it open keeps its place too.
    assert!(key(&mut scene, Key::Character("]".into()), false));
    scene.pdf_keep_place();
    assert!(state.places().starts_with("book.pdf\t2\t"), "{:?}", state.places());
    // Nothing written in either library.
    for lib in [&dir, &dir2] {
        let found = walk(lib.path()).into_iter().any(|p| p.ends_with("pdf-places"));
        assert!(!found, "no pdf-places in the library {}", lib.path().display());
    }
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_dir() {
            out.extend(walk(&p));
        }
        out.push(p);
    }
    out
}

#[test]
fn a_line_that_does_not_read_lands_on_page_1_at_100() {
    let Some(gpu) = gpu() else { return };
    let state = State::new("pdf-places-bad");
    std::fs::create_dir_all(state.0.join("delve")).unwrap();
    std::fs::write(state.0.join("delve/pdf-places"), "long.pdf\t25\t0.5\t110\n").unwrap();
    let (mut scene, _dir) = reader_scene("places-bad", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert_eq!((scene.pdf_zoom(), scene.pdf_top_page()), (100, 1), "page 25 of 24 and 110%: page 1 at 100%");
}

#[test]
fn each_field_of_a_place_is_read_or_skipped() {
    use super::places::read;
    // (page, fraction, zoom) for a line of a 24-page PDF.
    let cases: [(&str, (usize, f32, u32)); 13] = [
        ("a.pdf\t7\t0.25\t150", (7, 0.25, 150)),
        ("a.pdf\t0\t0.5\t100", (1, 0.5, 100)),
        ("a.pdf\t25\t0.5\t100", (1, 0.5, 100)),
        ("a.pdf\t3\t-0.1\t100", (3, 0.0, 100)),
        ("a.pdf\t3\t1.1\t100", (3, 0.0, 100)),
        ("a.pdf\t3\t0\t100", (3, 0.0, 100)),
        ("a.pdf\t3\t1\t100", (3, 1.0, 100)),
        ("a.pdf\t3\t0.5\t49", (3, 0.5, 100)),
        ("a.pdf\t3\t0.5\t301", (3, 0.5, 100)),
        ("a.pdf\t3\t0.5\t110", (3, 0.5, 100)),
        ("a.pdf\t3\t0.5\t50", (3, 0.5, 50)),
        ("a.pdf\t3\t0.5\t300", (3, 0.5, 300)),
        ("a.pdf\t3\t0.5", (1, 0.0, 100)),
    ];
    for (line, want) in cases {
        assert_eq!(read(line, 24), want, "{line:?}");
    }
}

#[test]
fn the_newest_200_places_are_kept() {
    use super::places::put;
    let mut file = String::new();
    for n in 0..201 {
        file = put(&file, &format!("book-{n}.pdf"), (1, 0.0, 100));
    }
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(lines.len(), 200);
    assert!(lines[0].starts_with("book-200.pdf\t"), "newest first: {}", lines[0]);
    assert!(!file.contains("book-0.pdf\t"), "the oldest went");
    // Closing one again moves it to the top, once.
    let file = put(&file, "book-5.pdf", (3, 0.5, 125));
    assert!(file.starts_with("book-5.pdf\t3\t0.5\t125\n"), "{}", &file[..40]);
    assert_eq!(file.matches("book-5.pdf\t").count(), 1);
}

// ---- merge review round 1 ----

/// G while the labels are still being read: no loaded label matches, so
/// nothing moves and the box stays (a label not read yet may be it), for
/// a number and for a miss alike; once they're in, it goes.
#[test]
fn g_waits_for_the_labels_rather_than_guessing_the_nth_page() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("goto-labels", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    // Only i, ii, iii, iv and 1 read so far.
    scene.pdf_labels_only_to(5);
    for typed_text in ["3", "zz", "24"] {
        let was = scene.pdf_scroll_y();
        assert!(typed(&mut scene, "g"));
        for c in typed_text.chars() {
            assert!(typed(&mut scene, &c.to_string()));
        }
        assert!(key(&mut scene, Key::Named(NamedKey::Enter), false));
        assert_eq!(scene.pdf_goto_text().as_deref(), Some(typed_text), "{typed_text}: the box stays with its text");
        assert!((scene.pdf_scroll_y() - was).abs() < 0.5, "{typed_text}: nothing moved");
        assert_eq!(said(&scene), "Still reading the page labels: Enter again in a moment", "{typed_text}");
        assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    }
    // A label already read still goes at once.
    assert!(typed(&mut scene, "g"));
    assert!(typed(&mut scene, "i") && typed(&mut scene, "v"));
    assert!(key(&mut scene, Key::Named(NamedKey::Enter), false));
    assert_eq!(scene.pdf_goto_text(), None, "iv was read: the box closed");
    assert!((scene.pdf_scroll_y() - scene.pdf_page_top(4).unwrap()).abs() < 0.5);
}

/// A places file that can't be read (not missing: unreadable) is never
/// overwritten: the reader says so once, and the file is as it was.
#[test]
fn a_places_file_that_cant_be_read_is_left_alone() {
    let Some(gpu) = gpu() else { return };
    let state = State::new("pdf-places-bad");
    let file = state.0.join("delve/pdf-places");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // Not UTF-8: read_to_string fails with InvalidData.
    let bytes: &[u8] = b"other.pdf\t3\t0\t100\n\xff\xfe broken\n";
    std::fs::write(&file, bytes).unwrap();
    let (mut scene, _dir) = reader_scene("places-bad", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert!(typed(&mut scene, "]"));
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the file is as it was");
    assert!(said(&scene).starts_with("The reader's places file couldn't be read"), "says so: {}", said(&scene));
    // Closing again doesn't try again or say it again.
    settled(&mut scene, &gpu, "long.pdf");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert!(!said(&scene).contains("couldn't be read"), "once: {}", said(&scene));
}

/// A place that can't be written (the state's `delve` folder read-only,
/// no file in it yet) is said on Esc, not covered by "Reader closed".
#[test]
fn a_place_that_cant_be_saved_is_said_on_esc() {
    let Some(gpu) = gpu() else { return };
    let state = State::new("pdf-places-unwritable");
    let folder = state.0.join("delve");
    std::fs::create_dir_all(&folder).unwrap();
    let mut perms = std::fs::metadata(&folder).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&folder, perms.clone()).unwrap();
    let (mut scene, _dir) = reader_scene("places-unwritable", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert!(typed(&mut scene, "]"));
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    let words = said(&scene);
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&folder, perms).unwrap();
    assert!(words.starts_with("The reader's place wasn't saved"), "said on Esc: {words}");
}

// ---- 12: pdf_wait's ceiling ----

#[test]
fn pdf_wait_says_when_it_ran_out_and_the_shot_names_what_waited() {
    let (mut scene, _dir) = reader_scene("wait", 2560.0, 1400.0);
    scene.pdf_pane.stall = true;
    scene.pdf_pane.ceiling = Some(Duration::from_millis(200));
    assert!(scene.open_chip("book.pdf"));
    assert!(!scene.pdf_wait(), "the open never came: false");
    // `shot --pdf` names it.
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("wait-shot", 2560.0, 1400.0);
    scene.pdf_pane.stall = true;
    scene.pdf_pane.ceiling = Some(Duration::from_millis(200));
    let err = scene.shot_pdf("open", &gpu, Instant::now()).expect_err("the shot fails");
    assert!(err.contains("the open"), "names what waited: {err}");
}
