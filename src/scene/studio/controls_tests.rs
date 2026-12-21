use std::path::{Path, PathBuf};
use std::time::Instant;

use delve::actions::ActionRegistry;
use delve::plugin::{parse_manifest, DiscoveryReport, LoadedPlugin, PluginTier};
use delve::testdir::TestDir;
use delve_render::shared_gpu::test_gpu as gpu;
use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::app::add_text;
use crate::scene::caps::test_scene;
use crate::scene::side_pane::{KeyAt, PanePress};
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

fn sample_plugin_report() -> DiscoveryReport {
    let toml = r#"
schema_version = 1
id = "demo"
name = "Demo Plugin"
version = "0.1.0"

[[actions]]
id = "ping"
label = "Ping Demo"
url = "https://example.com/{id}"
"#;
    let manifest = parse_manifest(toml, Path::new("/")).expect("sample manifest parses");
    DiscoveryReport {
        plugins_dir: PathBuf::new(),
        plugins: vec![LoadedPlugin {
            dir: PathBuf::new(),
            manifest_path: PathBuf::new(),
            manifest,
            enabled: true,
            schema_path: None,
        }],
        errors: Vec::new(),
    }
}

#[test]
fn controls_tab_renders_real_action_registry_entries_not_placeholder() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-controls-entries", 1440.0, 900.0);
    scene.actions = ActionRegistry::from_keymap_str("", &sample_plugin_report()).unwrap();

    assert!(scene.toggle_studio());
    let k3 = ch("3");
    assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&k3, None, false, false, true, now)).is_some());
    assert_eq!(scene.studio.as_ref().unwrap().tab, StudioTab::Controls);

    scene.frame(&gpu, now);
    assert!(!scene.drew("arrive in Step 8.7c"), "8.7b placeholder must be replaced by real Controls tab");
    assert!(
        scene.drew("core.open_find") || scene.drew("core.guide") || scene.drew("core.toggle_studio"),
        "Controls tab must render real core.* ActionRegistry entries"
    );
    // Scroll down to confirm loaded plugin.* actions are also rendered in the list.
    for _ in 0..30 {
        scene.studio_scroll(200.0);
        scene.frame(&gpu, now);
        if scene.drew("plugin.demo.ping") {
            break;
        }
    }
    assert!(scene.drew("plugin.demo.ping"), "Controls tab must render loaded plugin.* actions");
}

#[test]
fn controls_tab_conflict_banner_renders_swap_and_dismiss() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-controls-conflict-ui", 1440.0, 900.0);
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    let conflicts = scene.actions.set_binding("core.toggle_chat", "Ctrl+K").unwrap();
    assert_eq!(conflicts.len(), 1);
    scene.frame(&gpu, now);

    assert!(scene.drew("Ctrl+K"), "conflict banner must show colliding chord");
    assert!(scene.drew("core.open_find"), "conflict banner must name kept action");
    assert!(scene.drew("core.toggle_chat"), "conflict banner must name dropped action");
    assert!(!scene.drew("arrive in Step 8.7c"), "must not be placeholder text");
    assert!(scene.drew("Swap"), "conflict banner must offer 1-click Swap");
    assert!(scene.drew("Dismiss"), "conflict banner must offer 1-click Dismiss");
}

#[test]
fn controls_tab_alt_r_restores_action_registry_snapshot() {
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-controls-reset-snap", 1440.0, 900.0);
    assert_eq!(scene.actions.key_for("core.toggle_timeline"), Some("T"));
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    scene.actions.set_binding("core.toggle_timeline", "F6").unwrap();
    scene.actions.toggle_bar_hide("core.expand").unwrap();
    scene
        .actions
        .reorder_bar_bank("view", vec!["core.toggle_lineage".into(), "core.toggle_timeline".into()])
        .unwrap();
    assert_eq!(scene.actions.key_for("core.toggle_timeline"), Some("F6"));

    let r_key = ch("r");
    scene.studio_key(&press(&r_key, None, false, false, true, now));
    assert_eq!(scene.actions.key_for("core.toggle_timeline"), Some("T"), "Alt+R must restore original keybindings");
    assert!(!scene.actions.bar().hide.iter().any(|id| id == "core.expand"), "Alt+R must restore bar.hide");
    assert!(!scene.actions.bar().banks.contains_key("view"), "Alt+R must restore bar.banks");
}

