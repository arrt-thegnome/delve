use super::*;
use crate::looks::Shape;

#[test]
fn bar_keys_centre_their_word_and_key() {
    assert!(DefaultLook.key_words().centred, "the bottom bar's caps centre their word and key");
}

fn obsidian_ctx(connectors: Connectors, dot_grid: bool) -> Ctx {
    let mut t = crate::themes::built_in_obsidian(Palette::Dark);
    t.shape = Shape { connectors, connector_width: 1.25, corner_radius: 8.0, dot_grid };
    Ctx::new(t, 1.0)
}

#[test]
fn curved_and_orthogonal_bus_draw_distinct_geometry() {
    let path = [[100.0, 100.0], [100.0, 180.0], [260.0, 180.0], [260.0, 260.0]];
    let c_curved = obsidian_ctx(Connectors::Curved, true);
    let c_ortho = obsidian_ctx(Connectors::Orthogonal, true);
    let curved = DefaultLook.bus(&c_curved, &path, 3.0, c_curved.t.bus_beside);
    let ortho = DefaultLook.bus(&c_ortho, &path, 3.0, c_ortho.t.bus_beside);

    assert!(curved.len() >= 10, "curved bus should produce smooth multi-segment quads, got {}", curved.len());
    assert!(ortho.len() >= 5, "orthogonal bus with rounded elbows should produce multiple segments, got {}", ortho.len());

    let seg_coords = |quads: &[Quad]| -> Vec<([i32; 2], [i32; 2])> {
        quads
            .iter()
            .filter_map(|q| q.segment.map(|s| ([s.from[0].round() as i32, s.from[1].round() as i32], [s.to[0].round() as i32, s.to[1].round() as i32])))
            .collect()
    };
    assert_ne!(seg_coords(&curved), seg_coords(&ortho), "curved and orthogonal buses must draw distinct geometry");
    // Curved path sweeps smoothly through the middle (not flat horizontal y=180 run).
    let flat_mid_curved = curved.iter().filter_map(|q| q.segment).filter(|s| (s.from[1] - 180.0).abs() < 0.5 && (s.to[1] - 180.0).abs() < 0.5).count();
    let flat_mid_ortho = ortho.iter().filter_map(|q| q.segment).filter(|s| (s.from[1] - 180.0).abs() < 0.5 && (s.to[1] - 180.0).abs() < 0.5).count();
    assert_eq!(flat_mid_curved, 0, "curved S-bend should not have a flat horizontal elbow segment");
    assert!(flat_mid_ortho >= 1, "orthogonal path should have a horizontal elbow segment");
}

