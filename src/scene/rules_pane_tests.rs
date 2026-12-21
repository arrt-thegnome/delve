//! Step 10.8b-2: `SidePane::Rules` (Truth rules / `README.md`), quiet Home
//! utility strip, `CoreAction::TruthRules`, contrast checks, and compact
//! hover ink cleanup.

use std::fs;
use std::time::Instant;

use delve::actions::CoreAction;
use delve::testdir::TestDir;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::home_strip::HomeUtil;
use super::side_pane::{PaneShows, SidePane};
use super::tests::gpu;
use super::{Button, Group, Scene, Selection};
use crate::app::App;
use crate::looks::Style;
use crate::theme::Palette;

fn make_library(name: &str, readme: Option<&str>, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    if let Some(body) = readme {
        fs::write(dir.join("README.md"), body).unwrap();
    }
    for (id, body) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), body).unwrap();
    }
    dir
}

fn scene_sized(dir: &TestDir, w: f32, h: f32) -> Scene {
    let mut scene = Scene::new(dir.to_path_buf());
    scene.motion = false;
    scene.resize(w, h, 1.0);
    scene
}

fn long_readme() -> String {
    let mut s = String::from("# Truth rules\n\n- **DOCUMENTED:** primary record.\n- **DISPUTED:** sources disagree.\n- See [[other]] for context.\n\n");
    for i in 1..=40 {
        s.push_str(&format!("Paragraph {i}: every claim in this library rests on primary records and careful cross-checking.\n\n"));
    }
    s
}

/// Case 1: Truth rules pane renders `README.md`, banner, and action buttons in
/// wide (2560x1400, 1440x900) & narrow (560x480 floating box) windows, and
/// `core.truth_rules` is registered palette-only.
#[test]
fn rules_pane_renders_in_wide_and_narrow_windows() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-render",
        Some(&long_readme()),
        &[
            ("home", "---\ntitle: My Research Library\nhome: true\n---\nWelcome.\n"),
            ("other", "---\ntitle: Other page\nparents:\n  - home\n---\nOther.\n"),
        ],
    );
    let now = Instant::now();

    let action = CoreAction::from_id("core.truth_rules").expect("core.truth_rules must be registered");
    assert_eq!(action.default_key(), None);
    assert_eq!(action.default_bank(), None);

    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let mut scene = scene_sized(&dir, w, h);
        let rows = scene.command_rows("truth rules");
        assert!(rows.iter().any(|r| r.id == "core.truth_rules" && !r.dimmed));
        assert!(scene.open_rules());
        assert_eq!(scene.pane_shows(), PaneShows::Rules);
        scene.frame(&gpu, now);
        assert!(scene.drew("LIBRARY RULES · README.md"), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.drew("Truth rules"), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.drew_where(|s| s.contains("Back to Home note")), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.drew_where(|s| s.contains("Open in editor")), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.drew_where(|s| s.contains("Detached from the map")), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.drew_where(|s| s.contains("Esc back")), "{w}x{h}: {}", scene.drawn_text());
        assert!(scene.docs.rules.as_ref().unwrap().scroll_max > 0.0, "{w}x{h}: long README must overflow");
    }

    // Narrow 560x480: floating box over the map; clicking inside does not click map behind it.
    let mut scene = scene_sized(&dir, 560.0, 480.0);
    assert!(scene.layout.side.is_none());
    assert!(scene.open_rules());
    scene.frame(&gpu, now);
    assert!(scene.drew("Truth rules"), "narrow floating box must draw Truth rules");
    let box_rect = scene.rules_rect().expect("narrow rules_rect");
    let mid = box_rect.mid();
    let before_focus = scene.focus.clone();
    scene.click(mid.0 * scene.scale, mid.1 * scene.scale, now);
    assert_eq!(scene.focus, before_focus, "clicking inside narrow Rules box must not click map behind it");
    assert!(scene.rules_open(), "clicking inside narrow Rules box keeps it open");

    // Clicking Back button inside narrow box closes Rules.
    let back = scene.docs.rules.as_ref().unwrap().back_rect.expect("back_rect");
    scene.click(back.mid().0 * scene.scale, back.mid().1 * scene.scale, now);
    assert!(!scene.rules_open(), "clicking Back button must close Rules");
}

