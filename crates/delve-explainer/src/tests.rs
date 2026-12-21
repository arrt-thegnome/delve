//! The kit against its fixture (consilience, moved across from the web
//! draft): the loader's worded errors, the time and step mapping (checked
//! against the web prototype's own `warp.ts` plan), glyph coverage of every
//! on-screen string, and frames that hold still when they should.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::fonts::Fonts;
use super::render::Renderer;
use super::sheet::Sheet;
use super::time::{self, read_time, Autoplay, Plan};
use super::{glyph_gaps, parse, Command, Want};

/// The `crowd` pattern's tests, in their own file (this one is long).
mod crowd;
/// The step sounds' voices, measured (soft voices).
mod synth;

/// The `chart` pattern's tests.
mod chart;

/// The five named move lengths, and the check that holds a sheet to them.
mod lengths;

/// The repo's root (this crate is `crates/delve-explainer`): the fixtures
/// are shared with the program's tests and shots.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn dir() -> PathBuf {
    repo().join("fixtures/explainers/consilience")
}

fn fixture_value() -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir().join("consilience.json")).unwrap()).unwrap()
}

fn load(v: &Value) -> Result<Sheet, String> {
    Sheet::parse(&v.to_string(), &dir())
}

fn fixture() -> Sheet {
    Sheet::load(&dir().join("consilience.json")).expect("the fixture loads")
}

/// The fixture changed by `edit`, loaded; its error.
fn error_after(edit: impl FnOnce(&mut Value)) -> String {
    let mut v = fixture_value();
    edit(&mut v);
    match load(&v) {
        Ok(_) => panic!("loaded, but should have been refused"),
        Err(e) => e,
    }
}

fn shot<'a>(v: &'a mut Value, id: &str) -> &'a mut Value {
    v["shots"].as_array_mut().unwrap().iter_mut().find(|s| s["id"] == id).unwrap()
}

fn step<'a>(v: &'a mut Value, id: &str) -> &'a mut Value {
    v["steps"].as_array_mut().unwrap().iter_mut().find(|s| s["id"] == id).unwrap()
}

#[test]
fn the_fixture_loads_whole() {
    let s = fixture();
    assert_eq!((s.width, s.height, s.shots.len(), s.steps.len()), (1080, 1920, 7, 26));
    assert_eq!(s.end, 37.0);
    assert_eq!(s.crossfade, 0.4);
    let ids: Vec<&str> = s.shots.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, ["fit", "tear", "lines", "ridge", "code", "words", "end"]);
    // Times and durations kept apart: the slide's cue has both.
    let fit = &s.shots[0];
    assert_eq!((fit.cues["slide"].at, fit.cues["slide"].dur), (1.2, Some(2.0)));
    assert_eq!(fit.cues["caption"].dur, None);
}

/// Every on-screen string of the web draft's cues.json is in the sheet,
/// word for word, and the sheet adds none of its own beyond the draft's
/// scenes' fixed words.
#[test]
fn every_string_is_the_web_drafts() {
    let s = fixture();
    let ours: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    let draft = [
        "Two coasts that seem to fit.",
        "Wegener saw it on a world map.",
        "First papers, 1912.",
        "fitted at the continental edge (diagram)",
        "Wegener 1920, ch. 1 · Bullard et al. 1965",
        "A shape is a reason to look, not a proof.",
        "Wegener’s test: tear a newspaper, fit the edges, then see if the lines of print run on.",
        "Wegener, Die Entstehung der Kontinente und Ozeane, 1929, p. 79",
        "The lines run on.",
        "Mesosaurus",
        ": a reptile, both sides",
        "Glossopteris",
        ": a plant, both sides",
        "Cape fold belt ",
        "↔",
        " sierras of Buenos Aires",
        "Each is a separate line of evidence.",
        "places shown roughly (diagram)",
        "du Toit’s list, in Wegener 1929, pp. 70–72",
        "Doubted for decades: no mechanism.",
        "1962: Hess: the seafloor spreads.",
        "Prediction: it should carry magnetic stripes, mirrored.",
        "1966: found.",
        "diagram, not a survey",
        "Hess 1962 · Vine & Matthews 1963 · Vine, Science 1966",
        "RIDGE",
        "Same kind of match, no pattern: the Bible Code (1994).",
        "English demo: the same method on Moby-Dick",
        "Critics: the names could be spelled and chosen many ways.",
        "‘wiggle room’",
        "McKay, Bar-Natan, Bar-Hillel & Kalai, Statistical Science, 1999",
        "PATTERN: every 38th letter",
        "Independent.",
        "Rigid.",
        "Predicts.",
        "A mechanism.",
        "One match is a shape. Many independent ones are a pattern.",
        "Whewell’s word for it, 1840: consilience",
        "Whewell, The Philosophy of the Inductive Sciences, 1840",
        "Sources in the description.",
        "EXAMPLE AUTHOR",
    ];
    for d in draft {
        assert!(ours.iter().any(|o| o == d), "the sheet has the draft's \"{d}\"");
    }
    // The fold belt's label as one line (the draft's "rest") is split only around its ↔.
    let grid_rows = 11;
    assert_eq!(ours.len(), draft.len() + grid_rows, "{ours:#?}");
}

