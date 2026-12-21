use std::time::Instant;

use delve::layout::{BoardMode, CardDensity, LayoutConfig, SidePlacement};
use delve::testdir::TestDir;
use delve_render::shared_gpu::test_gpu as gpu;
use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::agents::State;
use crate::app::add_text;
use crate::looks::Connectors;
use crate::scene::caps::test_scene;
use crate::scene::debrief_pane::tests::{card, wide};
use crate::scene::side_pane::{Board, KeyAt, PanePress, PaneShows, SidePane};
use crate::scene::ImeTo;

fn no_paste() -> Option<String> {
    None
}

fn press<'a>(key: &'a Key, text: Option<&'a str>, ctrl: bool, shift: bool, alt: bool, now: Instant) -> PanePress<'a> {
    PanePress { key, text, ctrl, shift, alt, now, paste: &no_paste, add: add_text }
}

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

#[test]
fn studio_seam_room_board_hidden_placement_and_close() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-seam", 1440.0, 900.0);
    // Opening Studio closes Settings when Settings is open.
    assert!(scene.toggle_settings());
    assert!(scene.side_pane_is_open(SidePane::Settings));
    assert!(scene.toggle_studio());
    assert!(scene.side_pane_is_open(SidePane::Studio));
    assert!(!scene.side_pane_is_open(SidePane::Settings), "opening Studio closes Settings");
    assert_eq!(scene.pane_shows(), PaneShows::Studio);
    assert!(scene.side_pane_room().desk, "Studio takes This link's room");
    assert_eq!(scene.side_pane_board(), Board::Folded, "What's running folds to one line when docked");

    // Esc closes Studio cleanly.
    let esc = Key::Named(NamedKey::Escape);
    assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&esc, None, false, false, false, now)).is_some());
    assert!(!scene.side_pane_is_open(SidePane::Studio));

    // Under side_placement = Hidden, opening Studio temporarily docks on the right and closing restores Hidden.
    scene.apply_layout_cfg(LayoutConfig { side_placement: SidePlacement::Hidden, ..LayoutConfig::default() });
    assert!(scene.layout.side.is_none(), "Hidden hides the side column while Studio is closed");
    assert!(scene.toggle_studio());
    assert!(scene.layout.side.is_some(), "Studio temporarily docks when side_placement is Hidden");
    assert!(scene.toggle_studio(), "Ctrl+Shift+D closes Studio");
    assert!(!scene.side_pane_is_open(SidePane::Studio));
    assert!(scene.layout.side.is_none(), "closing Studio restores Hidden side placement");
}

#[test]
fn studio_over_debrief_intercepts_alt_r_tabs_and_toml_without_leaking_r() {
    let now = Instant::now();
    let (mut scene, _dir) = wide("studio-over-debrief");
    assert!(scene.debrief_open());
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);

    assert!(scene.toggle_studio());
    assert_eq!(scene.pane_shows(), PaneShows::Studio);
    assert!(scene.debrief_open(), "Debrief stays open underneath Studio");

    // Dirty an edit, then press Alt+R: resets Studio without leaking R to Debrief's reply/chat.
    let orig_radius = scene.theme.shape.corner_radius;
    scene.studio_apply_hit(StudioHit::CornerRadius(1));
    assert_ne!(scene.theme.shape.corner_radius, orig_radius);
    let r_key = ch("r");
    let took = scene.side_pane_key(KeyAt::OverBoxes, &press(&r_key, None, false, false, true, now));
    assert!(took.is_some(), "Studio intercepts Alt+R at KeyAt::OverBoxes");
    assert_eq!(scene.theme.shape.corner_radius, orig_radius, "Alt+R resets Studio edits");
    assert!(!scene.side_pane_is_open(SidePane::Chat), "Alt+R must NOT leak R to Debrief's chat reply");
    assert!(scene.debrief_open(), "Debrief remains intact underneath");

    // Alt+1 / Alt+2 / Alt+3 switch tabs; Alt+T toggles inline TOML peek.
    for (digit, want) in [("2", StudioTab::Layout), ("3", StudioTab::Controls), ("1", StudioTab::Theme)] {
        let k = ch(digit);
        assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&k, None, false, false, true, now)).is_some());
        assert_eq!(scene.studio.as_ref().unwrap().tab, want);
    }
    let t_key = ch("t");
    assert!(!scene.studio.as_ref().unwrap().show_toml);
    assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&t_key, None, false, false, true, now)).is_some());
    assert!(scene.studio.as_ref().unwrap().show_toml);
    assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&t_key, None, false, false, true, now)).is_some());
    assert!(!scene.studio.as_ref().unwrap().show_toml);

    // Closing Studio returns pane cleanly to Debrief.
    scene.close_studio();
    assert_eq!(scene.pane_shows(), PaneShows::Debrief);
}