/// Case 2: Truth rules keys via `app.key_in`, open-in-editor (`O` / `Ctrl+Alt+O`),
/// map-hotkey suppression (`'l'`), `Esc`, and missing-README handling.
#[test]
fn rules_pane_keys_via_app_key_in_and_missing_readme() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-keys",
        Some(&long_readme()),
        &[
            ("home", "---\ntitle: My Research Library\nhome: true\n---\nWelcome.\n"),
            ("other", "---\ntitle: Other page\nparents:\n  - home\n---\nOther.\n"),
        ],
    );
    let now = Instant::now();
    let mut scene = scene_sized(&dir, 1440.0, 900.0);
    scene.dry = Some(Default::default());
    let mut app = App::new(scene, crate::sync::Sync::off(now), None);

    assert!(app.scene.open_rules());
    app.scene.frame(&gpu, now);
    assert!(app.scene.docs.rules.as_ref().unwrap().scroll_max > 0.0);

    // ArrowDown and PageDown scroll.
    app.key_in(&Key::Named(NamedKey::ArrowDown), None);
    let after_down = app.scene.docs.rules.as_ref().unwrap().scroll;
    assert!(after_down > 0.0, "ArrowDown must scroll Rules");
    app.key_in(&Key::Named(NamedKey::PageDown), None);
    let after_pgdn = app.scene.docs.rules.as_ref().unwrap().scroll;
    assert!(after_pgdn > after_down, "PageDown must scroll further");

    // Map hotkey letter 'l' must not open Lineage or flash an error in said_text().
    let said_before = app.scene.said_text().map(str::to_string);
    app.key_in(&Key::Character("l".into()), Some("l"));
    assert!(!app.scene.cover_open(), "'l' while Rules is open must not open Lineage");
    assert_eq!(app.scene.said_text().map(str::to_string), said_before, "'l' must not flash a refusal");

    // 'O' queues <dir>/README.md for the external editor.
    app.key_in(&Key::Character("o".into()), Some("o"));
    assert_eq!(app.opened_urls.last().map(String::as_str), Some(dir.join("README.md").to_string_lossy().as_ref()));

    // Ctrl+Alt+O also queues <dir>/README.md.
    let before_count = app.opened_urls.len();
    app.modifiers = ModifiersState::CONTROL | ModifiersState::ALT;
    app.key_in(&Key::Character("o".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.opened_urls.len(), before_count + 1);
    assert_eq!(app.opened_urls.last().map(String::as_str), Some(dir.join("README.md").to_string_lossy().as_ref()));

    // Esc closes Truth rules cleanly.
    app.key_in(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.rules_open(), "Esc must close Rules");

    // Missing README.md renders empty message and 'O' refuses cleanly without queueing open_file.
    let empty_dir = make_library(
        "rp-missing",
        None,
        &[("home", "---\ntitle: Home\nhome: true\n---\nWelcome.\n")],
    );
    let mut empty_scene = scene_sized(&empty_dir, 1440.0, 900.0);
    empty_scene.dry = Some(Default::default());
    let mut empty_app = App::new(empty_scene, crate::sync::Sync::off(now), None);
    assert!(empty_app.scene.open_rules());
    empty_app.scene.frame(&gpu, now);
    assert!(empty_app.scene.drew_where(|s| s.contains("No README.md in this library yet")), "missing README message");
    empty_app.key_in(&Key::Character("o".into()), Some("o"));
    assert!(empty_app.opened_urls.is_empty(), "missing README must not open any file");
    assert!(empty_app.scene.said_text().is_some_and(|s| s.contains("No README.md")));
}