#[test]
fn every_string_in_the_fixture_draws_from_its_own_face() {
    let s = fixture();
    let mut fonts = Fonts::new();
    assert_eq!(glyph_gaps(&s, &mut fonts), Vec::new());
}

#[test]
fn missing_and_bad_fields_are_named_in_words() {
    type Break = Box<dyn FnOnce(&mut Value)>;
    let cases: Vec<(Break, &str)> = vec![
        (Box::new(|v| { v.as_object_mut().unwrap().remove("end"); }), "end is missing (when the piece ends, as { \"at\": seconds })"),
        (Box::new(|v| v["crossfade"] = json!(0.4)), "crossfade should be an object ({ … }), not the number 0.4"),
        (Box::new(|v| v["palette"]["bone"] = json!("white")), "palette.bone is \"white\"; a colour is written \"#rrggbb\""),
        (Box::new(|v| v["format"] = json!("cues")), "format is \"cues\"; a cue sheet says \"delve-explainer\""),
        (Box::new(|v| v["version"] = json!(2)), "version is 2; this Delve reads version 1"),
        (Box::new(|v| v["frame"]["width"] = json!("wide")), "frame.width should be a number (px), not \"wide\""),
        (Box::new(|v| { v.as_object_mut().unwrap().insert("titel".into(), json!("x")); }), "the sheet has an unknown field \"titel\""),
        (Box::new(|v| { shot(v, "fit")["cues"]["caption"] = json!({ "for": 0.3 }); }), "shots[0] \"fit\".cues.caption.at is missing"),
        (Box::new(|v| { shot(v, "fit")["cues"]["caption"] = json!({ "at": -1 }); }), "shots[0] \"fit\".cues.caption.at is -1; it can't be below 0"),
        (Box::new(|v| { shot(v, "fit")["cues"]["caption"] = json!({ "at": 0.3, "dur": 1 }); }), "shots[0] \"fit\".cues.caption has an unknown field \"dur\" (its fields are at, for, why)"),
        (Box::new(|v| { shot(v, "fit")["pattern"] = json!("map-fitt"); }), "\"map-fitt\" isn't a pattern Delve has"),
        (Box::new(|v| { shot(v, "tear")["settings"].as_object_mut().unwrap().remove("rows"); }), "shots[1] \"tear\".settings.rows is missing (how many lines of print)"),
        (Box::new(|v| { shot(v, "tear")["settings"]["row_every"] = json!(0.22); }), "shots[1] \"tear\".settings.row_every should be an object"),
        (Box::new(|v| { shot(v, "fit")["cues"]["slide"] = json!({ "at": 1.2 }); }), "cue \"slide\" needs a \"for\" (how long the slide takes)"),
        (Box::new(|v| { shot(v, "fit")["text"][1]["colour"] = json!("coral"); }), "shots[0] \"fit\".text[1] has an unknown field \"colour\""),
        (Box::new(|v| { shot(v, "fit")["text"][0]["cue"] = json!("captoin"); }), "shots[0] \"fit\".text[0].cue is \"captoin\", which isn't one of this shot's cues"),
        (Box::new(|v| { shot(v, "fit")["text"][0]["face"] = json!("comic"); }), "shots[0] \"fit\".text[0].face is \"comic\"; the faces are serif, serif-light, serif-italic, math, mono, mono-medium"),
        (Box::new(|v| { shot(v, "fit")["text"][0]["color"] = json!("teal"); }), "shots[0] \"fit\".text[0].color is \"teal\", which isn't in the palette"),
        (Box::new(|v| { shot(v, "fit")["text"][0]["size"] = json!(20); }), "below the smallest type (34 px)"),
        (Box::new(|v| { shot(v, "fit")["cues"].as_object_mut().unwrap().remove("start"); }), "shots[0] \"fit\".cues has no \"start\""),
        (Box::new(|v| { step(v, "print-runs-on")["cues"] = json!([]); step(v, "print-runs-on")["sounds"] = json!([]); }), "cue \"tear.print\" is in no step"),
        (Box::new(|v| { step(v, "print-runs-on")["cues"] = json!([]); }), "steps[7] \"print-runs-on\".sounds[0].cue is \"tear.print\", which isn't one of this step's cues"),
        (Box::new(|v| { step(v, "map-1912")["cues"] = json!(["fit.small", "fit.caption"]); }), "cue \"fit.caption\" is in two steps, \"coasts\" and \"map-1912\""),
        (Box::new(|v| { step(v, "map-1912")["start"] = json!({ "at": 1.0 }); }), "steps[1] \"map-1912\": cue \"fit.small\" at 0.9 s is outside the step's window (1 s up to 1.2 s, the next step's start)"),
        (Box::new(|v| { step(v, "coasts")["cues"] = json!(["fit.start", "tear.caption"]); }), "steps[0] \"coasts\".cues[1] is \"tear.caption\", but shot \"tear\" has no cue \"caption\""),
        (Box::new(|v| { step(v, "slide")["sounds"][0]["cue"] = json!("fit.edge"); }), "steps[2] \"slide\".sounds[0].cue is \"fit.edge\", which isn't one of this step's cues"),
        (Box::new(|v| { step(v, "slide")["page"] = json!("Bullard et al"); }), "steps[2] \"slide\".page is \"Bullard et al\"; a library page id is lower-case words joined by -"),
        (Box::new(|v| { step(v, "slide")["settle"] = json!({ "at": 1.0 }); }), "steps[2] \"slide\" settles (1 s) before it starts (1.2 s)"),
        (Box::new(|v| v["assets"]["map"] = json!("nowhere.json")), "asset \"map\": can't read"),
        (Box::new(|v| v["assets"]["avatar"] = json!("map.json")), "asset \"avatar\": can't read the picture"),
        (Box::new(|v| { shot(v, "lines")["settings"]["links"][2]["rest"] = json!("Cape fold belt and sierras"); }), "a label with no name is two places joined by one ↔"),
        (Box::new(|v| { v["palette"].as_object_mut().unwrap().remove("ink"); }), "palette is missing ink; the patterns draw with ink, ink2, bone, ash, graphite, coral"),
        (Box::new(|v| { shot(v, "fit")["text"][0]["text"] = json!("Two coasts\nthat seem to fit."); }), "\"Two coasts\\nthat seem to fit.\" has a line break or other control character"),
        (Box::new(|v| { shot(v, "lines")["settings"]["links"][0]["name"] = json!("ὥρα\na"); }), "has a line break or other control character"),
        (Box::new(|v| v["post"] = json!({ "vignette": 2 })), "post.vignette is 2; it's how much the corners darken, 0 to 1"),
        // Bloom: each setting out of its range, and a setting Delve doesn't have.
        (Box::new(|v| v["post"]["bloom"] = json!(3)), "post.bloom is 3; it's how strongly bright lines glow, 0 to 2"),
        (Box::new(|v| v["post"]["bloom"] = json!(-0.5)), "post.bloom is -0.5; it can't be below 0"),
        (Box::new(|v| v["post"]["bloom"] = json!("on")), "post.bloom should be a number"),
        (Box::new(|v| v["post"]["bloom_threshold"] = json!(3)), "post.bloom_threshold is 3; it's the linear brightness its soft knee is centred on, 0 to 2"),
        (Box::new(|v| v["post"]["bloom_knee"] = json!(1.5)), "post.bloom_knee is 1.5; it's how softly the glow starts, 0 to 1"),
        (Box::new(|v| v["post"]["bloom_radius"] = json!(2)), "post.bloom_radius is 2; it's how far the glow spreads, 0 to 1"),
        (Box::new(|v| v["post"]["bloom_size"] = json!(1)), "post has an unknown field \"bloom_size\""),
        (Box::new(|v| v["post"]["halation"] = json!(0.2)), "post has an unknown field \"halation\""),
        // Wave 4: type under the floor, wherever a size is set.
        (Box::new(|v| v["layout"]["small"] = json!(28)), "layout.small is 28 px; the smallest type is 34 px"),
        (Box::new(|v| { shot(v, "words")["settings"]["size"] = json!(30); }), "shots[5] \"words\".settings.size is 30 px, below the smallest type (34 px)"),
        (Box::new(|v| { shot(v, "code")["settings"]["size"] = json!(20); }), "shots[4] \"code\".settings.size is 20 px, below the smallest type"),
        (Box::new(|v| { shot(v, "lines")["settings"]["rows"]["size"] = json!(33); }), "shots[2] \"lines\".settings.rows.size is 33 px, below the smallest type"),
        // A step with no page.
        (Box::new(|v| { step(v, "slide").as_object_mut().unwrap().remove("page"); }), "steps[2] \"slide\".page is missing"),
    ];
    for (edit, want) in cases {
        let got = error_after(edit);
        assert!(got.contains(want), "\nwanted: {want}\n   got: {got}");
    }
    // Not JSON at all.
    let e = Sheet::parse("{ \"format\": ", &dir()).unwrap_err();
    assert!(e.starts_with("isn't valid JSON (line 1"), "{e}");
    // A file that isn't there names itself.
    let e = Sheet::load(Path::new("/nowhere/sheet.json")).unwrap_err();
    assert!(e.contains("can't read the cue sheet /nowhere/sheet.json"), "{e}");
}

