//! Pictures in the text (10.2b-1): what's drawn, its size, the steps
//! (Tab, → and Enter) through chips and pictures, and a copy across one.
//! Drawn from `scene.frame()`, never from the pieces alone.

use std::time::{Duration, Instant};

use super::super::caps::test_scene;
use super::super::file_chips::size_words;
use super::super::tests::gpu;
use super::super::*;

/// Writes a `w`×`h` PNG of one colour into the library's `files/`.
fn png(dir: &Path, name: &str, w: u32, h: u32) -> u64 {
    std::fs::create_dir_all(dir.join("files")).unwrap();
    let pixels: Vec<u8> = (0..w * h).flat_map(|_| [200u8, 80, 40, 255]).collect();
    image::save_buffer(dir.join("files").join(name), &pixels, w, h, image::ExtendedColorType::Rgba8).unwrap();
    std::fs::metadata(dir.join("files").join(name)).unwrap().len()
}

/// The test library's Claim with `text` as its text (and `head` lines in
/// its front matter), shown in the side panel.
fn page_scene(name: &str, w: f32, h: f32, head: &str, text: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = test_scene(&format!("pictures-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    let claim = format!("---\ntitle: Claim\nkind: claim\n{head}parents:\n  - topic\nchildren:\n  - kid\n---\n{text}");
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    scene.reload();
    scene.go("claim", Instant::now(), false);
    (scene, dir)
}

/// The piece drawn for `name` (a chip or a picture), on screen, logical px.
fn piece_of(scene: &Scene, name: &str) -> Option<Rect> {
    scene.test_chips().into_iter().find(|c| c.1 == name).map(|c| c.0)
}

/// The picture drawn for `name`: the biggest picture quad inside its
/// piece that's taller than any line of words (30 px), physical px.
fn picture_quad(scene: &Scene, quads: &[Quad], name: &str) -> Option<[f32; 4]> {
    let r = piece_of(scene, name)?;
    let s = scene.scale;
    let (x, y, right, bottom) = (r.x * s - 1.0, r.y * s - 1.0, r.right() * s + 1.0, r.bottom() * s + 1.0);
    quads
        .iter()
        .filter(|q| q.picture.is_some() && q.segment.is_none())
        .map(|q| q.rect)
        .filter(|q| q[0] >= x && q[1] >= y && q[0] + q[2] <= right && q[1] + q[3] <= bottom && q[3] >= 30.0 * s)
        .max_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])))
}

/// Frames until `name`'s picture is drawn (its decode landed), at most
/// ten seconds: the last frame's quads.
fn settled(scene: &mut Scene, gpu: &Gpu, name: &str) -> Vec<Quad> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let quads = scene.frame(gpu, Instant::now());
        if picture_quad(scene, &quads, name).is_some() || Instant::now() > end {
            return quads;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn an_image_line_draws_the_picture_and_its_name_and_size_under_it() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("draws", 2560.0, 1400.0, "", "Above the picture.\n\n![[a.png]]\n\nBelow the picture.\n");
    let bytes = png(&dir, "a.png", 300, 200);
    let quads = settled(&mut scene, &gpu, "a.png");
    let pic = picture_quad(&scene, &quads, "a.png").unwrap_or_else(|| panic!("a picture where the chip was: {:?}", scene.test_chips()));
    // Its own pixels, at its own shape.
    assert!((pic[2] / pic[3] - 1.5).abs() < 0.02, "300x200's shape: {pic:?}");
    // Its name and size under it, in words.
    let caption = format!("a.png · {}", size_words(bytes));
    assert!(scene.drew(&caption), "{caption}: {}", scene.drawn_text());
    assert!(!scene.drew_where(|m| m.starts_with("PNG · ")), "not the chip's kind line: {}", scene.drawn_text());
    // The paragraph under it starts under the picture.
    let below = scene.test_piece_rects().into_iter().filter(|r| r.y * scene.scale > pic[1]).map(|r| r.y).fold(f32::MAX, f32::min);
    assert!(below * scene.scale >= pic[1] + pic[3], "the text under it is under it");
}

