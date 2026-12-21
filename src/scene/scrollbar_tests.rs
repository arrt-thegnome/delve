use super::*;
use crate::looks::{shown, Ctx};
use crate::theme::{contrast, Palette, Rgb};
use crate::themes;
use std::time::Instant;

/// A page whose notes run 3000 px, in a 1440x900 window.
fn long_page(name: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::new(&format!("scrollbar-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\n---\nLong.\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("claim", Instant::now(), false);
    scene.notes = Some(crate::scene::NotesCache { key: ("claim".into(), 0, 0), pieces: Vec::new(), height: 3000.0, sources: None, targets: Vec::new(), select: Default::default() });
    (scene, dir)
}

#[test]
fn the_thumb_drags_the_notes_and_the_track_jumps() {
    let (mut scene, _dir) = long_page("drag");
    let (glass, bar) = scene.notes_bar(scene.notes_glass_below_props()).expect("3000 px of notes overflow");
    let x = bar.track_x + WIDTH / 2.0;
    let travel = bar.track_h - bar.thumb_h;

    // Held on the thumb, dragged half its travel: the notes scroll half way.
    assert!(scene.bar_mouse_down(x, bar.thumb_y + 5.0), "a press on the thumb takes it");
    assert_eq!(scene.notes_scroll, 0.0, "a press on the thumb doesn't move it");
    assert!(scene.text_dragging(), "the hold counts as a drag, so point_at follows it");
    assert!(scene.text_mouse_drag(x, bar.thumb_y + 5.0 + travel / 2.0));
    assert!((scene.notes_scroll - bar.max_scroll / 2.0).abs() < 1.0, "half way: {} of {}", scene.notes_scroll, bar.max_scroll);
    // Dragged past the bottom: the notes stop at their end.
    scene.text_mouse_drag(x, glass.bottom() + 400.0);
    assert!((scene.notes_scroll - bar.max_scroll).abs() < 1.0, "end: {}", scene.notes_scroll);
    assert!(scene.text_mouse_up(), "letting go ends the hold (and eats the click)");
    assert!(!scene.bar_dragging());
    assert!(!scene.text_mouse_drag(x, bar.track_y), "no hold: a move does nothing");

    // A press on the track jumps the thumb's middle there.
    scene.notes_scroll = 0.0;
    let mid = bar.track_y + bar.track_h / 2.0;
    assert!(scene.bar_mouse_down(x, mid));
    let (_, after) = scene.notes_bar(scene.notes_glass_below_props()).unwrap();
    assert!((after.thumb_y + after.thumb_h / 2.0 - mid).abs() < 1.0, "thumb centred on the press");
    scene.text_mouse_up();

    // The strip reaches GRAB px left of the track, and no further.
    assert!(scene.bar_mouse_down(bar.track_x - GRAB + 1.0, mid));
    scene.text_mouse_up();
    assert!(!scene.bar_mouse_down(bar.track_x - GRAB - 2.0, mid), "left of the strip: the prose keeps the press");
    assert!(!scene.bar_mouse_down(glass.x + glass.w / 2.0, mid), "mid-pane: the prose keeps the press");
}

#[test]
fn under_docked_properties_the_press_lands_on_the_drawn_thumb() {
    let (mut scene, _dir) = long_page("props");
    assert!(scene.open_properties());
    assert!(scene.props_is_docked());
    // What `props_docked_quads` leaves after a frame with a 200 px box.
    scene.props.as_mut().unwrap().docked_offset = 200.0;
    let drawn_glass = scene.notes_glass_below_props();
    assert_eq!(drawn_glass.y, scene.look().notes_glass(scene.text_area()).y + 200.0);
    let quads = scene.notes_scrollbar_quads(drawn_glass, (0.0, 0.0, 1e4, 1e4));
    let (track, thumb) = (quads[0].rect, quads[1].rect);
    let x = thumb[0] + 2.0;
    // Above the drawn track (beside the box): not the bar's.
    assert!(!scene.bar_mouse_down(x, track[1] - 20.0), "above the drawn track: no press");
    // On the drawn thumb: held, not jumped.
    assert!(scene.bar_mouse_down(x, thumb[1] + 5.0));
    assert_eq!(scene.notes_scroll, 0.0, "a press on the drawn thumb doesn't jump");
    // Half the drawn travel scrolls half way.
    let travel = track[3] - thumb[3];
    scene.text_mouse_drag(x, thumb[1] + 5.0 + travel / 2.0);
    let (_, bar) = scene.notes_bar(drawn_glass).unwrap();
    assert!((scene.notes_scroll - bar.max_scroll / 2.0).abs() < 2.0, "half way: {} of {}", scene.notes_scroll, bar.max_scroll);
    scene.text_mouse_up();
}

#[test]
fn a_page_that_fits_has_no_bar_to_grab() {
    let (mut scene, _dir) = long_page("fits");
    scene.notes.as_mut().unwrap().height = 100.0;
    assert!(scene.notes_bar(scene.notes_glass_below_props()).is_none());
    let area = scene.text_area();
    assert!(!scene.bar_mouse_down(area.right() - 6.0, area.y + area.h / 2.0));
}

fn blend(fg: Rgb, bg: Rgb, alpha: f32) -> Rgb {
    [0, 1, 2].map(|i| (fg[i] as f32 * alpha + bg[i] as f32 * (1.0 - alpha)).round() as u8)
}

fn tint_rgb(tint: [f32; 4]) -> Rgb {
    [0, 1, 2].map(|i| (tint[i] * 255.0).round() as u8)
}

#[test]
fn scrollbar_quads_empty_when_note_fits_or_pane_too_short() {
    let theme = themes::built_in_obsidian(Palette::Dark);
    let glass = Rect::new(1000.0, 60.0, 400.0, 500.0);
    assert!(scrollbar_quads(glass, 400.0, 0.0, 1.0, &theme, false).is_empty(), "short note draws no scrollbar");
    assert!(scrollbar_quads(glass, 500.5, 0.0, 1.0, &theme, false).is_empty(), "content <= glass.h + 0.5 draws none");

    let tiny = Rect::new(1000.0, 60.0, 400.0, 24.0);
    assert!(scrollbar_quads(tiny, 600.0, 0.0, 1.0, &theme, false).is_empty(), "glass.h <= 24 draws none");

    // Edge case: 24 < glass.h < 36 must not panic even though track_h < MIN_THUMB.
    let narrow_h = Rect::new(1000.0, 60.0, 400.0, 30.0);
    assert_eq!(scrollbar_quads(narrow_h, 600.0, 0.0, 1.0, &theme, false).len(), 2);
}

#[test]
fn scrollbar_geometry_stays_inside_glass_right_of_body_and_tracks_scroll() {
    let theme = themes::built_in_obsidian(Palette::Dark);
    let glass = Rect::new(1040.0, 80.0, 400.0, 500.0);
    // `body_column` uses 20 px right padding for width < 700.
    let body_right = glass.right() - 20.0;
    let content_h = 2000.0;
    let max_scroll = content_h - glass.h;

    let at_top = scrollbar_quads(glass, content_h, 0.0, 1.0, &theme, false);
    assert_eq!(at_top.len(), 2);
    let track = at_top[0].rect;
    let thumb_top = at_top[1].rect;

    // Strictly inside glass and right of body_column.
    assert!(track[0] >= body_right, "track left {} >= body_right {body_right}", track[0]);
    assert!(track[0] + track[2] <= glass.right(), "track right inside glass");
    assert!(track[1] >= glass.y && track[1] + track[3] <= glass.bottom(), "track vertically inside glass");
    assert_eq!(track[2], WIDTH);
    assert_eq!(thumb_top[0], track[0]);
    assert_eq!(thumb_top[2], WIDTH);
    assert!(thumb_top[3] >= MIN_THUMB, "thumb height {} >= {MIN_THUMB}", thumb_top[3]);
    assert!((thumb_top[1] - track[1]).abs() <= 1.0, "scroll=0 puts thumb at track top");

    // Extreme overflow still enforces >= 24 px minimum thumb height.
    let huge = scrollbar_quads(glass, 50_000.0, 0.0, 1.0, &theme, false);
    assert!(huge[1].rect[3] >= MIN_THUMB, "extreme overflow thumb height {} >= {MIN_THUMB}", huge[1].rect[3]);

    // Mid-scroll puts thumb halfway along track travel.
    let at_mid = scrollbar_quads(glass, content_h, max_scroll * 0.5, 1.0, &theme, false);
    let expected_mid = track[1] + (track[3] - at_mid[1].rect[3]) * 0.5;
    assert!((at_mid[1].rect[1] - expected_mid).abs() <= 1.0, "mid-scroll thumb position");

    // Max scroll aligns thumb bottom with track bottom.
    let at_bot = scrollbar_quads(glass, content_h, max_scroll, 1.0, &theme, true);
    let thumb_bot = at_bot[1].rect;
    assert!(
        ((thumb_bot[1] + thumb_bot[3]) - (track[1] + track[3])).abs() <= 1.0,
        "max scroll puts thumb bottom at track bottom: thumb={thumb_bot:?} track={track:?}"
    );
}

#[test]
fn scrollbar_thumb_meets_mark_contrast_in_dark_and_light_for_default_and_silicon_rig() {
    let reg = themes::Registry::built_in();
    let cases = [
        ("obsidian-dark", themes::built_in_obsidian(Palette::Dark), Style::Default, 0usize),
        ("obsidian-light", themes::built_in_obsidian(Palette::Light), Style::Default, 0usize),
        ("silicon-rig-dark", reg.get("silicon-rig-dark").unwrap().theme.clone().unwrap(), Style::SiliconRig, 1usize),
        ("silicon-rig-light", reg.get("silicon-rig-light").unwrap().theme.clone().unwrap(), Style::SiliconRig, 1usize),
    ];
    let glass = Rect::new(0.0, 0.0, 400.0, 500.0);
    for (name, theme, style, bg_idx) in cases {
        let notes_bg = shown(style).notes(&Ctx::new(theme.clone(), 1.0), glass);
        let ground = tint_rgb(notes_bg[bg_idx].tint);
        let track_over_bg = blend(theme.rule, ground, TRACK_ALPHA);
        for (state, focused, fg) in [("unfocused", false, theme.ink2), ("focused", true, theme.focus)] {
            let quads = scrollbar_quads(glass, 1600.0, 200.0, 1.0, &theme, focused);
            assert_eq!(quads.len(), 2, "{name} {state}");
            let thumb_alpha = quads[1].tint[3];
            let over_ground = blend(fg, ground, thumb_alpha);
            let over_track = blend(fg, track_over_bg, thumb_alpha);
            let cr_ground = contrast(over_ground, ground);
            let cr_track = contrast(over_track, ground);
            assert!(cr_ground >= 3.0, "{name} {state}: thumb vs ground contrast {cr_ground:.2} < 3.0");
            assert!(cr_track >= 3.0, "{name} {state}: thumb-over-track vs ground contrast {cr_track:.2} < 3.0");
        }
    }
}
