//! A move's length by name, and the check that holds a sheet to the five
//! (`strict_lengths`). The fixtures are edited in memory; the names and
//! their seconds are written out here, not read from the code's table.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::super::lengths::exceptions;
use super::super::render::Renderer;
use super::super::sheet::Sheet;
use super::super::{check, problems};
use super::{dir, fixture_value, loop_dir, loop_value, repo, shot, step};

const NAMES: [(&str, f64); 5] = [("tick", 0.2), ("small", 0.5), ("move", 0.8), ("lap", 1.4), ("big", 2.4)];
/// The five as every message lists them.
const LIST: &str = "tick (0.2 s), small (0.5 s), move (0.8 s), lap (1.4 s), big (2.4 s)";

fn fixture_of(name: &str) -> (Value, PathBuf) {
    match name {
        "consilience" => (fixture_value(), dir()),
        "loop" => (loop_value(), loop_dir()),
        other => {
            let at = repo().join("fixtures/explainers").join(other);
            (serde_json::from_str(&std::fs::read_to_string(at.join(format!("{other}.json"))).unwrap()).unwrap(), at)
        }
    }
}

fn load_with(name: &str, edit: impl FnOnce(&mut Value)) -> Result<Sheet, String> {
    let (mut v, at) = fixture_of(name);
    edit(&mut v);
    Sheet::parse(&v.to_string(), &at)
}

fn refusal(name: &str, edit: impl FnOnce(&mut Value)) -> String {
    match load_with(name, edit) {
        Ok(_) => panic!("loaded, but should have been refused"),
        Err(e) => e,
    }
}

/// Puts `value` at `at` ("settings.bars.0.to.for") in a shot, making the
/// objects on the way.
fn put(v: &mut Value, id: &str, at: &str, value: Value) {
    let mut here = shot(v, id);
    for key in at.split('.') {
        here = match key.parse::<usize>() {
            Ok(i) => &mut here[i],
            Err(_) => &mut here[key],
        };
    }
    *here = value;
}

/// Every setting that is a move's length (docs/explainer-cues.md,
/// "Lengths"): the fixture, its shot, the pattern, and where the `for` goes.
const SETTINGS: [(&str, &str, &str, &str); 16] = [
    ("consilience", "fit", "map-fit", "settings.appear.for"),
    ("consilience", "lines", "map-links", "settings.draw.for"),
    ("consilience", "tear", "tear", "settings.row_every.for"),
    ("consilience", "ridge", "ridge", "settings.appear_for.for"),
    ("consilience", "code", "letter-grid", "settings.hit_every.for"),
    ("consilience", "words", "terms", "settings.dim.for"),
    ("loop", "thermostat", "loop", "settings.appear_for.for"),
    ("loop", "thermostat", "loop", "settings.relabel_for.for"),
    ("loop", "thermostat", "loop", "settings.light_for.for"),
    ("crowd", "crowd", "crowd", "settings.cpu.appear_for.for"),
    ("crowd", "crowd", "crowd", "settings.gpu.appear_for.for"),
    ("crowd", "crowd", "crowd", "settings.step_every.for"),
    ("crowd", "crowd", "crowd", "settings.flash_for.for"),
    ("chart", "weeks", "chart", "settings.appear_for.for"),
    ("chart", "weeks", "chart", "settings.grow_for.for"),
    ("chart", "weeks", "chart", "settings.bars.0.to.for"),
];

fn pattern_of(name: &str, id: &str, at: &str, value: Value) -> Result<String, String> {
    let s = load_with(name, |v| put(v, id, at, value))?;
    Ok(format!("{:?}", s.shots.iter().find(|x| x.id == id).unwrap().pattern))
}

// ------------------------------------------------------- names, at load