#[test]
fn a_wide_picture_draws_at_the_texts_width_and_a_small_one_at_its_own_pixels() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("width", 2560.0, 1400.0, "", "Above.\n\n![[wide.png]]\n\n![[small.png]]\n\nBelow.\n");
    // The window at scale 2: 1280x700 logical.
    scene.resize(2560.0, 1400.0, 2.0);
    png(&dir, "wide.png", 4000, 1000);
    png(&dir, "small.png", 40, 40);
    settled(&mut scene, &gpu, "wide.png");
    let quads = settled(&mut scene, &gpu, "small.png");
    let s = scene.scale;
    assert!((s - 2.0).abs() < 0.01, "{s}");
    let (_, body_w) = scene.body_column();
    let wide = picture_quad(&scene, &quads, "wide.png").expect("the wide picture");
    assert!(wide[2] <= body_w * s + 0.5 && wide[2] >= body_w * s - 4.0 * s, "the text's width ({}): {wide:?}", body_w * s);
    assert!((wide[2] / wide[3] - 4.0).abs() < 0.05, "its shape: {wide:?}");
    let small = picture_quad(&scene, &quads, "small.png").expect("the small picture");
    assert!((small[2] - 40.0 * s).abs() < 1.0 && (small[3] - 40.0 * s).abs() < 1.0, "40 px at the window's scale, never blown up: {small:?}");
}

#[test]
fn a_tall_picture_is_no_taller_than_most_of_the_notes() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("tall", 2560.0, 1400.0, "", "Above.\n\n![[tall.png]]\n\nBelow.\n");
    png(&dir, "tall.png", 100, 4000);
    let quads = settled(&mut scene, &gpu, "tall.png");
    let s = scene.scale;
    let tall = picture_quad(&scene, &quads, "tall.png").expect("the tall picture");
    let notes_h = scene.text_area().h;
    assert!(tall[3] <= 0.7 * notes_h * s + 1.0, "no taller than 70% of the notes ({notes_h}): {tall:?}");
    // (To the whole pixel: 543 tall is 13.6 wide, drawn 14.)
    assert!((tall[2] - tall[3] / 40.0).abs() <= 1.0, "narrower, keeping its shape: {tall:?}");
}

