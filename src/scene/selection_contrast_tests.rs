//! 9.3e: selected text reads at 4.5:1 in every theme. Each place that
//! draws a text selection (`TextSelection::selection_quads`, and the
//! typing boxes' `InputStyle::selection_color`) is drawn with two lines
//! (or a box's text) selected, in the four built-in themes and the two
//! palettes' base themes; the words are measured on the selection's fill
//! over the opaque fill under it, in linear light as the GPU blends
//! (`rules_pane::blended_contrast`).

use std::sync::OnceLock;
use std::time::Instant;

use super::find::{Find, Mode};
use super::rules_pane::blended_contrast;
use super::tests::gpu;
use super::text_select::{clamp_boundary, BlockSlice, TextPos, TextSelection};
use super::web_pane::tests::{library, scene_on};
use super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::looks::Style;
use crate::theme::{Palette, Rgb, Theme, SELECTION_ALPHA};
use crate::themes::Registry;
use crate::write::Role;

const BUILT_IN: [&str; 4] = ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"];

/// Each built-in theme's `selected` (the map's selected card) before 9.3e,
/// which it keeps.
const SELECTED: [(&str, Rgb); 4] = [("obsidian-dark", [0x6c, 0x80, 0xe6]), ("obsidian-light", [0x47, 0x58, 0xb8]), ("silicon-rig-dark", [0xf3, 0xe2, 0xa0]), ("silicon-rig-light", [0x26, 0x31, 0x4a])];
/// The palettes' base themes' `selected`: silicon-rig's.
const BASE_SELECTED: [(Palette, Rgb); 2] = [(Palette::Dark, [0xf3, 0xe2, 0xa0]), (Palette::Light, [0x26, 0x31, 0x4a])];
/// Obsidian-dark's blue, the made-up theme files' `selected`.
const BLUE: Rgb = [0x6c, 0x80, 0xe6];

/// The four built-in themes and the palettes' base themes, by name.
fn themes() -> Vec<(String, Theme)> {
    let reg = Registry::built_in();
    let mut out: Vec<(String, Theme)> = BUILT_IN.iter().map(|n| (n.to_string(), reg.get(n).expect("built in").theme.clone().expect("parses"))).collect();
    out.push(("base dark".into(), Palette::Dark.theme()));
    out.push(("base light".into(), Palette::Light.theme()));
    out
}

/// A role by its theme-file name (`text_selected` once it exists).
fn role(t: &Theme, name: &str) -> Option<Rgb> {
    t.roles().into_iter().find(|(n, _)| *n == name).map(|(_, c)| c)
}

fn rgb_of(q: &Quad) -> Rgb {
    [(q.tint[0] * 255.0).round() as u8, (q.tint[1] * 255.0).round() as u8, (q.tint[2] * 255.0).round() as u8]
}

/// A plain filled box: no picture, line, gradient, outline, glow or multiply.
fn flat(q: &Quad) -> bool {
    q.picture.is_none() && q.segment.is_none() && q.gradient.is_none() && q.shape[1] == 0.0 && !q.feather && !q.multiply && q.camera == 0
}

/// A selection's fill: flat, at the selection's alpha, in a selection colour.
fn is_selection(q: &Quad, t: &Theme) -> bool {
    let c = rgb_of(q);
    flat(q) && (q.tint[3] - SELECTION_ALPHA).abs() < 0.005 && (c == t.selected || Some(c) == role(t, "text_selected"))
}

/// The selection's fills a frame drew that the one before it didn't
/// (each with the opaque fill under its middle): (fill, ground).
fn selection_on(before: &[Quad], after: &[Quad], t: &Theme) -> Vec<(Rgb, Rgb)> {
    let old: Vec<[f32; 4]> = before.iter().filter(|q| is_selection(q, t)).map(|q| q.rect).collect();
    let mut out = Vec::new();
    for (i, q) in after.iter().enumerate() {
        if !is_selection(q, t) || old.contains(&q.rect) {
            continue;
        }
        let (mx, my) = (q.rect[0] + q.rect[2] / 2.0, q.rect[1] + q.rect[3] / 2.0);
        let ground = after[..i]
            .iter()
            .filter(|g| flat(g) && g.tint[3] >= 0.999)
            .rfind(|g| g.rect[0] <= mx && g.rect[1] <= my && g.rect[0] + g.rect[2] >= mx && g.rect[1] + g.rect[3] >= my)
            .map(rgb_of);
        out.push((rgb_of(q), ground.expect("an opaque ground under the selection")));
    }
    out
}