#[test]
fn each_name_is_its_seconds() {
    for (name, seconds) in NAMES {
        let s = load_with("consilience", |v| shot(v, "fit")["cues"]["slide"]["for"] = json!(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(s.shots[0].cues["slide"].dur, Some(seconds), "{name}");
    }
}

#[test]
fn a_name_works_in_every_setting_that_is_a_moves_length() {
    for (fixture, id, pattern, at) in SETTINGS {
        let named = pattern_of(fixture, id, at, json!("tick")).unwrap_or_else(|e| panic!("{pattern} {at}: {e}"));
        assert_eq!(named, pattern_of(fixture, id, at, json!(0.2)).unwrap(), "{pattern} {at}: \"tick\" is 0.2");
        assert_ne!(named, pattern_of(fixture, id, at, json!(0.3)).unwrap(), "{pattern} {at}: the length is read");
    }
}

#[test]
fn a_name_works_in_a_line_charts_own_draw() {
    let at = |value: Value| load_with("chart", |v| shot(v, "speed")["settings"]["draw"] = json!({ "for": value })).map(|s| format!("{:?}", s.shots[0].pattern));
    assert_eq!(at(json!("big")).expect("loads"), at(json!(2.4)).unwrap());
    assert_ne!(at(json!("big")).unwrap(), at(json!(2.5)).unwrap());
}

#[test]
fn a_name_draws_what_its_number_draws() {
    let with = |value: Value| load_with("consilience", |v| shot(v, "fit")["cues"]["slide"]["for"] = value);
    let (named, number) = (with(json!("big")).expect("loads"), with(json!(2.4)).unwrap());
    let mut r = Renderer::new();
    // The slide runs 1.2 to 3.6 s.
    for (t, what) in [(2.0, "mid-slide"), (4.9, "held")] {
        assert!(r.frame(&named, t).rgb == r.frame(&number, t).rgb, "{what} differs");
    }
}

#[test]
fn a_wrong_name_is_refused_with_its_path_and_the_five() {
    for wrong in ["bigg", "Big", ""] {
        let cue = refusal("consilience", |v| shot(v, "fit")["cues"]["slide"]["for"] = json!(wrong));
        assert!(cue.contains(&format!("shots[0] \"fit\".cues.slide.for is \"{wrong}\"")) && cue.contains(LIST), "{cue}");
        let setting = refusal("consilience", |v| shot(v, "tear")["settings"]["row_every"]["for"] = json!(wrong));
        assert!(setting.contains(&format!("shots[1] \"tear\".settings.row_every.for is \"{wrong}\"")) && setting.contains(LIST), "{setting}");
    }
}

#[test]
fn a_name_where_it_isnt_a_moves_length_is_refused_in_words() {
    type Edit = fn(&mut Value);
    let cases: [(Edit, &str); 5] = [
        (|v| v["crossfade"] = json!({ "for": "small" }), "crossfade.for"),
        (|v| v["margin"] = json!({ "for": "tick" }), "margin.for"),
        (|v| step(v, "slide")["read"] = json!({ "for": "big" }), "steps[2] \"slide\".read.for"),
        (|v| shot(v, "fit")["text"][0]["fade"] = json!("small"), "shots[0] \"fit\".text[0].fade"),
        (|v| step(v, "slide")["sounds"][0]["for"] = json!("big"), "steps[2] \"slide\".sounds[0].for"),
    ];
    for (edit, path) in cases {
        let e = refusal("consilience", edit);
        assert!(e.contains(&format!("{path} is \"")) && e.contains("isn't a move's length") && e.contains("number of seconds"), "{path}: {e}");
    }
}

// ------------------------------------------------------------------ why

#[test]
fn a_why_goes_beside_a_cues_for_and_every_settings_for() {
    load_with("consilience", |v| shot(v, "fit")["cues"]["slide"]["why"] = json!("two oceans wide")).expect("beside a cue's for");
    for (fixture, id, pattern, at) in SETTINGS {
        let why = format!("{}.why", at.strip_suffix(".for").unwrap());
        let got = load_with(fixture, |v| {
            put(v, id, at, json!(0.3));
            put(v, id, &why, json!("a reason"));
        });
        assert!(got.is_ok(), "{pattern} {why}: {}", got.err().unwrap_or_default());
    }
    load_with("chart", |v| shot(v, "speed")["settings"]["draw"] = json!({ "for": 3.0, "why": "33 years" })).expect("beside a line's draw.for");
}

#[test]
fn a_why_is_refused_blank_not_text_or_with_no_for() {
    let slide = |why: Value| refusal("consilience", |v| shot(v, "fit")["cues"]["slide"]["why"] = why);
    let blank = slide(json!("  "));
    assert!(blank.contains("shots[0] \"fit\".cues.slide.why is empty"), "{blank}");
    let number = slide(json!(3));
    assert!(number.contains("shots[0] \"fit\".cues.slide.why should be text"), "{number}");
    let alone = refusal("consilience", |v| shot(v, "fit")["cues"]["caption"]["why"] = json!("a reason"));
    assert!(alone.contains("shots[0] \"fit\".cues.caption has a \"why\" but no \"for\""), "{alone}");
}

// ----------------------------------------------------------- the check

#[test]
fn a_sheet_that_doesnt_ask_for_strict_lengths_has_no_length_problems() {
    for name in ["consilience", "loop", "crowd", "chart"] {
        let s = load_with(name, |_| {}).unwrap();
        assert_eq!(problems(&s, None), Vec::<String>::new(), "{name} as committed");
    }
}

#[test]
fn strict_lengths_false_is_the_same_as_leaving_it_out() {
    let s = load_with("consilience", |v| v["strict_lengths"] = json!(false)).expect("loads");
    assert_eq!(problems(&s, None), Vec::<String>::new());
}

/// Consilience held to the five, with every length on the scale; then
/// `edit`. What the check names.
fn strict(edit: impl FnOnce(&mut Value)) -> Vec<String> {
    let s = load_with("consilience", |v| {
        v["strict_lengths"] = json!(true);
        shot(v, "fit")["cues"]["slide"]["for"] = json!(2.4);
        shot(v, "tear")["cues"]["fit"]["for"] = json!(0.8);
        shot(v, "tear")["settings"]["row_every"] = json!({ "for": 0.2 });
        shot(v, "lines")["settings"]["draw"] = json!({ "for": 0.8 });
        shot(v, "ridge")["settings"]["appear_for"] = json!({ "for": 0.5 });
        shot(v, "ridge")["cues"]["spread"]["for"] = json!(2.4);
        shot(v, "code")["settings"]["hit_every"] = json!({ "for": 0.2 });
        edit(v);
    });
    problems(&s.expect("loads"), None)
}

/// One line, about this field of this shot, with its seconds.
fn names_once(found: &[String], shot: &str, field: &str, seconds: &str) {
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].starts_with(&format!("{shot}: {field} is {seconds} s")), "{found:#?}");
    assert!(found[0].contains(LIST) && found[0].contains("\"why\""), "says the fix: {found:#?}");
}