#[test]
fn controls_tab_bar_edits_reflected_in_bar_groups_live() {
    let (mut scene, _dir) = test_scene("studio-controls-live-bar", 1440.0, 900.0);
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    scene.actions.toggle_bar_hide("core.expand").unwrap();
    scene
        .actions
        .reorder_bar_bank("view", vec!["core.toggle_lineage".into(), "core.toggle_timeline".into()])
        .unwrap();

    let groups = scene.bar_groups();
    let view = groups.iter().find(|g| g.tag == "VIEW").expect("Controls tab previews live map bar VIEW bank");
    let view_ids: Vec<&str> = view.buttons().filter_map(|b| b.action.as_deref()).collect();
    assert_eq!(view_ids, vec!["core.toggle_lineage", "core.toggle_timeline"]);

    let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    assert!(
        !ai.buttons().any(|b| b.action.as_deref() == Some("core.expand")),
        "hidden core.expand must vanish from live bar_groups()"
    );
}

#[test]
fn alt_p_opens_two_column_command_studio_sheet_and_collapses_at_560() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    for (w, h) in [(1440.0, 900.0), (2548.0, 1402.0)] {
        let (mut scene, _dir) = test_scene(&format!("studio-sheet-{w}x{h}"), w, h);
        assert!(scene.toggle_studio());
        let p_key = ch("p");
        assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&p_key, None, false, false, true, now)).is_some());

        scene.frame(&gpu, now);
        assert!(scene.drew("LIVE TOML"), "{w}x{h}: expanded Command Sheet must show live TOML header without Alt+T");
        assert!(scene.drew("[colours]"), "{w}x{h}: expanded Command Sheet must show live TOML body without Alt+T");
        assert!(scene.drew("Pin"), "{w}x{h}: expanded Command Sheet header shows Pin toggle");

        // Clicking outside the sheet collapses it without selecting/opening a map cell behind it.
        let focus_before = scene.focus.clone();
        scene.click(6.0, 200.0, now);
        assert_eq!(scene.focus, focus_before, "{w}x{h}: scrim click must not leak to map");
        scene.frame(&gpu, now);
        assert!(!scene.drew("LIVE TOML"), "{w}x{h}: scrim click collapses sheet back to docked Side Pane A");
    }

    // At 560x480 (< 800 px wide), expanded sheet drops cleanly to a single column (no side-by-side TOML).
    let (mut narrow, _dir) = test_scene("studio-sheet-560", 560.0, 480.0);
    assert!(narrow.toggle_studio());
    let p_key = ch("p");
    narrow.side_pane_key(KeyAt::OverBoxes, &press(&p_key, None, false, false, true, now));
    narrow.frame(&gpu, now);
    assert!(narrow.drew("STUDIO"));
    assert!(!narrow.drew("LIVE TOML"), "560x480 (< 800 px) must drop right TOML column cleanly");
}

#[test]
fn alt_e_opens_export_pack_panel_with_declarative_manifest_preview() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-export-open", 1440.0, 900.0);
    assert!(scene.toggle_studio());

    let e_key = ch("e");
    assert!(scene.side_pane_key(KeyAt::OverBoxes, &press(&e_key, None, false, false, true, now)).is_some());
    scene.frame(&gpu, now);
    assert!(scene.drew("tier = \"pack\""), "Export panel must preview declarative tier = \"pack\"");
    assert!(scene.drew("schema_version = 1"), "Export panel must preview schema_version = 1");
    assert!(scene.drew("Export Pack"), "Export panel must render Export Pack confirm button");
}

#[test]
fn guide_has_studio_chapter_covering_all_keys() {
    let guide = crate::guide::parse(crate::guide::TEXT).expect("GUIDE.md parses");
    let studio = guide.chapter_by("studio").expect("GUIDE.md must include a Studio chapter (Id: studio)");
    let all = format!(
        "{}\n{}",
        studio.rules,
        studio.steps.iter().map(|s| s.body.as_str()).collect::<Vec<_>>().join("\n")
    );
    for key in ["`Ctrl+Shift+D`", "`Alt+1`", "`Alt+2`", "`Alt+3`", "`Alt+P`", "`Alt+T`", "`Alt+R`", "`Alt+E`", "`Ctrl+S`"] {
        assert!(all.contains(key), "Studio GUIDE.md chapter must document {key}");
    }
}