#[test]
fn what_cant_draw_as_a_picture_draws_as_a_chip() {
    let Some(gpu) = gpu() else { return };
    let text = "One.\n\n![[fake.png]]\n\n![[drawing.svg]]\n\n![[old.bmp]]\n\nTwo.\n";
    let (mut scene, dir) = page_scene("chips", 2560.0, 1400.0, "file: a.png\n", text);
    png(&dir, "a.png", 300, 200);
    std::fs::write(dir.join("files/fake.png"), b"not a picture at all").unwrap();
    std::fs::write(dir.join("files/drawing.svg"), b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
    std::fs::write(dir.join("files/old.bmp"), b"BM not really").unwrap();
    let mut quads = Vec::new();
    for _ in 0..30 {
        quads = scene.frame(&gpu, Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
    // A file named .png that isn't one says it can't be shown.
    assert!(scene.drew("can't be shown"), "{}", scene.drawn_text());
    for name in ["fake.png", "drawing.svg", "old.bmp", "a.png"] {
        let r = piece_of(&scene, name).unwrap_or_else(|| panic!("{name} draws as a chip: {:?}", scene.test_chips()));
        assert!((r.h - super::super::file_chips::CHIP_H).abs() < 0.5, "{name} is a chip's height: {r:?}");
        assert!(picture_quad(&scene, &quads, name).is_none(), "{name} draws no picture");
    }
    // The `file:` line stays a chip even when it names a picture.
    assert!(scene.test_chips().iter().any(|c| c.1 == "a.png" && c.3), "the work's file");
    assert!(scene.drew_where(|m| m.starts_with("PNG · ") && m.ends_with("the work's file")), "the file: chip's kind line: {}", scene.drawn_text());
}

/// Tab, then → from the text's top: the `file:` chip, the link, the
/// picture, the MISSING chip, one step each, in reading order. Enter
/// opens the chip's and the picture's file (queued, never a real app);
/// on the MISSING chip it only says why.
#[test]
fn tab_and_arrows_step_through_chips_links_and_pictures() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("steps", 2560.0, 1400.0, "file: a.pdf\n", "See [[Kid]].\n\n![[a.png]]\n\nBelow.\n\n![[gone.pdf]]\n");
    std::fs::write(dir.join("files/a.pdf"), b"%PDF-1.4 a").unwrap();
    png(&dir, "a.png", 200, 100);
    settled(&mut scene, &gpu, "a.png");
    let now = Instant::now();
    assert!(scene.keys_to_notes());
    let (body_x, top) = (scene.body_column().0, scene.text_top());
    let mut steps = Vec::new();
    while scene.notes_step(true) {
        let b = scene.notes_target().unwrap().bounds();
        steps.push(Rect::new(body_x + b.x, top + b.y, b.w, b.h));
        assert!(steps.len() <= 8, "it stops at the end");
    }
    assert_eq!(steps.len(), 4, "four steps: {steps:?} chips {:?}", scene.test_chips());
    let on = |step: Rect, name: &str| {
        let (x, y) = piece_of(&scene, name).unwrap().mid();
        step.contains(x, y)
    };
    assert!(on(steps[0], "a.pdf"), "the file: chip first: {steps:?}");
    assert!(!on(steps[1], "a.pdf") && !on(steps[1], "a.png") && steps[1].y < piece_of(&scene, "a.png").unwrap().y, "then the link");
    assert!(on(steps[2], "a.png"), "then the picture: {steps:?}");
    assert!(on(steps[3], "gone.pdf"), "then the MISSING chip: {steps:?}");
    // Enter on each, stepping back from the end.
    assert!(scene.notes_enter(now));
    assert_eq!(scene.take_open_file(), None, "nothing opens");
    assert_eq!(scene.said_text(), Some("gone.pdf isn't in files/ on this machine"));
    scene.notes_step(false);
    scene.notes_enter(now);
    assert_eq!(scene.take_open_file(), Some(dir.join("files").join("a.png")), "the picture full size, in the system viewer");
    scene.notes_step(false);
    scene.notes_step(false);
    scene.notes_enter(now);
    // (A stand-in the reader can't open: the system app, once it's said so.)
    scene.pdf_wait();
    assert_eq!(scene.take_open_file(), Some(dir.join("files").join("a.pdf")));
    assert_eq!(scene.focus, "claim", "the map stays");
    assert!(scene.notes_have_keys());
}

/// A drag from the paragraph above a picture to the one below copies its
/// line as written between them.
#[test]
fn a_selection_across_a_picture_copies_its_line() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("copy", 2560.0, 1400.0, "", "Above the picture.\n\n![[a.png]]\n\nBelow the picture.\n");
    png(&dir, "a.png", 300, 200);
    settled(&mut scene, &gpu, "a.png");
    let pic = piece_of(&scene, "a.png").unwrap();
    let rects = scene.test_piece_rects();
    let above = *rects.iter().rev().find(|r| r.bottom() <= pic.y + 0.5).expect("a paragraph above");
    let below = *rects.iter().find(|r| r.y >= pic.bottom() - 0.5).expect("a paragraph below");
    let s = scene.scale;
    let now = Instant::now() + Duration::from_secs(2);
    assert!(scene.text_mouse_down((above.x + 1.0) * s, (above.y + above.h / 2.0) * s, now));
    scene.text_mouse_drag((below.right() - 1.0) * s, (below.y + below.h / 2.0) * s);
    scene.text_mouse_up();
    assert!(scene.copy_text_selection());
    let copied = scene.copied.take().unwrap_or_default();
    assert!(copied.contains("Above the picture.") && copied.contains("Below the picture"), "{copied:?}");
    let (a, p, b) = (copied.find("Above").unwrap(), copied.find("![[a.png]]").unwrap_or_else(|| panic!("{copied:?}")), copied.find("Below").unwrap());
    assert!(a < p && p < b, "its line between them: {copied:?}");
    assert!(!copied.contains('\u{2060}'), "no hidden mark");
}

// Landed with the code (they name what the build adds: the hold on
// decodes, the decode count and cap, the formats' encoders, `contrasts`).

/// Before the decode lands, a box of the picture's final size holds its
/// place and says so; the text under it is where it is after.
#[test]
fn a_box_of_its_final_size_holds_its_place_until_it_lands() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("box", 2560.0, 1400.0, "", "Above.\n\n![[a.png]]\n\nBelow the picture.\n");
    png(&dir, "a.png", 300, 200);
    scene.hold_pictures(true);
    let quads = scene.frame(&gpu, Instant::now());
    let s = scene.scale;
    assert!(picture_quad(&scene, &quads, "a.png").is_none(), "not decoded yet");
    assert!(quads.iter().any(|q| q.picture.is_none() && (q.rect[2] - 300.0 * s).abs() < 1.0 && (q.rect[3] - 200.0 * s).abs() < 1.0), "a box its final size");
    assert!(scene.drew("loading…"), "said in words: {}", scene.drawn_text());
    let before = scene.test_piece_rects();
    scene.hold_pictures(false);
    assert!(scene.pictures_wait());
    let quads = scene.frame(&gpu, Instant::now());
    let pic = picture_quad(&scene, &quads, "a.png").expect("the picture landed");
    assert!((pic[2] - 300.0 * s).abs() < 1.0 && (pic[3] - 200.0 * s).abs() < 1.0, "{pic:?}");
    assert_eq!(scene.test_piece_rects(), before, "nothing under it moved");
    assert!(!scene.drew("loading…"));
}

