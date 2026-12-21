use super::checks::blend;
use super::paint::{dim_face, mix};
use super::*;

/// the built-in theme files draw exactly as Silicon
/// rig drew from its constants: every role, material, effect, face and
/// palette, field by field, against the values it had (`dark`, `light`,
/// `DARK`, `LIGHT`, `DARK_FX`, `LIGHT_FX`, `FONTS`).
#[test]
fn the_built_in_theme_files_are_todays_values_field_by_field() {
    let r = crate::themes::Registry::built_in();
    for (name, before) in [("silicon-rig-dark", dark()), ("silicon-rig-light", light())] {
        let loaded = r.get(name).unwrap_or_else(|| panic!("{name} is built in")).theme.clone().unwrap_or_else(|why| panic!("{name}: {why}"));
        assert_eq!((loaded.name, loaded.palette), (name, before.palette));
        assert_eq!(loaded.roles().len(), 65);
        for ((role, a), (_, b)) in loaded.roles().into_iter().zip(before.roles()) {
            assert_eq!(a, b, "{name} {role}");
        }
        assert_eq!(loaded.rig.mat.values().len(), 42);
        for ((key, a), (_, b)) in loaded.rig.mat.values().into_iter().zip(before.rig.mat.values()) {
            assert_eq!(a, b, "{name} {key}");
        }
        for ((key, a), (_, b)) in loaded.rig.fx.values().into_iter().zip(before.rig.fx.values()) {
            assert_eq!(a, b, "{name} {key}");
        }
        assert_eq!(loaded.fonts, FONTS, "{name} fonts");
        assert!(loaded.textures.is_empty(), "{name}: the look's own textures");
        // And the whole theme, today's names (bg, fg…) included.
        assert_eq!(loaded, before, "{name}");
    }
    // The values themselves, as they were before the theme files.
    assert_eq!((DARK.led, LIGHT.cab, DARK.amber), ([0xff, 0x5a, 0x3c], [0xd9, 0xd3, 0xc5], [0xff, 0xb6, 0x27]));
    assert_eq!((DARK_FX.screen_bloom, DARK_FX.term_shade, LIGHT_FX.term_shade, LIGHT_FX.probe_shadow), (0.03, 0.45, 0.15, 0.32));
    assert_eq!((DARK.chuck_lit, DARK.chuck_far, LIGHT.chuck_lit, LIGHT.chuck_far), ([0x2a, 0x34, 0x46], [0x14, 0x1a, 0x24], [0xd6, 0xd3, 0xcb], [0xb3, 0xae, 0xa3]));
}

/// The blend is linear: a red glow on black comes out brighter than
/// an sRGB mix says (the reviewer's catch).
#[test]
fn glows_are_checked_in_linear_light() {
    assert!(blend(BLACK, DARK.led, 0.1)[0] > mix(BLACK, DARK.led, 0.1)[0]);
    assert_eq!(blend(DARK.glass, DARK.led, 0.0), DARK.glass);
}

/// A dim key's face is drawn opaque, so what's on screen is the colour
/// its words are checked on (no blending to differ).
#[test]
fn a_dim_keys_face_is_opaque() {
    let c = Ctx::new(dark(), 1.0);
    let key = KeyCap { rect: Rect::new(0.0, 0.0, 60.0, 40.0), depth: 3.0, ctrl: false, state: KeyState::Dim, lamp: None };
    let face = dim_face(&c.t.rig, DARK.key);
    let want = [face[0] as f32 / 255.0, face[1] as f32 / 255.0, face[2] as f32 / 255.0];
    assert!(tact_key(&c, key).iter().any(|q| (0..3).all(|i| (q.tint[i] - want[i]).abs() < 0.002) && q.tint[3] == 1.0), "its face, opaque");
}