#[test]
fn curved_and_orthogonal_trace_differ_and_every_trace_variant_is_structurally_distinct() {
    let from = [50.0, 50.0];
    let to = [170.0, 140.0];
    let metal = obsidian_ctx(Connectors::Curved, true).t.bus_children;

    for connectors in [Connectors::Curved, Connectors::Orthogonal] {
        let c = obsidian_ctx(connectors, true);
        let doc = DefaultLook.trace(&c, from, to, Trace::Documented(2), metal);
        let disp = DefaultLook.trace(&c, from, to, Trace::Disputed, metal);
        let fls = DefaultLook.trace(&c, from, to, Trace::False, metal);
        let none = DefaultLook.trace(&c, from, to, Trace::None, metal);
        let agent = DefaultLook.trace(&c, from, to, Trace::Agent, metal);

        // Every variant draws non-empty quads.
        for (name, q) in [("doc", &doc), ("disp", &disp), ("false", &fls), ("none", &none), ("agent", &agent)] {
            assert!(!q.is_empty(), "{connectors:?} {name} must draw quads");
        }

        // Documented: solid segments + circular source dots (2 sources -> 4 non-segment circle quads).
        assert!(doc.iter().filter_map(|q| q.segment).all(|s| s.stroke.dash.is_none()), "{connectors:?} documented is solid");
        assert_eq!(doc.iter().filter(|q| q.segment.is_none()).count(), 4, "{connectors:?} documented(2) has 2 ringed source dots");

        // Disputed: dashed segments + solid diamond marker segments.
        let disp_dashed = disp.iter().filter_map(|q| q.segment).filter(|s| s.stroke.dash.is_some()).count();
        let disp_solid = disp.iter().filter_map(|q| q.segment).filter(|s| s.stroke.dash.is_none()).count();
        assert!(disp_dashed > 0 && disp_solid == 4, "{connectors:?} disputed has dashed line + 4-edge diamond");

        // False: broken solid segments + 2 cross slashes, no non-segment circles.
        assert!(fls.iter().filter_map(|q| q.segment).all(|s| s.stroke.dash.is_none()), "{connectors:?} false is solid broken segments");
        assert_eq!(fls.iter().filter(|q| q.segment.is_none()).count(), 0);

        // None: dotted/dashed segments only, no extra markers.
        assert!(none.iter().filter_map(|q| q.segment).all(|s| s.stroke.dash.is_some()), "{connectors:?} none is dashed");
        assert_eq!(none.iter().filter(|q| q.segment.is_none()).count(), 0, "{connectors:?} none has no dot markers");

        // Agent: dashed segments + hollow ring marker (2 circle quads at midpoint).
        assert!(agent.iter().filter_map(|q| q.segment).all(|s| s.stroke.dash.is_some()), "{connectors:?} agent is dashed");
        assert_eq!(agent.iter().filter(|q| q.segment.is_none()).count(), 2, "{connectors:?} agent has hollow ring marker");
    }

    // Diagonal trace geometry differs between Curved and Orthogonal.
    let tc = DefaultLook.trace(&obsidian_ctx(Connectors::Curved, true), from, to, Trace::None, metal);
    let to_ = DefaultLook.trace(&obsidian_ctx(Connectors::Orthogonal, true), from, to, Trace::None, metal);
    assert_ne!(tc.len(), to_.len(), "curved and orthogonal diagonal traces should have different segment counts");
}

/// What needs no card: die_fill produces dots and die_ground handles None
/// cleanly.
#[test]
fn die_ground_without_a_picture_draws_only_the_ground() {
    let die = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mask = DefaultLook.die_fill(64, 64, 1.0).expect("die_fill produces a dot mask");
    assert!(mask.data.chunks(4).any(|px| px[3] > 0), "dot mask has lit dots");
    let off = DefaultLook.die_ground(&obsidian_ctx(Connectors::Curved, false), die, None);
    assert_eq!(off.len(), 1);
}

#[test]
fn die_ground_honors_dot_grid_toggle() {
    let die = Rect::new(0.0, 0.0, 800.0, 600.0);
    let Some(gpu) = crate::shared_gpu::test_gpu() else { return };
    let mask = DefaultLook.die_fill(64, 64, 1.0).expect("die_fill produces a dot mask");
    let pic = gpu.picture(&[mask]);
    let with_grid = DefaultLook.die_ground(&obsidian_ctx(Connectors::Curved, true), die, Some(&pic));
    let without_grid = DefaultLook.die_ground(&obsidian_ctx(Connectors::Curved, false), die, Some(&pic));
    assert_eq!(with_grid.len(), 2, "dot_grid = true includes the dot-fill quad");
    assert!(with_grid[1].picture.is_some() && with_grid[1].ripple, "second quad is rippled dot fill");
    assert_eq!(without_grid.len(), 1, "dot_grid = false omits the dot-fill quad");
    assert!(without_grid[0].picture.is_none(), "only solid background quad when dot_grid = false");
}

#[test]
fn default_look_debrief_card_draws_single_shadow() {
    let r = Rect::new(40.0, 40.0, 320.0, 200.0);
    for palette in [Palette::Dark, Palette::Light] {
        let c = Ctx::new(crate::themes::built_in_obsidian(palette), 1.0);
        let menu = DefaultLook.menu(&c, r);
        let card = DefaultLook.debrief_card(&c, r);
        assert_eq!(card.len(), menu.len(), "{palette:?}: debrief_card should draw DefaultLook::menu's single soft shadow without stacking Look::debrief_card's shadow");
    }
}