#[test]
fn shot_studio_accepts_controls_conflict_sheet_and_export() {
    let (mut scene, _dir) = test_scene("studio-shot-modes", 1440.0, 900.0);
    scene.shot_studio("controls:conflict").expect("shot_studio controls:conflict succeeds");
    assert!(!scene.actions.conflicts().is_empty(), "controls:conflict must inject a sample conflict");
    scene.shot_studio("sheet").expect("shot_studio sheet succeeds");
    scene.shot_studio("sheet:controls").expect("shot_studio sheet:controls succeeds");
    scene.shot_studio("export").expect("shot_studio export succeeds");
}

#[test]
fn controls_ime_filter_narrows_rendered_rows() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-controls-ime-filter", 1440.0, 900.0);
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    scene.studio_apply_hit(StudioHit::FocusFilter);
    assert!(scene.side_pane_wants_ime(), "focused Controls filter requests IME");
    assert!(scene.side_pane_ime("timeline", ImeTo::Anywhere, add_text));

    scene.frame(&gpu, now);
    assert!(scene.drew("core.toggle_timeline"), "filtered Controls view must show core.toggle_timeline");
    assert!(!scene.drew("core.open_find"), "filtered Controls view must hide non-matching core.open_find");
}

#[test]
fn controls_press_to_record_esc_cancel_and_protected_rails() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("studio-controls-record", 1440.0, 900.0);
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    // Esc cancels press-to-record without mutating bindings.
    scene.studio_apply_hit(StudioHit::RecordKey("core.toggle_timeline".into()));
    scene.frame(&gpu, now);
    assert!(scene.drew("Press a chord"), "recording row displays prompt");
    let esc = Key::Named(NamedKey::Escape);
    assert!(scene.side_pane_first_key(&esc, false, false, false));
    assert_eq!(scene.actions.key_for("core.toggle_timeline"), Some("T"));
    assert!(!scene.studio.as_ref().unwrap().controls_dirty);

    // Recording F6 updates binding, dirty flags, and rendered keycap.
    scene.studio_apply_hit(StudioHit::RecordKey("core.toggle_timeline".into()));
    let f6 = Key::Named(NamedKey::F6);
    assert!(scene.side_pane_first_key(&f6, false, false, false));
    assert_eq!(scene.actions.key_for("core.toggle_timeline"), Some("F6"));
    let p = scene.studio.as_ref().unwrap();
    assert!(p.controls_dirty && p.dirty);
    scene.studio_apply_hit(StudioHit::FocusFilter);
    assert!(scene.side_pane_ime("timeline", ImeTo::Anywhere, add_text));
    scene.frame(&gpu, now);
    assert!(scene.drew("F6"), "rendered Controls keycap reflects newly recorded F6");

    // Protected actions cannot be unbound; inline error appears and binding stays intact.
    for (id, expected) in [
        ("core.guide", "F1"),
        ("core.toggle_settings", "Ctrl+,"),
        ("core.toggle_studio", "Ctrl+Shift+D"),
    ] {
        scene.studio_apply_hit(StudioHit::UnbindAction(id.into()));
        assert_eq!(scene.actions.key_for(id), Some(expected), "{id} must stay protected");
        assert!(scene.studio.as_ref().unwrap().controls.err.is_some());
    }
    scene.frame(&gpu, now);
    assert!(scene.drew("cannot unbind"), "protected refusal renders inline error");

    // Unmodified fixed primitives (Enter, bare letter) are refused for Global actions.
    for bad_key in [Key::Named(NamedKey::Enter), ch("a")] {
        scene.studio_apply_hit(StudioHit::RecordKey("core.open_find".into()));
        assert!(scene.side_pane_first_key(&bad_key, false, false, false));
        assert_eq!(scene.actions.key_for("core.open_find"), Some("Ctrl+K"), "fixed primitive must be refused");
        assert!(scene.studio.as_ref().unwrap().controls.err.is_some());
    }
}

