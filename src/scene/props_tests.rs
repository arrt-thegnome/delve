//! Unit tests for the inline Properties metadata & source editor (`props.rs`,
//! `props_input.rs`, `props_draw.rs`).

use std::fs;
use std::time::Instant;

use delve::reads::How;
use winit::keyboard::{Key, NamedKey};

use super::*;
use crate::graph::What;
use delve::testdir::TestDir;
use delve_render::shared_gpu::test_gpu as gpu;

fn fixture(name: &str) -> (Scene, TestDir) {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n\n- [[topic]]\n").unwrap();
    fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nchildren:\n  - claim\n  - other\n---\nTopic text.\n").unwrap();
    fs::write(
        dir.join("pages/claim.md"),
        "---\n# top comment\ntitle: Claim\nkind: claim\nlabel: DOCUMENTED\nwhen: 1946\nwhere: New York\nsubjects: [history]\nstops: at Le Bon\nparents:\n  - topic\n---\nClaim body paragraph.\n",
    )
    .unwrap();
    fs::write(dir.join("pages/other.md"), "---\ntitle: Other\nkind: thing\nparents:\n  - topic\n---\nOther body.\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("claim", Instant::now(), false);
    (scene, dir)
}

#[test]
fn all_seven_kinds_write_and_undo_cleanly() {
    let (mut scene, dir) = fixture("props-all-kinds");
    let path = dir.join("pages/claim.md");
    assert!(scene.open_properties());

    for what in [What::Question, What::Hunch, What::Position, What::Work, What::Group, What::Thing, What::Claim] {
        let before = fs::read_to_string(&path).unwrap();
        scene.props_commit_kind(what);
        let after = fs::read_to_string(&path).unwrap();
        assert_eq!(scene.thought().what, what, "graph reloaded with kind {:?}", what);
        if what == What::Question {
            assert!(after.contains("kind: question") && after.contains("state: open"));
            assert!(!after.contains("label:"));
        } else if what == What::Thing {
            assert!(!after.contains("kind:"));
        } else {
            assert!(after.contains(&format!("kind: {}", what.word())), "{after}");
        }
        assert!(after.contains("# top comment") && after.ends_with("Claim body paragraph.\n"));
        scene.undo();
        assert_eq!(fs::read_to_string(&path).unwrap(), before, "undo restores exact bytes for {:?}", what);
    }
}

#[test]
fn tab_cycle_esc_dirty_revert_and_ime_selection_editing() {
    let (mut scene, _dir) = fixture("props-tab-esc-ime");
    let no_paste = || -> Option<String> { None };
    let clip_paste = || -> Option<String> { Some("PASTED".into()) };

    assert!(scene.open_properties());
    assert!(!scene.props_wants_ime(), "Kind chip row does not want IME");

    // Full Tab cycle through all 8 fields and wrap back to Kind.
    for expected in [
        PropsField::When,
        PropsField::Where,
        PropsField::Subjects,
        PropsField::Stops,
        PropsField::Source,
        PropsField::ReadDepth,
        PropsField::AddSource,
        PropsField::Kind,
    ] {
        scene.props_key(&Key::Named(NamedKey::Tab), None, false, false, false, &no_paste);
        assert_eq!(scene.props.as_ref().unwrap().focused, expected);
        assert_eq!(scene.props_wants_ime(), expected.is_text());
    }
    // Shift+Tab cycles backward.
    scene.props_key(&Key::Named(NamedKey::Tab), None, false, true, false, &no_paste);
    assert_eq!(scene.props.as_ref().unwrap().focused, PropsField::AddSource);

    // Move to When (pre-populated with "1946"), test Shift selection + IME replacement + Ctrl+C/X/V.
    scene.props.as_mut().unwrap().focused = PropsField::When;
    assert!(scene.props_wants_ime());
    // Home -> Shift+Right twice selects "19".
    scene.props_key(&Key::Named(NamedKey::Home), None, false, false, false, &no_paste);
    scene.props_key(&Key::Named(NamedKey::ArrowRight), None, false, true, false, &no_paste);
    scene.props_key(&Key::Named(NamedKey::ArrowRight), None, false, true, false, &no_paste);
    scene.props_key(&Key::Character("c".into()), None, true, false, false, &no_paste);
    assert_eq!(scene.copied.as_deref(), Some("19"));

    // IME commit replaces selection "19" with "20" -> "2046".
    assert!(scene.props_ime("20"));
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "2046");

    // Ctrl+A, Ctrl+X cuts "2046", Ctrl+V pastes "PASTED".
    scene.props_key(&Key::Character("a".into()), None, true, false, false, &no_paste);
    scene.props_key(&Key::Character("x".into()), None, true, false, false, &no_paste);
    assert_eq!(scene.copied.as_deref(), Some("2046"));
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "");
    scene.props_key(&Key::Character("v".into()), None, true, false, false, &clip_paste);
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "PASTED");

    // First Esc reverts uncommitted dirty draft back to saved "1946" without closing Properties.
    scene.props_key(&Key::Named(NamedKey::Escape), None, false, false, false, &no_paste);
    assert!(scene.props_open(), "first Esc reverts dirty draft");
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1946");

    // Second Esc closes Properties cleanly when no draft is dirty.
    scene.props_key(&Key::Named(NamedKey::Escape), None, false, false, false, &no_paste);
    assert!(!scene.props_open(), "second Esc closes Properties");
}