/// The step plan is the web prototype's (its `warp.ts` run on the draft's
/// cues.json and steps.json): every shift, arrival, settle and hold.
#[test]
fn the_step_plan_matches_the_prototypes() {
    let plan = Plan::new(&fixture());
    #[rustfmt::skip]
    let want: [(&str, f64, f64, f64, f64); 26] = [
        ("coasts", 0.0, 0.0, 1.3, 1.449), ("map-1912", 0.55, 1.449, 1.9, 2.049), ("slide", 0.85, 2.049, 4.05, 4.449),
        ("edge", 0.85, 4.449, 5.35, 6.249), ("look", 0.85, 6.249, 7.35, 7.499), ("test", 1.0, 7.499, 8.55, 8.999),
        ("fit-back", 1.0, 8.999, 9.6, 9.899), ("print-runs-on", 1.0, 9.899, 11.64, 12.399), ("lines", 1.0, 12.399, 13.5, 13.649),
        ("mesosaurus", 1.85, 13.649, 14.55, 14.849), ("glossopteris", 1.85, 14.849, 15.75, 16.049), ("fold-belt", 1.85, 16.049, 16.95, 17.749),
        ("separate", 1.85, 17.749, 18.2, 19.049), ("doubted", 1.85, 19.049, 20.25, 20.549), ("hess", 1.85, 20.549, 21.55, 21.849),
        ("prediction", 1.85, 21.849, 24.85, 25.049), ("found", 1.85, 25.049, 25.85, 26.249), ("bible-code", 1.85, 26.249, 26.9, 27.049),
        ("grid", 2.05, 27.049, 27.75, 27.899), ("hit", 2.4, 27.899, 29.48, 29.629), ("critics", 2.63, 29.629, 30.08, 30.929),
        ("wiggle-room", 2.63, 30.929, 31.38, 32.429), ("four-tests", 2.63, 32.429, 34.43, 34.579), ("payoff", 2.68, 34.579, 35.08, 35.479),
        ("whewell", 2.68, 35.479, 35.98, 36.679), ("end", 2.68, 36.679, 37.48, 37.63),
    ];
    assert_eq!(plan.steps.len(), want.len());
    for (s, (id, shift, from, to, hold)) in plan.steps.iter().zip(want) {
        assert_eq!(s.id, id);
        for (got, w, what) in [(s.shift, shift, "shift"), (s.from, from, "from"), (s.to, to, "to"), (s.hold, hold, "hold")] {
            assert!((got - w).abs() < 1e-9, "{id} {what}: {got} vs {w}");
        }
    }
    assert!((plan.end - 39.68).abs() < 1e-9);
}