#[test]
fn controls_conflict_swap_dismiss_and_reset_defaults() {
    let (mut scene, _dir) = test_scene("studio-controls-swap", 1440.0, 900.0);
    assert!(scene.toggle_studio());
    scene.studio_set_tab(StudioTab::Controls);

    // Collide core.toggle_chat with Ctrl+K (held by core.open_find).
    scene.studio_apply_hit(StudioHit::RecordKey("core.toggle_chat".into()));
    let k = ch("k");
    assert!(scene.side_pane_first_key(&k, true, false, false));
    assert_eq!(scene.actions.conflicts().len(), 1);

    // Dismiss clears the conflict while keeping original bindings.
    scene.studio_apply_hit(StudioHit::DismissConflict("core.open_find".into(), "core.toggle_chat".into()));
    assert!(scene.actions.conflicts().is_empty());
    assert_eq!(scene.actions.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(scene.actions.key_for("core.toggle_chat"), Some("Ctrl+J"));

    // Collide again, then Swap exchanges the two chords cleanly and clears the conflict.
    scene.studio_apply_hit(StudioHit::RecordKey("core.toggle_chat".into()));
    assert!(scene.side_pane_first_key(&k, true, false, false));
    assert_eq!(scene.actions.conflicts().len(), 1);
    scene.studio_apply_hit(StudioHit::SwapConflict("core.open_find".into(), "core.toggle_chat".into()));
    assert!(scene.actions.conflicts().is_empty());
    assert_eq!(scene.actions.key_for("core.toggle_chat"), Some("Ctrl+K"));
    assert_eq!(scene.actions.key_for("core.open_find"), Some("Ctrl+J"));

    // Reset defaults restores built-in chords.
    scene.studio_apply_hit(StudioHit::ResetDefaults);
    assert_eq!(scene.actions.key_for("core.toggle_chat"), Some("Ctrl+J"));
    assert_eq!(scene.actions.key_for("core.open_find"), Some("Ctrl+K"));
}

#[test]
fn controls_bar_reorder_hide_and_keymap_save_roundtrip() {
    let (mut scene, _dir) = test_scene("studio-controls-save", 1440.0, 900.0);
    let save_dir = TestDir::new("studio-keymap-out");
    let keymap_path = save_dir.join("keymap.toml");

    assert!(scene.toggle_studio());
    scene.studio.as_mut().unwrap().keymap_file_override = Some(keymap_path.clone());
    scene.studio_set_tab(StudioTab::Controls);

    scene.studio_apply_hit(StudioHit::BarToggleHide("core.expand".into()));
    scene.studio_apply_hit(StudioHit::BarBank("view"));
    scene.studio_apply_hit(StudioHit::BarMove("view", 0, 1));
    scene.studio_apply_hit(StudioHit::RecordKey("core.toggle_timeline".into()));
    assert!(scene.side_pane_first_key(&Key::Named(NamedKey::F6), false, false, false));

    scene.studio_save().expect("keymap.toml atomic save succeeds");
    assert!(keymap_path.is_file());
    let p = scene.studio.as_ref().unwrap();
    assert!(!p.dirty && !p.controls_dirty);

    let empty = DiscoveryReport { plugins_dir: PathBuf::new(), plugins: Vec::new(), errors: Vec::new() };
    let reloaded = ActionRegistry::load_from(&keymap_path, &empty).expect("saved keymap.toml round-trips");
    assert_eq!(reloaded.key_for("core.toggle_timeline"), Some("F6"));
    assert!(reloaded.bar().hide.iter().any(|id| id == "core.expand"));
    assert_eq!(
        reloaded.bar().banks.get("view").map(Vec::as_slice),
        Some(
            &[
                "core.toggle_lineage".to_string(),
                "core.toggle_timeline".to_string(),
                "core.toggle_sides".to_string(),
                "core.toggle_pdf_cover".to_string(),
                "core.toggle_like_this".to_string(),
            ][..]
        )
    );

    // Unwritable path surfaces error without clearing dirty.
    let bad_path = save_dir.join("dir-not-file");
    std::fs::create_dir_all(&bad_path).unwrap();
    scene.studio.as_mut().unwrap().keymap_file_override = Some(bad_path);
    scene.studio_apply_hit(StudioHit::BarToggleHidden);
    assert!(scene.studio_save().is_err());
    let p = scene.studio.as_ref().unwrap();
    assert!(p.dirty && p.controls_dirty && p.controls.err.is_some());
}

#[test]
fn sheet_bounds_stay_strictly_inside_sheet_and_never_leak_clicks() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(1440.0, 900.0), (2548.0, 1402.0), (560.0, 480.0)] {
        let (mut scene, _dir) = test_scene(&format!("studio-sheet-bounds-{w}x{h}"), w, h);
        assert!(scene.toggle_studio());
        scene.studio_toggle_expanded();
        assert!(scene.studio_is_expanded());
        let sheet = scene.studio_rect();
        assert!(sheet.w <= 1320.0 + 0.5, "{w}x{h}: sheet width {} > 1320", sheet.w);

        let _quads = scene.frame(&gpu, now);
        for (hr, _) in &scene.studio.as_ref().unwrap().hits {
            assert!(hr.x >= sheet.x - 1.0 && hr.right() <= sheet.right() + 1.0, "{w}x{h}: hit {hr:?} escaped sheet {sheet:?}");
            assert!(hr.y >= sheet.y - 1.0 && hr.bottom() <= sheet.bottom() + 1.0, "{w}x{h}: hit {hr:?} escaped sheet {sheet:?}");
        }
        // Clicking inside the sheet never leaks to map cells behind it.
        let focus_before = scene.focus.clone();
        scene.click(sheet.x + sheet.w * 0.5, sheet.y + sheet.h * 0.5, now);
        assert_eq!(scene.focus, focus_before);
        assert!(scene.studio_is_expanded(), "click inside sheet keeps sheet open");
    }
}