#[test]
fn add_source_depth_chips_click_and_undo() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = fixture("props-source-chips");
    let path = dir.join("pages/claim.md");
    let now = Instant::now();
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    // At 1440x900 the drawer caps at 62% of notes_glass and scrolls cleanly to its source row.
    let rect = scene.props.as_ref().unwrap().rect.unwrap();
    if scene.props.as_ref().unwrap().scroll_max > 0.0 {
        assert!(scene.props_scroll_at(rect.x + 12.0, rect.y + 40.0, 10.0));
        scene.frame(&gpu, now);
    }

    for (how, label) in [(How::Full, "full"), (How::Excerpts, "excerpts"), (How::Abstract, "abstract")] {
        let before = fs::read_to_string(&path).unwrap();
        let chip_r = scene
            .props
            .as_ref()
            .unwrap()
            .hits
            .iter()
            .find(|(_, h)| *h == PropsHit::ReadDepth(how))
            .map(|(r, _)| *r)
            .expect("read depth chip hit");
        assert!(scene.props_click(chip_r.x + 4.0, chip_r.y + 4.0));
        scene.props.as_mut().unwrap().source.set_text(format!("Author, Work ({label})"));
        let add_r = scene
            .props
            .as_ref()
            .unwrap()
            .hits
            .iter()
            .find(|(_, h)| *h == PropsHit::AddSource)
            .map(|(r, _)| *r)
            .expect("+ Add hit");
        assert!(scene.props_click(add_r.x + 4.0, add_r.y + 4.0));
        let after = fs::read_to_string(&path).unwrap();
        assert!(after.contains(&format!("Author, Work ({label}) (read: {label})")), "{after}");
        assert!(scene.props.as_ref().unwrap().source.is_empty(), "source box clears after add");
        scene.undo();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        scene.frame(&gpu, now);
    }

    // Close via × button click.
    let close_r = scene
        .props
        .as_ref()
        .unwrap()
        .hits
        .iter()
        .find(|(_, h)| *h == PropsHit::Close)
        .map(|(r, _)| *r)
        .expect("close button hit");
    assert!(scene.props_click(close_r.x + 4.0, close_r.y + 4.0));
    assert!(!scene.props_open());
}

