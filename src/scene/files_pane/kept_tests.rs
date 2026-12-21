//! 10.10b-2d-3: a web page's kept copy (`files-web.txt`) in the Files
//! pane: its row, its preview, and Del, F2 and Tab on it. What shows is
//! read off what the frame drew.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::super::caps::test_scene;
use super::super::side_pane::PanePress;
use super::super::tests::gpu;
use super::super::*;
use super::rows_of;

const LINK: &str = "https://www.harbour.example/keepers";
const OTHER: &str = "http://tides.example/log?2";
/// What the pane says of a copy that's in `files/` and on no page.
const COPY: &str = "Copy of harbour.example/keepers";

/// The test library with `a.png` (nothing names it), `b.pdf` (Page B's
/// `file:`), `clocks.pdf` (whatever `record` says of it) and `d.pdf`
/// (Claim's text), and the record's text; the trash a fake one.
fn scene(name: &str, w: f32, h: f32, record: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = test_scene(&format!("fkept-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    for (file, size) in [("a.png", 10), ("b.pdf", 3000), ("clocks.pdf", 2048), ("d.pdf", 5000)] {
        std::fs::write(dir.join("files").join(file), vec![1u8; size]).unwrap();
    }
    std::fs::write(dir.join("pages/pb.md"), "---\ntitle: Page B\nkind: work\nfile: b.pdf\nparents:\n  - topic\n---\nB.\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n![[d.pdf]]\n").unwrap();
    std::fs::write(dir.join("files-web.txt"), record).unwrap();
    super::fake_trash(&dir.join("bin"), true);
    scene.reload();
    (scene, dir)
}

fn line(link: &str, name: &str) -> String {
    format!("{link}\t{name}\t2026-12-03\n")
}

/// The pane open on the file `name`, and the frame drawn.
fn on(scene: &mut Scene, gpu: &Gpu, name: &str) -> Vec<Quad> {
    let now = Instant::now();
    if scene.files_pane.is_none() {
        assert!(scene.toggle_files(now));
    }
    let at = scene.files_pane.as_ref().unwrap().rows.iter().position(|r| r.name == name).unwrap_or_else(|| panic!("{name} has a row"));
    scene.files_choose(at, now);
    scene.frame(gpu, now)
}

fn press(scene: &mut Scene, key: NamedKey) {
    send(scene, Key::Named(key));
}

fn send(scene: &mut Scene, key: Key) {
    let paste = || None;
    scene.files_key(&PanePress { key: &key, text: None, ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &paste, add: |s, t| s.push_str(t) });
}

#[test]
fn kept_editors_return_to_a_visible_last_file() {
    let Some(gpu) = gpu() else { return };
    let mut hidden = Vec::new();
    for attach in [false, true] {
        for exit in [NamedKey::Escape, NamedKey::Enter] {
            let (mut scene, dir) = scene("return", 560., 480., &line(&format!("{LINK}/{}", "lamps/".repeat(15)), "clocks.pdf"));
            std::fs::write(dir.join("files/c.txt"), b"c").unwrap();
            on(&mut scene, &gpu, "d.pdf");
            send(&mut scene, if attach { Key::Character("a".into()) } else { Key::Named(NamedKey::F2) });
            scene.frame(&gpu, Instant::now());
            assert_eq!(scene.files_attaching(), attach);
            assert_eq!(scene.files_pane.as_ref().unwrap().renaming.is_some(), !attach);
            press(&mut scene, exit);
            scene.frame(&gpu, Instant::now());
            let pane = scene.files_pane.as_ref().unwrap();
            assert!(pane.attaching.is_none() && pane.renaming.is_none());
            assert_eq!(pane.rows[pane.chosen].name, "d.pdf");
            if !pane.hits.iter().any(|(_, at)| *at == pane.chosen) { hidden.push((attach, exit)); }
        }
    }
    assert!(hidden.is_empty(), "hidden after (attach, exit): {hidden:?}");
}

#[test]
fn kept_attachment_choices_stay_visible_through_the_last_match() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(1440., 700.), (1440., 640.), (560., 480.)] {
        let (mut scene, dir) = scene("matches", w, h, &line(&format!("{LINK}/{}", "lamps/".repeat(15)), "b.pdf"));
        for i in 0..6 {
            std::fs::write(dir.join(format!("pages/pier-{i}.md")), format!("---\ntitle: Pier {i}\nkind: claim\n---\nLamp.\n")).unwrap();
        }
        scene.reload();
        on(&mut scene, &gpu, "b.pdf");
        send(&mut scene, Key::Character("a".into()));
        assert!(scene.files_ime("Pier"));
        for i in 0..6 {
            if i > 0 { press(&mut scene, NamedKey::ArrowDown); }
            scene.frame(&gpu, Instant::now());
            let a = scene.files_pane.as_ref().unwrap().attaching.as_ref().unwrap();
            assert_eq!(a.chosen, i);
            assert_eq!(a.rows.len(), 6, "{w}x{h}");
        }
    }
}

