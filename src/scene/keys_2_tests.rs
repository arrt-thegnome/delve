//! Step 9.7c (Keys 2 / K4): split THIS PAGE into PAGE and AI banks.

use std::path::PathBuf;
use std::time::Instant;

use delve::actions::{ActionRegistry, BANK_NAMES};
use delve::plugin::DiscoveryReport;

use super::gpu;
use crate::agents::{Card, RunMode, State};
use crate::scene::bar::{drop_one, without_files_cap, BarGroup, Job, LINEAGE_KEY};
use crate::scene::caps::{test_scene, Bar};
use crate::scene::panel::Lamp;
use crate::scene::{Group, Selection};

fn keys_of(g: &BarGroup) -> Vec<String> {
    g.buttons().map(|b| b.keys[0].clone()).collect()
}

fn actions_of(g: &BarGroup) -> Vec<String> {
    g.buttons().filter_map(|b| b.action.clone()).collect()
}

/// Test 1: Five banks in order across every selection (centre, child, sibling, parent, jump).
#[test]
fn k4_five_banks_in_order_across_selections() {
    assert_eq!(BANK_NAMES, &["page", "move", "ai", "open", "view"]);

    let (mut scene, _dir) = test_scene("k4-five-banks", 2560.0, 1400.0);
    scene.set_deck_expanded(true);
    for sel in [
        Selection::Center,
        Selection::Cell(Group::Children, 0),
        Selection::Cell(Group::Siblings, 0),
        Selection::Cell(Group::Parents, 0),
        Selection::Cell(Group::Jumps, 0),
    ] {
        scene.selection = sel;
        let groups = scene.map_groups();
        let tags: Vec<&str> = groups.iter().map(|g| g.tag.as_str()).collect();
        assert_eq!(tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"], "{sel:?}");
        assert_eq!(groups[0].job, Job::Page, "{sel:?}");
        assert_eq!(groups[1].job, Job::Move, "{sel:?}");
        assert!(
            !matches!(groups[2].job, Job::Page | Job::Move | Job::Open | Job::View | Job::Mode),
            "{sel:?}: AI bank must have its own Job::Ai variant, got {:?}",
            groups[2].job
        );
        assert_eq!(groups[3].job, Job::Open, "{sel:?}");
        assert_eq!(groups[4].job, Job::View, "{sel:?}");
    }
}

/// Test 2: PAGE bank contents (editing caps only, Del/F2 plain first, Ctrl keys after, contextual ^V).
#[test]
fn k4_page_bank_contents_and_hold_paste_link() {
    let (mut scene, _dir) = test_scene("k4-page-bank", 2560.0, 1400.0);
    scene.set_deck_expanded(true);

    let groups = scene.map_groups();
    let page = groups.iter().find(|g| g.tag == "PAGE").expect("PAGE bank present");
    assert_eq!(
        actions_of(page),
        [
            "core.delete",
            "core.rename",
            "core.add",
            "core.write",
            "core.label",
            "core.stance",
            "core.question",
            "core.hold",
        ]
    );
    assert_eq!(
        keys_of(page),
        ["Del", "F2", "Ctrl+N", "Ctrl+E", "Ctrl+L", "Ctrl+;", "Ctrl+/", "Ctrl+C"]
    );
    for ai_id in [
        "core.ask",
        "core.agent",
        "core.expand",
        "core.accept",
        "core.put_back",
        "core.toggle_chat",
        "core.toggle_debrief",
        "core.toggle_runs",
        "core.open_review",
    ] {
        assert!(
            !page.buttons().any(|b| b.action.as_deref() == Some(ai_id)),
            "PAGE must not contain AI action {ai_id}"
        );
    }

    // While holding a page, contextual `paste link` (^V) appears in PAGE.
    scene.hold = Some("claim".into());
    let held_groups = scene.map_groups();
    let held_page = held_groups.iter().find(|g| g.tag == "PAGE").expect("PAGE bank present");
    assert!(
        held_page.buttons().any(|b| b.action.as_deref() == Some("core.drop_held") && b.keys == ["Ctrl+V"]),
        "PAGE must include paste link (^V) while holding"
    );
}

/// Test 3 (map bar): AI bank contents (7 base caps + contextual ^Enter / ^Bksp on proposed page).
#[test]
fn k4_ai_bank_contents_and_contextual_accept_put_back() {
    let (mut scene, _dir) = test_scene("k4-ai-bank", 2560.0, 1400.0);
    scene.set_deck_expanded(true);

    let groups = scene.map_groups();
    let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    assert_eq!(
        actions_of(ai),
        [
            "core.ask",
            "core.agent",
            "core.expand",
            "core.toggle_chat",
            "core.toggle_debrief",
            "core.toggle_runs",
            "core.open_review",
        ]
    );
    assert_eq!(
        keys_of(ai),
        ["?", "/", "Ctrl+Shift+E", "Ctrl+J", "Ctrl+Shift+A", "Ctrl+H", "Ctrl+R"]
    );

    // On an agent-proposed centre page, accept (^Enter) and put back (^Bksp) appear in AI.
    scene.graph.thoughts.get_mut("claim").unwrap().proposed = true;
    let prop_groups = scene.map_groups();
    let prop_ai = prop_groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    let prop_keys = keys_of(prop_ai);
    assert!(prop_keys.contains(&"Ctrl+Enter".to_string()), "AI must show ^Enter on proposed page: {prop_keys:?}");
    assert!(prop_keys.contains(&"Ctrl+Backspace".to_string()), "AI must show ^Bksp on proposed page: {prop_keys:?}");
}

/// Test 4 (map bar): OPEN bank contents (F1 guide, ^G health, ^, settings, optional ^⇧F files).
#[test]
fn k4_open_bank_contents() {
    let (mut scene, _dir) = test_scene("k4-open-bank", 2560.0, 1400.0);
    scene.set_deck_expanded(true);

    let groups = scene.map_groups();
    let open = groups.iter().find(|g| g.tag == "OPEN").expect("OPEN bank present");
    assert_eq!(
        actions_of(open),
        ["core.guide", "core.toggle_health", "core.toggle_settings", "core.toggle_files"]
    );
    assert_eq!(keys_of(open), ["F1", "Ctrl+G", "Ctrl+,", "Ctrl+Shift+F"]);
}

/// Test 5: LOCAL dimming covers AI bank (paid actions dimmed with reason; free actions stay lit).
#[test]
fn k4_local_dimming_covers_ai_bank() {
    let (mut scene, _dir) = test_scene("k4-local-ai", 2560.0, 1400.0);
    scene.settings.local = true;
    scene.board.runs.push(Card {
        id: "1".into(),
        mode: RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Check".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: State::Done,
        doing: String::new(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("Done.".into()),
        cost: None,
    });

    let groups = scene.bar_groups();
    let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    for paid in ["core.ask", "core.agent", "core.expand"] {
        let btn = ai.buttons().find(|b| b.action.as_deref() == Some(paid)).unwrap_or_else(|| panic!("missing {paid}"));
        assert!(btn.dim, "LOCAL must dim {paid} in AI bank");
        assert!(btn.why.is_some(), "LOCAL must attach refusal reason to {paid}");
    }
    for free in ["core.toggle_chat", "core.toggle_debrief", "core.toggle_runs", "core.open_review"] {
        let btn = ai.buttons().find(|b| b.action.as_deref() == Some(free)).unwrap_or_else(|| panic!("missing {free}"));
        assert!(!btn.dim, "LOCAL must keep free action {free} lit in AI bank");
    }
}

/// Test 6: Running-agent lamp stays on `/` and waiting-review lamp stays on `^R` inside AI bank.
#[test]
fn k4_lamps_stay_on_ai_caps() {
    let (mut scene, dir) = test_scene("k4-ai-lamps", 2560.0, 1400.0);
    scene.board.agents.cards.push(Card {
        id: "run-1".into(),
        mode: RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Running".into(),
        focus: "claim".into(),
        started: 100,
        ended: None,
        state: State::Running,
        doing: "reading".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: None,
        cost: None,
    });
    std::fs::write(
        dir.join("pages/agent_note.md"),
        "---\ntitle: Agent Note\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nparents:\n  - claim\n---\nBody.\n",
    )
    .unwrap();
    scene.reload();

    let groups = scene.bar_groups();
    let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    let agent_btn = ai.buttons().find(|b| b.action.as_deref() == Some("core.agent")).expect("/ in AI");
    let review_btn = ai.buttons().find(|b| b.action.as_deref() == Some("core.open_review")).expect("^R in AI");
    assert_eq!(scene.lamp_of(agent_btn), Some(Lamp::Running), "running-agent lamp on / in AI bank");
    assert_eq!(scene.lamp_of(review_btn), Some(Lamp::Waiting), "waiting-review lamp on ^R in AI bank");
}

/// Test 7 (map bar): custom `[bar.banks] ai` overrides the AI bank on the map bar.
#[test]
fn k4_custom_keymap_ai_bank_overrides_map_bar() {
    let (mut scene, _dir) = test_scene("k4-custom-ai-bank", 2560.0, 1400.0);
    let empty = DiscoveryReport { plugins_dir: PathBuf::new(), plugins: Vec::new(), errors: Vec::new() };
    scene.actions = ActionRegistry::from_keymap_str(
        "[bar.banks]\nai = [\"core.open_review\", \"core.ask\"]\n",
        &empty,
    )
    .expect("custom ai bank parses");

    let groups = scene.map_groups();
    let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank present");
    // Plain `?` before Ctrl `^R` (Ctrl keys sort to end of bank).
    assert_eq!(actions_of(ai), ["core.ask", "core.open_review"]);
}

/// Test 9: Fitting at 2560x1400, 2548x1402, 1440x900, and narrow drop order.
#[test]
fn k4_fitting_and_drop_order_five_banks() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    // 2560x1400 and 2548x1402: all 5 banks fit in 1 row with no caps dropped (except optional files/pdf).
    for (w, h) in [(2560.0, 1400.0), (2548.0, 1402.0)] {
        let (mut scene, _dir) = test_scene(&format!("k4-fit-{w}x{h}"), w, h);
        scene.set_deck_expanded(true);
        scene.frame(&gpu, now);

        let tags: Vec<&str> = scene.bar_shown.iter().map(|g| g.tag.as_str()).collect();
        assert_eq!(tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"], "{w}x{h}: all 5 banks shown");
        assert_eq!(
            scene.bar_shown,
            without_files_cap(&scene.bar_groups()),
            "{w}x{h}: no base caps dropped"
        );
        let mut ys: Vec<i32> = scene
            .caps
            .iter()
            .filter(|c| c.id.bar == Bar::Bottom)
            .map(|c| c.rect.y.round() as i32)
            .collect();
        ys.sort();
        ys.dedup();
        assert_eq!(ys.len(), 1, "{w}x{h}: all 5 banks fit in 1 row");
    }

    // 1440x900: VIEW's T and L still show alongside PAGE, MOVE, AI, OPEN.
    let (mut scene, _dir) = test_scene("k4-fit-1440", 1440.0, 900.0);
    scene.set_deck_expanded(true);
    scene.frame(&gpu, now);
    let tags: Vec<&str> = scene.bar_shown.iter().map(|g| g.tag.as_str()).collect();
    assert_eq!(tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"], "1440x900: all 5 banks present");
    let view = scene.bar_shown.iter().find(|g| g.job == Job::View).expect("VIEW shown at 1440x900");
    let view_keys = keys_of(view);
    assert!(
        view_keys.contains(&"T".to_string()) && view_keys.contains(&LINEAGE_KEY.to_string()),
        "1440x900: VIEW keeps T and L, got {view_keys:?}"
    );

    // Narrow drop order by hand:
    // optional extras -> PAGE tail -> AI tail -> OPEN tail down to F1 guide -> VIEW -> remaining OPEN/MOVE.
    let full = scene.bar_groups();
    let full_tags: Vec<&str> = full.iter().map(|g| g.tag.as_str()).collect();
    assert_eq!(full_tags, ["PAGE", "MOVE", "AI", "OPEN", "VIEW"]);

    let mut g = full.clone();
    let mut dropped_banks = Vec::new();
    let len = |gs: &[BarGroup], tag: &str| gs.iter().find(|x| x.tag == tag).map_or(0, |x| x.items.len());
    loop {
        let before: Vec<usize> = full_tags.iter().map(|t| len(&g, t)).collect();
        if !drop_one(&mut g) {
            break;
        }
        let idx = (0..full_tags.len()).find(|&i| len(&g, full_tags[i]) < before[i]).unwrap();
        dropped_banks.push(full_tags[idx]);
    }

    // Optional extras: OPEN files, VIEW N, VIEW V, VIEW B.
    let mut expected: Vec<&str> = vec!["OPEN", "VIEW", "VIEW", "VIEW"];
    // PAGE tail down to 1.
    expected.extend(std::iter::repeat_n("PAGE", full[0].items.len() - 1));
    // AI tail down to 1.
    expected.extend(std::iter::repeat_n("AI", full[2].items.len() - 1));
    // OPEN tail down to F1 guide (1 cap: health and settings drop; files already dropped).
    expected.extend(std::iter::repeat_n("OPEN", full[3].items.len() - 2));
    // VIEW (L, then T and the bank).
    expected.extend(["VIEW", "VIEW"]);
    // MOVE tail down to 1.
    expected.extend(std::iter::repeat_n("MOVE", full[1].items.len() - 1));

    assert_eq!(dropped_banks, expected);
    let remaining_tags: Vec<&str> = g.iter().map(|x| x.tag.as_str()).collect();
    assert_eq!(remaining_tags, ["PAGE", "MOVE", "AI", "OPEN"]);
    for bank in &g {
        assert_eq!(bank.items.len(), 1, "{} keeps at least 1 cap", bank.tag);
    }
    assert_eq!(keys_of(&g[3]), ["F1"], "OPEN keeps F1 guide");
}
