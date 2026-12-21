//! Step 10.8b-1: K1 Keystone crest look, parent/trail Home marks,
//! `Set as Home` actions (Command Palette + right-click menus), and
//! OpenAPI `parent` description cleanup.

use std::fs;
use std::time::Instant;

use delve::actions::CoreAction;
use delve::graph::{self, Kind};
use delve::testdir::TestDir;
use winit::keyboard::{Key, NamedKey};

use super::menu::Item;
use super::tests::gpu;
use super::{Button, Scene, Selection};

fn make_library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Truth rules\n\nFollow the sources.\n").unwrap();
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

/// Case 1: K1 Home hub renders `HOME`, `TOP OF LIBRARY` ceiling hairline, and
/// live vitals (`PAGES`, `NOTES`, `TOPICS`, and `TO REVIEW` iff review > 0)
/// when parentless.
#[test]
fn k1_home_hub_draws_home_ceiling_and_live_vitals_when_parentless() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "hl-top-vitals",
        &[
            ("home", "---\ntitle: My Research Library\nhome: true\n---\nWelcome.\n"),
            ("c1", "---\ntitle: Power and institutions\nparents:\n  - home\n---\n"),
            ("c2", "---\ntitle: Long field note\nlong: true\nparents:\n  - home\n---\n"),
            ("c3", "---\ntitle: Agent proposal\nfrom: agent\nparents:\n  - home\n---\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 2560.0, 1400.0);
    let now = Instant::now();
    scene.frame(&gpu, now);

    assert!(scene.drew("HOME"), "must draw HOME chip: {}", scene.drawn_text());
    assert!(scene.drew("TOP OF LIBRARY"), "must draw TOP OF LIBRARY ceiling: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("4 PAGES")), "must draw total pages: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("1 NOTES")), "must draw notes count: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("3 TOPICS")), "must draw topics count: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("1 TO REVIEW")), "must draw unreviewed count: {}", scene.drawn_text());

    // Without any unreviewed agent pages, `TO REVIEW` is omitted.
    fs::write(dir.join("pages/c3.md"), "---\ntitle: Confirmed page\nparents:\n  - home\n---\n").unwrap();
    scene.reload();
    scene.frame(&gpu, now);
    assert!(!scene.drew_where(|w| w.contains("TO REVIEW")), "must omit TO REVIEW when 0: {}", scene.drawn_text());
}

/// Case 2: K1 nested Home preserves real kind (`TOPIC`), shows `PAGES` and
/// `HERE` vitals, and does not draw `TOP OF LIBRARY`.
#[test]
fn k1_nested_home_preserves_kind_and_hides_ceiling() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "hl-nested",
        &[
            ("top", "---\ntitle: Top Page\n---\n"),
            ("t1", "---\ntitle: Power and institutions\nhome: true\nparents:\n  - top\n---\n"),
            ("k1", "---\ntitle: Kid One\nparents:\n  - t1\n---\n"),
            ("k2", "---\ntitle: Kid Two\nparents:\n  - t1\n---\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 2560.0, 1400.0);
    scene.graph.thoughts.get_mut("t1").unwrap().kind = Kind::Topic;
    assert_eq!(scene.focus, "t1");
    scene.frame(&gpu, Instant::now());

    assert!(scene.drew("HOME"), "must draw HOME chip: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("TOPIC")), "must preserve real TOPIC kind in eyebrow: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("4 PAGES")), "must draw total pages: {}", scene.drawn_text());
    assert!(scene.drew_where(|w| w.contains("2 HERE")), "must draw HERE child count: {}", scene.drawn_text());
    assert!(!scene.drew("TOP OF LIBRARY"), "nested Home must not draw TOP OF LIBRARY: {}", scene.drawn_text());
}