/// Case 3: Mutual exclusion, `Ctrl+E` yield, on-disk `README.md` reload, and
/// `apply_deep_link` closing Truth rules.
#[test]
fn rules_pane_mutual_exclusion_ctrl_e_reload_and_deeplink() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-mutex",
        Some("# Rules v1\n\nOriginal truth rules text.\n"),
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\nWelcome.\n"),
            ("other", "---\ntitle: Other\nparents:\n  - home\n---\nOther.\n"),
        ],
    );
    let now = Instant::now();
    let mut scene = scene_sized(&dir, 1440.0, 900.0);

    // Opening Rules closes sibling panes (Settings, Health, Files).
    assert!(scene.toggle_settings());
    assert!(scene.open_rules());
    assert!(!scene.side_pane_is_open(SidePane::Settings) && scene.rules_open());

    // Opening Settings / Health / Files / Chat closes Rules.
    assert!(scene.toggle_settings());
    assert!(!scene.rules_open());
    assert!(scene.open_rules());
    assert!(scene.toggle_health(now));
    assert!(!scene.rules_open());
    assert!(scene.open_rules());
    assert!(scene.toggle_files(now));
    assert!(!scene.rules_open());
    assert!(scene.open_rules());
    scene.toggle_chat();
    assert!(!scene.rules_open());
    scene.toggle_chat();

    // Ctrl+E yields Rules and enters writing on a thought page.
    assert!(scene.open_rules());
    let mut app = App::new(scene, crate::sync::Sync::off(now), None);
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("e".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(!app.scene.rules_open(), "Ctrl+E must close Rules");
    assert!(app.scene.edit.is_some(), "Ctrl+E must enter writing");
    app.scene.end_edit();

    // Modifying README.md on disk and calling reload() updates rendered body.
    assert!(app.scene.open_rules());
    app.scene.frame(&gpu, now);
    let body_text = |s: &Scene| -> String {
        s.docs.rules
            .as_ref()
            .and_then(|p| p.cache.as_ref())
            .map(|c| {
                c.pieces
                    .iter()
                    .flat_map(|p| p.lines.iter().map(|l| l.text.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    };
    assert!(body_text(&app.scene).contains("Original truth rules text"), "body: {}", body_text(&app.scene));
    fs::write(dir.join("README.md"), "# Rules v2\n\nUpdated truth rules body.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now);
    assert!(body_text(&app.scene).contains("Updated truth rules body"), "reloaded body: {}", body_text(&app.scene));

    // apply_deep_link closes Rules.
    let link = delve::deeplink::DeepLink::parse_url("delve://page/other").unwrap();
    app.scene.apply_deep_link(&link, now);
    assert!(!app.scene.rules_open(), "apply_deep_link must close Rules");
    assert_eq!(app.scene.focus, "other");
}

/// Case 4: Quiet Home utility strip shows only on Home, shifts notes cleanly,
/// and executes every pill (`Edit note`, `Truth rules`, `Open file`).
#[test]
fn home_utility_strip_draws_shifts_and_executes_every_pill() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-strip-home",
        Some("# Truth rules\n\nFollow the sources.\n"),
        &[
            ("home", "---\ntitle: My Research Library\nhome: true\n---\nFirst line of home notes.\n"),
            ("other", "---\ntitle: Other page\nparents:\n  - home\n---\nFirst line of other notes.\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 1440.0, 900.0);
    let now = Instant::now();
    scene.frame(&gpu, now);

    assert!(scene.drew_where(|w| w.contains("Edit note")), "Home strip must draw Edit note: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("Truth rules")), "Home strip must draw Truth rules: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("Open file")), "Home strip must draw Open file: {}", scene.drawn_text());
    let strip_h = scene.home_strip_offset();
    assert!(strip_h >= 30.0);
    let home_text_top = scene.text_top();
    let glass_top = scene.notes_glass_below_props().y;
    assert!(home_text_top >= glass_top, "line 1 ({home_text_top}) must sit at or below shifted glass ({glass_top})");

    // Clicking Edit note starts Ctrl+E and hides strip while writing; Esc restores it.
    let edit_r = scene.buttons.iter().find(|(_, b)| *b == Button::HomeUtil(HomeUtil::EditNote)).map(|(r, _)| *r).expect("EditNote button");
    scene.click(edit_r.mid().0 * scene.scale, edit_r.mid().1 * scene.scale, now);
    assert!(scene.edit.is_some(), "clicking Edit note must start writing");
    assert_eq!(scene.home_strip_offset(), 0.0, "strip hides while writing");
    scene.end_edit();
    assert!(scene.home_strip_offset() > 0.0, "strip restores when editing ends");

    // Clicking Truth rules opens SidePane::Rules.
    scene.frame(&gpu, now);
    let rules_r = scene.buttons.iter().find(|(_, b)| *b == Button::HomeUtil(HomeUtil::TruthRules)).map(|(r, _)| *r).expect("TruthRules button");
    scene.click(rules_r.mid().0 * scene.scale, rules_r.mid().1 * scene.scale, now);
    assert!(scene.rules_open(), "clicking Truth rules pill must open SidePane::Rules");
    scene.close_rules();

    // Clicking Open file queues pages/home.md.
    scene.frame(&gpu, now);
    let open_r = scene.buttons.iter().find(|(_, b)| *b == Button::HomeUtil(HomeUtil::OpenFile)).map(|(r, _)| *r).expect("OpenFile button");
    scene.click(open_r.mid().0 * scene.scale, open_r.mid().1 * scene.scale, now);
    assert_eq!(scene.take_open_file(), Some(dir.join("pages/home.md")));

    // Non-Home page hides strip completely (0 offset).
    scene.go("other", now, false);
    scene.frame(&gpu, now);
    assert_eq!(scene.home_strip_offset(), 0.0);
    assert!(!scene.drew_where(|w| w.contains("Truth rules")));
    assert!(home_text_top > scene.text_top() + 20.0);
}

/// Case 5: Nested Home offers `Reset Home to top` (undoable via `Ctrl+Z`),
/// hides under Properties / Page Mode / short notes (< 84 px), and works in the
/// detached Page Window (`Ctrl+Shift+P`).
#[test]
fn nested_home_strip_resets_undoes_hides_when_constrained_and_works_in_page_window() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-strip-nested",
        Some("# Truth rules\n\nFollow the sources.\n"),
        &[
            ("home", "---\ntitle: Top Home\nhome: true\n---\nTop.\n"),
            ("topic", "---\ntitle: Power and institutions\nparents:\n  - home\n---\nTopic body.\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 1440.0, 900.0);
    let now = Instant::now();
    scene.go("topic", now, false);
    scene.set_home("topic", now);
    scene.frame(&gpu, now);

    assert!(scene.drew_where(|w| w.contains("Reset Home to top")));
    assert!(scene.drew_where(|w| w.contains("Truth rules")));
    assert!(scene.drew_where(|w| w.contains("Open file")));

    // Clicking Reset Home to top restores home: true to `home`, and Ctrl+Z undoes it.
    let reset_r = scene.buttons.iter().find(|(_, b)| *b == Button::HomeUtil(HomeUtil::ResetHome)).map(|(r, _)| *r).expect("ResetHome button");
    scene.click(reset_r.mid().0 * scene.scale, reset_r.mid().1 * scene.scale, now);
    assert_eq!(scene.graph.home_id(), "home");
    scene.undo();
    assert_eq!(scene.graph.home_id(), "topic", "Ctrl+Z must undo Reset Home to top");

    // Properties (Ctrl+I) hides the strip.
    assert!(scene.open_properties());
    assert_eq!(scene.home_strip_offset(), 0.0);
    scene.close_properties();

    // Page Mode hides the strip.
    scene.open_page_mode();
    assert_eq!(scene.home_strip_offset(), 0.0);
    scene.close_page_mode();

    // Shrinking layout.notes.h < 84.0 hides the strip.
    scene.layout.notes.h = 80.0;
    assert_eq!(scene.home_strip_offset(), 0.0);
    scene.relayout();

    // Detached Page Window (Ctrl+Shift+P): strip draws and clicks in the page window.
    scene.open_page_window(720.0, 900.0, 1.0);
    scene.page_frame(&gpu, now);
    assert!(scene.drew_where(|w| w.contains("Truth rules")), "Page Window must draw Home strip");
    let pw_rules = scene.buttons.iter().find(|(_, b)| *b == Button::HomeUtil(HomeUtil::TruthRules)).map(|(r, _)| *r).expect("TruthRules in page window");
    scene.click(pw_rules.mid().0 * scene.scale, pw_rules.mid().1 * scene.scale, now);
    assert!(scene.rules_open(), "clicking Home strip in Page Window must open Truth rules");
    scene.close_page_window();
}

/// Case 6: Button & chip linear-light contrast >= 4.5:1 across all 4 built-in themes.
#[test]
fn rules_and_home_strip_pills_linear_contrast_passes_all_four_themes() {
    let srgb_to_lin = |u: u8| -> f32 {
        let c = u as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let lin_lum = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let ratio = |fg: [u8; 3], bg_lin: [f32; 3]| -> f32 {
        let fg_lin = [srgb_to_lin(fg[0]), srgb_to_lin(fg[1]), srgb_to_lin(fg[2])];
        let (l1, l2) = (lin_lum(fg_lin), lin_lum(bg_lin));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    };

    let tmp = make_library("rp-contrast", Some("# Truth rules\n"), &[("home", "---\ntitle: Home\nhome: true\n---\n")]);
    for (style, palette, label) in [
        (Style::Default, Palette::Dark, "obsidian-dark"),
        (Style::Default, Palette::Light, "obsidian-light"),
        (Style::SiliconRig, Palette::Dark, "silicon-rig-dark"),
        (Style::SiliconRig, Palette::Light, "silicon-rig-light"),
    ] {
        let mut scene = scene_sized(&tmp, 1440.0, 900.0);
        scene.set_style(style);
        scene.set_palette(palette);
        let t = &scene.theme;

        // Quiet Home strip / Open-in-editor pill: t.ink2 (and hover t.ink_bright) on opaque t.kbd.
        let kbd_lin = [srgb_to_lin(t.kbd[0]), srgb_to_lin(t.kbd[1]), srgb_to_lin(t.kbd[2])];
        let r_kbd = ratio(t.ink2, kbd_lin);
        assert!(r_kbd >= 4.5, "{label}: pill t.ink2 on t.kbd contrast {r_kbd:.2}:1 < 4.5:1");
        let r_hov = ratio(t.ink_bright, kbd_lin);
        assert!(r_hov >= 4.5, "{label}: pill hover t.ink_bright on t.kbd contrast {r_hov:.2}:1 < 4.5:1");

        // Active Back pill in Truth rules: chosen ink on linear-blended t.bus_parents over t.kbd.
        let (a, back_ink) = super::rules_pane::active_back_ink(t);
        let r_active = super::rules_pane::blended_contrast(back_ink, t.bus_parents, a, t.kbd);
        assert!(r_active >= 4.5, "{label}: active Back pill contrast {r_active:.2}:1 < 4.5:1");
    }
}

/// Case 7: Compact hover ink cleanup (`stations.rs:230`) preserves label colour
/// on a hovered labelled non-home compact card while softening a hovered compact
/// Home card's neutral tag to `ink2`.
#[test]
fn compact_hover_ink_preserves_label_colour_on_non_home_card() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-compact-hover",
        Some("# Truth rules\n"),
        &[
            ("home", "---\ntitle: My Home\nhome: true\n---\n"),
            ("mid", "---\ntitle: Middle\nparents:\n  - home\n---\n"),
            ("c1", "---\ntitle: Claim One\nkind: claim\nparents:\n  - mid | DOCUMENTED\n---\n"),
            ("c2", "---\ntitle: Claim Two\nparents:\n  - mid\n---\n"),
            ("c3", "---\ntitle: Claim Three\nparents:\n  - mid\n---\n"),
            ("c4", "---\ntitle: Claim Four\nparents:\n  - mid\n---\n"),
            ("c5", "---\ntitle: Claim Five\nparents:\n  - mid\n---\n"),
            ("c6", "---\ntitle: Claim Six\nparents:\n  - mid\n---\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 560.0, 480.0);
    scene.layout_cfg.card_density = delve::layout::CardDensity::Compact;
    let now = Instant::now();
    scene.go("mid", now, false);
    scene.relayout();
    let c1_idx = scene.list(Group::Children).iter().position(|n| n.id == "c1").expect("c1 child");
    scene.hover = Some(Selection::Cell(Group::Children, c1_idx));
    let quads = scene.frame(&gpu, now);
    let plate = scene.cell_of("c1").expect("c1 plate");
    assert!(plate.h < 60.0, "expected compact plate height < 60, got {}", plate.h);

    let doc_rgb = scene.theme.documented;
    let close = |a: f32, b: u8| (a * 255.0 - b as f32).abs() <= 2.0;
    let s = scene.scale;
    let has_doc_tag = quads.iter().any(|q| {
        q.rect[0] >= plate.x * s - 1.0
            && q.rect[0] + q.rect[2] <= plate.right() * s + 1.0
            && q.rect[1] >= (plate.y + plate.h * 0.4) * s
            && q.rect[1] + q.rect[3] <= plate.bottom() * s + 1.0
            && close(q.tint[0], doc_rgb[0])
            && close(q.tint[1], doc_rgb[1])
            && close(q.tint[2], doc_rgb[2])
    });
    assert!(has_doc_tag, "hovered labelled non-home compact card must preserve documented label ink inside {plate:?}");

    // Hovering a compact Home card softens its neutral tag to ink2 (not bus_parents).
    let home_idx = scene.list(Group::Parents).iter().position(|n| n.id == "home").expect("home parent");
    scene.hover = Some(Selection::Cell(Group::Parents, home_idx));
    let quads = scene.frame(&gpu, now);
    let home_plate = scene.cell_of("home").expect("home plate");
    assert!(home_plate.h < 60.0, "expected compact home plate height < 60, got {}", home_plate.h);
    let bp = scene.theme.bus_parents;
    let has_gold_tag = quads.iter().any(|q| {
        q.picture.is_some()
            && q.rect[0] >= (home_plate.x + 6.0) * s
            && q.rect[0] + q.rect[2] <= (home_plate.right() - 6.0) * s
            && q.rect[1] >= (home_plate.y + home_plate.h * 0.45) * s
            && q.rect[1] + q.rect[3] <= (home_plate.bottom() - 2.0) * s
            && close(q.tint[0], bp[0])
            && close(q.tint[1], bp[1])
            && close(q.tint[2], bp[2])
    });
    assert!(!has_gold_tag, "hovered compact Home card must soften its neutral tag to ink2");
}

/// Review r1 fix 1: a user-bound global chord for `core.truth_rules` toggles
/// Truth rules via `App::key_in` -> `route_key`.
#[test]
fn r1_rebound_truth_rules_global_hotkey_toggles_pane() {
    let dir = make_library(
        "rp-rebound-key",
        Some("# Truth rules\n\nRule 1.\n"),
        &[("home", "---\ntitle: My Home\nhome: true\n---\nBody.\n")],
    );
    let scene = scene_sized(&dir, 1440.0, 900.0);
    let mut app = App::new(scene, crate::sync::Sync::off(Instant::now()), None);
    app.scene.actions = delve::actions::ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.truth_rules\" = \"Ctrl+Shift+R\"\n",
        &delve::DiscoveryReport::default(),
    )
    .expect("valid keymap");

    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    let key = Key::Character("R".into());
    app.key_in(&key, Some("R"));
    assert!(app.scene.side_pane_is_open(SidePane::Rules), "rebound Ctrl+Shift+R must open Truth rules");

    app.key_in(&key, Some("R"));
    assert!(!app.scene.side_pane_is_open(SidePane::Rules), "pressing rebound Ctrl+Shift+R again must close Truth rules");
}

/// Review r1 fix 2: narrow floating `SidePane::Rules` (`560x480`) routes through
/// `scrim_covers`, blocking right-click menus, hidden map hover/cursor, and file
/// drops while keeping bottom-bar caps below `panel.y` live.
#[test]
fn r1_narrow_floating_rules_scrim_blocks_right_click_hover_and_file_drop() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-narrow-scrim",
        Some(&long_readme()),
        &[
            ("home", "---\ntitle: My Home\nhome: true\n---\nBody.\n"),
            ("child", "---\ntitle: Child Page\nparents:\n  - home\n---\nChild.\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 560.0, 480.0);
    let now = Instant::now();
    scene.frame(&gpu, now);
    let child_plate = scene.cell_of("child").expect("child card visible before Rules opens");
    assert!(scene.open_rules());
    scene.frame(&gpu, now);
    assert!(scene.layout.side.is_none(), "560x480 must use narrow floating Rules box");
    let box_r = scene.rules_rect().expect("rules rect");
    let veil_pt = (6.0f32, (scene.layout.top.bottom() + 4.0).min(scene.layout.panel.y - 4.0));
    let below_panel = (100.0f32, scene.layout.panel.y + 10.0);

    // 1. scrim_covers true over box & dimmed veil above panel.y, false below panel.y.
    assert!(scene.scrim_covers(box_r.mid().0, box_r.mid().1), "floating Rules box must activate scrim_covers");
    assert!(scene.scrim_covers(veil_pt.0, veil_pt.1), "floating Rules veil must activate scrim_covers");
    assert!(!scene.scrim_covers(below_panel.0, below_panel.1), "scrim_covers must stay false below panel.y");

    // 2. Right-clicking over the hidden card / box or veil must never open a map context menu.
    let s = scene.scale;
    scene.right_click(child_plate.mid().0 * s, child_plate.mid().1 * s, now);
    assert!(!scene.menu_open(), "right-click over floating Rules box must not open map context menu");
    scene.right_click(veil_pt.0 * s, veil_pt.1 * s, now);
    assert!(!scene.menu_open(), "right-click over floating Rules veil must not open map context menu");

    // 3. Moving pointer over hidden card / veil must not hover hidden map cards or show hand over veil.
    scene.point_at(child_plate.mid().0 * s, child_plate.mid().1 * s);
    assert!(scene.hover.is_none(), "hovering over floating Rules must not hover hidden map card");
    scene.point_at(veil_pt.0 * s, veil_pt.1 * s);
    assert!(!scene.pointing(veil_pt.0 * s, veil_pt.1 * s), "pointer over dimmed veil must not show hand cursor");

    // 4. Dragging a file over the floating Rules box must not target the hidden map card.
    scene.drag_hover_at(child_plate.mid().0 * s, child_plate.mid().1 * s);
    assert!(scene.drag_target().is_none(), "file drop over floating Rules box must not fall through to map card");
}

/// Review r1 fix 3: hovering Truth rules Back / Open pills triggers `point_at`
/// redraws on enter/leave in both wide (`1440x900`) and narrow (`560x480`) windows.
#[test]
fn r1_rules_pill_hover_transitions_trigger_point_at_redraw() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-pill-hover",
        Some("# Truth rules\n\nRule 1.\n"),
        &[("home", "---\ntitle: My Home\nhome: true\n---\nBody.\n")],
    );
    let now = Instant::now();
    for (w, h, label) in [(1440.0, 900.0, "wide"), (560.0, 480.0, "narrow")] {
        let mut scene = scene_sized(&dir, w, h);
        assert!(scene.open_rules());
        scene.frame(&gpu, now);
        let back = scene.docs.rules.as_ref().and_then(|p| p.back_rect).expect("back rect");
        let open = scene.docs.rules.as_ref().and_then(|p| p.open_rect).expect("open rect");
        let s = scene.scale;
        let neutral = (back.x, back.bottom() + 28.0);
        scene.point_at(neutral.0 * s, neutral.1 * s);

        assert!(scene.point_at(back.mid().0 * s, back.mid().1 * s), "{label}: entering Back pill must return true from point_at");
        assert!(!scene.point_at((back.mid().0 + 1.0) * s, back.mid().1 * s), "{label}: staying on Back pill must not keep redrawing");
        assert!(scene.point_at(open.mid().0 * s, open.mid().1 * s), "{label}: moving from Back to Open pill must return true");
        assert!(scene.point_at(neutral.0 * s, neutral.1 * s), "{label}: leaving Open pill must return true");
        assert!(!scene.point_at((neutral.0 + 1.0) * s, neutral.1 * s), "{label}: staying off pills must return false");
    }
}

/// Review r1 fix 4: Reading selection, double-click-to-edit, and keyboard link
/// stepping clip against `notes_glass_below_props()` so scrolled-away text behind
/// the Home utility strip can neither be selected/edited nor outlined over the strip.
#[test]
fn r1_reading_selection_double_click_and_link_stepping_respect_home_strip_clip() {
    let Some(gpu) = gpu() else { return };
    let mut body = String::from("---\ntitle: My Home\nhome: true\n---\nFirst line mentions [[child]] right at the top.\n\n");
    for i in 1..=35 {
        body.push_str(&format!("Paragraph {i} with plenty of prose so the Home note overflows and scrolls.\n\n"));
    }
    let dir = make_library(
        "rp-strip-clip",
        Some("# Truth rules\n"),
        &[
            ("home", &body),
            ("child", "---\ntitle: Child\nparents:\n  - home\n---\nChild.\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 1440.0, 900.0);
    let now = Instant::now();
    scene.frame(&gpu, now);
    let strip_h = scene.home_strip_offset();
    assert!(strip_h > 20.0, "Home strip must be visible");
    let raw_glass = scene.look().notes_glass(scene.text_area());
    let below_glass = scene.notes_glass_below_props();
    assert!((below_glass.y - (raw_glass.y + strip_h)).abs() < 1.0);

    // Scroll down so line 1 (containing `[[child]]`) sits behind the Home utility strip.
    scene.scroll_notes(strip_h + 6.0);
    scene.frame(&gpu, now);

    // 1. Clicking / double-clicking in the blank space of the strip beside the pills
    //    must not select scrolled-away text or open Ctrl+E.
    let strip_blank_x = raw_glass.right() - 12.0;
    let strip_blank_y = raw_glass.y + strip_h * 0.5;
    let s = scene.scale;
    assert!(!scene.text_mouse_down(strip_blank_x * s, strip_blank_y * s, now), "click inside Home strip must not select hidden text");
    assert!(!scene.text_mouse_down(strip_blank_x * s, strip_blank_y * s, now + std::time::Duration::from_millis(120)), "double-click inside Home strip must not select or open edit");
    assert!(scene.edit.is_none(), "double-click inside Home strip must not open Ctrl+E");

    // 2. Keyboard link stepping must not pick or outline the link hidden behind the strip.
    assert!(scene.keys_to_notes());
    let stepped = scene.notes_step(true);
    if stepped {
        let t = scene.notes_target().expect("stepped target");
        let b = t.bounds();
        let shown_y = scene.text_top() + b.y;
        assert!(shown_y >= below_glass.y - 1.0, "stepped target y={shown_y} must stay below Home strip y={}", below_glass.y);
    }
    let quads = scene.frame(&gpu, now);
    let focus = scene.theme.focus;
    let close = |a: f32, b: u8| (a * 255.0 - b as f32).abs() <= 2.0;
    let outline_over_strip = quads.iter().any(|q| {
        q.picture.is_none()
            && q.rect[0] >= raw_glass.x * s + 4.0
            && q.rect[0] + q.rect[2] <= raw_glass.right() * s - 4.0
            && q.rect[1] >= raw_glass.y * s + 2.0
            && q.rect[1] + q.rect[3] <= below_glass.y * s - 2.0
            && close(q.tint[0], focus[0])
            && close(q.tint[1], focus[1])
            && close(q.tint[2], focus[2])
    });
    assert!(!outline_over_strip, "notes link outline must never draw over the Home utility strip");
}

/// Review r1 fix 5: Home utility strip height and pill layout share one real
/// measurement source — no ghost blank row gap and zero pills dropped by `break`.
#[test]
fn r1_home_strip_offset_matches_actual_measured_pills_with_zero_dropped_pills() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "rp-strip-measure",
        Some("# Truth rules\n"),
        &[
            ("home", "---\ntitle: My Home\nhome: true\n---\nFirst line of notes.\n"),
            ("nested", "---\ntitle: Nested Topic\nparents:\n  - home\n---\nNested body.\n"),
        ],
    );
    let now = Instant::now();
    for (w, h, nested, side_w, label) in [
        (1440.0, 900.0, false, None, "1440-top"),
        (1440.0, 900.0, false, Some(400), "side400-top"),
        (1440.0, 900.0, false, Some(380), "side380-top"),
        (1440.0, 900.0, false, Some(300), "side300-top"),
        (2560.0, 1400.0, false, None, "2560-top"),
        (560.0, 480.0, false, None, "560-top"),
        (1440.0, 900.0, true, Some(400), "side400-nested"),
    ] {
        let mut scene = scene_sized(&dir, w, h);
        if let Some(sw) = side_w {
            scene.layout_cfg.side_pane_width = sw;
            scene.relayout();
        }
        if nested {
            scene.set_home("nested", now);
            scene.go("nested", now, false);
        }
        scene.frame(&gpu, now);
        let expected = scene.home_strip_pills();
        let drawn: Vec<super::Rect> = scene
            .buttons
            .iter()
            .filter_map(|(r, b)| matches!(b, Button::HomeUtil(_)).then_some(*r))
            .collect();
        assert_eq!(drawn.len(), expected.len(), "{label}: every Home strip pill must draw (zero dropped)");
        let raw_glass = scene.look().notes_glass(scene.text_area());
        let max_bottom = drawn.iter().map(|r| r.bottom()).fold(raw_glass.y, f32::max);
        let actual_used = (max_bottom - raw_glass.y) + 7.0 + 1.0;
        let reserved = scene.home_strip_offset();
        assert!(
            (reserved - actual_used).abs() <= 1.5,
            "{label}: reserved strip height ({reserved:.1}) must match actual drawn pills ({actual_used:.1}) without a ghost row gap"
        );
    }
}

/// Review r2 fixes 1-3: at `560x480` with narrow floating Truth rules open,
/// hidden notes underneath (`layout.notes` > 200 px tall) cannot be selected,
/// double-clicked into `Ctrl+E`, copied with `Ctrl+C`, dragged via the hidden
/// scrollbar, or scrolled through the dimmed veil.
#[test]
fn r2_narrow_floating_rules_blocks_hidden_text_select_double_click_copy_scrollbar_and_veil_wheel() {
    let Some(gpu) = gpu() else { return };
    let mut body = String::from("---\ntitle: My Home\nhome: true\n---\nAlpha beta gamma delta epsilon zeta.\n\n");
    for i in 1..=35 {
        body.push_str(&format!("Overflow paragraph {i} ensuring the hidden notes pane has a live scrollbar and prose under the modal.\n\n"));
    }
    let dir = make_library("rp-r2-narrow", Some(&long_readme()), &[("home", &body)]);
    let mut scene = scene_sized(&dir, 560.0, 480.0);
    let now = Instant::now();
    scene.frame(&gpu, now);

    // Pre-select some prose before opening Truth rules, then confirm open_rules clears it.
    let (word_x, word_y) = scene.word_point("Alpha", 0).expect("Alpha word drawn");
    assert!(scene.text_mouse_down(word_x, word_y, now));
    assert!(scene.text_mouse_down(word_x, word_y, now + std::time::Duration::from_millis(120)));
    scene.text_mouse_up();
    // (Double-click opened edit on thought; close edit and re-select via drag so selection is active.)
    scene.end_edit();
    scene.frame(&gpu, now);
    let (wx, wy) = scene.word_point("beta", 0).expect("beta word drawn");
    assert!(scene.text_mouse_down(wx - 4.0, wy, now));
    assert!(scene.text_mouse_drag(wx + 32.0, wy));
    scene.text_mouse_up();

    // Open narrow floating Truth rules.
    assert!(scene.open_rules());
    scene.frame(&gpu, now);
    assert!(scene.layout.side.is_none());
    let s = scene.scale;

    // 1. Ctrl+C must not copy hidden notes behind floating Truth rules.
    assert!(!scene.copy_reading_selection(), "Ctrl+C must not copy hidden notes behind narrow floating Rules");

    // 2. Single-click, drag, and double-click over hidden note words behind the floating box
    //    must return false and never open Ctrl+E.
    let (hx, hy) = scene.word_point("Overflow", 0).unwrap_or((scene.layout.notes.mid().0 * s, (scene.layout.notes.y + 40.0) * s));
    assert!(!scene.text_mouse_down(hx, hy, now), "text_mouse_down behind floating Rules must return false");
    assert!(
        !scene.text_mouse_down(hx, hy, now + std::time::Duration::from_millis(120)),
        "double-click behind floating Rules must not select or open Ctrl+E"
    );
    assert!(scene.edit.is_none(), "double-click behind floating Rules must not open Ctrl+E");
    assert!(scene.side_pane_is_open(SidePane::Rules), "Truth rules must stay open");

    // 3. Clicking over the hidden notes scrollbar behind the floating box/veil must return false.
    let bar_x = (scene.layout.notes.right() - 6.0) * s;
    let bar_y = (scene.layout.notes.y + 40.0) * s;
    assert!(!scene.bar_mouse_down(bar_x, bar_y), "bar_mouse_down behind floating Rules must return false");
    assert_eq!(scene.notes_scroll, 0.0, "hidden notes scrollbar must not jump behind floating Rules");

    // 4. Wheel-scrolling over the dimmed veil outside rules_rect() must not scroll hidden notes or map.
    let veil_x = 4.0 * s;
    let veil_y = (scene.layout.notes.y + 30.0).min(scene.layout.panel.y - 10.0) * s;
    let rules_scroll_before = scene.docs.rules.as_ref().unwrap().scroll;
    scene.scroll_at(veil_x, veil_y, 3.0);
    assert_eq!(scene.notes_scroll, 0.0, "wheel over dimmed veil must not scroll hidden notes");
    assert_eq!(scene.docs.rules.as_ref().unwrap().scroll, rules_scroll_before, "wheel outside Rules box must not scroll Rules");
}