#[test]
fn a_jpeg_a_webp_and_a_gif_draw_as_pictures() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("formats", 2560.0, 1400.0, "", "One.\n\n![[a.jpg]]\n\n![[b.webp]]\n\n![[c.gif]]\n\nTwo.\n");
    let files = dir.join("files");
    let rgb = image::RgbImage::from_pixel(120, 60, image::Rgb([30, 120, 200]));
    image::DynamicImage::ImageRgb8(rgb.clone()).save_with_format(files.join("a.jpg"), image::ImageFormat::Jpeg).unwrap();
    image::DynamicImage::ImageRgb8(rgb).save_with_format(files.join("b.webp"), image::ImageFormat::WebP).unwrap();
    two_frame_gif(&files.join("c.gif"));
    for name in ["a.jpg", "b.webp", "c.gif"] {
        let quads = settled(&mut scene, &gpu, name);
        assert!(picture_quad(&scene, &quads, name).is_some(), "{name} draws as a picture: {}", scene.drawn_text());
    }
}

/// A GIF of a red frame, then a blue one.
fn two_frame_gif(path: &Path) {
    use image::codecs::gif::GifEncoder;
    let file = std::fs::File::create(path).unwrap();
    let mut gif = GifEncoder::new(file);
    let frame = |c: [u8; 4]| image::Frame::new(image::RgbaImage::from_pixel(40, 30, image::Rgba(c)));
    gif.encode_frames([frame([220, 0, 0, 255]), frame([0, 0, 220, 255])]).unwrap();
}

/// An animated GIF draws its first frame, still.
#[test]
fn a_two_frame_gif_draws_its_first_frame() {
    let dir = delve::testdir::TestDir::new("pictures-gif");
    let path = dir.join("c.gif");
    two_frame_gif(&path);
    let bitmap = super::decode(&path, 40, 30).unwrap();
    assert_eq!((bitmap.w, bitmap.h), (40, 30));
    let px = &bitmap.data[..4];
    assert!(px[0] > 180 && px[2] < 40, "red, the first frame: {px:?}");
    // Shrunk to the size it draws at.
    let small = super::decode(&path, 20, 15).unwrap();
    assert_eq!((small.w, small.h), (20, 15));
}

/// Drawn again and again, a picture decodes once; changed on disk (its
/// size or its modified time), again; past the cap, the oldest goes.
#[test]
fn the_cache_decodes_once_again_on_a_change_and_drops_the_oldest() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("cache", 2560.0, 1400.0, "", "Above.\n\n![[a.png]]\n\nBelow.\n");
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nThe kid's picture.\n\n![[b.png]]\n").unwrap();
    png(&dir, "a.png", 300, 200);
    png(&dir, "b.png", 300, 200);
    scene.reload();
    scene.go("claim", Instant::now(), false);
    settled(&mut scene, &gpu, "a.png");
    for _ in 0..5 {
        scene.frame(&gpu, Instant::now());
    }
    assert_eq!(scene.pictures.decodes, 1, "drawn many times, decoded once");
    // A new size on disk.
    png(&dir, "a.png", 301, 200);
    settled(&mut scene, &gpu, "a.png");
    assert_eq!(scene.pictures.decodes, 2, "changed on disk: decoded again");
    // The same bytes, a new modified time.
    let file = std::fs::File::options().write(true).open(dir.join("files/a.png")).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(2_000_000_000)).unwrap();
    drop(file);
    settled(&mut scene, &gpu, "a.png");
    assert_eq!(scene.pictures.decodes, 3, "touched: decoded again");
    // Room for one picture: the kid's lands, and a.png's (not drawn now) goes.
    scene.pictures.set_cap(301 * 200 * 4 + 16);
    scene.go("kid", Instant::now(), false);
    settled(&mut scene, &gpu, "b.png");
    for _ in 0..3 {
        scene.frame(&gpu, Instant::now());
    }
    assert_eq!(scene.pictures.kept(), vec!["b.png".to_string()], "the oldest went");
    assert_eq!(scene.pictures.decodes, 4);
}