#[test]
fn step_time_moves_times_and_never_durations() {
    let sheet = fixture();
    let plan = Plan::new(&sheet);
    let stepped = plan.step_sheet(&sheet);
    let (a, b) = (&sheet.shots[1], &stepped.shots[1]);
    // tear.tear is in "test" (shift 1.0): its time moves, its length doesn't.
    assert!((b.cues["tear"].at - (a.cues["tear"].at + 1.0)).abs() < 1e-9);
    assert_eq!(b.cues["tear"].dur, a.cues["tear"].dur);
    // The shot's start moves with its first step ("look", 0.85).
    assert!((b.start() - (a.start() + 0.85)).abs() < 1e-9);
    // Settings' durations ("row_every") and offsets ("after") are untouched: same pattern data.
    assert_eq!(format!("{:?}", a.pattern), format!("{:?}", b.pattern));
    assert_eq!(a.source, b.source);
    assert!((stepped.end - 39.68).abs() < 1e-9);
    // Cues within one step keep their spacing.
    let gap = |s: &Sheet| s.shots[0].cues["label"].at - s.shots[0].cues["edge"].at;
    assert!((gap(&sheet) - gap(&stepped)).abs() < 1e-9);
}

#[test]
fn arriving_plays_once_then_holds_and_reduced_motion_cuts() {
    let plan = Plan::new(&fixture());
    let s = &plan.steps[2]; // slide
    assert_eq!(plan.arriving(2, 0.0, false), s.from);
    assert!((plan.arriving(2, 1.0, false) - (s.from + 1.0)).abs() < 1e-9);
    assert_eq!(plan.arriving(2, 1000.0, false), s.hold, "holds, never loops");
    assert_eq!(plan.arriving(2, 0.0, true), s.hold, "reduced motion: a cut");
    assert_eq!(plan.held(2), s.hold);
    assert_eq!(plan.step_at(s.from + 0.01), 2);
    assert_eq!(plan.step_at(0.0), 0);
}

#[test]
fn autoplay_maps_wall_time_to_step_time_at_any_speed() {
    let plan = Plan::new(&fixture());
    let one = Autoplay::new(&plan, 1.0, false);
    let two = Autoplay::new(&plan, 2.0, false);
    // Twice as fast, half as long, but no hold under 1.2 s (the floor).
    let floored: f64 = plan.steps.iter().map(|s| (time::HOLD_FLOOR - s.read / 2.0).max(0.0)).sum();
    assert!((two.length * 2.0 - one.length - 2.0 * floored).abs() < 1e-9, "{} {} {floored}", two.length, one.length);
    assert_eq!(one.at(0.0), (0, 0.0));
    let last = plan.steps.len() - 1;
    // It ends after the closing fade, on the piece's last frame.
    let (i, t) = one.at(one.length);
    assert!(i == last && (t - plan.end).abs() < 1e-9, "{i} {t}");
    // Step time only goes forward, and every step is reached in order.
    let mut prev = (0usize, -1.0f64);
    let mut n = 0.0;
    while n <= one.length {
        let now = one.at(n);
        assert!(now.1 >= prev.1 - 1e-9 && now.0 >= prev.0, "at {n}: {now:?} after {prev:?}");
        prev = now;
        n += 1.0 / 30.0;
    }
    // Each step holds for its reading time (decision, Nov 28 2026): 0.9 s
    // + 0.28 s a new word at 1×, at least 1.5 s.
    assert!((read_time(6) - 2.58).abs() < 1e-9);
    assert_eq!(read_time(0), 1.5);
    // Reduced motion: no moves, only the held frames (and at the very end,
    // the closing fade cut to its last frame).
    let still = Autoplay::new(&plan, 1.0, true);
    for k in 0..199 {
        let (i, t) = still.at(k as f64 * still.length / 199.0);
        assert_eq!(t, plan.steps[i].hold);
    }
    assert!((still.at(still.length).1 - plan.end).abs() < 1e-9);
    assert!(still.length < one.length);
}

