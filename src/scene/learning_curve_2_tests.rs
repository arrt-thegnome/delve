//! Step 9.7d (Learning curve 2): Add box target & role pills, standalone
//! Ctrl+L label picker, and Backspace history vs `-` up-a-level cues.

use std::time::Instant;

use delve::actions::CoreAction;
use delve::testdir::TestDir;
use winit::keyboard::{Key, NamedKey};

use super::tests::gpu;
use super::*;

fn lc2_folder(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("lc2-{name}"));
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(
        dir.join("README.md"),
        "# Research\n\n- [Claim Alpha](thoughts/claim-alpha.md)\n- [Long Title Page](thoughts/long-title.md)\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/claim-alpha.md"),
        "---\ntitle: Claim Alpha\nkind: claim\nlabel: DISPUTED\nparents:\n  - library\nchildren:\n  - child-one | DOCUMENTED\n  - child-exp | influence | exposure\n  - child-inf | influence | inference\n  - child-agent | agent: DISPUTED\n---\nBody of claim alpha.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/long-title.md"),
        "---\ntitle: A Very Long Research Page Title That Must Truncate Cleanly Inside Narrow Dialog Boxes\nkind: claim\nchildren:\n  - child-one\n---\nBody.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/child-one.md"),
        "---\ntitle: Child One\nkind: claim\n---\nChild one body.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/child-exp.md"),
        "---\ntitle: Exposure Target\nkind: claim\n---\nExposure body.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/child-inf.md"),
        "---\ntitle: Inference Target\nkind: claim\n---\nInference body.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("thoughts/child-agent.md"),
        "---\ntitle: Agent Labelled Child\nkind: claim\n---\nAgent child body.\n",
    )
    .unwrap();
    dir
}

fn scene_at(dir: &std::path::Path, focus: &str, w: f32, h: f32) -> Scene {
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.resize(w, h, 1.0);
    scene.go(focus, Instant::now(), false);
    scene
}

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

fn no_paste() -> Option<String> {
    None
}

/// 1. Add box shows target title (`ADD TO ...`), 3 role pills (`Child`, `Parent`, `Jump`),
///    and a role-specific placeholder across 2560x1400, 1440x900, and 560x480,
///    including long-title truncation with `…`.
#[test]
fn add_box_shows_target_title_and_three_role_pills() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("add-pills");
    let now = Instant::now();

    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let mut scene = scene_at(&dir, "claim-alpha", w, h);
        scene.start_add(None);
        scene.frame(&gpu, now);
        let drawn = scene.drawn_text();
        assert!(scene.find_box.is_some(), "{w}x{h}: find_box drawn");
        assert!(
            drawn.contains("ADD TO") && drawn.contains("Claim Alpha"),
            "{w}x{h}: expected target title in Add box, got:\n{drawn}"
        );
        for pill in ["Child", "Parent", "Jump"] {
            assert!(
                scene.drew(pill),
                "{w}x{h}: expected role pill '{pill}' in Add box, got:\n{drawn}"
            );
        }
        assert!(
            scene.drew("Name a new child, or find one to link"),
            "{w}x{h}: expected child-specific placeholder, got:\n{drawn}"
        );

        // Switch to Parent and Jump and verify role-specific placeholders.
        scene.find_key(&named(NamedKey::Tab), None, false, false, false, now, &no_paste);
        scene.frame(&gpu, now);
        assert!(
            scene.drew("Name a new parent, or find one to link"),
            "{w}x{h}: expected parent-specific placeholder, got:\n{}",
            scene.drawn_text()
        );
        scene.find_key(&named(NamedKey::Tab), None, false, false, false, now, &no_paste);
        scene.frame(&gpu, now);
        assert!(
            scene.drew("Name a new jump, or find one to link"),
            "{w}x{h}: expected jump-specific placeholder, got:\n{}",
            scene.drawn_text()
        );
    }

    // Long title truncates cleanly with `…` at narrow 560x480.
    let mut narrow = scene_at(&dir, "long-title", 560.0, 480.0);
    narrow.start_add(None);
    narrow.frame(&gpu, now);
    let drawn = narrow.drawn_text();
    assert!(
        drawn.contains("ADD TO") && drawn.contains('…'),
        "long title should truncate with ellipsis at 560x480:\n{drawn}"
    );
    for pill in ["Child", "Parent", "Jump"] {
        assert!(narrow.drew(pill), "narrow long-title Add box must keep pill '{pill}'");
    }
}