fn has_rgb(quads: &[Quad], rgb: Rgb, min_alpha: f32) -> bool {
    let want = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
    quads.iter().any(|q| (0..3).all(|i| (q.tint[i] - want[i]).abs() < 0.01) && q.tint[3] >= min_alpha)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QuadKey {
    rect: [i32; 4],
    shape: [i32; 4],
    seg: Option<[i32; 4]>,
}

fn geometry_sig(quads: &[Quad]) -> Vec<QuadKey> {
    let q10 = |v: f32| (v * 10.0).round() as i32;
    quads
        .iter()
        .map(|q| QuadKey {
            rect: q.rect.map(q10),
            shape: q.shape.map(q10),
            seg: q.segment.map(|s| [q10(s.from[0]), q10(s.from[1]), q10(s.to[0]), q10(s.to[1])]),
        })
        .collect()
}

#[test]
fn default_look_fonts_are_inter_noto_sans_and_jetbrains_mono_with_bundled_noto() {
    let r = crate::themes::Registry::built_in();
    assert!(r.problems.is_empty(), "built-in theme problems: {:?}", r.problems);
    for (name, palette) in [("obsidian-dark", Palette::Dark), ("obsidian-light", Palette::Light)] {
        let entry = r.get(name).unwrap_or_else(|| panic!("{name} is built in"));
        let t = entry.theme.clone().unwrap_or_else(|why| panic!("{name} builds: {why}"));
        assert_eq!(t.palette, palette, "{name} palette");
        assert_eq!(t.fonts.read, &["Inter", "Noto Sans"], "{name} read fonts");
        assert_eq!(t.fonts.display, &["Inter", "Noto Sans"], "{name} display fonts");
        assert_eq!(t.fonts.brand, &["Inter", "Noto Sans"], "{name} brand fonts");
        assert!(t.fonts.data.starts_with(&["JetBrainsMono Nerd Font", "JetBrains Mono"]), "{name} data fonts: {:?}", t.fonts.data);
        assert_eq!(t.shape.connectors, Connectors::Curved, "{name} keeps curved connectors");
        assert_eq!(crate::themes::contrast(&t), Vec::<String>::new(), "{name} passes contrast");
    }

    let bundled = DefaultLook.bundled_fonts();
    assert!(!bundled.is_empty(), "DefaultLook bundles Noto Sans faces");
    let mut db = cosmic_text::fontdb::Database::new();
    for bytes in bundled {
        db.load_font_source(cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(*bytes)));
    }
    let has_noto = |weight: u16| db.faces().any(|f| f.weight.0 == weight && f.families.iter().any(|(name, _)| name == "Noto Sans"));
    assert!(has_noto(400), "bundled fonts include Noto Sans Regular (400)");
    assert!(has_noto(700), "bundled fonts include Noto Sans Bold (700)");
}