#[test]
fn live_theme_edits_ime_hex_input_and_contrast_badges() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-theme-ime", 1440.0, 900.0);
    assert!(scene.toggle_studio());

    // Preset switch, connectors, connector_width, corner_radius, dot_grid update scene.theme immediately.
    scene.studio_apply_hit(StudioHit::Preset("obsidian-light".into()));
    assert_eq!(scene.theme.name, "obsidian-light");
    scene.studio_apply_hit(StudioHit::Preset("obsidian-dark".into()));
    assert_eq!(scene.theme.name, "obsidian-dark");

    scene.studio_apply_hit(StudioHit::Connectors(Connectors::Orthogonal));
    scene.studio_apply_hit(StudioHit::ConnectorWidth(1));
    scene.studio_apply_hit(StudioHit::CornerRadius(-1));
    assert!(!scene.theme.shape.dot_grid, "obsidian-dark draws no dot grid");
    scene.studio_apply_hit(StudioHit::DotGrid(true));
    assert_eq!(scene.theme.shape.connectors, Connectors::Orthogonal);
    assert!((scene.theme.shape.connector_width - 1.5).abs() < 1e-3);
    assert!((scene.theme.shape.corner_radius - 6.0).abs() < 1e-3);
    assert!(scene.theme.shape.dot_grid);
    scene.frame(&gpu, now);
    assert!(scene.drew("STUDIO"));

    // IME-safe hex input on hub_edge: Ime::Commit("#22aa88"), then Backspace + '9' + Enter.
    scene.studio_focus_colour("hub_edge");
    assert!(scene.side_pane_wants_ime(), "focused hex box requests IME");
    assert!(scene.side_pane_ime("#22aa88", ImeTo::Anywhere, add_text));
    assert_eq!(scene.theme.hub_edge, [0x22, 0xaa, 0x88]);
    assert!(scene.studio.as_ref().unwrap().hex_err.is_none());
    scene.frame(&gpu, now);
    assert!(scene.drew("#22aa88"), "rendered output shows live hex text");

    let bksp = Key::Named(NamedKey::Backspace);
    scene.studio_key(&press(&bksp, None, false, false, false, now));
    let nine = ch("9");
    scene.studio_key(&press(&nine, Some("9"), false, false, false, now));
    assert_eq!(scene.theme.hub_edge, [0x22, 0xaa, 0x89]);
    let enter = Key::Named(NamedKey::Enter);
    scene.studio_key(&press(&enter, None, false, false, false, now));
    assert!(!scene.side_pane_wants_ime(), "Enter commits and leaves hex input");

    // Invalid hex ("#zzzzzz") sets inline error without corrupting scene.theme.
    scene.studio_focus_colour("hub_edge");
    assert!(scene.side_pane_ime("#zzzzzz", ImeTo::Anywhere, add_text));
    assert_eq!(scene.theme.hub_edge, [0x22, 0xaa, 0x89], "invalid hex must not corrupt scene.theme");
    assert!(scene.studio.as_ref().unwrap().hex_err.is_some());
    scene.frame(&gpu, now);
    assert!(scene.drew("Invalid hex"), "rendered output shows inline hex error");

    // Low-contrast ink (#101320 on dark cell #101320) immediately surfaces failing contrast pairs.
    scene.studio_focus_colour("cell");
    assert!(scene.side_pane_ime("#101320", ImeTo::Anywhere, add_text));
    scene.studio_focus_colour("ink");
    assert!(scene.side_pane_ime("#101320", ImeTo::Anywhere, add_text));
    let failing = crate::themes::contrast(&scene.theme);
    assert!(!failing.is_empty(), "identical ink and cell must fail contrast");
    scene.frame(&gpu, now);
    assert!(scene.drew("CONTRAST FAILURES"), "rendered output shows contrast failure count");
    assert!(scene.drew(&failing[0][..failing[0].len().min(18)]), "rendered output shows first failing pair");
}