#[test]
fn export_pack_ime_roundtrip_and_validation_guardrails() {
    let (mut scene, _dir) = test_scene("studio-export-pack", 1440.0, 900.0);
    let out_dir = TestDir::new("studio-packs-out");
    assert!(scene.toggle_studio());
    scene.studio.as_mut().unwrap().pack_dir_override = Some(out_dir.path().to_path_buf());
    scene.studio_toggle_export();

    // IME commits land cleanly in slug and name inputs.
    scene.studio.as_mut().unwrap().export.slug.clear();
    scene.studio_apply_hit(StudioHit::FocusExportSlug);
    assert!(scene.side_pane_wants_ime());
    assert!(scene.side_pane_ime("research-desk", ImeTo::Anywhere, add_text));
    scene.studio.as_mut().unwrap().export.name.clear();
    scene.studio_apply_hit(StudioHit::FocusExportName);
    assert!(scene.side_pane_ime("Research Desk", ImeTo::Anywhere, add_text));

    let res = scene.studio_export_pack().expect("valid declarative pack export succeeds");
    assert!(res.pack_dir.join("plugin.toml").is_file());
    assert!(res.pack_dir.join("theme.toml").is_file());
    assert!(res.pack_dir.join("layout.toml").is_file());
    assert!(res.pack_dir.join("keymap.toml").is_file());
    let manifest_text = std::fs::read_to_string(res.pack_dir.join("plugin.toml")).unwrap();
    let parsed = parse_manifest(&manifest_text, Path::new("/")).expect("exported plugin.toml parses");
    assert_eq!(parsed.tier, PluginTier::Pack);
    assert_eq!(parsed.schema_version, Some(1));
    assert!(parsed.actions.is_empty() && parsed.hooks.is_empty() && parsed.adapters.is_empty() && parsed.models.is_empty());

    // Invalid slugs and built-in theme collisions are rejected cleanly with inline error.
    for bad in ["../bad", "bad slug", "UpperCase", "obsidian-dark"] {
        scene.studio.as_mut().unwrap().export.slug = bad.into();
        assert!(scene.studio_export_pack().is_err(), "slug '{bad}' must be rejected");
        assert!(scene.studio.as_ref().unwrap().export.err.is_some());
    }
    scene.studio.as_mut().unwrap().export.slug = "valid-pack".into();
    scene.studio.as_mut().unwrap().draft_theme.name = "obsidian-dark".into();
    assert!(scene.studio_export_pack().is_err(), "built-in theme name inside theme.toml must be rejected");
    assert!(scene.studio.as_ref().unwrap().export.err.is_some());
}