/// Case 3: Home seen as a parent card draws `HOME` in its text and adds a top
/// crest quad (`home_plate_crest`) inside the parent plate rect.
#[test]
fn home_as_parent_card_draws_home_mark_and_crest() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "hl-parent-card",
        &[
            ("home", "---\ntitle: My Research Library\nhome: true\n---\n"),
            ("child", "---\ntitle: Power and institutions\nparents:\n  - home\n---\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 2560.0, 1400.0);
    let now = Instant::now();
    scene.go("child", now, false);
    let quads = scene.frame(&gpu, now);

    assert!(scene.drew_where(|w| w.contains("HOME")), "parent Home card must draw HOME: {}", scene.drawn_text());
    let plate = scene.cell_of("home").expect("home parent plate");
    let s = scene.scale;
    let crest_rgb = scene.theme.bus_parents;
    let close = |a: f32, b: u8| (a * 255.0 - b as f32).abs() <= 2.0;
    let has_crest = quads.iter().any(|q| {
        let r = q.clip.unwrap_or(q.rect);
        r[0] >= plate.x * s - 1.0
            && r[0] + r[2] <= plate.right() * s + 1.0
            && (r[1] - plate.y * s).abs() <= 3.0
            && r[3] >= 1.5 * s
            && r[3] <= 4.0 * s
            && r[2] >= plate.w * s * 0.5
            && close(q.tint[0], crest_rgb[0])
            && close(q.tint[1], crest_rgb[1])
            && close(q.tint[2], crest_rgb[2])
    });
    assert!(has_crest, "parent Home card must have a top crest quad in bus_parents colour inside {plate:?}");
}

/// Case 4: Breadcrumb trail shows custom Home title with Home icon and clicking
/// `Button::Ancestor(0)` returns to Home.
#[test]
fn breadcrumb_trail_shows_custom_home_title_and_clicks_back() {
    let Some(gpu) = gpu() else { return };
    let dir = make_library(
        "hl-trail",
        &[
            ("home", "---\ntitle: Atlas Desk\nhome: true\n---\n"),
            ("child", "---\ntitle: Power and institutions\nparents:\n  - home\n---\n"),
        ],
    );
    let mut scene = scene_sized(&dir, 2560.0, 1400.0);
    let now = Instant::now();
    scene.go("child", now, false);
    let quads = scene.frame(&gpu, now);

    assert!(scene.drew("Atlas Desk"), "trail must draw custom Home title: {}", scene.drawn_text());
    let crest_rgb = scene.theme.bus_parents;
    let close = |a: f32, b: u8| (a * 255.0 - b as f32).abs() <= 2.0;
    let crumb_rect = scene
        .buttons
        .iter()
        .find(|(_, b)| *b == Button::Ancestor(0))
        .map(|(r, _)| *r)
        .expect("Ancestor(0) button in trail");
    let s = scene.scale;
    let has_gold_icon = quads.iter().any(|q| {
        q.rect[0] >= crumb_rect.x * s - 4.0
            && q.rect[0] <= (crumb_rect.x + 20.0) * s
            && q.rect[1] >= crumb_rect.y * s - 4.0
            && q.rect[1] <= crumb_rect.bottom() * s + 4.0
            && close(q.tint[0], crest_rgb[0])
            && close(q.tint[1], crest_rgb[1])
            && close(q.tint[2], crest_rgb[2])
    });
    assert!(has_gold_icon, "Home crumb in trail must draw home_icon in bus_parents colour inside {crumb_rect:?}");

    let mid = crumb_rect.mid();
    scene.click(mid.0 * s, mid.1 * s, now);
    assert_eq!(scene.focus, "home", "clicking Ancestor(0) must return to Home");
}

/// Case 5: Command Palette `core.set_as_home` sets Home, writes `home: true` on
/// disk, undoes with `Ctrl+Z`, and refuses cleanly on current Home or list page.
#[test]
fn command_palette_set_as_home_writes_undoes_and_refuses_invalid() {
    let dir = make_library(
        "hl-cmd",
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\n"),
            ("other", "---\ntitle: Other\nparents:\n  - home\n---\n"),
            ("to-read", "---\ntitle: To read\nlong: true\nlist: true\nparents:\n  - home\n---\n"),
        ],
    );
    let now = Instant::now();
    let mut scene = scene_sized(&dir, 1440.0, 900.0);

    // Registered in CoreAction as palette-only Map action.
    assert_eq!(CoreAction::from_id("core.set_as_home"), Some(CoreAction::SetAsHome));
    assert_eq!(CoreAction::SetAsHome.default_key(), None);
    assert_eq!(CoreAction::SetAsHome.default_bank(), None);

    // On current Home: dimmed in palette and refuses cleanly.
    let home_rows = scene.command_rows("set as home");
    assert!(home_rows.iter().any(|r| r.id == "core.set_as_home" && r.dimmed));
    scene.set_home("home", now);
    assert!(scene.said_text().is_some_and(|s| s.contains("already Home")), "refusal on Home: {:?}", scene.said_text());

    // On list page: dimmed in palette and refuses cleanly.
    scene.go("to-read", now, false);
    let list_rows = scene.command_rows("set as home");
    assert!(list_rows.iter().any(|r| r.id == "core.set_as_home" && r.dimmed));
    scene.set_home("to-read", now);
    assert!(scene.said_text().is_some_and(|s| s.contains("list page")), "refusal on list: {:?}", scene.said_text());

    // On non-Home page: enabled in palette, moves Home on disk, and Ctrl+Z undoes it.
    scene.go("other", now, false);
    let rows = scene.command_rows("set as home");
    assert!(rows.iter().any(|r| r.id == "core.set_as_home" && !r.dimmed));
    scene.set_home("other", now);
    assert_eq!(scene.graph.home_id(), "other");
    assert!(fs::read_to_string(dir.join("pages/other.md")).unwrap().contains("home: true"));
    assert!(!fs::read_to_string(dir.join("pages/home.md")).unwrap().contains("home: true"));

    scene.undo();
    assert_eq!(scene.graph.home_id(), "home", "Ctrl+Z must restore previous Home");
    assert!(fs::read_to_string(dir.join("pages/home.md")).unwrap().contains("home: true"));
    assert!(!fs::read_to_string(dir.join("pages/other.md")).unwrap().contains("home: true"));
}