#[test]
fn non_thought_kinds_topic_and_note_refuse_cleanly() {
    let dir = TestDir::new("props-non-thought");
    fs::create_dir_all(dir.join("thoughts")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n\n## Faith\n- [Long note](note.md)\n- [A thought](thoughts/t.md)\n").unwrap();
    fs::write(dir.join("note.md"), "# Long note\n\nPlain body without frontmatter.\n").unwrap();
    fs::write(dir.join("thoughts/t.md"), "---\ntitle: A thought\n---\nText.\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    let now = Instant::now();

    for id in [crate::graph::ROOT, "topic-faith", "note"] {
        scene.go(id, now, false);
        assert!(!scene.open_properties(), "{id} must refuse Properties");
        let msg = scene.said_text().unwrap_or("");
        assert!(msg.contains("Ctrl+Alt+O"), "{id} refusal mentions Ctrl+Alt+O: '{msg}'");
    }
}

#[test]
fn long_text_clipping_and_add_button_reachability_at_small_and_160_scale() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = fixture("props-clip-reach");
    let now = Instant::now();
    let long_180 = "X".repeat(180);

    // 1. At 2548x1402 (100% scale): all 6 rows fit without scrolling and note body remains visible.
    scene.resize(2548.0, 1402.0, 1.0);
    assert!(scene.open_properties());
    {
        let p = scene.props.as_mut().unwrap();
        p.where_place.set_text(&long_180);
        p.stops.set_text(&long_180);
        p.source.set_text(&long_180);
    }
    scene.frame(&gpu, now);
    assert!(scene.drew("thing") && scene.drew("claim") && scene.drew("group"), "all kind chips show their word");
    {
        let p = scene.props.as_ref().unwrap();
        let rect = p.rect.expect("props rect at 2548x1402");
        assert_eq!(p.scroll_max, 0.0, "all 6 rows must fit without scrolling at 2548x1402");
        assert!(p.hits.iter().any(|(_, h)| *h == PropsHit::AddSource), "+ Add active at 2548x1402");
        let first_piece = scene.notes.as_ref().and_then(|n| n.pieces.first()).expect("note prose built");
        let body_y = scene.text_top() + first_piece.y;
        assert!(body_y >= rect.bottom(), "note prose starts below Properties ({body_y} >= {})", rect.bottom());
        assert!(body_y + first_piece.shown.h <= scene.layout.notes.bottom(), "note prose remains visible below Properties");
    }

    // 2. At 560x480 and at 160% UI scale (2548x1402 & 1440x900):
    //    - every quad strictly clipped inside props rect
    //    - scrolling to end leaves + Add button with its hit rect surviving viewport clipping!
    for (w, h, ui_pct) in [(560.0f32, 480.0f32, 100u16), (2548.0, 1402.0, 160), (1440.0, 900.0, 160)] {
        scene.settings.ui_size = ui_pct;
        scene.resize(w, h, 1.0);
        scene.apply_sizes();
        if let Some(p) = scene.props.as_mut() {
            p.scroll = f32::MAX;
        }
        scene.frame(&gpu, now);
        let p = scene.props.as_ref().expect("props stays open");
        let rect = p.rect.expect("props rect recorded");
        let list = p.content_rect.expect("props content rect recorded");
        let add_hit = p.hits.iter().find(|(_, h)| *h == PropsHit::AddSource).map(|(r, _)| *r);
        let add_r = add_hit.unwrap_or_else(|| panic!("+ Add hit must survive viewport clipping at {w}x{h} ui={ui_pct}% (list={list:?}, scroll={}/{})", p.scroll, p.scroll_max));
        assert!(add_r.y >= list.y && add_r.bottom() <= list.bottom(), "+ Add hit {add_r:?} inside list {list:?}");

        // Every quad drawn by the Properties drawer has a clip strictly bounded by `rect`.
        let props_quads = if scene.props_is_floating() {
            // Skip the dimmed full-window modal backdrop veil emitted first by look().modal().
            let all = scene.props_box_quads(&gpu);
            all.into_iter().filter(|q| q.clip.is_some()).collect::<Vec<_>>()
        } else {
            let glass = scene.look().notes_glass(scene.layout.notes);
            scene.props_docked_quads(&gpu, glass).0
        };
        assert!(!props_quads.is_empty(), "Properties must emit quads at {w}x{h} ui={ui_pct}%");
        let s = scene.scale;
        let (rx0, ry0, rx1, ry1) = ((rect.x * s).round(), (rect.y * s).round(), (rect.right() * s).round(), (rect.bottom() * s).round());
        for q in &props_quads {
            let [cx, cy, cw, ch] = q.clip.expect("every Properties quad must carry an explicit clip rect");
            assert!(
                cx >= rx0 - 1.0 && cy >= ry0 - 1.0 && cx + cw <= rx1 + 1.0 && cy + ch <= ry1 + 1.0,
                "Properties quad clip {cx},{cy},{cw},{ch} escaped drawer {rx0}..{rx1}, {ry0}..{ry1} at {w}x{h} ui={ui_pct}%"
            );
        }
        // Drawer itself stays strictly above bottom panel / inside window.
        assert!(rect.bottom() <= scene.layout.panel.y + 1.0, "drawer {rect:?} must not overlap bottom panel {:?}", scene.layout.panel);
    }
}

#[test]
fn unsaved_drafts_survive_saving_another_field_reload_and_esc_or_close_guards_all_boxes() {
    let (mut scene, _dir) = fixture("props-draft-guard");
    assert!(scene.open_properties());
    // Type an unsaved draft into `When` (currently "1946").
    scene.props.as_mut().unwrap().focused = PropsField::When;
    scene.props_key(&Key::Character("a".into()), None, true, false, false, &|| None);
    assert!(scene.props_ime("1955"));
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1955");

    // Edit and commit `Where` (currently "New York" -> "London") — `When`'s unsaved draft must NOT be wiped by reload().
    scene.props.as_mut().unwrap().focused = PropsField::Where;
    scene.props_key(&Key::Character("a".into()), None, true, false, false, &|| None);
    assert!(scene.props_ime("London"));
    scene.props_key(&Key::Named(NamedKey::Enter), None, false, false, false, &|| None);
    assert_eq!(scene.thought().place, "London", "Where committed to disk");
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1955", "dirty When draft must survive saving Where");

    // Background reload() must likewise preserve the dirty `When` draft.
    scene.reload();
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1955", "dirty When draft must survive reload()");

    // Pressing Esc while focus is on clean `Where` must revert dirty `When` instead of silently closing!
    scene.props.as_mut().unwrap().focused = PropsField::Where;
    scene.props_key(&Key::Named(NamedKey::Escape), None, false, false, false, &|| None);
    assert!(scene.props_open(), "first Esc with dirty unfocused field must revert, not close");
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1946", "dirty When reverted to saved value");

    // Clicking × with a dirty draft must also revert first, then close on the second click.
    scene.props.as_mut().unwrap().focused = PropsField::When;
    assert!(scene.props_ime("-draft"));
    scene.props.as_mut().unwrap().rect = Some(Rect::new(0.0, 0.0, 400.0, 300.0));
    scene.props.as_mut().unwrap().hits = vec![(Rect::new(360.0, 4.0, 24.0, 20.0), PropsHit::Close)];
    assert!(scene.props_click(370.0, 14.0));
    assert!(scene.props_open(), "first × click with dirty draft must revert, not discard and close");
    assert_eq!(scene.props.as_ref().unwrap().when.as_str(), "1946");
    assert!(scene.props_click(370.0, 14.0));
    assert!(!scene.props_open(), "second × click with clean fields closes Properties");
}

#[test]
fn guide_and_debrief_close_properties_and_unbound_shortcut_omits_ctrl_i() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = fixture("props-pane-close-unbound");
    let now = Instant::now();
    scene.resize(1440.0, 900.0, 1.0);

    // F1 Guide closes Properties so Properties never steals Guide's keys or IME.
    assert!(scene.open_properties());
    scene.props.as_mut().unwrap().focused = PropsField::When;
    assert!(scene.props_wants_ime());
    scene.open_guide(now);
    assert!(!scene.props_open(), "open_guide must close Properties");
    assert!(!scene.props_wants_ime(), "Properties must not request IME when Guide is open");
    scene.close_guide();

    // Debrief closes Properties cleanly ("topic" is a Kind::Thought with 3 children).
    fs::write(dir.join("pages/third.md"), "---\ntitle: Third\nkind: thing\nparents:\n  - topic\n---\nThird.\n").unwrap();
    scene.reload();
    scene.go("topic", now, false);
    assert!(scene.open_properties());
    scene.shot_debrief("answer", now).expect("debrief opens");
    assert!(!scene.props_open(), "opening Debrief must close Properties");
    scene.close_debrief();
    scene.go("claim", now, false);

    // When core.toggle_properties is explicitly unbound in keymap, neither the hub menu
    // nor the Properties header falls back to a stale "Ctrl+I" hint.
    scene.actions.unbind("core.toggle_properties").expect("unbind core.toggle_properties");
    assert_eq!(scene.actions.key_for("core.toggle_properties"), None);
    let later = now + std::time::Duration::from_secs(5);
    scene.selection = crate::plex::Selection::Center;
    scene.menu_for_selection(later);
    let props_row = scene.menu_rows().into_iter().find(|r| r.item == crate::scene::menu::Item::Properties).expect("Properties menu row");
    assert_eq!(props_row.tag, None, "unbound core.toggle_properties must not show stale Ctrl+I menu tag");
    scene.modal_close(crate::scene::Modal::Menu);

    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(!scene.drew("Ctrl+I / Esc closes"), "unbound core.toggle_properties must not draw stale Ctrl+I header hint");
    assert!(scene.drew("Esc closes"), "unbound header hint still says Esc closes");
}