#[test]
fn controls_and_export_scroll_to_last_row_at_560x480_and_160_pct() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    for (label, w, h, ui) in [("560x480", 560.0, 480.0, 100), ("1440x900-160%", 1440.0, 900.0, 160)] {
        let (mut scene, _dir) = test_scene(&format!("studio-87c-scroll-{label}"), w, h);
        scene.settings.ui_size = ui;
        scene.settings.reading_size = ui;
        scene.relayout();
        assert!(scene.toggle_studio());

        scene.studio_set_tab(StudioTab::Controls);
        scene.frame(&gpu, now);
        assert!(scene.studio.as_ref().unwrap().scroll_max > 0.0, "{label} Controls must scroll");
        let last = scene.studio_row_count().saturating_sub(1);
        scene.studio.as_mut().unwrap().choose(last, last + 1);
        scene.frame(&gpu, now);
        assert!(scene.drew("Reset defaults"), "{label} Controls last row 'Reset defaults' must be reachable");
        assert!(
            scene.studio.as_ref().unwrap().hits.iter().any(|(_, h)| matches!(h, StudioHit::ResetDefaults)),
            "{label} Controls last row 'Reset defaults' must stay visible and clickable in hits"
        );

        scene.studio_toggle_export();
        scene.frame(&gpu, now);
        let last_ex = scene.studio_row_count().saturating_sub(1);
        scene.studio.as_mut().unwrap().choose(last_ex, last_ex + 1);
        scene.frame(&gpu, now);
        assert!(scene.drew("Export Pack"), "{label} Export Pack button must be reachable");
        assert!(
            scene.studio.as_ref().unwrap().hits.iter().any(|(_, h)| matches!(h, StudioHit::ConfirmExport)),
            "{label} Export Pack button must stay visible and clickable in hits (not scrolled off top)"
        );
        // Wheel scrolling further still reaches the bottom of the inline PLUGIN.TOML preview.
        let scroll_max = scene.studio.as_ref().unwrap().scroll_max;
        if scroll_max > 0.0 {
            let r = scene.studio_rect();
            scene.scroll_at((r.x + 20.0) * scene.scale, (r.y + r.h - 20.0) * scene.scale, 40.0);
            scene.frame(&gpu, now);
            assert!(
                (scene.studio.as_ref().unwrap().scroll - scroll_max).abs() < 1.0,
                "{label} wheel scroll must still reach scroll_max ({scroll_max}) for inline preview"
            );
        }
    }
}

#[test]
fn k4_studio_controls_lists_and_selects_all_five_banks() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    assert_eq!(
        super::controls::default_bank_actions("ai"),
        &[
            "core.ask",
            "core.agent",
            "core.expand",
            "core.toggle_chat",
            "core.toggle_debrief",
            "core.toggle_runs",
            "core.open_review",
            "core.accept",
            "core.put_back",
        ]
    );

    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let (mut scene, _dir) = test_scene(&format!("k4-studio-banks-{w}x{h}"), w, h);
        assert!(scene.toggle_studio());
        scene.studio_set_tab(StudioTab::Controls);

        // Scroll to bottom so the BOTTOM KEY BAR bank pills are visible in the viewport.
        scene.frame(&gpu, now);
        let max_scroll = scene.studio.as_ref().unwrap().scroll_max;
        scene.studio.as_mut().unwrap().scroll = max_scroll;
        scene.frame(&gpu, now);

        let pane = scene.studio_rect();
        let bank_hits: Vec<(crate::plex::Rect, &'static str)> = scene
            .studio
            .as_ref()
            .unwrap()
            .hits
            .iter()
            .filter_map(|(r, h)| match h {
                StudioHit::BarBank(b) => Some((*r, *b)),
                _ => None,
            })
            .collect();

        let names: Vec<&str> = bank_hits.iter().map(|(_, b)| *b).collect();
        assert_eq!(names, ["page", "move", "ai", "open", "view"], "{w}x{h}: all 5 bank pills rendered");

        // No clipping outside the studio pane and no pairwise overlap.
        for (i, (r, name)) in bank_hits.iter().enumerate() {
            assert!(
                r.x >= pane.x - 0.5 && r.right() <= pane.right() + 0.5 && r.y >= pane.y - 0.5 && r.bottom() <= pane.bottom() + 0.5,
                "{w}x{h}: bank pill '{name}' {r:?} clipped outside {pane:?}"
            );
            for (o, oname) in &bank_hits[i + 1..] {
                assert!(!r.overlaps(o), "{w}x{h}: bank pill '{name}' overlaps '{oname}'");
            }
        }

        // Selecting each of the 5 banks updates selected_bank cleanly.
        for bank in ["page", "move", "ai", "open", "view"] {
            scene.studio_apply_hit(StudioHit::BarBank(bank));
            assert_eq!(scene.studio.as_ref().unwrap().controls.selected_bank, bank, "{w}x{h}: select {bank}");
        }
    }
}