/// Pictures draw wherever chips do: page mode, the page window, and the
/// preview of a selected cell.
#[test]
fn pictures_draw_in_page_mode_the_page_window_and_the_preview() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("places", 2560.0, 1400.0, "", "Above.\n\n![[a.png]]\n\nBelow.\n");
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nThe kid's picture.\n\n![[b.png]]\n").unwrap();
    png(&dir, "a.png", 300, 200);
    png(&dir, "b.png", 120, 80);
    scene.reload();
    scene.go("claim", Instant::now(), false);
    // Page mode.
    assert!(scene.open_page_mode());
    let quads = settled(&mut scene, &gpu, "a.png");
    assert!(picture_quad(&scene, &quads, "a.png").is_some(), "page mode");
    scene.close_page_mode();
    // The page window.
    scene.open_page_window(1000.0, 1200.0, 1.0);
    scene.frame(&gpu, Instant::now());
    let quads = scene.page_frame(&gpu, Instant::now());
    assert!(scene.drew("a.png · "), "the page window: {}", scene.drawn_text());
    assert!(quads.iter().any(|q| q.picture.is_some() && (q.rect[2] - 300.0).abs() < 1.0 && (q.rect[3] - 200.0).abs() < 1.0), "its picture in the page window");
    scene.close_page_window();
    // The preview of the selected child: its picture, whole, with its line.
    scene.selection = Selection::Cell(Group::Children, 0);
    scene.frame(&gpu, Instant::now());
    assert!(scene.pictures_wait());
    let quads = scene.frame(&gpu, Instant::now());
    assert!(scene.layout.preview.is_some(), "a 2560x1400 window has the preview");
    assert!(scene.drew("b.png · "), "the preview: {}", scene.drawn_text());
    assert!(quads.iter().any(|q| q.picture.is_some() && (q.rect[2] - 120.0).abs() < 1.0 && (q.rect[3] - 80.0).abs() < 1.0), "its picture in the preview");
}

/// The caption, the loading words, the frame and the step outline round
/// a picture, in `t`: (what, ratio, needed). Words 4.5:1 on what's under
/// them (the frame's ground is `board`, the box's `cell`); the frame and
/// the outline 3:1 on the panels the notes sit on.
fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = vec![
        ("words: NAME · SIZE on the frame".to_string(), contrast(t.ink2, t.board), 4.5),
        ("words: loading on its box".to_string(), contrast(t.ink2, t.cell), 4.5),
    ];
    for (ground, name) in [(t.bench, "bench"), (t.screen, "screen")] {
        out.push((format!("mark: frame on {name}"), contrast(t.cell_edge, ground), 3.0));
        out.push((format!("mark: step outline on {name}"), contrast(t.focus, ground), 3.0));
    }
    out.push(("mark: step outline beside the frame".into(), contrast(t.focus, t.board), 3.0));
    out
}

/// The `NAME · SIZE` line reads 4.5:1 on the frame, and the frame and the
/// step outline round a picture 3:1 on the panel, in every built-in theme.
#[test]
fn pictures_read_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    let names: Vec<String> = registry.names().into_iter().map(String::from).collect();
    assert!(names.len() >= 4, "{names:?}");
    for name in names {
        let Some(Ok(t)) = registry.get(&name).map(|e| e.theme.clone()) else { continue };
        let list = contrasts(&t);
        assert!(list.len() >= 7, "{name}: every word and mark is checked");
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}