/// Case 6: Right-click menu offers `Set as Home` on hub and card with proper
/// ordering and greyed reasons.
#[test]
fn right_click_menu_offers_set_as_home_on_hub_and_card() {
    let dir = make_library(
        "hl-menu",
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\n"),
            ("other", "---\ntitle: Other\nparents:\n  - home\n---\n"),
            ("kid", "---\ntitle: Kid\nparents:\n  - other\n---\n"),
            ("to-read", "---\ntitle: To read\nlong: true\nlist: true\nparents:\n  - other\n---\n"),
        ],
    );
    let now = Instant::now();
    let mut scene = scene_sized(&dir, 1440.0, 900.0);

    // On current Home page: hub menu has `Set as Home` greyed with ALREADY HOME.
    scene.selection = Selection::Center;
    scene.menu_for_selection(now);
    let home_rows = scene.menu_rows();
    assert_eq!(home_rows.first().map(|r| r.words.as_str()), Some("Copy title"));
    assert_eq!(home_rows.last().map(|r| r.words.as_str()), Some("Archive…"));
    let set_idx = home_rows.iter().position(|r| r.item == Item::SetHome).expect("hub menu must include Set as Home");
    assert!(home_rows[set_idx].why.is_some(), "already-Home hub must grey out Set as Home");
    assert_eq!(home_rows[set_idx].tag.as_deref(), Some("ALREADY HOME"));

    // On non-Home hub: `Set as Home` is enabled and moves Home.
    scene.go("other", now, false);
    scene.selection = Selection::Center;
    scene.menu_for_selection(now);
    let hub_rows = scene.menu_rows();
    let set_idx = hub_rows.iter().position(|r| r.item == Item::SetHome).expect("hub menu must include Set as Home");
    assert!(hub_rows[set_idx].why.is_none(), "non-Home hub must enable Set as Home");
    for _ in 0..set_idx {
        scene.menu_key(&Key::Named(NamedKey::ArrowDown), false, false, false, now);
    }
    scene.menu_key(&Key::Named(NamedKey::Enter), false, false, false, now);
    assert_eq!(scene.graph.home_id(), "other", "executing Set as Home on hub must move Home");

    // On list page card (`to-read`): greyed with LIST PAGE.
    let list_mid = scene.cell_of("to-read").expect("to-read card").mid();
    scene.right_click(list_mid.0, list_mid.1, now);
    let list_card_rows = scene.menu_rows();
    let list_set_idx = list_card_rows.iter().position(|r| r.item == Item::SetHome).expect("list card menu must include Set as Home");
    assert!(list_card_rows[list_set_idx].why.is_some());
    assert_eq!(list_card_rows[list_set_idx].tag.as_deref(), Some("LIST PAGE"));

    // On neighbor card (`kid`): `Set as Home` is between Go there and Unlink, and moves Home to `kid`.
    let mid = scene.cell_of("kid").expect("kid card").mid();
    scene.right_click(mid.0, mid.1, now);
    let card_rows = scene.menu_rows();
    assert_eq!(card_rows.first().map(|r| r.words.as_str()), Some("Go there"));
    assert!(card_rows.last().is_some_and(|r| r.words.starts_with("Unlink ")));
    let card_set_idx = card_rows.iter().position(|r| r.item == Item::SetHome).expect("card menu must include Set as Home");
    assert!(card_rows[card_set_idx].why.is_none());
    for _ in 0..card_set_idx {
        scene.menu_key(&Key::Named(NamedKey::ArrowDown), false, false, false, now);
    }
    scene.menu_key(&Key::Named(NamedKey::Enter), false, false, false, now);
    assert_eq!(scene.graph.home_id(), "kid", "executing Set as Home on card must move Home to card");

    // Synthetic Kind::Root: greyed with NOT A PAGE FILE.
    let legacy = make_library("hl-menu-legacy", &[("a", "---\ntitle: A\nparents:\n  - library\n---\n")]);
    let mut legacy_scene = scene_sized(&legacy, 1440.0, 900.0);
    assert_eq!(legacy_scene.focus, graph::ROOT);
    legacy_scene.selection = Selection::Center;
    legacy_scene.menu_for_selection(now);
    let lrows = legacy_scene.menu_rows();
    let lidx = lrows.iter().position(|r| r.item == Item::SetHome).expect("legacy root hub menu must list Set as Home");
    assert!(lrows[lidx].why.is_some());
    assert_eq!(lrows[lidx].tag.as_deref(), Some("NOT A PAGE FILE"));
}