/// Two lines selected: the first block of two lines or more, from its
/// start to its second line's twentieth byte.
fn two_lines(blocks: BlockSlice<'_>, sel: &mut TextSelection) -> bool {
    for bi in 0..blocks.len() {
        let Some((_, _, lines, _)) = blocks.get(bi) else { continue };
        if lines.len() >= 2 && lines[0].text.len() >= 6 {
            let end = clamp_boundary(&lines[1].text, lines[1].text.len().min(20));
            sel.select_range(TextPos { block: bi, line: 0, byte: 0 }, TextPos { block: bi, line: 1, byte: end });
            return true;
        }
    }
    false
}

/// The library: the web reader's (`topic` with five children, `keepers`
/// a work with a link) and `long`, a page whose first paragraph wraps,
/// with a link in it.
fn dir(name: &str) -> delve::testdir::TestDir {
    let dir = library(name);
    let words = "The harbour keepers wrote the time of every ship that passed the light, and the log they kept ran for ninety years without a gap. ".repeat(4);
    let text = format!("---\ntitle: Long\nkind: claim\nparents:\n  - topic\n---\n{words}See [[Topic]] for the rest, and the keepers' own words after it.\n\nA second paragraph.\n");
    std::fs::write(dir.join("pages/long.md"), text).unwrap();
    dir
}

/// A scene on `dir` at `w`x`h`, centred on `focus`, drawn in `theme`.
///
/// A built-in theme draws in its own look. The palettes' base themes draw
/// in the plain look, whose grounds are the theme's own roles: the rig
/// look takes its glass and cabinet from a theme file's rig materials,
/// which the base themes don't carry (their default glass is black).
fn dressed(dir: &delve::testdir::TestDir, w: f32, h: f32, focus: &str, theme: &Theme) -> Scene {
    let mut scene = scene_on(dir, w, h, focus);
    let base = BUILT_IN.iter().all(|n| *n != theme.name);
    scene.set_style(if base { Style::Default } else { theme.look });
    scene.set_palette(theme.palette);
    scene.theme = theme.clone();
    scene.notes = None;
    scene
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Notes,
    PageMode,
    Debrief,
    Chat,
    Web(f32, f32),
    Find,
    EditFind,
    Props,
    Add,
    /// The welcome screen's path box (Create's folder), a new library's
    /// first screen.
    Welcome,
}

impl Place {
    const READING: [Place; 6] = [Place::Notes, Place::PageMode, Place::Debrief, Place::Chat, Place::Web(2560.0, 1400.0), Place::Web(560.0, 480.0)];
    const BOXES: [Place; 5] = [Place::Find, Place::EditFind, Place::Props, Place::Add, Place::Welcome];
}

/// The welcome screen in `theme`, Create's path box with all its text
/// selected (Ctrl+A): (fill, ground) per selection fill drawn.
fn select_on_welcome(gpu: &Gpu, dir: &delve::testdir::TestDir, theme: &Theme) -> Vec<(Rgb, Rgb)> {
    use super::welcome::{Welcome, Why};
    use winit::keyboard::{Key, NamedKey};
    let mut scene = dressed(dir, 2560.0, 1400.0, "topic", theme);
    let looked = std::path::PathBuf::from("/home/you/.local/share/delve/library");
    let mut welcome = Welcome::new(looked.clone(), Why::Default, looked, "/home/you".into());
    welcome.key(&Key::Character("1".into()), None, false, false, &|| None);
    welcome.key(&Key::Named(NamedKey::Enter), None, false, false, &|| None);
    scene.welcome_frame(gpu, &mut welcome);
    let before = scene.welcome_frame(gpu, &mut welcome);
    welcome.key(&Key::Character("a".into()), None, true, false, &|| None);
    let after = scene.welcome_frame(gpu, &mut welcome);
    selection_on(&before, &after, theme)
}