/// 2. Add box role switching: Tab cycles Child -> Parent -> Jump -> Child,
///    Shift+Tab cycles backward Child -> Jump -> Parent -> Child without closing
///    the box or clearing typed text; Enter adds in the newly picked role.
#[test]
fn add_box_role_switching_tab_and_shift_tab() {
    let dir = lc2_folder("add-tab");
    let now = Instant::now();
    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    scene.start_add(None);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Child)));

    // Type text first.
    for ch in "Fresh Idea".chars() {
        let s = ch.to_string();
        scene.find_key(&Key::Character(s.clone().into()), Some(&s), false, false, false, now, &no_paste);
    }
    assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Fresh Idea"));

    // Forward Tab: Child -> Parent -> Jump -> Child
    scene.find_key(&named(NamedKey::Tab), None, false, false, false, now, &no_paste);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Parent)));
    assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Fresh Idea"));

    scene.find_key(&named(NamedKey::Tab), None, false, false, false, now, &no_paste);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Jump)));
    assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Fresh Idea"));

    scene.find_key(&named(NamedKey::Tab), None, false, false, false, now, &no_paste);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Child)));

    // Backward Shift+Tab: Child -> Jump -> Parent -> Child
    scene.find_key(&named(NamedKey::Tab), None, false, true, false, now, &no_paste);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Jump)), "Shift+Tab from Child -> Jump");
    assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Fresh Idea"));

    scene.find_key(&named(NamedKey::Tab), None, false, true, false, now, &no_paste);
    assert_eq!(scene.find_mode(), Some(Mode::Add(Role::Parent)), "Shift+Tab from Jump -> Parent");
    assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Fresh Idea"));

    // Enter adds in Parent role.
    scene.find_key(&named(NamedKey::Enter), None, false, false, false, now, &no_paste);
    assert!(scene.find_mode().is_none(), "Enter closes Add box");
    let parents = scene.graph.neighbours("claim-alpha").parents;
    assert!(
        parents.iter().any(|p| p.id == "fresh-idea"),
        "expected Fresh Idea added as parent, got parents: {:?}",
        parents.iter().map(|p| &p.id).collect::<Vec<_>>()
    );
}

/// 3 & 4 (partial red): shot_menu supports standalone `label-link` and `label-page`
///    and draws LINK LABEL vs PAGE LABEL headers.
#[test]
fn shot_menu_supports_standalone_label_picker_modes() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("shot-menu-label");
    let now = Instant::now();

    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    scene.shot_menu("label-link", now).expect("shot_menu label-link");
    assert!(scene.modal_is_open(Modal::Menu));
    scene.frame(&gpu, now);
    assert!(
        scene.drawn_text().contains("LINK LABEL"),
        "label-link should draw LINK LABEL header:\n{}",
        scene.drawn_text()
    );

    scene.shot_menu("label-page", now).expect("shot_menu label-page");
    assert!(scene.modal_is_open(Modal::Menu));
    scene.frame(&gpu, now);
    assert!(
        scene.drawn_text().contains("PAGE LABEL"),
        "label-page should draw PAGE LABEL header:\n{}",
        scene.drawn_text()
    );
}