/// What the preview draws: the words above the first row (its name and
/// the facts), in order.
fn preview(scene: &Scene) -> Vec<String> {
    let pane = scene.files_rect().expect("the pane");
    let x = pane.x + 100.0;
    let floor = scene.files_pane.as_ref().unwrap().hits.iter().map(|(r, _)| r.y).fold(f32::MAX, f32::min);
    let s = scene.scale;
    let put = scene.made.put_at.borrow();
    // (A row's words start left of the preview's, a heading's right of them,
    // and the map's under the box where they like: the name's x says which.)
    let mine: Vec<_> = put.iter().filter(|(_, at)| at[0] / s > x && at[1] / s > pane.y + 40.0 && at[1] / s < floor && at[0] / s < pane.right()).collect();
    let chosen = &scene.files_chosen().expect("a row").name;
    let Some(name) = mine.iter().find(|(words, _)| words == chosen) else { return Vec::new() };
    mine.iter().filter(|(_, at)| at[0] == name.1[0]).map(|(w, _)| w.clone()).collect()
}

/// The dash of every type mark drawn, by the row the mark is on.
fn dash_on(scene: &Scene, quads: &[Quad], name: &str) -> f32 {
    let pane = scene.files_pane.as_ref().unwrap();
    let at = pane.rows.iter().position(|r| r.name == name).unwrap();
    let row = pane.hits.iter().find(|(_, i)| *i == at).unwrap_or_else(|| panic!("{name} shows")).0;
    let s = scene.scale;
    let marks: Vec<f32> = quads
        .iter()
        .filter(|q| q.picture.is_none() && q.shape[1] > 0.0 && q.rect[2] < 40.0 * s && q.rect[0] / s >= row.x && q.rect[0] / s < row.x + 40.0 && q.rect[1] / s >= row.y && (q.rect[1] + q.rect[3]) / s <= row.bottom())
        .map(|q| q.shape[2])
        .collect();
    assert_eq!(marks.len(), 1, "one mark on {name}'s row");
    marks[0]
}

/// Case 1: a file only the record names is with the used ones, says whose
/// copy it is, and its mark is solid; the command's unlinked list agrees.
#[test]
fn a_kept_copy_is_with_the_used_files() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("row", 2560.0, 1400.0, &line(LINK, "clocks.pdf"));
    let names: Vec<String> = rows_of(&scene.graph, &dir).into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["a.png", "b.pdf", "clocks.pdf", "d.pdf"], "a.png is unlinked; the rest by name");
    let quads = on(&mut scene, &gpu, "a.png");
    assert!(scene.drew("UNLINKED 1") && scene.drew("USED 3"), "{}", scene.drawn_text());
    assert_eq!(scene.drew_times("UNLINKED"), 1, "a.png's tag only: {}", scene.drawn_text());
    assert_eq!((scene.drew_times("PDF · 2 KB"), scene.drew_times(COPY)), (1, 1), "{}", scene.drawn_text());
    assert_eq!(scene.drew_times("image · 10 B"), 1, "a file in neither stays as it was");
    assert_eq!(dash_on(&scene, &quads, "clocks.pdf"), 0.0, "something names it");
    assert!(dash_on(&scene, &quads, "a.png") > 0.0);
    let ask: Vec<String> = ["files", "--unlinked", "--dir", dir.to_str().unwrap()].map(String::from).into();
    let said = crate::cli::files::run_in(&crate::cli::parse(&ask).unwrap(), false, &|_| Ok(())).unwrap();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].starts_with("a.png ") && said[1].ends_with(" 1 unlinked"), "{said:?}");
}