#[test]
fn forced_scrolling_clips_offscreen_add_button_and_scrollbar_clears_docked_properties() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = fixture("props-scroll-and-bar");
    let now = Instant::now();
    // Write a long body on "claim" so the Reading Pane below docked Properties overflows too.
    let long_body = (0..40).map(|i| format!("Paragraph {i} with enough prose to force notes scrolling.\n\n")).collect::<String>();
    crate::write::set_body(&scene.graph, "claim", &long_body).expect("write long body on claim");
    scene.reload();

    // 1440x700 gives a docked notes pane (~250 px tall) so Properties caps at ~160 px and MUST scroll.
    scene.resize(1440.0, 700.0, 1.0);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    {
        let p = scene.props.as_ref().expect("props open");
        assert!(scene.props_is_docked(), "1440x700 uses docked Properties");
        assert!(p.scroll_max > 0.0, "Properties must overflow and scroll at 1440x700 (scroll_max={})", p.scroll_max);
        assert!(
            !p.hits.iter().any(|(_, h)| *h == PropsHit::AddSource),
            "+ Add must NOT be in active hits while scrolled off bottom at scroll=0"
        );
        assert!(scene.drew("MORE BELOW · WHEEL"), "overflowing Properties draws MORE BELOW · WHEEL at scroll=0");
    }

    // Scroll Properties to end: + Add becomes active inside content_rect and footer switches to MORE ABOVE.
    scene.props.as_mut().unwrap().scroll = f32::MAX;
    scene.frame(&gpu, now);
    let props_bottom = {
        let p = scene.props.as_ref().expect("props open");
        let list = p.content_rect.expect("content_rect");
        let add_r = p.hits.iter().find(|(_, h)| *h == PropsHit::AddSource).map(|(r, _)| *r).expect("+ Add active at :end");
        assert!(add_r.y >= list.y && add_r.bottom() <= list.bottom(), "+ Add {add_r:?} inside {list:?}");
        assert!(scene.drew("MORE ABOVE · WHEEL"), "scrolled-to-end Properties draws MORE ABOVE · WHEEL");
        p.rect.expect("props rect").bottom()
    };

    // Reading Pane scrollbar in the ACTUAL rendered frame() below docked Properties
    // sits right below `props_bottom` (NOT double-offset!) and reaches track bottom at max scroll.
    let find_scrollbar = |quads: &[crate::gpu::Quad], glass: Rect, body_right: f32, s: f32| -> Vec<[f32; 4]> {
        quads
            .iter()
            .filter(|q| {
                q.picture.is_none()
                    && q.segment.is_none()
                    && q.shape[0] > 0.5
                    && q.shape[1] == 0.0
                    && q.rect[2] >= 3.0 * s
                    && q.rect[2] <= 6.0 * s
                    && q.rect[3] >= 20.0 * s
                    && q.rect[0] >= body_right * s
                    && q.rect[0] + q.rect[2] <= glass.right() * s + 0.5
                    && q.rect[1] >= glass.y * s - 0.5
                    && q.rect[1] + q.rect[3] <= glass.bottom() * s + 0.5
            })
            .map(|q| q.rect)
            .collect()
    };
    for (w, h) in [(1440.0f32, 700.0f32), (2548.0, 1402.0)] {
        scene.resize(w, h, 1.0);
        let _ = scene.frame(&gpu, now);
        let pb = scene.props.as_ref().and_then(|p| p.rect).expect("props rect").bottom();
        scene.scroll_notes(100_000.0);
        let quads = scene.frame(&gpu, now);
        let glass = scene.look().notes_glass(scene.layout.notes);
        let (bx, bw) = scene.body_column();
        let s = scene.scale;
        let bars = find_scrollbar(&quads, glass, bx + bw, s);
        assert_eq!(bars.len(), 2, "{w}x{h}: overflowing notes below docked Properties must emit track + thumb in frame(), got {bars:?}");
        let (track, thumb) = (bars[0], bars[1]);
        assert!(track[1] >= pb * s - 1.0, "{w}x{h}: scrollbar track y={} must sit below docked Properties bottom={}", track[1], pb * s);
        assert!(
            track[1] <= (pb + 24.0) * s,
            "{w}x{h}: scrollbar track y={} must sit right below docked Properties bottom={} (no double props_off)",
            track[1],
            pb * s
        );
        assert!(
            ((thumb[1] + thumb[3]) - (track[1] + track[3])).abs() <= 1.5,
            "{w}x{h}: scrollbar thumb bottom must reach track bottom under docked Properties: thumb={thumb:?} track={track:?}"
        );
    }
    let _ = props_bottom;
}