/// 7. Top bar separates depth from history back, and Button::Out covers only the history segment.
#[test]
fn top_bar_separates_depth_from_history_and_scopes_button_out() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("top-bar");
    let now = Instant::now();

    // Depth > 0 with no history: unchanged "{levels} level in" and no Button::Out.
    let mut no_hist = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    no_hist.frame(&gpu, now);
    assert!(no_hist.drew("1 level in"), "depth drawn without history:\n{}", no_hist.drawn_text());
    assert!(
        !no_hist.buttons.iter().any(|(_, b)| *b == Button::Out),
        "no Button::Out when history is empty"
    );

    // Depth > 0 with history: separate depth segment + "Bksp history: ..." and Button::Out only on history.
    let mut with_hist = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    with_hist.go("child-one", now, true);
    with_hist.frame(&gpu, now);
    let drawn = with_hist.drawn_text();
    assert!(drawn.contains("2 levels in"), "depth segment drawn:\n{drawn}");
    assert!(drawn.contains("Bksp history: Claim Alpha"), "history segment drawn:\n{drawn}");
    let out_rect = with_hist
        .buttons
        .iter()
        .find(|(_, b)| *b == Button::Out)
        .map(|(r, _)| *r)
        .expect("Button::Out present when back.is_some()");
    // Depth icon starts well to the left of the history segment; Button::Out must not cover it.
    let depth_text_end_estimate = out_rect.x;
    assert!(
        depth_text_end_estimate > 220.0,
        "Button::Out rect {out_rect:?} should start after DELVE + library chip + depth segment"
    );
    // Width of Button::Out should match the history segment only (not include the depth segment).
    assert!(
        out_rect.w < 260.0,
        "Button::Out rect {out_rect:?} looks too wide (likely still covers depth segment)"
    );

    // Small window keeps compact "⌫ {back}" (truncated if narrow).
    let mut small = scene_at(&dir, "claim-alpha", 560.0, 480.0);
    small.go("child-one", now, true);
    small.frame(&gpu, now);
    let small_drawn = small.drawn_text();
    assert!(
        small_drawn.contains("⌫ Claim"),
        "small window keeps compact history cue:\n{small_drawn}"
    );
}

/// 8. Empty-history Backspace cue, CoreAction::Back bar dim reason, and Command Palette labels.
#[test]
fn empty_history_backspace_cue_and_command_palette_labels() {
    let dir = lc2_folder("back-cues");
    let now = Instant::now();

    // On a page with can_go_up() and empty history:
    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    assert!(scene.can_go_up());
    scene.back(now);
    assert_eq!(scene.focus, "claim-alpha");
    assert_eq!(
        scene.said.as_ref().map(|s| s.text.as_str()),
        Some("No visit history yet; press − to climb up a level")
    );

    // On root (!can_go_up()) with empty history:
    let mut at_root = scene_at(&dir, graph::ROOT, 1440.0, 900.0);
    assert!(!at_root.can_go_up());
    at_root.back(now);
    assert_eq!(at_root.focus, graph::ROOT);
    assert_eq!(
        at_root.said.as_ref().map(|s| s.text.as_str()),
        Some("No visit history to go back to yet")
    );

    // CoreAction::Back bar dim reason names history and −:
    let back_btn = scene.map_button_raw("core.back").expect("core.back button");
    assert!(back_btn.dim);
    assert_eq!(
        back_btn.why.as_deref(),
        Some("No visit history to go back to yet (− climbs up a level)")
    );
    assert_eq!(back_btn.word, "back", "keep map bar cap word short");
    let up_btn = scene.map_button_raw("core.level_up").expect("core.level_up button");
    assert_eq!(up_btn.word, "up", "keep map bar cap word short");

    // Command Palette labels and search matching:
    assert_eq!(CoreAction::Back.label(), "back in history");
    assert_eq!(CoreAction::LevelUp.label(), "up a level (parent)");
    assert_eq!(CoreAction::LevelDown.label(), "down a level");

    let hist_hits = scene.find_results_for(Mode::Commands { from_find: false }, "history");
    assert!(
        hist_hits.iter().any(|(id, _)| id == "core.back"),
        "Command Palette 'history' should match core.back, got: {hist_hits:?}"
    );
    let parent_hits = scene.find_results_for(Mode::Commands { from_find: false }, "parent");
    assert!(
        parent_hits.iter().any(|(id, _)| id == "core.level_up"),
        "Command Palette 'parent' should match core.level_up, got: {parent_hits:?}"
    );
    let level_hits = scene.find_results_for(Mode::Commands { from_find: false }, "level");
    assert!(
        level_hits.iter().any(|(id, _)| id == "core.level_up"),
        "Command Palette 'level' should match core.level_up, got: {level_hits:?}"
    );
}