/// Case 1: highlights give way to the copy's words; two links are one
/// row; a page's title comes before either.
#[test]
fn a_copys_second_line_gives_way_only_to_a_page() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("second", 2560.0, 1400.0, &(line(LINK, "clocks.pdf") + &line(LINK, "b.pdf")));
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/clocks.pdf.md"), "# Highlights: clocks.pdf\n\n- p. 1: First words\n").unwrap();
    scene.reload();
    on(&mut scene, &gpu, "a.png");
    assert_eq!(scene.drew_times(COPY), 1, "{}", scene.drawn_text());
    assert!(!scene.drew("1 highlight"), "{}", scene.drawn_text());
    // (The map's card says Page B too.)
    let said = scene.drew_in(scene.files_rect().unwrap());
    assert_eq!(said.iter().filter(|w| *w == "Page B").count(), 1, "b.pdf's first page: {said:?}");
    std::fs::write(dir.join("files-web.txt"), line(OTHER, "clocks.pdf") + &line(LINK, "clocks.pdf")).unwrap();
    scene.close_files();
    on(&mut scene, &gpu, "a.png");
    assert_eq!(scene.drew_times("Copy of tides.example/log?2 · +1"), 1, "{}", scene.drawn_text());
    // Marked, as any row says it.
    let at = scene.files_pane.as_ref().unwrap().rows.iter().position(|r| r.name == "clocks.pdf").unwrap();
    scene.files_choose(at, Instant::now());
    scene.files_toggle_mark();
    scene.frame(&gpu, Instant::now());
    assert_eq!(scene.drew_times("marked · Copy of tides.example/log?2 · +1"), 1, "{}", scene.drawn_text());
}

/// Case 2: what the file is, then the page it's a copy of and the day it
/// was kept; a line with no day leaves that out.
#[test]
fn the_preview_says_what_a_copy_is_of() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("preview", 2560.0, 1400.0, &line(LINK, "clocks.pdf"));
    on(&mut scene, &gpu, "clocks.pdf");
    let said = preview(&scene).join(" ");
    assert!(said.starts_with("clocks.pdf PDF · 2 KB · Added "), "{said}");
    // (The link breaks after its last mark in the line's second half.)
    assert!(said.ends_with(" Copy of https://www.harbour. example/keepers Kept Dec 3 2026"), "{said}");
    assert!(!scene.drew("Not used by any page"), "{}", scene.drawn_text());
    // Pages use it too: that comes first.
    std::fs::write(dir.join("files-web.txt"), line(LINK, "b.pdf") + &format!("{OTHER}\tclocks.pdf\n")).unwrap();
    scene.close_files();
    on(&mut scene, &gpu, "b.pdf");
    let said = preview(&scene).join("");
    assert!(said.ends_with(&format!("Used by 1 page, as its fileCopy of {LINK}Kept Dec 3 2026")), "{said}");
    on(&mut scene, &gpu, "clocks.pdf");
    let said = preview(&scene).join("");
    assert!(said.ends_with(&format!("Copy of {OTHER}")), "no day, none said: {said}");
}

/// Case 2: the preview takes the same room whichever row is chosen, and in
/// the small box two rows show whole under it, the chosen one among them.
#[test]
fn the_rows_hold_still_and_two_show_under_the_preview() {
    let Some(gpu) = gpu() else { return };
    let long = format!("{LINK}/{}", "a-long-part/".repeat(30));
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)] {
        for link in [LINK, &long] {
            for extra in [false, true] {
                let (mut scene, dir) = scene(&format!("still-{extra}-{w}-{h}-{}", link.len()), w, h, &line(link, "clocks.pdf"));
                if extra { std::fs::write(dir.join("files/c.txt"), b"c").unwrap(); }
                let mut heads = Vec::new();
                for name in ["a.png", "c.txt", "b.pdf", "clocks.pdf", "d.pdf"] {
                    if !extra && name == "c.txt" { continue; }
                    on(&mut scene, &gpu, name);
                    let pane = scene.files_pane.as_ref().unwrap();
                    assert!(pane.hits.len() >= 2, "{w}x{h}, {name}: {:?}", pane.hits);
                    assert!(pane.hits.iter().any(|(_, at)| *at == pane.chosen), "{w}x{h}: {name}'s row shows whole");
                    assert!(scene.drew(if name == "clocks.pdf" { "Kept Dec 3 2026" } else { " · Added " }), "{w}x{h}, {name}: {}", scene.drawn_text());
                    let scroll = pane.scroll;
                    let (row, at) = pane.hits[0];
                    let heading = if row.h == 44.0 { 20.0 } else { 32.0 };
                    heads.push(row.y + scroll - at as f32 * row.h - if at > usize::from(extra) { heading } else { 0.0 });
                }
                assert!(heads.iter().all(|y| (y - heads[0]).abs() < 0.5), "{w}x{h}: the list starts at one height: {heads:?}");
            }
        }
    }
}