#[test]
fn universal_port_badge_kind_mark_hub_mark_and_key_parts_cover_all_kinds() {
    assert!(DefaultLook.hub_mark_room() > 0.0, "DefaultLook reserves hub_mark_room");
    let parts = DefaultLook.key_parts();
    assert!(!parts.is_empty(), "DefaultLook provides key_parts");
    let key_kinds: Vec<&str> = parts.iter().map(|(k, _, _)| *k).collect();
    for want in ["CLAIM", "OPEN QUESTION", "HUNCH", "POSITION", "WORK", "THING", "GROUP", "PERSON", "LONG NOTE", "TOPIC"] {
        assert!(key_kinds.contains(&want), "key_parts missing {want}");
    }
    // Step 7.5a: the key gains PERSON, worded `person`; THING stays "thing, event".
    assert_eq!(parts.len(), 11, "Default's key: {key_kinds:?}");
    assert!(parts.iter().any(|&(k, o, w)| k == "PERSON" && o == Outline::Plain && w == "person"), "{parts:?}");

    let kinds = [
        ("OPEN QUESTION", Outline::Question { open: true }, false),
        ("ANSWERED", Outline::Question { open: false }, false),
        ("CLAIM", Outline::Plain, false),
        ("POSITION", Outline::Position, false),
        ("HUNCH", Outline::Hunch, false),
        ("WORK", Outline::Work, false),
        ("THING", Outline::Plain, false),
        ("GROUP", Outline::Plain, false),
        ("PERSON", Outline::Plain, false),
        ("LONG NOTE", Outline::Long, false),
        ("TOPIC", Outline::Topic, false),
        ("LIBRARY", Outline::Topic, true),
    ];

    for palette in [Palette::Dark, Palette::Light] {
        let t = crate::themes::built_in_obsidian(palette);
        let c = Ctx::new(t.clone(), 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let hub_r = Rect::new(16.0, 14.0, 34.0, 34.0);

        let mut sigs = Vec::with_capacity(kinds.len());
        for &(kind, outline, root) in &kinds {
            let quiet_mini = Mini { root, ..Mini::default() };
            let busy_mini = Mini { parents: 3, children: 5, jumps: 2, siblings: 4, root };
            let q_quiet = DefaultLook.kind_mark(&c, r, quiet_mini, kind, outline, false, false);
            let q_busy = DefaultLook.kind_mark(&c, r, busy_mini, kind, outline, false, false);
            assert!(q_quiet.len() >= 3, "{palette:?} {kind}: kind_mark draws badge + icon quads");
            assert_eq!(geometry_sig(&q_quiet), geometry_sig(&q_busy), "{palette:?} {kind}: kind_mark must not depend on mini neighbour counts");

            let q_agent = DefaultLook.kind_mark(&c, r, quiet_mini, kind, outline, true, false);
            assert!(has_rgb(&q_agent, t.agent, 0.35), "{palette:?} {kind}: proposed kind_mark tints in t.agent");

            let q_hub = DefaultLook.hub_mark(&c, hub_r, quiet_mini, kind, outline, false);
            assert!(q_hub.len() >= 3, "{palette:?} {kind}: hub_mark draws badge + icon quads");
            let q_hub_agent = DefaultLook.hub_mark(&c, hub_r, quiet_mini, kind, outline, true);
            assert!(has_rgb(&q_hub_agent, t.agent, 0.35), "{palette:?} {kind}: proposed hub_mark tints in t.agent");

            sigs.push(geometry_sig(&q_quiet));
        }

        // NOTE and LONG NOTE map to the same document icon.
        let note_q = DefaultLook.kind_mark(&c, r, Mini::default(), "NOTE", Outline::Plain, false, false);
        let long_q = DefaultLook.kind_mark(&c, r, Mini::default(), "LONG NOTE", Outline::Long, false, false);
        assert_eq!(geometry_sig(&note_q), geometry_sig(&long_q), "{palette:?}: NOTE and LONG NOTE share document icon");

        for i in 0..sigs.len() {
            for j in i + 1..sigs.len() {
                assert_ne!(sigs[i], sigs[j], "{palette:?}: {} and {} must draw distinct icon geometry", kinds[i].0, kinds[j].0);
            }
        }
    }
}

#[test]
fn default_look_plates_and_hub_omit_silicon_edge_ticks() {
    let r = Rect::new(40.0, 40.0, 180.0, 92.0);
    let hr = Rect::new(200.0, 200.0, 320.0, 120.0);
    let non_hunch = [Outline::Question { open: true }, Outline::Question { open: false }, Outline::Position, Outline::Work, Outline::Long, Outline::Topic];
    for palette in [Palette::Dark, Palette::Light] {
        let t = crate::themes::built_in_obsidian(palette);
        let c = Ctx::new(t.clone(), 1.0);
        let plain = DefaultLook.plate(&c, Plate { rect: r, outline: Outline::Plain, fill: t.cell, edge: t.cell_edge, width: 1.0, dashed: false });
        let plain_sig = geometry_sig(&plain);
        for outline in non_hunch {
            let got = DefaultLook.plate(&c, Plate { rect: r, outline, fill: t.cell, edge: t.cell_edge, width: 1.0, dashed: false });
            assert_eq!(geometry_sig(&got), plain_sig, "{palette:?} {outline:?}: plate should draw no Silicon edge-tick extras");
        }
        let hunch = DefaultLook.plate(&c, Plate { rect: r, outline: Outline::Hunch, fill: t.cell, edge: t.cell_edge, width: 1.0, dashed: false });
        assert_eq!(hunch.len(), plain.len(), "{palette:?}: hunch plate has same quad count as plain");
        assert!(hunch.iter().any(|q| q.shape[2] > 0.0), "{palette:?}: Outline::Hunch keeps dashed outline");

        let hub_plain = DefaultLook.hub(&c, hr, Outline::Plain, false);
        let hub_plain_sig = geometry_sig(&hub_plain);
        for outline in non_hunch {
            let hub_got = DefaultLook.hub(&c, hr, outline, false);
            assert_eq!(geometry_sig(&hub_got), hub_plain_sig, "{palette:?} {outline:?}: hub should draw no Silicon edge-tick extras");
        }
    }
}

#[test]
fn top_bar_universal_icons_and_quiet_button_borders() {
    let btn_r = Rect::new(10.0, 10.0, 96.0, 22.0);
    let cap_r = Rect::new(10.0, 10.0, 56.0, 22.0);
    let pk_r = Rect::new(10.0, 10.0, 72.0, 44.0);
    let chip_r = Rect::new(10.0, 10.0, 74.0, 22.0);
    let well_r = Rect::new(10.0, 10.0, 240.0, 80.0);
    let tab_r = Rect::new(18.0, 16.0, 8.0, 8.0);
    let sw_r = Rect::new(10.0, 10.0, 46.0, 22.0);
    let div_r = Rect::new(10.0, 10.0, 18.0, 60.0);
    let word_r = Rect::new(12.0, 30.0, 14.0, 16.0);

    let outlines_are_quiet = |quads: &[Quad]| -> bool {
        let outlines: Vec<_> = quads.iter().filter(|q| q.shape[1] > 0.0).collect();
        !outlines.is_empty() && outlines.iter().all(|q| q.tint[3] < 0.95)
    };

    for palette in [Palette::Dark, Palette::Light] {
        let t = crate::themes::built_in_obsidian(palette);
        let c = Ctx::new(t.clone(), 1.0);

        let brand = DefaultLook.brand(&c, 14.0, 18.0, 24.0);
        assert!(has_rgb(&brand, super::default_icons::BRAND_TILE, 1.0), "{palette:?}: brand keeps the logo's own dark tile in both palettes");
        assert!(brand.iter().filter(|q| q.segment.is_some()).count() >= 6, "{palette:?}: brand draws the hub's bars, stem, tiwaz and star, got {}", brand.len());

        let lens_off = DefaultLook.lens_knob(&c, 100.0, 30.0, 20.0, 0);
        let lens_on = DefaultLook.lens_knob(&c, 100.0, 30.0, 20.0, 1);
        assert!(lens_off.iter().any(|q| q.segment.is_some()), "{palette:?}: lens_knob draws funnel/filter vector segments");
        assert!(has_rgb(&lens_on, t.focus, 0.5), "{palette:?}: active lens_knob highlights in focus colour");

        let depth_bar = DefaultLook.depth(&c, 80.0, 22.0, 16.0, 2);
        let depth_crumb = DefaultLook.depth(&c, 80.0, 22.0, 9.0, 3);
        assert!(depth_bar.iter().any(|q| q.segment.is_some()), "{palette:?}: top-bar depth draws stacked layers icon");
        assert!(depth_crumb.iter().any(|q| q.segment.is_some()), "{palette:?}: trail depth draws stacked layers icon");

        let wb_rest = DefaultLook.word_button(&c, btn_r, false, t.ink);
        let wb_lit = DefaultLook.word_button(&c, btn_r, true, t.agent);
        assert!(outlines_are_quiet(&wb_rest), "{palette:?}: resting word_button has quiet border");
        assert!(outlines_are_quiet(&wb_lit), "{palette:?}: lit word_button has quiet tinted border");

        let kc = DefaultLook.key_cap(&c, cap_r, 0.0, false);
        assert!(outlines_are_quiet(&kc), "{palette:?}: resting key_cap has quiet border");
        assert!(kc.len() >= 3, "{palette:?}: key_cap includes subtle bottom lip");

        let pk = DefaultLook.panel_key(&c, KeyCap { rect: pk_r, depth: 3.0, ctrl: false, state: KeyState::Rest, lamp: None });
        assert!(outlines_are_quiet(&pk), "{palette:?}: resting panel_key has quiet border");
        assert!(pk.len() >= 3, "{palette:?}: panel_key includes subtle bottom lip");

        let chip = DefaultLook.setting_chip(&c, chip_r, false);
        assert!(outlines_are_quiet(&chip), "{palette:?}: resting setting_chip has quiet border");

        let bank = DefaultLook.bank(&c, well_r, tab_r, t.bus_children, false);
        assert!(outlines_are_quiet(&bank), "{palette:?}: bank well has ultra-quiet border");

        let sw = DefaultLook.line_switch(&c, sw_r, 0.0);
        assert!(outlines_are_quiet(&sw), "{palette:?}: line_switch has quiet border");

        let div_full = DefaultLook.ctrl_divider(&c, div_r, word_r, false);
        let div_strip = DefaultLook.ctrl_divider(&c, div_r, word_r, true);
        assert!(!div_full.is_empty() && div_full.iter().all(|q| q.tint[3] < 0.95), "{palette:?}: ctrl_divider full is quiet");
        assert!(!div_strip.is_empty() && div_strip.iter().all(|q| q.tint[3] < 0.95), "{palette:?}: ctrl_divider strip is quiet");
    }
}

#[test]
fn silicon_rig_remains_unchanged_in_fonts_packages_and_contrast() {
    let r = crate::themes::Registry::built_in();
    for name in ["silicon-rig-dark", "silicon-rig-light"] {
        let t = r.get(name).expect(name).theme.clone().unwrap();
        assert_eq!(t.fonts.read, &["IBM Plex Sans", "Noto Sans"], "{name} read fonts unchanged");
        assert_eq!(t.fonts.data[0], "Delve Mono", "{name} data font unchanged");
        assert_eq!(t.shape.connectors, Connectors::Orthogonal, "{name} stays orthogonal");
        assert_eq!(crate::themes::contrast(&t), Vec::<String>::new(), "{name} contrast clean");
    }
    let rig = crate::looks::shown(Style::SiliconRig);
    assert_eq!(rig.key_parts().len(), 9, "Silicon rig keeps its 9 chip-package key parts (PERSON joined in 7.5a)");
}

#[test]
fn default_look_uses_reading_face_for_ui_labels_while_silicon_and_defaults_keep_data() {
    struct Defaults;
    impl Look for Defaults {
        fn style(&self) -> Style {
            Style::SiliconRig
        }
    }
    assert!(DefaultLook.label_words_read(), "DefaultLook sets UI labels in the reading face");
    assert!(!crate::looks::shown(Style::SiliconRig).label_words_read(), "SiliconRig leaves UI labels in data face");
    assert!(!Defaults.label_words_read(), "Look::label_words_read defaults to false");
}

#[test]
fn thing_icon_is_neutral_geometric_node_not_person_silhouette() {
    assert!(
        default_icons::KEY_PARTS.iter().any(|&(k, o, w)| k == "THING" && o == Outline::Plain && w == "thing, event"),
        "default_icons::KEY_PARTS must label THING as \"thing, event\""
    );
    assert!(
        !default_icons::KEY_PARTS.iter().any(|&(_, _, w)| w == "person, event"),
        "default_icons::KEY_PARTS must not label THING as \"person, event\""
    );

    let others = [
        ("OPEN QUESTION", Outline::Question { open: true }, false),
        ("ANSWERED", Outline::Question { open: false }, false),
        ("CLAIM", Outline::Plain, false),
        ("POSITION", Outline::Position, false),
        ("HUNCH", Outline::Hunch, false),
        ("WORK", Outline::Work, false),
        ("GROUP", Outline::Plain, false),
        ("LONG NOTE", Outline::Long, false),
        ("TOPIC", Outline::Topic, false),
        ("LIBRARY", Outline::Topic, true),
    ];

    for palette in [Palette::Dark, Palette::Light] {
        let c = Ctx::new(crate::themes::built_in_obsidian(palette), 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let quads = DefaultLook.kind_mark(&c, r, Mini::default(), "THING", Outline::Plain, false, false);
        assert!(quads.len() >= 11, "{palette:?}: badge (2) + isometric cube segments (>= 9), got {}", quads.len());
        let glyph = &quads[2..];
        assert!(
            glyph.iter().all(|q| q.segment.is_some()),
            "{palette:?}: neutral cube/node THING glyph must use pure geometric segments (no person head ring)"
        );
        for q in glyph {
            let seg = q.segment.expect("segment");
            for pt in [seg.from, seg.to] {
                assert!(
                    pt[0] >= r.x && pt[0] <= r.right() && pt[1] >= r.y && pt[1] <= r.bottom(),
                    "{palette:?}: THING segment endpoint {pt:?} must stay inside badge {r:?}"
                );
            }
        }
        let sig = geometry_sig(&quads);
        for &(kind, outline, root) in &others {
            let other_q = DefaultLook.kind_mark(&c, r, Mini { root, ..Mini::default() }, kind, outline, false, false);
            assert_ne!(sig, geometry_sig(&other_q), "{palette:?}: THING must stay distinct from {kind}");
        }
    }
}

/// Step 7.5a: a person's icon is one head and shoulders, distinct from
/// every other kind's (the group's two people above all), drawn whole
/// inside its badge in both palettes.
#[test]
fn person_icon_is_one_head_and_shoulders_inside_its_badge() {
    let others = [
        ("OPEN QUESTION", Outline::Question { open: true }, false),
        ("ANSWERED", Outline::Question { open: false }, false),
        ("CLAIM", Outline::Plain, false),
        ("POSITION", Outline::Position, false),
        ("HUNCH", Outline::Hunch, false),
        ("WORK", Outline::Work, false),
        ("THING", Outline::Plain, false),
        ("GROUP", Outline::Plain, false),
        ("LONG NOTE", Outline::Long, false),
        ("TOPIC", Outline::Topic, false),
        ("LIBRARY", Outline::Topic, true),
    ];
    for palette in [Palette::Dark, Palette::Light] {
        let c = Ctx::new(crate::themes::built_in_obsidian(palette), 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let quads = DefaultLook.kind_mark(&c, r, Mini::default(), "PERSON", Outline::Plain, false, false);
        let sig = geometry_sig(&quads);
        for &(kind, outline, root) in &others {
            let other_q = DefaultLook.kind_mark(&c, r, Mini { root, ..Mini::default() }, kind, outline, false, false);
            assert_ne!(sig, geometry_sig(&other_q), "{palette:?}: PERSON must stay distinct from {kind}");
        }
        let glyph = &quads[2..];
        // One head: a single ring (the group draws one ring and an arc).
        let rings = glyph.iter().filter(|q| q.segment.is_none()).count();
        assert_eq!(rings, 1, "{palette:?}: one head ring, got {rings}");
        for q in glyph {
            if let Some(seg) = q.segment {
                for pt in [seg.from, seg.to] {
                    assert!(pt[0] >= r.x && pt[0] <= r.right() && pt[1] >= r.y && pt[1] <= r.bottom(), "{palette:?}: PERSON point {pt:?} outside {r:?}");
                }
            } else {
                let [x, y, w, h] = q.rect;
                assert!(x >= r.x && y >= r.y && x + w <= r.right() && y + h <= r.bottom(), "{palette:?}: PERSON quad {:?} outside {r:?}", q.rect);
            }
        }
    }
}