/// The place drawn in `theme` with its text selected: (fill, ground) per
/// selection fill drawn.
fn select_in(gpu: &Gpu, dir: &delve::testdir::TestDir, place: Place, theme: &Theme) -> Vec<(Rgb, Rgb)> {
    if place == Place::Welcome {
        return select_on_welcome(gpu, dir, theme);
    }
    let now = Instant::now();
    let (w, h) = match place {
        Place::Web(w, h) => (w, h),
        // (Its reading frame is wide: in this window the answer wraps.)
        Place::Debrief => (700.0, 1400.0),
        _ => (2560.0, 1400.0),
    };
    let focus = match place {
        Place::Web(..) => "keepers",
        Place::Notes | Place::PageMode | Place::EditFind => "long",
        _ => "topic",
    };
    let mut scene = dressed(dir, w, h, focus, theme);
    match place {
        Place::Notes => {}
        Place::PageMode => scene.shot_page_mode(gpu, "none", now).expect("page mode"),
        Place::Debrief => scene.shot_debrief("answer", now).expect("the debrief"),
        Place::Chat => scene.shot_chat("reply", now).expect("the chat"),
        Place::Web(..) => scene.shot_web("read").expect("the reader"),
        Place::Find => scene.find = Some(Find::with_query(Mode::Go, "Keepers and their clocks")),
        Place::Add => scene.find = Some(Find::with_query(Mode::Add(Role::Child), "A new page on the keepers")),
        Place::EditFind => {
            scene.start_edit();
            scene.edit_find_start();
            scene.edit_find_set_query("harbour keepers");
        }
        Place::Props => scene.shot_props("source").expect("Properties"),
        Place::Welcome => unreachable!("drawn by select_on_welcome"),
    }
    scene.frame(gpu, now);
    let before = scene.frame(gpu, now);
    match place {
        Place::Notes | Place::PageMode => {
            let notes = scene.notes.as_mut().expect("the notes are laid out");
            assert!(two_lines(BlockSlice::Pieces(&notes.pieces), &mut notes.select), "{place:?}: two lines to select");
        }
        Place::Debrief | Place::Chat => assert!(scene.side_pane_shot_select_text(&two_lines), "{place:?}: two lines to select"),
        Place::Web(..) => assert!(scene.web_shot_select_text(&two_lines), "{place:?}: two lines to select"),
        Place::Find | Place::Add => scene.find.as_mut().expect("open").input.select_all(),
        Place::EditFind => scene.edit_find_select_chars(0, "harbour keepers".len()),
        Place::Props => scene.props.as_mut().expect("open").source.select_all(),
        Place::Welcome => unreachable!("drawn by select_on_welcome"),
    }
    let after = scene.frame(gpu, now);
    selection_on(&before, &after, &scene.theme)
}

/// One measure: (theme, place, fill, ground).
type Measure = (String, Place, Rgb, Rgb);

/// Every theme in every place, drawn once for all the cases.
fn measures() -> Option<&'static [Measure]> {
    static ALL: OnceLock<Option<Vec<Measure>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let gpu = gpu()?;
        let dir = dir("selection-contrast");
        let mut out = Vec::new();
        for (name, theme) in themes() {
            for place in Place::READING.into_iter().chain(Place::BOXES) {
                // The welcome screen is only drawn after `apply_style`, in
                // a look's built-in theme (`app::welcome::welcome_scene`),
                // never in a palette's base theme.
                if place == Place::Welcome && !BUILT_IN.contains(&name.as_str()) {
                    continue;
                }
                let drawn = select_in(&gpu, &dir, place, &theme);
                let need = if Place::READING.contains(&place) { 2 } else { 1 };
                assert!(drawn.len() >= need, "{name} {place:?}: {} selection fills drawn, want {need} or more", drawn.len());
                out.extend(drawn.into_iter().map(|(fill, ground)| (name.clone(), place, fill, ground)));
            }
        }
        Some(out)
    })
    .as_deref()
}

fn theme_named(name: &str) -> Theme {
    themes().into_iter().find(|(n, _)| n == name).expect("a theme").1
}

/// Case 1: the words' ink and a link's ink read at 4.5:1 on the selection
/// in every reading place, in every theme.
#[test]
fn selected_words_and_links_read_in_every_reading_place() {
    let Some(all) = measures() else { return };
    let mut low = Vec::new();
    for (name, place, fill, ground) in all.iter().filter(|m| Place::READING.contains(&m.1)) {
        let t = theme_named(name);
        for (what, ink) in [("notes", t.notes), ("ink", t.ink), ("link", t.link)] {
            let r = blended_contrast(ink, *fill, SELECTION_ALPHA, *ground);
            if r < 4.5 {
                low.push(format!("{name} {place:?}: {what} {r:.2}:1 on {fill:?} over {ground:?}"));
            }
        }
    }
    low.sort();
    low.dedup();
    assert!(low.is_empty(), "{low:#?}");
}