/// 2b. Clicking each Add box role pill (`Button::AddRole`) switches `Mode::Add(role)`
///     without closing the box or clearing typed text, and `pointing()` returns true over pills.
#[test]
fn add_box_role_pill_clicks_switch_role_and_keep_text() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("add-pill-click");
    let now = Instant::now();
    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);
    scene.start_add(None);
    for ch in "Clickable Idea".chars() {
        let s = ch.to_string();
        scene.find_key(&Key::Character(s.clone().into()), Some(&s), false, false, false, now, &no_paste);
    }
    scene.frame(&gpu, now);

    for role in [Role::Parent, Role::Jump, Role::Child] {
        let pill_rect = scene
            .buttons
            .iter()
            .find(|(_, b)| *b == Button::AddRole(role))
            .map(|(r, _)| *r)
            .unwrap_or_else(|| panic!("missing Button::AddRole({role:?})"));
        let (mx, my) = pill_rect.mid();
        assert!(scene.pointing(mx, my), "hand cursor over {role:?} pill");
        scene.click(mx, my, now);
        assert_eq!(scene.find_mode(), Some(Mode::Add(role)), "click switched to {role:?}");
        assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Clickable Idea"), "typed text preserved");
        scene.frame(&gpu, now);
    }

    // Click Jump and press Enter -> adds as jump.
    let jump_mid = scene.buttons.iter().find(|(_, b)| *b == Button::AddRole(Role::Jump)).unwrap().0.mid();
    scene.click(jump_mid.0, jump_mid.1, now);
    scene.find_key(&named(NamedKey::Enter), None, false, false, false, now, &no_paste);
    assert!(scene.find_mode().is_none());
    let jumps = scene.graph.neighbours("claim-alpha").jumps;
    assert!(
        jumps.iter().any(|p| p.id == "clickable-idea"),
        "expected Jump added, got jumps: {:?}",
        jumps.iter().map(|p| &p.id).collect::<Vec<_>>()
    );
}