#[test]
fn floating_properties_scrim_blocks_map_hover_right_click_caps_wheel_and_drag() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = fixture("props-floating-scrim");
    let now = Instant::now();
    let long_body = (0..30).map(|i| format!("Line {i} of prose.\n\n")).collect::<String>();
    crate::write::set_body(&scene.graph, "claim", &long_body).expect("write long body");
    scene.reload();

    // 560x480 puts layout.notes.h < 140.0 -> floating Properties modal over the map.
    scene.resize(560.0, 480.0, 1.0);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(scene.props_is_floating(), "560x480 must use floating Properties box");

    // 1. Top-bar cap behind the scrim is blocked (at 1440x900 @ 160% UI scale where top caps draw and Properties floats).
    scene.settings.ui_size = 160;
    scene.resize(1440.0, 900.0, 1.0);
    scene.apply_sizes();
    scene.frame(&gpu, now);
    if scene.props_is_floating() {
        if let Some(top_cap) = scene.caps.iter().find(|c| c.id.bar == crate::scene::caps::Bar::Top).map(|c| c.rect) {
            let (tcx, tcy) = top_cap.mid();
            assert!(scene.cap_at(tcx, tcy).is_none(), "floating Properties scrim must block top-bar cap_at");
            assert!(!scene.pointing(tcx * scene.scale, tcy * scene.scale), "pointing on top bar behind floating scrim must be false");
        }
    }
    scene.settings.ui_size = 100;
    scene.resize(560.0, 480.0, 1.0);
    scene.apply_sizes();
    scene.frame(&gpu, now);
    assert!(scene.props_is_floating(), "560x480 must use floating Properties box");
    let rect = scene.props.as_ref().and_then(|p| p.rect).expect("floating rect");
    let s = scene.scale;

    // 2. Right-clicking on the map/box behind the scrim never opens a context menu.
    let (dcx, dcy) = scene.layout.die.mid();
    scene.right_click(dcx * s, dcy * s, now + std::time::Duration::from_secs(5));
    assert!(!scene.menu_open(), "right-click on floating Properties / scrim must not open map context menu");

    // 3. Hovering a map card behind the scrim does not set scene.hover.
    if let Some((_, cell_r)) = scene.layout.group(crate::plex::Group::Parents).and_then(|g| g.cells.first()) {
        let (cx, cy) = cell_r.mid();
        scene.point_at(cx * s, cy * s);
        assert!(scene.hover.is_none(), "hovering behind floating scrim must not hover hidden map cards");
    }

    // 4. Text drag & wheel on dimmed notes behind the scrim are blocked.
    let (nx, ny) = scene.layout.notes.mid();
    assert!(!scene.text_mouse_down(nx * s, ny * s, now), "text_mouse_down must be blocked under floating scrim");
    scene.notes_scroll = 0.0;
    scene.scroll_at(nx * s, ny * s, 3.0);
    assert_eq!(scene.notes_scroll, 0.0, "wheel behind floating scrim must not scroll hidden notes");

    // 5. Drag-select inside a floating Properties TextInput works even if a hidden button sits behind it.
    let when_hit = scene.props.as_ref().unwrap().input_hits.iter().find(|(f, _)| *f == PropsField::When).map(|(_, g)| *g).expect("When input hit");
    let (wx, wy) = when_hit.rect.mid();
    assert!(scene.input_mouse_down(wx * s, wy * s), "input_mouse_down inside floating Properties must succeed");
    assert!(scene.input_dragging(), "floating Properties input starts drag");
    let _ = rect;
}