#[test]
fn the_rigs_own_materials_read_in_both_cabinets() {
    let mut failures = Vec::new();
    for t in [dark(), light()] {
        for c in material_checks(&t).iter().filter(|c| !c.passes()) {
            failures.push(format!("{} {} on {}: {:.2} (needs {})", t.palette.name(), c.fg.0, c.bg.0, c.ratio(), c.kind.needs()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn silicon_rig_is_built_with_both_palettes_on_silicons_die() {
    assert_eq!(super::super::shown(Style::SiliconRig).style(), Style::SiliconRig);
    assert_eq!(super::super::chosen_words(Style::SiliconRig), "Style: Silicon rig");
    let (d, l) = (SiliconRig.palette(Palette::Dark).unwrap(), SiliconRig.palette(Palette::Light).unwrap());
    assert_eq!((d.palette, l.palette), (Palette::Dark, Palette::Light));
    // The die is Silicon's, in each palette.
    for (rig, silicon) in [(&d, Theme::dark()), (&l, Theme::light())] {
        assert_eq!((rig.die, rig.cell, rig.hub, rig.bus_children, rig.agent), (silicon.die, silicon.cell, silicon.hub, silicon.bus_children, silicon.agent));
    }
    // The cabinets differ: charcoal and putty.
    assert_eq!((d.bench, l.bench), (DARK.cab, LIGHT.cab));
    assert_eq!(SiliconRig.bundled_fonts().len(), 5);
    assert!(SiliconRig.die_fill(8, 8, 1.0).is_some(), "Silicon's die keeps its dots for the ripple");
}

#[test]
fn the_screen_is_led_red_in_both_cabinets() {
    for t in [dark(), light()] {
        assert_eq!(SiliconRig.screen_ink(&t, 0, t.new_ink), mat(&t).led);
        assert_eq!(SiliconRig.screen_ink(&t, 2, t.ink2), mat(&t).led2);
        assert_eq!(SiliconRig.screen_ink(&t, 1, t.alarm), mat(&t).ledhi);
    }
}

#[test]
fn the_depth_window_shows_its_digit() {
    let c = Ctx::new(dark(), 1.0);
    let led = [DARK.led[0] as f32 / 255.0, DARK.led[1] as f32 / 255.0, DARK.led[2] as f32 / 255.0];
    // (Flat segments only: the glow behind them is a gradient.)
    let lit = |n| SiliconRig.depth(&c, 0.0, 0.0, 16.0, n).iter().filter(|q| q.gradient.is_none() && (0..3).all(|i| (q.tint[i] - led[i]).abs() < 0.002) && q.tint[3] > 0.9).count();
    assert_eq!(lit(1), 2, "1 lights b and c");
    assert_eq!(lit(8), 7, "8 lights them all");
    assert_eq!(lit(3), 5);
    assert_eq!(lit(42), 6, "past 9 it shows 9");
}

/// each kind is its own part.
#[test]
fn each_kind_maps_to_its_package() {
    use super::super::silicon::Outline;
    assert_eq!(package("CLAIM", Outline::Plain, false), Package::Dip);
    assert_eq!(package("OPEN QUESTION", Outline::Question { open: true }, false), Package::Can { answered: false });
    assert_eq!(package("ANSWERED", Outline::Question { open: false }, false), Package::Can { answered: true });
    assert_eq!(package("HUNCH", Outline::Hunch, false), Package::Window);
    assert_eq!(package("POSITION", Outline::Position, false), Package::Power);
    assert_eq!(package("WORK", Outline::Work, false), Package::Stick);
    assert_eq!(package("LONG NOTE", Outline::Long, false), Package::Square);
    assert_eq!(package("NOTE", Outline::Plain, false), Package::Square);
    assert_eq!(package("TOPIC", Outline::Topic, false), Package::Edge);
    assert_eq!(package("LIBRARY", Outline::Topic, true), Package::Board);
    assert_eq!(package("THING", Outline::Plain, false), Package::Figure, "a thing, group or event");
}

fn tinted(q: &[Quad], rgb: Rgb) -> bool {
    let want = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
    q.iter().any(|q| (0..3).all(|i| (q.tint[i] - want[i]).abs() < 0.002) && q.tint[3] > 0.5)
}

/// Violet when an agent made it, in the ink otherwise; the hub's big
/// mark and the key's samples are the same parts.
#[test]
fn an_agents_page_is_violet_and_the_hub_and_key_use_the_parts() {
    use super::super::silicon::{Mini, Outline};
    for t in [dark(), light()] {
        let c = Ctx::new(t.clone(), 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let mine = SiliconRig.kind_mark(&c, r, Mini::default(), "CLAIM", Outline::Plain, false, false);
        let agents = SiliconRig.kind_mark(&c, r, Mini::default(), "CLAIM", Outline::Plain, true, false);
        assert!(tinted(&mine, t.ink) && !tinted(&mine, t.agent), "{:?}: in the ink", t.palette);
        assert!(tinted(&agents, t.agent) && !tinted(&agents, t.ink), "{:?}: violet", t.palette);
        // No neighbour dots: a thing's mark is the same whatever its links.
        let busy = Mini { parents: 3, children: 4, jumps: 3, siblings: 3, root: false };
        let rects = |q: &[Quad]| q.iter().map(|q| q.rect).collect::<Vec<_>>();
        assert_eq!(rects(&SiliconRig.kind_mark(&c, r, busy, "THING", Outline::Plain, false, false)), rects(&SiliconRig.kind_mark(&c, r, Mini::default(), "THING", Outline::Plain, false, false)));
        // The hub has room for its big mark, and draws the same part.
        assert!(SiliconRig.hub_mark_room() > 0.0);
        let big = Rect::new(0.0, 0.0, 46.0, 46.0);
        assert!(tinted(&SiliconRig.hub_mark(&c, big, Mini::default(), "CLAIM", Outline::Plain, true), t.agent));
        // The key lists every kind's part, a thing among them.
        let key: Vec<&str> = SiliconRig.key_parts().iter().map(|(kind, _, _)| *kind).collect();
        for kind in ["CLAIM", "OPEN QUESTION", "HUNCH", "POSITION", "WORK", "THING", "LONG NOTE", "TOPIC"] {
            assert!(key.contains(&kind), "{kind} in the key");
        }
    }
    // Each kind's part reads apart: no two draw the same shapes.
    let c = Ctx::new(dark(), 1.0);
    let r = Rect::new(0.0, 0.0, 26.0, 26.0);
    let kinds = [("CLAIM", Outline::Plain), ("OPEN QUESTION", Outline::Question { open: true }), ("ANSWERED", Outline::Question { open: false }), ("HUNCH", Outline::Hunch), ("POSITION", Outline::Position), ("WORK", Outline::Work), ("LONG NOTE", Outline::Long), ("TOPIC", Outline::Topic), ("THING", Outline::Plain)];
    let drawn: Vec<Vec<[f32; 4]>> = kinds.iter().map(|(k, o)| SiliconRig.kind_mark(&c, r, Mini::default(), k, *o, false, false).iter().map(|q| q.rect).collect()).collect();
    for i in 0..drawn.len() {
        for j in i + 1..drawn.len() {
            assert_ne!(drawn[i], drawn[j], "{} and {} draw alike", kinds[i].0, kinds[j].0);
        }
    }
}

#[test]
fn the_probes_land_on_the_selection_and_lift_while_it_glides() {
    let c = Ctx::new(dark(), 1.0);
    let r = Rect::new(100.0, 100.0, 140.0, 60.0);
    let rest = SiliconRig.probes(&c, r, 0.0);
    assert!(!rest.is_empty());
    let rects = |q: &[Quad]| q.iter().map(|q| q.rect).collect::<Vec<_>>();
    assert_ne!(rects(&rest), rects(&SiliconRig.probes(&c, r, 1.0)), "lifted, they move");
    // A look that keeps the default has none.
    struct Defaults;
    impl Look for Defaults {
        fn style(&self) -> Style {
            Style::SiliconRig
        }
    }
    assert!(Defaults.probes(&c, r, 0.0).is_empty(), "the default has none");
}

/// Retro 2026-11-30: with every corner key at an odd value, a ring or
/// shadow drawn on a fill's exact box takes the fill's corner (the
/// well's shadow kept a fixed 4 px while its fill followed
/// `well_corner`, and the built-ins' 4.0 hid it).
#[test]
fn a_ring_on_a_fill_takes_the_fills_corner_key() {
    // Each key its own value, so a ring reading the wrong key shows too
    // (none reaches the membrane's cap, a third of the 120 px box).
    let mut t = dark();
    (t.rig.fx.key_corner, t.rig.fx.membrane_corner, t.rig.fx.terminal_corner, t.rig.fx.well_corner) = (11.0, 13.0, 17.0, 19.0);
    for s in [1.0, 1.6] {
        let c = Ctx::new(t.clone(), s);
        let r = Rect::new(20.0, 30.0, 300.0, 120.0);
        let tab = Rect::new(24.0, 34.0, 40.0, 8.0);
        let key = KeyCap { rect: Rect::new(20.0, 30.0, 80.0, 60.0), depth: 6.0, ctrl: false, state: KeyState::Lifted(1.0), lamp: None };
        let drawn: Vec<(&str, Vec<Quad>)> = vec![
            ("bank", SiliconRig.bank(&c, r, tab, DARK.led, false)),
            ("panel", SiliconRig.panel(&c, r)),
            ("panel_screen", SiliconRig.panel_screen(&c, r, 3)),
            ("pane", SiliconRig.pane(&c, r)),
            ("notes", SiliconRig.notes(&c, r)),
            ("writing", SiliconRig.writing(&c, r, false)),
            ("input", SiliconRig.input(&c, r)),
            ("model_chip", SiliconRig.model_chip(&c, r, false)),
            ("model_chip paid", SiliconRig.model_chip(&c, r, true)),
            ("setting_chip", SiliconRig.setting_chip(&c, r, true)),
            ("setting_row", SiliconRig.setting_row(&c, r)),
            ("menu", SiliconRig.menu(&c, r)),
            ("pick_list", SiliconRig.pick_list(&c, r)),
            ("card", SiliconRig.card(&c, r, true)),
            ("key_cap", SiliconRig.key_cap(&c, r, 0.0, false)),
            ("panel_key", SiliconRig.panel_key(&c, key)),
        ];
        for (name, quads) in drawn {
            for (i, ring) in quads.iter().enumerate().filter(|(_, q)| q.segment.is_none() && q.shape[1] > 0.0 && q.shape[0] > 0.01) {
                let fill = quads[..i].iter().rev().find(|f| f.segment.is_none() && f.shape[1] == 0.0 && f.rect == ring.rect && f.shape[0] > 0.01);
                if let Some(fill) = fill {
                    assert_eq!(ring.shape[0], fill.shape[0], "{name} at {s}: ring {i} on {:?}", ring.rect);
                }
            }
        }
    }
}

#[test]
fn silicon_rig_thing_package_is_neutral_node_not_person_silhouette() {
    use super::super::silicon::{Mini, Outline};
    assert!(
        SiliconRig.key_parts().iter().any(|&(k, o, w)| k == "THING" && o == Outline::Plain && w == "thing, event"),
        "Silicon rig KEY_PARTS must label THING as \"thing, event\""
    );
    assert!(
        !SiliconRig.key_parts().iter().any(|&(_, _, w)| w == "person, event"),
        "Silicon rig KEY_PARTS must not label THING as \"person, event\""
    );
    for t in [dark(), light()] {
        let c = Ctx::new(t, 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let quads = SiliconRig.kind_mark(&c, r, Mini::default(), "THING", Outline::Plain, false, false);
        let segs: Vec<_> = quads.iter().filter_map(|q| q.segment).collect();
        assert!(segs.len() >= 4, "neutral diamond cavity should draw at least 4 diagonal segments, got {}", segs.len());
        let has_rounded_shoulders = quads.iter().any(|q| q.segment.is_none() && q.shape[0] > 0.5 && q.shape[0] < q.rect[2].min(q.rect[3]) * 0.49);
        assert!(!has_rounded_shoulders, "Package::Figure must not draw rounded person shoulders");
    }
}

/// Step 7.5a: a person's part is the head-and-shoulders cutout, its own
/// package (a thing keeps the diamond node), distinct from every other
/// kind's in both cabinets; the key lists it as `person`.
#[test]
fn a_person_is_a_head_and_shoulders_package() {
    use super::super::silicon::{Mini, Outline};
    assert_ne!(package("PERSON", Outline::Plain, false), Package::Figure, "a person isn't a thing's part");
    assert_eq!(package("PERSON", Outline::Plain, false), Package::Person);
    assert_eq!(package("THING", Outline::Plain, false), Package::Figure);
    assert!(SiliconRig.key_parts().iter().any(|&(k, o, w)| k == "PERSON" && o == Outline::Plain && w == "person"), "{:?}", SiliconRig.key_parts());
    let others = [
        ("CLAIM", Outline::Plain, false),
        ("OPEN QUESTION", Outline::Question { open: true }, false),
        ("ANSWERED", Outline::Question { open: false }, false),
        ("HUNCH", Outline::Hunch, false),
        ("POSITION", Outline::Position, false),
        ("WORK", Outline::Work, false),
        ("LONG NOTE", Outline::Long, false),
        ("TOPIC", Outline::Topic, false),
        ("LIBRARY", Outline::Topic, true),
        ("THING", Outline::Plain, false),
    ];
    for t in [dark(), light()] {
        let c = Ctx::new(t.clone(), 1.0);
        let r = Rect::new(10.0, 10.0, 26.0, 26.0);
        let rects = |q: &[Quad]| q.iter().map(|q| (q.rect, q.shape, q.segment.map(|s| (s.from, s.to)))).collect::<Vec<_>>();
        let person = SiliconRig.kind_mark(&c, r, Mini::default(), "PERSON", Outline::Plain, false, false);
        for (kind, outline, root) in others {
            let other = SiliconRig.kind_mark(&c, r, Mini { root, ..Mini::default() }, kind, outline, false, false);
            assert_ne!(rects(&person), rects(&other), "{:?}: PERSON must draw unlike {kind}", t.palette);
        }
        // A head (a disc) and rounded shoulders, cut in the cell's colour.
        let cut = |q: &&Quad| q.segment.is_none() && q.shape[1] == 0.0 && q.shape[0] > 0.5 && q.tint != person[0].tint;
        let head = person.iter().filter(cut).any(|q| q.rect[2] == q.rect[3]);
        let shoulders = person.iter().filter(cut).any(|q| q.rect[2] > q.rect[3] * 1.5);
        assert!(head && shoulders, "{:?}: a person's part is a head (a disc) over rounded shoulders", t.palette);
        assert!(person.iter().all(|q| q.segment.is_none()), "{:?}: a cutout, no diamond lines", t.palette);
    }
}