/// "Seen whole": a link of 300 characters stays inside the pane, in the
/// row and in the preview, and ends in "…" where it's cut.
#[test]
fn a_300_character_link_stays_inside_the_pane() {
    let Some(gpu) = gpu() else { return };
    // Words a line can break between, and none.
    for path in ["the-keepers/".repeat(30), "k".repeat(300)] {
        let link = format!("{LINK}/{path}")[..300].to_string();
        for (w, h) in [(2560.0, 1400.0), (1440.0, 700.0), (560.0, 480.0)] {
            let (mut scene, _dir) = scene(&format!("long-{w}-{}", path.len()), w, h, &(line(&link, "clocks.pdf") + &line(OTHER, "clocks.pdf")));
            on(&mut scene, &gpu, "clocks.pdf");
            let pane = scene.files_rect().unwrap();
            // The preview's two lines, and the row's one.
            let said = preview(&scene);
            let at = said.iter().position(|l| l.starts_with("Copy of https://")).unwrap_or_else(|| panic!("{w}x{h}: {said:?}"));
            assert!(!said[at].ends_with('…') && said[at + 1].ends_with("… · +1") && said[at + 2] == "Kept Dec 3 2026", "{w}x{h}: {said:?}");
            let row = scene.drew_in(pane).into_iter().find(|l| l.starts_with("Copy of harbour.example/")).expect("the row's line");
            assert!(row.ends_with("… · +1"), "{w}x{h}: {row}");
            let s = scene.scale;
            let mine = [&said[at], &said[at + 1], &row];
            let put = scene.made.put_at.borrow();
            let boxes: Vec<_> = put.iter().filter(|(words, _)| mine.contains(&words)).collect();
            assert_eq!(boxes.len(), 3);
            for (words, at) in boxes {
                assert!(at[0] / s >= pane.x && (at[0] + at[2]) / s <= pane.right() && at[1] / s >= pane.y && (at[1] + at[3]) / s <= pane.bottom(), "{w}x{h}: {words} at {at:?} in {pane:?}");
            }
        }
    }
}

/// The rules already running: Tab says no page names it and the map stays;
/// F2 takes the record along; Del asks, then takes the file and its line,
/// and Ctrl+Z brings both back.
#[test]
fn keys_on_a_copy_do_what_they_did() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("keys", 2560.0, 1400.0, &line(LINK, "clocks.pdf"));
    let record = || std::fs::read_to_string(dir.join("files-web.txt")).unwrap();
    let centre = scene.focus.clone();
    let at = rows_of(&scene.graph, &dir).iter().position(|r| r.name == "clocks.pdf").unwrap();
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(at, Instant::now());
    assert_eq!(scene.focus, centre, "no page to go to");
    press(&mut scene, NamedKey::Tab);
    assert_eq!(scene.said_text(), Some("No page names clocks.pdf: Tab goes to a used file's pages"));
    press(&mut scene, NamedKey::F2);
    assert!(scene.files_ime("keepers.pdf"));
    press(&mut scene, NamedKey::Enter);
    assert_eq!(record(), line(LINK, "keepers.pdf"));
    assert!(scene.said_text().is_some_and(|s| s.starts_with("Renamed clocks.pdf to keepers.pdf · its line in files-web.txt follows")), "{:?}", scene.said_text());
    scene.frame(&gpu, Instant::now());
    assert_eq!(scene.drew_times(COPY), 1, "{}", scene.drawn_text());
    press(&mut scene, NamedKey::Delete);
    assert!(scene.said_text().is_some_and(|s| s.starts_with("Del again sends keepers.pdf")), "{:?}", scene.said_text());
    press(&mut scene, NamedKey::Delete);
    assert!(!dir.join("files/keepers.pdf").exists());
    assert_eq!(record(), "");
    scene.undo();
    assert!(dir.join("files/keepers.pdf").is_file());
    assert_eq!(record(), line(LINK, "keepers.pdf"));
    scene.frame(&gpu, Instant::now());
    assert_eq!(scene.drew_times(COPY), 1, "{}", scene.drawn_text());
}