#[test]
fn live_layout_edits_reset_snapshot_and_atomic_save() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-layout-save", 1440.0, 900.0);
    let save_dir = TestDir::new("studio-save-out");
    let themes_dir = save_dir.join("themes");
    let layout_path = save_dir.join("layout.toml");

    let orig_theme = scene.theme.clone();
    let orig_layout = scene.layout_cfg.clone();
    let orig_ui = scene.settings.ui_size;
    let orig_read = scene.settings.reading_size;

    assert!(scene.toggle_studio());
    {
        let p = scene.studio.as_mut().unwrap();
        p.themes_dir_override = Some(themes_dir.clone());
        p.layout_file_override = Some(layout_path.clone());
    }

    // Mutate all Layout controls and verify immediate live updates.
    scene.studio_set_tab(StudioTab::Layout);
    scene.studio_apply_hit(StudioHit::SidePlacement(SidePlacement::Left));
    scene.studio_apply_hit(StudioHit::SideWidth(2)); // 400 -> 440
    scene.studio_apply_hit(StudioHit::ShowKeyBar(false));
    scene.studio_apply_hit(StudioHit::ShowTopBar(false));
    scene.studio_apply_hit(StudioHit::BoardMode(BoardMode::Hidden));
    scene.studio_apply_hit(StudioHit::CardDensity(CardDensity::Compact));
    scene.studio_apply_hit(StudioHit::BusFold(-3)); // 9 -> 6
    scene.studio_apply_hit(StudioHit::UiSize(1)); // 100 -> 110
    scene.studio_apply_hit(StudioHit::ReadingSize(2)); // 100 -> 120
    scene.studio_apply_hit(StudioHit::ReducedMotion(Some(true)));

    assert_eq!(scene.layout_cfg.side_placement, SidePlacement::Left);
    assert_eq!(scene.layout_cfg.side_pane_width, 440);
    assert!(!scene.layout_cfg.show_key_bar);
    assert!(!scene.layout_cfg.show_top_bar);
    assert_eq!(scene.layout_cfg.board_mode, BoardMode::Hidden);
    assert_eq!(scene.layout_cfg.card_density, CardDensity::Compact);
    assert_eq!(scene.layout_cfg.bus_fold_threshold, 6);
    assert_eq!(scene.settings.ui_size, 110);
    assert_eq!(scene.settings.reading_size, 120);
    assert_eq!(scene.layout_cfg.reduced_motion, Some(true));
    assert_eq!(scene.layout.side.unwrap().x, 0.0, "Left placement docks side panel at x=0");

    // Alt+R restores the exact pre-open snapshot and clears dirty state.
    let r_key = ch("r");
    scene.studio_key(&press(&r_key, None, false, false, true, now));
    assert_eq!(scene.theme, orig_theme);
    assert_eq!(scene.layout_cfg, orig_layout);
    assert_eq!(scene.settings.ui_size, orig_ui);
    assert_eq!(scene.settings.reading_size, orig_read);
    assert!(!scene.studio.as_ref().unwrap().dirty);

    // Edit both Theme & Layout; verify built-in overwrite is refused.
    scene.studio_apply_hit(StudioHit::CornerRadius(2)); // +4 px
    scene.studio_apply_hit(StudioHit::SideWidth(1)); // 420
    scene.studio.as_mut().unwrap().draft_theme.name = "obsidian-dark".into();
    assert!(scene.studio_save().is_err(), "built-in theme overwrite must be refused");
    assert!(!themes_dir.join("obsidian-dark.toml").exists());

    // Valid custom name saves atomically, reloads scene.themes, and keeps saved theme active.
    scene.studio.as_mut().unwrap().draft_theme.name = "my-desk-dark".into();
    scene.studio_save().expect("valid custom Studio save succeeds");
    assert!(themes_dir.join("my-desk-dark.toml").is_file());
    assert!(layout_path.is_file());
    assert_eq!(scene.theme.name, "my-desk-dark", "reloaded saved theme stays active");
    assert!(scene.themes.get("my-desk-dark").is_some());
    assert!(!scene.studio.as_ref().unwrap().dirty);
    let saved_layout = LayoutConfig::load_from(&layout_path).unwrap();
    assert_eq!(saved_layout.side_pane_width, 420);
    // Ensure no leftover .tmp files in themes_dir.
    let theme_files: Vec<String> = std::fs::read_dir(&themes_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(theme_files, vec!["my-desk-dark.toml".to_string()]);
}