/// 3. `Ctrl+L` opens standalone label picker without writing; Esc, outside click,
///    or `Ctrl+L` again closes it with nothing written.
#[test]
fn ctrl_l_opens_label_picker_without_writing_and_closes_cleanly() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("picker-open-close");
    let now = Instant::now();
    let before = std::fs::read_to_string(dir.join("thoughts/claim-alpha.md")).unwrap();
    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);

    // On centre (label: DISPUTED -> row index 1):
    scene.toggle_label_picker(now);
    assert!(scene.modal_is_open(Modal::Menu));
    assert_eq!(scene.menu.as_ref().map(|m| (m.label_only, m.chosen)), Some((true, 1)));
    assert!(scene.undo.is_empty());
    assert_eq!(std::fs::read_to_string(dir.join("thoughts/claim-alpha.md")).unwrap(), before);
    assert_eq!(scene.modal_first_hints(), Some(("LABEL", "↑↓ choose · 1 2 3 4 pick · Enter sets it · Esc closes".into())));
    let groups = scene.bar_groups();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].tag, "LABEL");
    let btns: Vec<(Vec<&str>, &str)> = groups[0]
        .items
        .iter()
        .filter_map(|item| match item {
            super::bar::Item::Btn(b) => Some((b.keys.iter().map(String::as_str).collect(), b.word.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        btns,
        vec![
            (vec!["↑", "↓"], "choose"),
            (vec!["1", "2", "3", "4"], "pick"),
            (vec!["Enter"], "sets it"),
            (vec!["Esc"], "closes"),
        ],
        "LABEL bar must emit separate ↑↓, 1-4, Enter, Esc caps with no dangling 'or '"
    );

    // Alt+1 must not fire digit pick and Ctrl+Alt+L must not falsely toggle closed.
    assert!(scene.modal_first_key(&Key::Character("1".into()), false, false, true, now));
    assert!(scene.modal_is_open(Modal::Menu), "Alt+1 must not pick or close");
    assert_eq!(scene.thought().label, Label::Disputed);
    assert!(scene.modal_first_key(&Key::Character("l".into()), true, false, true, now));
    assert!(scene.modal_is_open(Modal::Menu), "Ctrl+Alt+L must not toggle closed when bound to Ctrl+L");

    // Esc closes without writing.
    assert!(scene.modal_first_key(&named(NamedKey::Escape), false, false, false, now));
    assert!(!scene.modal_is_open(Modal::Menu));
    assert!(scene.undo.is_empty());

    // Ctrl+L again opens, then Ctrl+L toggles closed without writing.
    scene.toggle_label_picker(now);
    assert!(scene.modal_is_open(Modal::Menu));
    assert!(scene.modal_first_key(&Key::Character("l".into()), true, false, false, now));
    assert!(!scene.modal_is_open(Modal::Menu));
    assert!(scene.undo.is_empty());

    // On a child card (DOCUMENTED -> row index 0), outside click closes without writing.
    assert!(scene.select(Group::Children, "child-one"));
    scene.toggle_label_picker(now);
    assert!(scene.modal_is_open(Modal::Menu));
    assert_eq!(scene.menu.as_ref().map(|m| (m.label_only, m.chosen)), Some((true, 0)));
    scene.frame(&gpu, now);
    scene.click(2.0, 2.0, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    assert!(scene.undo.is_empty());
    assert_eq!(std::fs::read_to_string(dir.join("thoughts/claim-alpha.md")).unwrap(), before);
}

/// 4. Standalone label picker header says PAGE LABEL vs LINK LABEL clearly,
///    fitted inside the box at 2560x1400 and 560x480 even with a long title.
#[test]
fn label_picker_header_says_page_vs_link_clearly() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("picker-headers");
    let now = Instant::now();

    for (w, h) in [(2560.0, 1400.0), (560.0, 480.0)] {
        let mut scene = scene_at(&dir, "long-title", w, h);
        scene.toggle_label_picker(now);
        scene.frame(&gpu, now);
        let drawn = scene.drawn_text();
        assert!(drawn.contains("PAGE LABEL"), "{w}x{h}: expected PAGE LABEL:\n{drawn}");
        assert!(drawn.contains('…'), "{w}x{h}: long page title truncated with ellipsis:\n{drawn}");
        let placed = scene.menu_placed().expect("placed");
        assert!(placed.main.x >= 0.0 && placed.main.right() <= w && placed.main.y >= 0.0 && placed.main.bottom() <= h);

        // Close and open on child link.
        scene.modal_first_key(&named(NamedKey::Escape), false, false, false, now);
        assert!(scene.select(Group::Children, "child-one"));
        scene.toggle_label_picker(now);
        scene.frame(&gpu, now);
        let link_drawn = scene.drawn_text();
        assert!(
            link_drawn.contains("LINK LABEL") && link_drawn.contains("Child One"),
            "{w}x{h}: expected LINK LABEL · Child One:\n{link_drawn}"
        );
        let link_placed = scene.menu_placed().expect("placed");
        assert!(link_placed.main.x >= 0.0 && link_placed.main.right() <= w && link_placed.main.y >= 0.0 && link_placed.main.bottom() <= h);
    }
}

/// 5. Standalone label picker picks via ↑↓+Enter, 1–4, and mouse click (centre & link),
///    skips no-op undo when picking already-active user label, and confirms AGENT'S label.
#[test]
fn label_picker_picks_via_arrows_digits_and_click() {
    let Some(gpu) = gpu() else { return };
    let dir = lc2_folder("picker-pick");
    let now = Instant::now();
    let mut scene = scene_at(&dir, "claim-alpha", 1440.0, 900.0);

    // Centre: pick DOCUMENTED via digit '1'.
    scene.toggle_label_picker(now);
    scene.modal_first_key(&Key::Character("1".into()), false, false, false, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    assert_eq!(scene.thought().label, Label::Documented);
    assert_eq!(scene.undo.len(), 1);
    assert!(scene.last_change.as_deref().is_some_and(|s| s.contains("DOCUMENTED")));

    // Centre: picking already-active non-agent DOCUMENTED is a clean no-op (no undo entry).
    scene.toggle_label_picker(now);
    scene.modal_first_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    assert_eq!(scene.undo.len(), 1, "no-op pick must not push an undo entry");

    // Centre: pick No label via ↓ ↓ ↓ + Enter.
    scene.toggle_label_picker(now);
    for _ in 0..3 {
        scene.modal_first_key(&named(NamedKey::ArrowDown), false, false, false, now);
    }
    scene.modal_first_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    assert_eq!(scene.thought().label, Label::None);
    assert_eq!(scene.undo.len(), 2);

    // Link (child-one, currently DOCUMENTED): click row 2 (FALSE).
    assert!(scene.select(Group::Children, "child-one"));
    scene.toggle_label_picker(now);
    scene.frame(&gpu, now);
    let false_mid = scene.menu_placed().unwrap().rows[2].mid();
    scene.click(false_mid.0, false_mid.1, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    let child_one = scene.list(Group::Children).iter().find(|n| n.id == "child-one").unwrap();
    assert_eq!(child_one.label, Label::False);
    assert_eq!(scene.undo.len(), 3);

    // Link with AGENT'S DISPUTED (child-agent): pressing Enter confirms it as user's own.
    assert!(scene.select(Group::Children, "child-agent"));
    scene.toggle_label_picker(now);
    assert_eq!(scene.menu.as_ref().map(|m| m.chosen), Some(1));
    scene.modal_first_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.modal_is_open(Modal::Menu));
    let agent_child = scene.list(Group::Children).iter().find(|n| n.id == "child-agent").unwrap();
    assert_eq!(agent_child.label, Label::Disputed);
    assert!(!agent_child.label_by_agent, "confirming AGENT'S label makes it the user's own");
    assert_eq!(scene.undo.len(), 4);
}

/// 6. Label picker refuses invalid targets before opening, and dims DOCUMENTED
///    on exposure/inference links without silently writing DISPUTED.
#[test]
fn label_picker_refuses_invalid_targets_and_blocks_documented_on_exposure_inference() {
    let Some(gpu) = gpu() else { return };
    let dir = TestDir::new("lc2-refusals");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::create_dir_all(dir.join("notes")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("notes/long-note.md"), "# A Long Note\nBody.\n").unwrap();
    std::fs::write(
        dir.join("thoughts/q.md"),
        "---\ntitle: Open Q\nkind: question\nstate: open\nchildren:\n  - crux-a | crux\n  - sib-a\n  - sib-b\n---\n",
    )
    .unwrap();
    std::fs::write(dir.join("thoughts/crux-a.md"), "---\ntitle: Crux A\nkind: question\nstate: open\n---\n").unwrap();
    std::fs::write(
        dir.join("thoughts/sib-a.md"),
        "---\ntitle: Sib A\nchildren:\n  - exp-c | influence | exposure\n  - inf-c | influence | inference\n---\n",
    )
    .unwrap();
    std::fs::write(dir.join("thoughts/sib-b.md"), "---\ntitle: Sib B\n---\n").unwrap();
    std::fs::write(dir.join("thoughts/exp-c.md"), "---\ntitle: Exp C\n---\n").unwrap();
    std::fs::write(dir.join("thoughts/inf-c.md"), "---\ntitle: Inf C\n---\n").unwrap();
    let now = Instant::now();

    // Root (README) refuses:
    let mut root_s = scene_at(&dir, graph::ROOT, 1440.0, 900.0);
    root_s.toggle_label_picker(now);
    assert!(!root_s.modal_is_open(Modal::Menu));
    assert!(root_s.said.as_ref().is_some_and(|s| s.error));

    // Long note refuses:
    let mut note_s = scene_at(&dir, "long-note", 1440.0, 900.0);
    note_s.toggle_label_picker(now);
    assert!(!note_s.modal_is_open(Modal::Menu));
    assert!(note_s.said.as_ref().is_some_and(|s| s.error));

    // Question centre refuses:
    let mut q_s = scene_at(&dir, "q", 1440.0, 900.0);
    q_s.toggle_label_picker(now);
    assert!(!q_s.modal_is_open(Modal::Menu));
    assert!(q_s.said.as_ref().is_some_and(|s| s.error && s.text.contains("question")));

    // Crux link refuses:
    assert!(q_s.select(Group::Children, "crux-a"), "crux-a must appear in Open Q's children");
    q_s.said = None;
    q_s.toggle_label_picker(now);
    assert!(!q_s.modal_is_open(Modal::Menu), "crux link must not open label picker");
    assert!(q_s.said.as_ref().is_some_and(|s| s.error), "crux link must report refusal");

    // Sibling refuses:
    let mut sib_s = scene_at(&dir, "sib-a", 1440.0, 900.0);
    assert!(sib_s.select(Group::Siblings, "sib-b"));
    sib_s.toggle_label_picker(now);
    assert!(!sib_s.modal_is_open(Modal::Menu));
    assert!(sib_s.said.as_ref().is_some_and(|s| s.error && s.text.contains("siblings")));

    // Fold of agent pages refuses (> LONG_BUS = 9 children triggers fold cell at end):
    let mut folded_children = String::new();
    for i in 1..=10 {
        let id = format!("ag-{i}");
        folded_children.push_str(&format!("  - {id}\n"));
        std::fs::write(
            dir.join(format!("thoughts/{id}.md")),
            format!("---\ntitle: Agent {i}\nfrom: agent\n---\n"),
        )
        .unwrap();
    }
    std::fs::write(
        dir.join("thoughts/folded.md"),
        format!("---\ntitle: Folded Host\nchildren:\n{folded_children}---\n"),
    )
    .unwrap();
    let mut fold_s = scene_at(&dir, "folded", 1440.0, 900.0);
    let fold_idx = fold_s
        .list(Group::Children)
        .iter()
        .position(|n| n.id == super::fold::FOLD_ID)
        .expect("10 agent children must produce a fold cell");
    fold_s.selection = Selection::Cell(Group::Children, fold_idx);
    assert!(fold_s.fold_selected(), "fold cell must be selected");
    fold_s.said = None;
    fold_s.toggle_label_picker(now);
    assert!(!fold_s.modal_is_open(Modal::Menu), "fold cell must not open label picker");
    assert!(fold_s.said.as_ref().is_some_and(|s| s.error), "fold cell must report refusal");

    // Exposure & inference links: picker opens, DOCUMENTED is blocked; digit '1',
    // Enter on row 0, and clicking row 0 all report documented_refusal and keep
    // the picker open without silently writing DISPUTED.
    for (child_id, tag, reason_part) in [
        ("exp-c", "NOT ON EXPOSURE", "exposure link can't be DOCUMENTED"),
        ("inf-c", "NOT ON INFERENCE", "inference link can't be DOCUMENTED"),
    ] {
        let before = std::fs::read_to_string(dir.join("thoughts/sib-a.md")).unwrap();
        assert!(sib_s.select(Group::Children, child_id));
        sib_s.toggle_label_picker(now);
        assert!(sib_s.modal_is_open(Modal::Menu));
        sib_s.frame(&gpu, now);
        assert!(sib_s.drew(tag), "expected '{tag}' on {child_id}:\n{}", sib_s.drawn_text());

        // 1) Digit '1':
        sib_s.said = None;
        sib_s.modal_first_key(&Key::Character("1".into()), false, false, false, now);
        assert!(sib_s.modal_is_open(Modal::Menu), "picker stays open on digit '1' refusal");
        assert!(
            sib_s.said.as_ref().is_some_and(|s| s.error && s.text.contains(reason_part)),
            "digit '1' expected documented_refusal reason, got: {:?}",
            sib_s.said.as_ref().map(|s| &s.text)
        );
        assert_eq!(std::fs::read_to_string(dir.join("thoughts/sib-a.md")).unwrap(), before);

        // 2) ArrowUp to row 0 + Enter:
        for _ in 0..4 {
            sib_s.modal_first_key(&named(NamedKey::ArrowUp), false, false, false, now);
        }
        assert_eq!(sib_s.menu.as_ref().map(|m| m.chosen), Some(0));
        sib_s.said = None;
        sib_s.modal_first_key(&named(NamedKey::Enter), false, false, false, now);
        assert!(sib_s.modal_is_open(Modal::Menu), "picker stays open on Enter row 0 refusal");
        assert!(
            sib_s.said.as_ref().is_some_and(|s| s.error && s.text.contains(reason_part)),
            "Enter row 0 expected documented_refusal reason, got: {:?}",
            sib_s.said.as_ref().map(|s| &s.text)
        );
        assert_eq!(std::fs::read_to_string(dir.join("thoughts/sib-a.md")).unwrap(), before);

        // 3) Mouse click on row 0:
        let doc_mid = sib_s.menu_placed().expect("placed").rows[0].mid();
        sib_s.said = None;
        sib_s.click(doc_mid.0, doc_mid.1, now);
        assert!(sib_s.modal_is_open(Modal::Menu), "picker stays open on click row 0 refusal");
        assert!(
            sib_s.said.as_ref().is_some_and(|s| s.error && s.text.contains(reason_part)),
            "click row 0 expected documented_refusal reason, got: {:?}",
            sib_s.said.as_ref().map(|s| &s.text)
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("thoughts/sib-a.md")).unwrap(),
            before,
            "must not silently write DISPUTED"
        );
        sib_s.modal_first_key(&named(NamedKey::Escape), false, false, false, now);
    }
}

/// 9. Contrast (>= 4.5:1 text, >= 3:1 pill borders) across Default & Silicon rig dark/light.
#[test]
fn add_role_pills_and_label_picker_meet_contrast_floor() {
    use crate::theme::{contrast, Palette};
    let reg = crate::themes::Registry::built_in();
    let mut all = vec![Palette::Dark.theme(), Palette::Light.theme()];
    for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
        all.push(reg.get(name).expect("built-in theme").theme.clone().expect("theme parses"));
    }
    for t in all {
        // Add role pills:
        assert!(contrast(t.ink_bright, t.raised) >= 4.5, "{}: active pill text", t.name);
        assert!(contrast(t.focus, t.bench) >= 3.0, "{}: active pill border on bench", t.name);
        assert!(contrast(t.ink, t.cell) >= 4.5, "{}: inactive pill text", t.name);
        assert!(contrast(t.cell_edge, t.bench) >= 3.0, "{}: inactive pill border on bench", t.name);
        assert!(contrast(t.ink2, t.bench) >= 4.5, "{}: Tab hint on bench", t.name);
        // Standalone label picker:
        for ground in [t.bench, t.raised] {
            assert!(contrast(t.ink2, ground) >= 4.5, "{}: picker header/digits/ON on ground", t.name);
            assert!(contrast(t.ink, ground) >= 4.5, "{}: picker No label on ground", t.name);
            assert!(contrast(t.documented, ground) >= 4.5, "{}: picker DOCUMENTED", t.name);
            assert!(contrast(t.disputed, ground) >= 4.5, "{}: picker DISPUTED", t.name);
            assert!(contrast(t.false_, ground) >= 4.5, "{}: picker FALSE", t.name);
            assert!(contrast(t.agent, ground) >= 4.5, "{}: picker AGENT'S", t.name);
        }
    }
}