fn diff(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

#[test]
fn frames_are_deterministic_and_held_frames_hold_still() {
    let sheet = fixture();
    let plan = Plan::new(&sheet);
    let stepped = plan.step_sheet(&sheet);
    let mut r = Renderer::new();
    // The same frame twice is the same frame.
    let a = r.frame(&sheet, 12.9);
    let b = Renderer::new().frame(&sheet, 12.9);
    assert_eq!(a.rgb, b.rgb);
    assert_eq!((a.w, a.h, a.rgb.len()), (1080, 1920, 1080 * 1920 * 3));
    // A step's frame is still from its settle to its hold: nothing loops or creeps.
    for i in [0, 3, 7, 15, 19, 22, 24] {
        let s = &plan.steps[i];
        let settled = r.frame(&stepped, s.to + 0.06);
        let held = r.frame(&stepped, s.hold);
        assert_eq!(diff(&settled.rgb, &held.rgb), 0, "step {} \"{}\" moves while held", i + 1, s.id);
    }
    // Arriving at step 3 starts from step 2's held frame.
    let arrive = r.frame(&stepped, plan.arriving(2, 0.0, false));
    let before = r.frame(&stepped, plan.held(1));
    assert_eq!(diff(&arrive.rgb, &before.rgb), 0);
    // Piece time and step time agree before any shift (the first step).
    let t = 0.8;
    assert_eq!(diff(&r.frame(&sheet, t).rgb, &r.frame(&stepped, t).rgb), 0);
    // The end fades fully to black.
    let end = r.frame(&sheet, sheet.end);
    assert!(end.rgb.iter().all(|c| *c == 0));
}

/// FNV-1a over a frame's bytes: a short stand-in for "the same bytes".
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// A sheet with no `post.bloom` draws exactly what it drew before bloom
/// existed: these are the frames' checksums from main at b68e1a9.
#[test]
fn a_sheet_without_bloom_draws_the_same_bytes_as_before_bloom() {
    let sheet = fixture();
    assert_eq!(sheet.post.bloom, super::sheet::Bloom::default());
    assert_eq!(sheet.post.bloom.strength, 0.0);
    let stepped = Plan::new(&sheet).step_sheet(&sheet);
    let mut r = Renderer::new();
    let got = [fnv(&r.frame(&sheet, 12.9).rgb), fnv(&r.frame(&sheet, 24.0).rgb), fnv(&r.frame_sized(&stepped, 3.0, 390).rgb)];
    assert_eq!(got, BEFORE_BLOOM, "{got:#x?}");
}

const BEFORE_BLOOM: [u64; 3] = [0xfa5d_7290_4300_17fd, 0x959d_2776_c34a_cac7, 0xdd12_7e4f_d773_0d65];

#[test]
fn bloom_settings_load_with_the_web_engines_defaults() {
    let mut v = fixture_value();
    v["post"]["bloom"] = json!(0.55);
    let b = load(&v).unwrap().post.bloom;
    assert_eq!((b.strength, b.threshold, b.knee, b.radius), (0.55, 0.85, 0.5, 0.75));
    v["post"]["bloom_threshold"] = json!(0.6);
    v["post"]["bloom_knee"] = json!(0.3);
    v["post"]["bloom_radius"] = json!(0.25);
    let b = load(&v).unwrap().post.bloom;
    assert_eq!((b.strength, b.threshold, b.knee, b.radius), (0.55, 0.6, 0.3, 0.25));
}

/// Bloom on: the same sheet and time give the same bytes twice, and they
/// aren't the frame without bloom.
#[test]
fn bloom_frames_are_deterministic() {
    let mut v = fixture_value();
    let plain = load(&v).unwrap();
    v["post"]["bloom"] = json!(0.55);
    let sheet = load(&v).unwrap();
    for t in [3.0, 24.0] {
        let a = Renderer::new().frame_sized(&sheet, t, 540);
        let b = Renderer::new().frame_sized(&sheet, t, 540);
        assert!(a.rgb == b.rgb, "at {t} s the two renders differ");
        let off = Renderer::new().frame_sized(&plain, t, 540);
        assert!(diff(&a.rgb, &off.rgb) > 100, "at {t} s bloom changed nothing");
    }
}

#[test]
fn the_render_command_is_parsed_in_words() {
    let a = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert_eq!(parse(&a(&["render", "s.json", "--at", "2.5", "--out", "f.png"])).unwrap(), Command::Render { sheet: "s.json".into(), want: Want::At(2.5), out: Some("f.png".into()) });
    assert_eq!(parse(&a(&["render", "s.json", "--step", "3", "--out", "f.png"])).unwrap(), Command::Render { sheet: "s.json".into(), want: Want::Step { n: 3, arriving: None }, out: Some("f.png".into()) });
    assert_eq!(
        parse(&a(&["render", "s.json", "--frames", "d", "--autoplay", "1.5", "--reduced-motion"])).unwrap(),
        Command::Render { sheet: "s.json".into(), want: Want::Frames { dir: "d".into(), fps: 30.0, from: None, to: None, autoplay: Some(1.5), reduced: true }, out: None }
    );
    assert_eq!(parse(&a(&["check", "s.json"])).unwrap(), Command::Check("s.json".into(), None));
    assert_eq!(parse(&a(&["check", "s.json", "--dir", "lib"])).unwrap(), Command::Check("s.json".into(), Some("lib".into())));
    assert_eq!(
        parse(&a(&["new", "explain-entropy", "--parent", "what-is-entropy", "--music", "m"])).unwrap(),
        Command::New { name: "explain-entropy".into(), parent: "what-is-entropy".into(), dir: None, music: Some("m".into()), by: None, avatar: None }
    );
    assert_eq!(
        parse(&a(&["new", "explain-entropy", "--parent", "what-is-entropy", "--by", "Alice", "--avatar", "a.png"])).unwrap(),
        Command::New { name: "explain-entropy".into(), parent: "what-is-entropy".into(), dir: None, music: None, by: Some("Alice".into()), avatar: Some("a.png".into()) }
    );
    assert_eq!(parse(&a(&["sheet", "video-x", "x.json"])).unwrap(), Command::Point { page: "video-x".into(), sheet: "x.json".into(), dir: None });
    for (bad, want) in [
        (&["check", "s.json", "--out", "x"][..], "check doesn't take --out"),
        (&["check", "s.json", "--dir"], "--dir needs a value"),
        (&["new", "entropy", "--parent", "p"], "isn't a piece's name"),
        (&["new", "explain-Entropy", "--parent", "p"], "isn't a piece's name"),
        (&["new", "explain-entropy"], "new needs --parent PAGE"),
        (&["new", "explain-entropy", "--parent", "p", "--parent", "q"], "--parent is given twice"),
        (&["new"], "which piece?"),
        (&["sheet", "video-x"], "which sheet?"),
    ] {
        let e = parse(&a(bad)).unwrap_err();
        assert!(e.contains(want), "{bad:?}: {e}");
    }
    for (bad, want) in [
        (&["render", "s.json", "--at", "1"][..], "one frame needs --out"),
        (&["render", "s.json", "--at", "1", "--step", "2", "--out", "f"], "one of --at, --step or --frames"),
        (&["render", "s.json", "--step", "0", "--out", "f"], "from 1"),
        (&["render", "s.json", "--at", "soon", "--out", "f"], "not \"soon\""),
        (&["render", "s.json", "--at", "1", "--fps", "30", "--out", "f"], "go with --frames"),
        (&["render", "s.json", "--frames", "d", "--fps", "0"], "above 0"),
        (&["render", "s.json", "--frames", "d", "--fps", "1e300"], "up to 240"),
        (&["render", "s.json", "--frames", "d", "--reduced-motion"], "--reduced-motion goes with --autoplay"),
        (&["render", "s.json", "--arriving", "1", "--at", "1", "--out", "f"], "--arriving goes with --step"),
        (&["render", "s.json", "--frames", "d", "--out", "f"], "--out is for one frame"),
        (&["render"], "which cue sheet?"),
        (&["play", "s.json"], "isn't an explainer command"),
    ] {
        let e = parse(&a(bad)).unwrap_err();
        assert!(e.contains(want), "{bad:?}: {e}");
    }
}

#[test]
fn a_frames_folder_that_already_holds_frames_is_refused() {
    use super::export::prepare_dir;
    let dir = delve::testdir::TestDir::unmade("explainer-frames");
    // A new folder, and an existing one with other files, are both fine.
    prepare_dir(&dir).expect("a new folder is made");
    std::fs::write(dir.join("notes.txt"), "kept").unwrap();
    prepare_dir(&dir).expect("other files don't count");
    // One old frame refuses it, so two sets never mix.
    std::fs::write(dir.join("frame-00001.png"), "old").unwrap();
    let e = prepare_dir(&dir).unwrap_err();
    assert!(e.contains("already holds frames"), "{e}");
    // A file where the folder should be.
    let file = dir.join("notes.txt");
    assert!(prepare_dir(&file).unwrap_err().contains("is a file"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- wave 4: the authoring checks (the scaffold and `sheet` write
// library pages, so their tests are the program's: src/explainer/tests.rs)

/// A fresh scratch folder of its own (tests run side by side).
fn scratch(name: &str) -> delve::testdir::TestDir {
    delve::testdir::TestDir::new(&format!("explainer-{name}"))
}

/// A small library: the root and the pages given as (id, frontmatter lines).
fn library(pages: &[(&str, &str)]) -> delve::testdir::TestDir {
    let dir = scratch("library");
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    for (id, front) in pages {
        std::fs::write(dir.join("pages").join(format!("{id}.md")), format!("---\n{front}\n---\nText.\n")).unwrap();
    }
    dir
}

#[test]
fn the_check_names_each_authoring_mistake_by_step() {
    use delve::graph;
    let mut v = fixture_value();
    step(&mut v, "slide")["sounds"][0]["voice"] = json!("rumbel");
    step(&mut v, "slide")["sounds"][0]["gian"] = json!(0.3);
    let sheet = load(&v).expect("loads: the synth's words are the check's");
    let lib = library(&[("bullard-everett-and-smith-fitted-the-atlantic-continents-by", "title: Bullard")]);
    let g = graph::load(&lib);
    let found = super::problems(&sheet, Some(&|id: &str| g.get(id).is_some()));
    assert!(found.contains(&"step 3 \"slide\": sound 1 asks for the voice \"rumbel\", which the synth doesn't have (thock, scratch, pluck, chime, ping-run, tick-stripes, pluck-nodes, bell, tear, sweep, rumble)".to_string()), "{found:#?}");
    assert!(found.iter().any(|p| p.starts_with("step 3 \"slide\": sound 1 has \"gian\", which no voice reads")), "{found:#?}");
    // Every step but slide rests on a page this small library hasn't got.
    assert!(found.contains(&"step 1 \"coasts\" rests on the page \"wegener-got-the-idea-from-the-parallel-atlantic-coasts\", which isn't in the library".to_string()), "{found:#?}");
    assert!(!found.iter().any(|p| p.starts_with("step 3 \"slide\" rests")));
    // The fixture as it is: its sounds are all the synth's.
    assert!(super::problems(&fixture(), None).is_empty());
    let _ = std::fs::remove_dir_all(&lib);
}

// ---------------------------------------------------------------- loop

fn loop_dir() -> PathBuf {
    repo().join("fixtures/explainers/loop")
}

fn loop_value() -> Value {
    serde_json::from_str(&std::fs::read_to_string(loop_dir().join("loop.json")).unwrap()).unwrap()
}

fn loop_error(edit: impl FnOnce(&mut Value)) -> String {
    let mut v = loop_value();
    edit(&mut v);
    match Sheet::parse(&v.to_string(), &loop_dir()) {
        Ok(_) => panic!("loaded, but should have been refused"),
        Err(e) => e,
    }
}

#[test]
fn the_loop_fixture_loads_draws_its_glyphs_and_lands_clear() {
    let s = Sheet::load(&loop_dir().join("loop.json")).expect("the loop fixture loads");
    assert_eq!((s.shots.len(), s.steps.len()), (3, 11));
    let mut fonts = Fonts::new();
    assert!(glyph_gaps(&s, &mut fonts).is_empty());
    assert!(super::problems(&s, None).is_empty(), "{:?}", super::problems(&s, None));
    assert!(super::layout_gaps(&s, &mut fonts).is_empty(), "{:?}", super::layout_gaps(&s, &mut fonts));
    // The shot list's words, exactly (and the error bar's).
    let words: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    for w in ["sense: 18°", "compare: goal 21°", "act: heat on", "the room warms", "sense: flyballs spread", "compare: too fast", "act: close the throttle", "the engine slows", "sense: eye on the pencil", "compare: how far off?", "act: move the hand", "the gap shrinks", "error"] {
        assert!(words.iter().any(|x| x == w), "missing \"{w}\"");
    }
}

#[test]
fn a_loop_refuses_bad_settings_in_words() {
    let e = loop_error(|v| {
        let nodes = v["shots"][0]["settings"]["nodes"].as_array_mut().unwrap();
        nodes.truncate(2);
    });
    assert!(e.contains("has 2 nodes; a loop has 3 to 5"), "{e}");
    let e = loop_error(|v| {
        let nodes = v["shots"][0]["settings"]["nodes"].as_array_mut().unwrap();
        let more: Vec<Value> = nodes.to_vec();
        nodes.extend(more);
    });
    assert!(e.contains("has 8 nodes"), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["nodes"][1]["label"] = json!(" "));
    assert!(e.contains("nodes[1].label is empty"), "{e}");
    let e = loop_error(|v| {
        v["shots"][0]["settings"]["nodes"][2].as_object_mut().unwrap().remove("label");
    });
    assert!(e.contains("nodes[2].label is missing"), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["wobble"] = json!(1));
    assert!(e.contains("unknown field \"wobble\""), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["size"] = json!(30));
    assert!(e.contains("settings.size is 30 px, below the smallest type"), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["error"]["node"] = json!(4));
    assert!(e.contains("error.node is 4; it's a node's number, 0 to 3"), "{e}");
    let e = loop_error(|v| v["shots"][0]["cues"]["lap"] = json!({ "at": 3.2 }));
    assert!(e.contains("needs a \"for\""), "{e}");
    let e = loop_error(|v| v["shots"][1]["settings"]["passes"][1]["overshoot"] = json!(60));
    assert!(e.contains("more than half the way"), "{e}");
    let e = loop_error(|v| v["shots"][2]["cues"]["pass2"] = json!({ "at": 15.0, "for": 1.4 }));
    assert!(e.contains("before the trip on \"pass1\" has ended"), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["relabel"] = json!([{ "cue": "small", "labels": ["a", "b"] }]));
    assert!(e.contains("has 2 labels for 4 nodes"), "{e}");
    let e = loop_error(|v| {
        v["shots"][0]["cues"]["swap"] = json!({ "at": 6.6 });
        v["steps"][2]["cues"].as_array_mut().unwrap().push(json!("thermostat.swap"));
        let four = json!(["a", "b", "c", "d"]);
        v["shots"][0]["settings"]["relabel"] = json!([{ "cue": "small", "labels": four }, { "cue": "swap", "labels": four }]);
    });
    assert!(e.contains("before the relabel on \"small\" has faded in"), "{e}");
    let e = loop_error(|v| v["shots"][0]["settings"]["highlight"] = json!({ "node": 2, "after": 1.5 }));
    assert!(e.contains("highlight has an \"after\" but no \"cue\""), "{e}");
}

#[test]
fn a_loop_label_off_the_frame_or_over_another_is_named() {
    let mut v = loop_value();
    v["shots"][0]["settings"]["ring"]["cx"] = json!(800);
    v["shots"][0]["settings"]["ring"]["cy"] = json!(1400);
    let s = Sheet::parse(&v.to_string(), &loop_dir()).unwrap();
    let gaps = super::layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.contains("bottom quarter")), "{gaps:?}");
    // A label wider than the room left of Shorts' buttons.
    let mut v = loop_value();
    v["shots"][0]["settings"]["nodes"][1]["side"] = json!("right");
    let s = Sheet::parse(&v.to_string(), &loop_dir()).unwrap();
    let gaps = super::layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.contains("past Shorts' right edge")), "{gaps:?}");
    // The error bar's word counts, at its real width.
    let mut v = loop_value();
    v["shots"][0]["settings"]["error"] = json!({ "node": 1, "label": "error signal from the dial", "width": 60 });
    let s = Sheet::parse(&v.to_string(), &loop_dir()).unwrap();
    let gaps = super::layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.contains("error bar crosses the ring")), "{gaps:?}");
    let mut v = loop_value();
    v["shots"][0]["settings"]["ring"] = json!({ "cx": 520, "cy": 790, "rx": 120 });
    let s = Sheet::parse(&v.to_string(), &loop_dir()).unwrap();
    let gaps = super::layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.contains("overlaps node")), "{gaps:?}");
}