#[test]
fn studio_scrolls_cleanly_at_560x480_and_160_pct_and_clips_inside_notes() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    for (label, w, h, ui, rd) in [
        ("560x480-100%", 560.0, 480.0, 100, 100),
        ("1440x900-160%", 1440.0, 900.0, 160, 160),
    ] {
        let (mut scene, _dir) = test_scene(&format!("studio-scroll-{label}"), w, h);
        scene.settings.ui_size = ui;
        scene.settings.reading_size = rd;
        scene.relayout();
        assert!(scene.toggle_studio());

        for (tab, last_label) in [(StudioTab::Theme, "Dot grid"), (StudioTab::Layout, "Reduced motion")] {
            scene.studio_set_tab(tab);
            let quads_top = scene.frame(&gpu, now);
            let p = scene.studio.as_ref().unwrap();
            assert!(p.scroll_max > 0.0, "{label} {tab:?}: must scroll (scroll_max={})", p.scroll_max);
            assert_no_studio_quad_escapes_notes(&scene, &quads_top, &format!("{label} {tab:?} top"));

            // Wheel / PageDown / Down arrow scrolls all the way to the last row.
            let pgdn = Key::Named(NamedKey::PageDown);
            let down = Key::Named(NamedKey::ArrowDown);
            for _ in 0..20 {
                scene.studio_key(&press(&pgdn, None, false, false, false, now));
                scene.studio_key(&press(&down, None, false, false, false, now));
            }
            let quads_end = scene.frame(&gpu, now);
            let p = scene.studio.as_ref().unwrap();
            assert!(p.scroll > 0.0, "{label} {tab:?}: scroll moved down");
            assert!(scene.drew(last_label), "{label} {tab:?}: last row '{last_label}' renders when scrolled");
            assert!(!scene.drew("MORE BELOW"), "{label} {tab:?}: MORE BELOW must clear once scrolled to last row");
            assert_no_studio_quad_escapes_notes(&scene, &quads_end, &format!("{label} {tab:?} end"));
        }
    }
}

fn assert_no_studio_quad_escapes_notes(scene: &Scene, quads: &[crate::gpu::Quad], ctx: &str) {
    let notes = scene.layout.notes;
    let s = scene.scale;
    let (nx0, ny0, nx1, ny1) = (
        (notes.x * s).round(),
        (notes.y * s).round(),
        (notes.right() * s).round(),
        (notes.bottom() * s).round(),
    );
    let panel_y = (scene.layout.panel.y * s).round();
    for q in quads {
        if let Some([cx, cy, cw, ch]) = q.clip {
            // Only inspect quads clipped inside the notes column's x span.
            if cx >= nx0 - 1.0 && cx + cw <= nx1 + 1.0 && cy >= ny0 - 1.0 && ch > 0.0 {
                assert!(cy >= ny0 - 1.0, "{ctx}: quad clip top {cy} above notes.y {ny0}");
                assert!(cy + ch <= ny1 + 1.0, "{ctx}: quad clip bottom {} past notes.bottom {ny1}", cy + ch);
                assert!(cy + ch <= panel_y + 1.0, "{ctx}: quad clip bottom {} overlaps key bar {panel_y}", cy + ch);
            }
        }
    }
}