#[test]
fn a_length_on_the_scale_passes_by_number_or_by_name() {
    assert_eq!(strict(|_| {}), Vec::<String>::new());
    assert_eq!(strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!(0.8)), Vec::<String>::new());
    assert_eq!(strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!("move")), Vec::<String>::new());
}

#[test]
fn nought_passes() {
    assert_eq!(strict(|v| shot(v, "fit")["settings"]["appear"]["for"] = json!(0)), Vec::<String>::new());
}

#[test]
fn a_hair_off_the_scale_is_named() {
    names_once(&strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!(0.79)), "S1 \"fit\"", "cues.edge.for", "0.79");
    names_once(&strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!(0.81)), "S1 \"fit\"", "cues.edge.for", "0.81");
    names_once(&strict(|v| shot(v, "tear")["settings"]["row_every"]["for"] = json!(0.21)), "S2 \"tear\"", "settings.row_every.for", "0.21");
}

#[test]
fn an_off_scale_length_passes_only_with_a_why() {
    let found = strict(|v| shot(v, "fit")["cues"]["slide"]["for"] = json!(3.0));
    names_once(&found, "S1 \"fit\"", "cues.slide.for", "3");
    let excused = strict(|v| shot(v, "fit")["cues"]["slide"] = json!({ "at": 1.2, "for": 3.0, "why": "two oceans wide" }));
    assert_eq!(excused, Vec::<String>::new());
}

#[test]
fn the_check_lists_each_exception_with_its_reason() {
    let with_why = |v: &mut Value| {
        shot(v, "fit")["cues"]["slide"] = json!({ "at": 1.2, "for": 3.0, "why": "two oceans wide" });
        // On the scale, so its why excuses nothing and isn't listed.
        shot(v, "fit")["cues"]["edge"]["why"] = json!("a short coast");
    };
    let strict = load_with("consilience", |v| {
        v["strict_lengths"] = json!(true);
        with_why(v);
    });
    assert_eq!(exceptions(&strict.unwrap()), ["S1 \"fit\": cues.slide.for is 3 s: two oceans wide"]);
    assert_eq!(exceptions(&load_with("consilience", with_why).unwrap()), Vec::<String>::new(), "not asked for");
}