#[test]
fn a_pluck_per_node_follows_the_dot_and_needs_a_pass() {
    let s = Sheet::load(&loop_dir().join("loop.json")).unwrap();
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let events = super::synth::events(&stepped, &plan);
    // The thermostat's lap reaches four nodes: four plucks, in order, inside the lap.
    let lap = stepped.shots[0].at("lap");
    let plucks: Vec<f64> = events.iter().filter(|e| e.step == 1 && e.voice == "pluck").map(|e| e.at).collect();
    assert_eq!(plucks.len(), 4);
    assert!(plucks.windows(2).all(|w| w[0] < w[1]) && plucks[0] > lap && plucks[3] <= lap + 2.4 + 1e-6, "{plucks:?}");
    // The overshoot reaches one node.
    assert_eq!(events.iter().filter(|e| e.step == 5 && e.voice == "pluck").count(), 1);
    // On a cue that isn't a pass, the check names it.
    let mut v = loop_value();
    v["steps"][2]["sounds"][0]["voice"] = json!("pluck-nodes");
    let s = Sheet::parse(&v.to_string(), &loop_dir()).unwrap();
    let p = super::problems(&s, None);
    assert!(p.iter().any(|x| x.contains("pluck-nodes on \"thermostat.small\", which isn't a loop's pass")), "{p:?}");
}