/// Case 2: the typed text reads at 4.5:1 on the selection in every
/// typing box, in every theme.
#[test]
fn selected_typed_text_reads_in_every_typing_box() {
    let Some(all) = measures() else { return };
    let mut low = Vec::new();
    for (name, place, fill, ground) in all.iter().filter(|m| Place::BOXES.contains(&m.1)) {
        let t = theme_named(name);
        // The welcome box types in `ink`, the others in `ink_bright`.
        let typed = if *place == Place::Welcome { t.ink } else { t.ink_bright };
        let r = blended_contrast(typed, *fill, SELECTION_ALPHA, *ground);
        if r < 4.5 {
            low.push(format!("{name} {place:?}: typed text {r:.2}:1 on {fill:?} over {ground:?}"));
        }
    }
    low.sort();
    low.dedup();
    assert!(low.is_empty(), "{low:#?}");
}

/// Case 3: the selection still shows, 1.3:1 or more against its ground,
/// in every place and theme.
#[test]
fn the_selection_still_shows_everywhere() {
    let Some(all) = measures() else { return };
    let mut low = Vec::new();
    for (name, place, fill, ground) in all {
        let r = blended_contrast(*ground, *fill, SELECTION_ALPHA, *ground);
        if r < 1.3 {
            low.push(format!("{name} {place:?}: the fill shows {r:.2}:1 on {ground:?}"));
        }
    }
    low.sort();
    low.dedup();
    assert!(low.is_empty(), "{low:#?}");
}

/// The notes' selection fill drawn in a theme loaded from `text`.
fn notes_fill_in(gpu: &Gpu, file: &str, text: &str) -> (Theme, Vec<String>, Rgb) {
    let mut reg = Registry::built_in();
    reg.add(file, text, None);
    let name = file.trim_end_matches(".toml");
    let entry = reg.get(name).expect("listed");
    let theme = entry.theme.clone().unwrap_or_else(|why| panic!("{file}: {why}"));
    let dir = dir(&format!("selection-file-{name}"));
    let drawn = select_in(gpu, &dir, Place::Notes, &theme);
    let fill = drawn.first().expect("a selection drawn").0;
    assert!(drawn.iter().all(|(f, _)| *f == fill), "{file}: one fill");
    (theme, entry.contrast.clone(), fill)
}

/// Case 6: a theme file that doesn't set `text_selected` draws its
/// selection in its own `selected`, as before: a whole file without the
/// key, and one based on a built-in that changes `selected` alone. The
/// example (`green-bench`, based on silicon-rig-dark, changing neither)
/// draws what silicon-rig-dark does. A file whose selection misses 4.5:1
/// shows it in the theme check.
#[test]
fn a_theme_file_without_the_key_draws_its_own_selected() {
    let Some(gpu) = gpu() else { return };
    let dark = include_str!("../../themes/obsidian-dark.toml");
    let whole: String = dark
        .lines()
        .filter(|l| !l.trim_start().starts_with("text_selected"))
        .map(|l| if l.starts_with("name =") { "name = \"a-whole-file\"" } else if l.starts_with("pair =") { "" } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    let (theme, contrast, fill) = notes_fill_in(&gpu, "a-whole-file.toml", &whole);
    assert_eq!(fill, theme.selected, "a whole file without the key");
    assert_eq!(fill, BLUE);
    assert!(contrast.iter().any(|l| l.contains("text_selected") || l.contains("selection")), "its selection's link at 3.1:1 is in the theme check: {contrast:#?}");

    let blue = "name = \"blue-rig\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\nselected = \"#6c80e6\"\n";
    let (theme, _, fill) = notes_fill_in(&gpu, "blue-rig.toml", blue);
    assert_eq!(fill, theme.selected, "based on a theme, changing selected alone");
    assert_eq!(fill, BLUE);

    let srd = theme_named("silicon-rig-dark");
    let (_, contrast, fill) = notes_fill_in(&gpu, "green-bench.toml", include_str!("../../themes/examples/green-bench.toml"));
    assert_eq!(fill, role(&srd, "text_selected").unwrap_or(srd.selected), "the example draws its base's selection");
    assert!(contrast.is_empty(), "the example is clean: {contrast:#?}");
}

/// Case 7: `selected` (the map's selected card) keeps its value in every
/// built-in theme.
#[test]
fn the_maps_selected_colour_is_unchanged() {
    for (name, want) in SELECTED {
        assert_eq!(theme_named(name).selected, want, "{name}");
    }
    for (palette, want) in BASE_SELECTED {
        assert_eq!(palette.theme().selected, want, "{palette:?}");
    }
}

/// Case 8: the PDF reader's selection keeps `selected` (multiplied onto
/// the page), in every theme.
#[test]
fn the_pdf_readers_selection_keeps_selected() {
    for (name, t) in themes() {
        assert_eq!(super::pdf_pane::select_marks_for_test(&t).0, t.selected, "{name}");
    }
}