/// Review round 1, item 1: a window dragged to new widths keeps drawing
/// the decoded copy, scaled into each new box, never the loading box; of
/// the sizes asked for while one decode waits, only the newest decodes.
#[test]
fn a_new_width_keeps_the_picture_drawn_and_decodes_only_the_newest_size() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("resize", 2560.0, 1400.0, "", "Above.\n\n![[a.png]]\n\nBelow.\n");
    png(&dir, "a.png", 3000, 1000);
    settled(&mut scene, &gpu, "a.png");
    let first = scene.pictures.decodes;
    scene.hold_pictures(true);
    // (The side panel's text keeps its width over many window widths; a
    // new scale is a new decoded size in every window.)
    let mut sizes = Vec::new();
    for s in [1.25, 1.5, 2.0] {
        scene.resize(2560.0, 1400.0, s);
        let quads = scene.frame(&gpu, Instant::now());
        let r = piece_of(&scene, "a.png").expect("still a picture");
        sizes.push((r.w * s).round());
        let pic = picture_quad(&scene, &quads, "a.png").unwrap_or_else(|| panic!("{s}: the decoded copy stands in while the new size decodes"));
        assert!(pic[2] <= r.w * s + 1.0 && pic[0] >= r.x * s - 1.0, "{s}: scaled into the new box: {pic:?} in {r:?}");
        assert!(!scene.drew("loading…"), "{s}: no loading box on a resize");
    }
    let s = scene.scale;
    sizes.dedup();
    assert_eq!(sizes.len(), 3, "each scale is a new size: {sizes:?}");
    assert_eq!(scene.pictures.decodes, first + 3, "each new size asked for once");
    scene.hold_pictures(false);
    assert!(scene.pictures_wait());
    let quads = scene.frame(&gpu, Instant::now());
    assert_eq!(scene.pictures.skipped, 2, "the two older sizes never decoded");
    assert!(!scene.pictures.pending(), "nothing left waiting");
    let r = piece_of(&scene, "a.png").unwrap();
    let pic = picture_quad(&scene, &quads, "a.png").expect("the newest size landed");
    assert!((pic[2] - (r.w - 2.0) * s).abs() <= 1.5, "drawn at the newest size: {pic:?} in {r:?}");
}

/// Review round 1, item 2: a decoder that panics on one file draws that
/// file as a chip that says why, decodes the next file, and leaves nothing
/// waiting (so no frames are asked for forever).
#[test]
fn a_decoder_panic_draws_a_chip_and_leaves_nothing_waiting() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("panic", 2560.0, 1400.0, "", "Above.\n\n![[panic-a.png]]\n\n![[b.png]]\n\nBelow.\n");
    png(&dir, "panic-a.png", 50, 50);
    png(&dir, "b.png", 60, 40);
    let quads = settled(&mut scene, &gpu, "b.png");
    assert!(picture_quad(&scene, &quads, "b.png").is_some(), "the worker goes on after the panic");
    for _ in 0..3 {
        scene.frame(&gpu, Instant::now());
    }
    assert!(!scene.pictures.pending(), "nothing waiting, so no frame is due");
    assert!(scene.pictures_due(Instant::now()).is_none());
    assert!(scene.drawn_text().contains("can't be shown"), "the panicked file is a chip saying why: {}", scene.drawn_text());
}

/// Review round 1, item 3: while decodes wait, a frame is due even with
/// the main window hidden, so the page window (drawn on its own) shows
/// the picture when it lands; none once it has.
#[test]
fn a_frame_is_due_for_pictures_even_with_the_main_window_hidden() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = page_scene("hidden", 2560.0, 1400.0, "", "Above.\n\n![[a.png]]\n\nBelow.\n");
    png(&dir, "a.png", 300, 200);
    scene.hold_pictures(true);
    scene.frame(&gpu, Instant::now());
    scene.hidden = true;
    let now = Instant::now();
    assert!(scene.pictures_due(now).is_some_and(|at| at > now && at <= now + Duration::from_millis(100)), "a frame soon, hidden or not");
    scene.hold_pictures(false);
    assert!(scene.pictures_wait());
    scene.frame(&gpu, Instant::now());
    assert!(scene.pictures_due(Instant::now()).is_none(), "landed: no more frames for it");
}

/// Review round 1, item 4: a picture scrolled half out of the notes still
/// opens from a click on the part that shows.
#[test]
fn a_click_on_a_picture_scrolled_half_out_of_view_opens_it() {
    let Some(gpu) = gpu() else { return };
    let filler: String = (0..60).map(|i| format!("Line {i} of the text under the picture.\n\n")).collect();
    let (mut scene, dir) = page_scene("scrolled", 2560.0, 1400.0, "", &format!("Above.\n\n![[a.png]]\n\n{filler}"));
    png(&dir, "a.png", 300, 400);
    let now = Instant::now() + Duration::from_secs(2);
    settled(&mut scene, &gpu, "a.png");
    let start = piece_of(&scene, "a.png").unwrap();
    let area = scene.text_area();
    scene.scroll_notes(start.y - area.y + start.h / 2.0);
    scene.frame(&gpu, now);
    let r = piece_of(&scene, "a.png").unwrap();
    let area = scene.text_area();
    assert!(r.y < area.y && r.bottom() > area.y + 20.0, "half out of view: {r:?} in {area:?}");
    scene.click(r.x + r.w / 2.0, (area.y + r.bottom()) / 2.0, now);
    assert_eq!(scene.take_open_file(), Some(dir.join("files").join("a.png")), "the part that shows takes the click");
}