#[test]
fn wide_window_toml_peek_and_no_bare_colour_literals() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-wide-toml", 2548.0, 1402.0);
    scene.board.agents.cards = vec![card("1", State::Done, Some("Answer."))];
    assert!(scene.toggle_studio());

    // Theme tab with Alt+T TOML peek renders [shape] and [colours] cleanly.
    scene.studio_toggle_toml();
    let quads = scene.frame(&gpu, now);
    assert!(scene.drew("[shape]"), "Theme TOML peek shows [shape]");
    assert!(scene.drew("[colours]"), "Theme TOML peek shows [colours]");
    assert_no_studio_quad_escapes_notes(&scene, &quads, "2548x1402 theme toml");

    // Layout tab with TOML peek renders side_placement and side_pane_width cleanly.
    scene.studio_set_tab(StudioTab::Layout);
    let quads = scene.frame(&gpu, now);
    assert!(scene.drew("side_placement"), "Layout TOML peek shows side_placement");
    assert!(scene.drew("side_pane_width"), "Layout TOML peek shows side_pane_width");
    assert_no_studio_quad_escapes_notes(&scene, &quads, "2548x1402 layout toml");

    // Verify zero bare RGB colour literals in src/scene/studio/{mod,input,apply,draw,tabs}.rs and all font sizes >= 12 px.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/scene/studio/mod.rs",
        "src/scene/studio/input.rs",
        "src/scene/studio/apply.rs",
        "src/scene/studio/draw.rs",
        "src/scene/studio/tabs.rs",
        "src/scene/studio/controls.rs",
        "src/scene/studio/controls_draw.rs",
        "src/scene/studio/sheet.rs",
        "src/scene/studio/export.rs",
    ] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        for (idx, line) in text.lines().enumerate() {
            let l = line.trim();
            if l.starts_with("//") {
                continue;
            }
            assert!(!l.contains("[0x"), "{rel}:{}: bare hex RGB literal: {l}", idx + 1);
            if let Some(rest) = l.split("TextLook::data(").nth(1).or_else(|| l.split("TextLook::read(").nth(1)) {
                if let Some(num) = rest.split(')').next().and_then(|s| s.parse::<f32>().ok()) {
                    assert!(num >= 12.0, "{rel}:{}: text size {num} < 12 px", idx + 1);
                }
            }
        }
    }
}

#[test]
fn opening_other_panes_closes_studio_and_open_studio_closes_run_log() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-mutual-exclusion", 1440.0, 900.0);

    // open_studio closes RunLog so RunLog cannot steal modal_hints/clicks behind Studio.
    scene.toggle_run_log();
    assert!(scene.modal_is_open(crate::scene::Modal::RunLog));
    assert!(scene.open_studio());
    assert!(scene.side_pane_is_open(SidePane::Studio));
    assert!(!scene.modal_is_open(crate::scene::Modal::RunLog), "open_studio must close RunLog");

    // open_health closes Studio instead of opening invisibly under it.
    assert!(scene.open_health(now));
    assert!(!scene.side_pane_is_open(SidePane::Studio), "open_health must close Studio");
    assert!(scene.side_pane_is_open(SidePane::Health));

    // toggle_chat closes Studio instead of opening behind it.
    assert!(scene.open_studio());
    scene.toggle_chat();
    assert!(!scene.side_pane_is_open(SidePane::Studio), "toggle_chat must close Studio");
    assert!(scene.side_pane_is_open(SidePane::Chat));
    scene.toggle_chat();

    // open_debrief_with closes Studio instead of opening behind it.
    assert!(scene.open_studio());
    let c = card("run-1", State::Done, Some("Done."));
    let d = crate::scene::debrief_pane::tests::by_hand();
    assert!(scene.open_debrief_with(c, d, now));
    assert!(!scene.side_pane_is_open(SidePane::Studio), "open_debrief_with must close Studio");
    assert!(scene.side_pane_is_open(SidePane::Debrief));
}

#[test]
fn external_palette_or_style_change_syncs_studio_draft_contrast_and_clamps_row() {
    let (mut scene, _dir) = test_scene("studio-external-restyle", 1440.0, 900.0);
    // Start on Silicon Rig (16 Theme rows) and place Studio selection at row 15.
    scene.pick_theme("silicon-rig-dark");
    assert!(scene.open_studio());
    if let Some(p) = scene.studio.as_mut() {
        p.row = 15;
    }

    // Pressing Ctrl+Shift+T (toggle_palette) must sync draft_theme palette + name and contrast_failures.
    scene.toggle_palette();
    assert_eq!(scene.palette, crate::theme::Palette::Light);
    let p = scene.studio.as_ref().unwrap();
    assert_eq!(p.draft_theme.palette, Some(crate::theme::Palette::Light), "draft_theme must track toggle_palette");
    assert_eq!(p.draft_theme.based_on.as_deref(), Some(scene.theme.name));
    assert_eq!(p.contrast_failures, crate::themes::contrast(&scene.theme));

    // Pressing Ctrl+Shift+S (cycle_style) switches SiliconRig (16 rows) -> Default (14 rows), clamping p.row.
    if let Some(p) = scene.studio.as_mut() {
        p.row = 15;
    }
    scene.cycle_style();
    let p = scene.studio.as_ref().unwrap();
    assert_eq!(p.draft_theme.look, scene.theme.look.word(), "draft_theme.look must track cycle_style");
    assert!(p.row < 14, "studio.row must be clamped after switching to fewer Theme rows, got {}", p.row);
}