#[test]
fn unchanged_kind_or_text_commits_do_not_rewrite_file_or_push_undo() {
    let dir = TestDir::new("props-noop-commit");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n\n- [[q]]\n").unwrap();
    let path = dir.join("pages/q.md");
    let original = "---\ntitle: Open Q\nkind: question\nstate: open\nwas: claim\ndates: 1946\nwhere: New York\nsubjects:\n  - history\nstops: at Le Bon\nparents:\n  - library\n---\nBody.\n";
    fs::write(&path, original).unwrap();

    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("q", Instant::now(), false);
    assert!(scene.open_properties());

    // Enter & Space on unchanged Kind (question) and clicking already-active Kind chip.
    scene.props_key(&Key::Named(NamedKey::Enter), None, false, false, false, &|| None);
    assert_eq!(scene.said_text(), Some("No change"), "Enter on unchanged Kind says No change");
    scene.props_key(&Key::Character(" ".into()), Some(" "), false, false, false, &|| None);
    assert_eq!(scene.said_text(), Some("No change"), "Space on unchanged Kind says No change");
    scene.props.as_mut().unwrap().rect = Some(Rect::new(0.0, 0.0, 400.0, 300.0));
    scene.props.as_mut().unwrap().hits = vec![(Rect::new(10.0, 10.0, 60.0, 20.0), PropsHit::Kind(What::Question))];
    assert!(scene.props_click(20.0, 15.0));
    assert_eq!(scene.said_text(), Some("No change"), "clicking active Kind chip says No change");

    // Enter on unchanged When, Where, Subjects, Stops.
    for field in [PropsField::When, PropsField::Where, PropsField::Subjects, PropsField::Stops] {
        scene.props.as_mut().unwrap().focused = field;
        scene.props_key(&Key::Named(NamedKey::Enter), None, false, false, false, &|| None);
        assert_eq!(scene.said_text(), Some("No change"), "Enter on unchanged {field:?} says No change");
    }

    assert_eq!(fs::read_to_string(&path).unwrap(), original, "unchanged commits must leave file bytes (was:, dates:, block subjects:) untouched");
    assert!(scene.written.is_empty(), "unchanged commits must record nothing in written");
    scene.undo();
    assert_eq!(scene.said_text(), Some("Nothing to undo"), "unchanged commits must push nothing to undo");
}