#[test]
fn a_loop_holds_still_when_held_and_its_dot_moves_only_on_a_pass() {
    let s = Sheet::load(&loop_dir().join("loop.json")).unwrap();
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let mut r = Renderer::new();
    for (i, st) in plan.steps.iter().enumerate() {
        let settled = r.frame(&stepped, st.to + 0.06);
        let held = r.frame(&stepped, st.hold);
        assert_eq!(diff(&settled.rgb, &held.rgb), 0, "step {} \"{}\" moves while held", i + 1, st.id);
    }
    // Mid-lap differs from just before it.
    let lap = s.shots[0].at("lap");
    let before = r.frame(&s, lap - 0.01);
    let mid = r.frame(&s, lap + 1.2);
    assert!(diff(&before.rgb, &mid.rgb) > 0);
}

#[test]
fn relabelled_words_cross_fade_once() {
    let mut v = loop_value();
    v["shots"][0]["cues"]["swap"] = json!({ "at": 6.9 });
    v["steps"][2]["cues"].as_array_mut().unwrap().push(json!("thermostat.swap"));
    v["shots"][0]["settings"]["relabel"] = json!([{ "cue": "swap", "labels": ["one", "two", "three", "four"] }]);
    v["shots"][0]["settings"]["highlight"] = json!({ "arc": 0 });
    let s = Sheet::parse(&v.to_string(), &loop_dir()).expect("relabel loads");
    let words: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    assert!(words.contains(&"three".to_string()));
    let mut r = Renderer::new();
    // The small caption has landed by 6.89; only the words change after it.
    let (a, mid, b, after) = (r.frame(&s, 6.89), r.frame(&s, 7.1), r.frame(&s, 7.42), r.frame(&s, 7.48));
    assert!(diff(&a.rgb, &mid.rgb) > 0 && diff(&mid.rgb, &b.rgb) > 0 && diff(&a.rgb, &b.rgb) > 0);
    assert_eq!(diff(&b.rgb, &after.rgb), 0, "the cross-fade happens once and holds");
}