#[test]
fn studio_save_surfaces_settings_errors_and_persists_cross_palette_file() {
    let (mut scene, dir) = test_scene("studio-save-errors-palette", 1440.0, 900.0);
    let themes_dir = dir.join("user-themes");
    let layout_path = dir.join("layout.toml");
    assert_eq!(scene.palette, crate::theme::Palette::Dark);
    assert!(scene.open_studio());
    if let Some(p) = scene.studio.as_mut() {
        p.themes_dir_override = Some(themes_dir.clone());
        p.layout_file_override = Some(layout_path.clone());
    }
    // Switch to light preset inside Studio and save: palette state file beside settings_file must update to "light".
    scene.studio_apply_hit(StudioHit::Preset("obsidian-light".into()));
    scene.studio_save().expect("cross-palette save succeeds");
    let palette_file = scene.settings_file.with_file_name("palette");
    let saved_pal = std::fs::read_to_string(&palette_file).expect("palette state file must be written on cross-palette save");
    assert_eq!(saved_pal.trim(), "light");

    // Make settings_file a directory so save_settings() fails: studio_save must return Err and NOT clear dirty.
    let bad_settings_dir = dir.join("settings-is-a-dir");
    std::fs::create_dir_all(&bad_settings_dir).unwrap();
    scene.settings_file = bad_settings_dir;
    scene.studio_apply_hit(StudioHit::DotGrid(false));
    let err = scene.studio_save().expect_err("unwritable settings_file must fail studio_save");
    assert!(!err.is_empty());
    assert!(scene.studio.as_ref().unwrap().dirty, "failed settings save must not silently clear dirty");
}

#[test]
fn studio_more_below_footer_never_overlaps_scrolled_rows() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-footer-no-overlap", 1440.0, 900.0);
    assert!(scene.open_studio());
    scene.studio_toggle_toml();
    let _ = scene.frame(&gpu, now);
    let p = scene.studio.as_ref().unwrap();
    assert!(p.scroll < p.scroll_max - 0.5, "Theme + TOML at 1440x900 must scroll");
    let glass_bottom = scene.look().notes_glass(scene.layout.notes).bottom();
    let footer_top = glass_bottom - 4.0 - 20.0;
    // No clickable row control in the scroll list may extend into the MORE BELOW footer band.
    for (hr, hit) in &p.hits {
        if !matches!(hit, StudioHit::Tab(_) | StudioHit::ToggleToml | StudioHit::Reset | StudioHit::Save) {
            assert!(
                hr.bottom() <= footer_top + 0.5,
                "scrolled hit {:?} ({:?}) overlapped MORE BELOW footer band (top={footer_top})",
                hit,
                hr
            );
        }
    }
}

#[test]
fn apply_deep_link_closes_studio_and_studio_reset_clamps_row() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-deeplink-and-reset-clamp", 1440.0, 900.0);

    // Inbound delve://page/<id> must close Studio so keys reach the navigated page.
    assert!(scene.open_studio());
    assert!(scene.side_pane_is_open(SidePane::Studio));
    let page_link = delve::deeplink::DeepLink::Page { id: "topic".into(), library: None };
    scene.apply_deep_link(&page_link, now);
    assert!(!scene.side_pane_is_open(SidePane::Studio), "DeepLink::Page must close Studio");

    // Inbound delve://review must close Studio so Studio cannot steal keys from Review Queue.
    assert!(scene.open_studio());
    let review_link = delve::deeplink::DeepLink::Review { pages: vec!["claim".into()], library: None };
    scene.apply_deep_link(&review_link, now);
    assert!(!scene.side_pane_is_open(SidePane::Studio), "DeepLink::Review must close Studio");
    assert!(scene.modal_is_open(crate::scene::Modal::Find));
    scene.modal_close(crate::scene::Modal::Find);

    // studio_reset from Silicon Rig (row 15) back to Default (14 rows) must clamp p.row < 14.
    scene.pick_theme("obsidian-dark");
    assert!(scene.open_studio());
    scene.studio_apply_hit(StudioHit::Preset("silicon-rig-dark".into()));
    if let Some(p) = scene.studio.as_mut() {
        p.row = 15;
    }
    scene.studio_reset();
    let p = scene.studio.as_ref().unwrap();
    assert!(p.row < 14, "studio_reset back to Default look must clamp row < 14, got {}", p.row);
}