// ---- The Settles field (step 7.7a) ----

/// A hunch `h`, a crux `c` under question `q`, a plain page `p` and a plain
/// page `ps` with a `settles:` line (`settles` its text, if given).
fn settles_fixture(name: &str, settles: &str) -> (Scene, TestDir) {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n\n- [[q]]\n").unwrap();
    let page = |id: &str, lines: &str| fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
    page("q", "title: Question?\nkind: question\nchildren:\n  - c | crux\n  - h\n  - p\n  - ps\n");
    page("c", "title: Crux?\nkind: question\n");
    page("h", &format!("title: Hunch\nkind: hunch\nstops: at Le Bon\n{}", if settles.is_empty() { String::new() } else { format!("settles: {settles}\n") }));
    page("p", "title: Plain\nstops: at Le Bon\n");
    page("ps", "title: Plain settled\nsettles: a dated record\n");
    let mut scene = Scene::new(dir.to_path_buf());
    scene.resize(1440.0, 900.0, 1.0);
    (scene, dir)
}

fn tab(scene: &mut Scene) {
    scene.props_key(&Key::Named(NamedKey::Tab), None, false, false, false, &|| None);
}

fn enter(scene: &mut Scene) {
    scene.props_key(&Key::Named(NamedKey::Enter), None, false, false, false, &|| None);
}

/// Test 4: on a hunch the Settles field is drawn after Stops; text typed
/// (an IME commit) and saved writes `settles:`; cleared and saved, the line
/// goes.
#[test]
fn settles_field_on_a_hunch_saves_and_clears() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = settles_fixture("props-settles-hunch", "");
    let path = dir.join("pages/h.md");
    let now = Instant::now();
    scene.go("h", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    let drawn = scene.drawn_text();
    let (stops, settles) = (drawn.find("Stops"), drawn.find("Settles"));
    assert!(stops.is_some() && settles > stops, "Settles drawn after Stops: {drawn}");
    scene.props.as_mut().unwrap().focused = PropsField::Stops;
    tab(&mut scene);
    assert!(scene.props_wants_ime(), "the Settles field takes IME commits");
    assert!(scene.props_ime("a letter from Flood"));
    enter(&mut scene);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("stops: at Le Bon\nsettles: a letter from Flood\n"), "{text}");
    // Cleared and saved: the line goes.
    scene.props_key(&Key::Character("a".into()), None, true, false, false, &|| None);
    scene.props_key(&Key::Named(NamedKey::Backspace), None, false, false, false, &|| None);
    enter(&mut scene);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("settles:"), "{text}");
}