#[test]
fn an_off_scale_default_is_named_and_says_to_set_it() {
    let cases = [
        ("consilience", 4, "ridge", "appear_for"),
        ("consilience", 3, "lines", "draw"),
        ("loop", 1, "thermostat", "light_for"),
        ("crowd", 1, "crowd", "flash_for"),
        ("chart", 2, "weeks", "grow_for"),
    ];
    for (fixture, n, id, field) in cases {
        let s = load_with(fixture, |v| {
            v["strict_lengths"] = json!(true);
            shot(v, id)["settings"].as_object_mut().unwrap().remove(field);
        })
        .expect("loads");
        let start = format!("S{n} \"{id}\": settings.{field} is 0.6 s");
        let found: Vec<String> = problems(&s, None).into_iter().filter(|p| p.starts_with(&start)).collect();
        assert_eq!(found.len(), 1, "{fixture} {field}: {:#?}", problems(&s, None));
        assert!(found[0].contains("default") && found[0].contains("set it") && found[0].contains(LIST), "{found:#?}");
        // Both fixes it gives, as it writes them, load and clear the line.
        assert!(found[0].contains("{ \"for\": \"move\" }"), "a name's shape: {found:#?}");
        assert!(found[0].contains("{ \"for\": 0.6, \"why\": \"the reason\" }"), "a why's shape: {found:#?}");
        for fix in [json!({ "for": "move" }), json!({ "for": 0.6, "why": "the reason" })] {
            let s = load_with(fixture, |v| {
                v["strict_lengths"] = json!(true);
                shot(v, id)["settings"][field] = fix.clone();
            })
            .unwrap_or_else(|e| panic!("{field} as {fix}: {e}"));
            // (Another shot of the fixture may leave it out too.)
            let here = format!("S{n} \"{id}\": settings.{field}");
            assert!(!problems(&s, None).iter().any(|p| p.starts_with(&here)),"{field} as {fix}: {:#?}", problems(&s, None));
        }
    }
}

/// `"light_for": "tick"` (or a bare number): the refusal shows how it's written.
#[test]
fn a_bare_length_is_refused_with_the_shape_to_write() {
    for (fixture, id, pattern, at) in SETTINGS {
        // (A `dim` and a bar's `to` hold more than a length.)
        if matches!(at, "settings.dim.for" | "settings.bars.0.to.for") {
            continue;
        }
        let field = at.strip_suffix(".for").unwrap();
        for bare in [json!("tick"), json!(0.2)] {
            let e = refusal(fixture, |v| put(v, id, field, bare.clone()));
            assert!(e.contains(&format!("{field} should be an object")) && e.ends_with(&format!("write it as {{ \"for\": {bare} }}")), "{pattern} {field}: {e}");
        }
    }
}

#[test]
fn one_big_move_a_shot() {
    // strict() has one in fit (slide) and one in ridge (spread): they pass.
    let two = strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!("big"));
    assert_eq!(two.len(), 1, "named together: {two:#?}");
    assert!(two[0].starts_with("S1 \"fit\": ") && two[0].contains("cues.slide.for") && two[0].contains("cues.edge.for") && two[0].contains("big (2.4 s)"), "{two:#?}");
    // 2.4 is big, however it's written.
    let numbers = strict(|v| shot(v, "fit")["cues"]["edge"]["for"] = json!(2.4));
    assert_eq!(numbers, two);
    // An exception longer than big isn't one.
    let longer = strict(|v| shot(v, "fit")["cues"]["edge"] = json!({ "at": 3.6, "for": 3.0, "why": "a long coast" }));
    assert_eq!(longer, Vec::<String>::new());
}

#[test]
fn a_cues_for_that_a_setting_reads_is_named_once() {
    let drawn = |settings_draw: Option<Value>| {
        let s = load_with("chart", |v| {
            v["strict_lengths"] = json!(true);
            if let Some(d) = settings_draw {
                shot(v, "speed")["settings"]["draw"] = d;
            }
        });
        problems(&s.expect("loads"), None).into_iter().filter(|p| p.starts_with("S1 ")).collect::<Vec<_>>()
    };
    names_once(&drawn(None), "S1 \"speed\"", "cues.draw.for", "3");
    names_once(&drawn(Some(json!({ "cue": "draw" }))), "S1 \"speed\"", "cues.draw.for", "3");
}

#[test]
fn the_check_fails_on_lengths_in_words_that_are_true() {
    let s = load_with("consilience", |v| v["strict_lengths"] = json!(true)).expect("loads: only the check refuses a length");
    let count = problems(&s, None).len();
    assert_eq!(count, 7, "slide, fit, row_every, draw, appear_for, spread, hit_every");
    let e = check(&s, &dir(), &|_| true).expect_err("the check fails");
    assert_eq!(e, "7 problems with the moves' lengths");
    // Beside a step's own problem, each is counted as what it is.
    let both = check(&s, &dir(), &|id| !id.starts_with("bullard")).expect_err("fails");
    assert!(both.contains("problems with the steps") && both.ends_with("and 7 problems with the moves' lengths"), "{both}");
}