#[test]
fn opening_and_expanding_studio_updates_just_changed_replacing_health_message() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-just-changed", 1440.0, 900.0);

    assert!(scene.open_health(now));
    let health_msg = scene.said.as_ref().map(|s| s.text.as_str()).unwrap_or("");
    assert!(health_msg.contains("Opened the health"), "baseline health message: {health_msg:?}");

    assert!(scene.open_studio());
    let studio_msg = scene.said.as_ref().map(|s| s.text.as_str()).unwrap_or("");
    assert!(studio_msg.contains("Studio"), "open_studio must update Just changed to Studio: {studio_msg:?}");
    assert!(!studio_msg.contains("Opened the health"), "open_studio must clear stale health message: {studio_msg:?}");

    scene.studio_toggle_expanded();
    let expanded_msg = scene.said.as_ref().map(|s| s.text.as_str()).unwrap_or("");
    assert!(expanded_msg.contains("Studio") && expanded_msg.contains("Expanded"), "expanding Studio updates Just changed: {expanded_msg:?}");

    scene.studio_toggle_expanded();
    let pinned_msg = scene.said.as_ref().map(|s| s.text.as_str()).unwrap_or("");
    assert!(pinned_msg.contains("Studio") && pinned_msg.contains("Pinned"), "pinning Studio back updates Just changed: {pinned_msg:?}");

    scene.close_studio();
    assert!(scene.open_health(now));
    assert!(scene.toggle_studio());
    let toggled_msg = scene.said.as_ref().map(|s| s.text.as_str()).unwrap_or("");
    assert!(toggled_msg.contains("Studio") && !toggled_msg.contains("Opened the health"), "toggle_studio must update Just changed: {toggled_msg:?}");
}

/// 9.3e: a Studio edit keeps the theme's selected-text fill, live and in
/// the file it saves, in both dark themes: an `ink` edit (by swatch) and
/// a `selected` edit (by hex; `selected` is the map's card, and
/// `text_selected` its own key).
#[test]
fn studio_edits_keep_the_selected_text_fill() {
    for (theme, dim) in [("obsidian-dark", [0x35, 0x4c, 0xc0]), ("silicon-rig-dark", [0xac, 0x8d, 0x16])] {
        let (mut scene, dir) = test_scene(&format!("studio-keeps-{theme}"), 1440.0, 900.0);
        assert!(scene.open_studio());
        if let Some(p) = scene.studio.as_mut() {
            p.themes_dir_override = Some(dir.join("user-themes"));
            p.layout_file_override = Some(dir.join("layout.toml"));
        }
        scene.studio_apply_hit(StudioHit::Preset(theme.into()));
        assert_eq!(scene.theme.text_selected, dim, "{theme}: its own fill to start");
        scene.studio_apply_hit(StudioHit::PickSwatch("ink", [0xee, 0xee, 0xee]));
        assert_eq!(scene.theme.text_selected, dim, "{theme}: an ink swatch keeps it");
        if let Some(p) = scene.studio.as_mut() {
            p.editing_colour = Some("selected".into());
            p.hex_buf = "#f3e2a0".into();
        }
        scene.apply_hex_buffer(true);
        assert_eq!(scene.theme.text_selected, dim, "{theme}: a hex selected keeps it");
        let failures = &scene.studio.as_ref().unwrap().contrast_failures;
        assert!(!failures.iter().any(|f| f.contains("text_selected")), "{theme}: {failures:?}");
        scene.studio.as_mut().unwrap().draft_theme.name = format!("{theme}-mine");
        scene.studio_save().expect("saves");
        assert_eq!(scene.theme.text_selected, dim, "{theme}: the saved file loads it");
    }
}