/// Case 7: OpenAPI spec describes `POST /api/v1/pages` `parent` without saying `'library'`.
#[test]
fn openapi_pages_parent_description_does_not_say_library() {
    let spec = delve::serve::openapi::document();
    let desc = spec["paths"]["/api/v1/pages"]["post"]["requestBody"]["content"]["application/json"]["schema"]["properties"]["parent"]["description"]
        .as_str()
        .expect("parent description in OpenAPI spec");
    assert!(!desc.contains("'library'"), "stale OpenAPI parent description: {desc}");
    assert!(desc.contains("Home"), "expected Home in OpenAPI parent description: {desc}");
}

/// R1 contrast fix: `HOME` chip text (`t.bus_parents`) over its linear-light
/// blended chip fill on `t.hub` stays >= 4.5:1 WCAG AA in all 4 built-in themes.
#[test]
fn home_chip_linear_blend_contrast_passes_all_four_themes() {
    let Some(gpu) = gpu() else { return };
    use crate::looks::Style;
    use crate::theme::Palette;

    let srgb_to_lin = |u: u8| -> f32 {
        let c = u as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let lin_lum = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;

    let tmp = make_library("hl-chip-contrast", &[("home", "---\ntitle: Home\nhome: true\n---\n")]);
    let now = Instant::now();
    for (style, palette, label) in [
        (Style::Default, Palette::Dark, "obsidian-dark"),
        (Style::Default, Palette::Light, "obsidian-light"),
        (Style::SiliconRig, Palette::Dark, "silicon-rig-dark"),
        (Style::SiliconRig, Palette::Light, "silicon-rig-light"),
    ] {
        let mut scene = scene_sized(&tmp, 1440.0, 900.0);
        scene.set_style(style);
        scene.set_palette(palette);
        let t = scene.theme.clone();
        let quads = scene.frame(&gpu, now);
        let hub = scene.layout.hub;
        // Find the `HOME` chip fill quad: a translucent `t.bus_parents` fill inside the hub's top eyebrow band.
        let fg_srgb = [t.bus_parents[0] as f32 / 255.0, t.bus_parents[1] as f32 / 255.0, t.bus_parents[2] as f32 / 255.0];
        let fg_lin = [srgb_to_lin(t.bus_parents[0]), srgb_to_lin(t.bus_parents[1]), srgb_to_lin(t.bus_parents[2])];
        let chip_fill = quads
            .iter()
            .find(|q| {
                q.rect[0] >= hub.x && q.rect[1] >= hub.y && q.rect[1] < hub.y + 40.0
                    && q.rect[2] > 20.0 && q.rect[3] >= 14.0 && q.rect[3] <= 24.0
                    && (q.tint[0] - fg_srgb[0]).abs() < 0.02
                    && (q.tint[1] - fg_srgb[1]).abs() < 0.02
                    && (q.tint[2] - fg_srgb[2]).abs() < 0.02
                    && q.tint[3] > 0.0 && q.tint[3] < 0.3
            })
            .unwrap_or_else(|| panic!("{label}: expected translucent HOME chip fill quad"));
        let a = chip_fill.tint[3];
        let bg_lin = [srgb_to_lin(t.hub[0]), srgb_to_lin(t.hub[1]), srgb_to_lin(t.hub[2])];
        let blended = [0, 1, 2].map(|i| fg_lin[i] * a + bg_lin[i] * (1.0 - a));
        let (l1, l2) = (lin_lum(fg_lin), lin_lum(blended));
        let ratio = (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05);
        assert!(ratio >= 4.5, "{label}: HOME chip contrast {ratio:.2}:1 < 4.5:1 (alpha={a})");
    }
}