/// Test 5: drawn on a crux; not on a plain page (and `Tab` from Stops goes
/// to Source there); drawn with its text on a plain page that has one.
#[test]
fn settles_field_shows_on_a_crux_and_on_a_page_that_has_one() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = settles_fixture("props-crux-where", "");
    let now = Instant::now();
    scene.go("c", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(scene.drew("Settles"), "on a crux: {}", scene.drawn_text());
    scene.close_properties();
    scene.go("p", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(scene.drew("Stops") && !scene.drew("Settles"), "not on a plain page: {}", scene.drawn_text());
    scene.props.as_mut().unwrap().focused = PropsField::Stops;
    tab(&mut scene);
    assert_eq!(scene.props.as_ref().unwrap().focused, PropsField::Source, "Tab skips the field that isn't drawn");
    tab(&mut scene);
    scene.props_key(&Key::Named(NamedKey::Tab), None, false, true, false, &|| None);
    assert_eq!(scene.props.as_ref().unwrap().focused, PropsField::Source);
    scene.props_key(&Key::Named(NamedKey::Tab), None, false, true, false, &|| None);
    assert_eq!(scene.props.as_ref().unwrap().focused, PropsField::Stops, "Shift+Tab skips it too");
    scene.close_properties();
    scene.go("ps", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(scene.drew("Settles") && scene.drew("a dated record"), "on a page with a settles: line: {}", scene.drawn_text());
}

/// Test 6: a plain page made a hunch in the drawer shows the field at
/// once, and `Tab` reaches it.
#[test]
fn settles_field_appears_when_the_kind_becomes_hunch() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = settles_fixture("props-crux-kind", "");
    let now = Instant::now();
    scene.go("p", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    assert!(!scene.drew("Settles"));
    scene.props_commit_kind(What::Hunch);
    scene.frame(&gpu, now);
    assert!(scene.drew("Settles"), "{}", scene.drawn_text());
    scene.props.as_mut().unwrap().focused = PropsField::Stops;
    tab(&mut scene);
    let focused = scene.props.as_ref().unwrap().focused;
    assert!(focused != PropsField::Source && focused.is_text(), "Tab from Stops reaches Settles, not {focused:?}");
}

/// Test 7: a 200-character `settles:` at 560x480: every quad of the drawer
/// stays inside it, and the text is drawn whole (the box clips it) or ends
/// in "…".
#[test]
fn a_long_settles_line_stays_in_its_box() {
    let Some(gpu) = gpu() else { return };
    let long = format!("{} end", "a letter naming the game ".repeat(8)).chars().take(200).collect::<String>();
    assert_eq!(long.chars().count(), 200);
    let (mut scene, _dir) = settles_fixture("props-settles-long", &long);
    let now = Instant::now();
    scene.resize(560.0, 480.0, 1.0);
    scene.go("h", now, false);
    assert!(scene.open_properties());
    scene.frame(&gpu, now);
    let shown = long.trim_end();
    assert!(scene.drew_where(|m| m == shown || (m.ends_with('…') && shown.starts_with(m.trim_end_matches('…')))), "{}", scene.drawn_text());
    let rect = scene.props.as_ref().unwrap().rect.expect("props rect");
    let quads: Vec<_> = if scene.props_is_floating() {
        scene.props_box_quads(&gpu).into_iter().filter(|q| q.clip.is_some()).collect()
    } else {
        let glass = scene.look().notes_glass(scene.layout.notes);
        scene.props_docked_quads(&gpu, glass).0
    };
    assert!(!quads.is_empty());
    let s = scene.scale;
    let (rx0, ry0, rx1, ry1) = ((rect.x * s).round(), (rect.y * s).round(), (rect.right() * s).round(), (rect.bottom() * s).round());
    for q in &quads {
        let [cx, cy, cw, ch] = q.clip.expect("every Properties quad carries a clip");
        assert!(cx >= rx0 - 1.0 && cy >= ry0 - 1.0 && cx + cw <= rx1 + 1.0 && cy + ch <= ry1 + 1.0, "quad clip {cx},{cy},{cw},{ch} escaped {rx0}..{rx1}, {ry0}..{ry1}");
    }
}
