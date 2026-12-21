//! The `crowd` pattern against its fixture (S3 of the GPU vs CPU piece): a
//! few big cores taking sums one at a time, over a field of small ones that
//! all light at once. Its settings' ranges, refused in words; the check's
//! layout gaps; one sound per visual event; frames that hold still.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::super::fonts::Fonts;
use super::super::patterns::crowd::Crowd;
use super::super::patterns::loops::Bbox;
use super::super::patterns::Pattern;
use super::super::render::{Frame, Renderer};
use super::super::sheet::Sheet;
use super::super::time::Plan;
use super::super::{glyph_gaps, layout_gaps, problems, synth};
use super::{diff, repo};

fn crowd_dir() -> PathBuf {
    repo().join("fixtures/explainers/crowd")
}

fn crowd_value() -> Value {
    serde_json::from_str(&std::fs::read_to_string(crowd_dir().join("crowd.json")).unwrap()).unwrap()
}

fn crowd() -> Sheet {
    Sheet::load(&crowd_dir().join("crowd.json")).expect("the crowd fixture loads")
}

fn crowd_with(edit: impl FnOnce(&mut Value)) -> Result<Sheet, String> {
    let mut v = crowd_value();
    edit(&mut v);
    Sheet::parse(&v.to_string(), &crowd_dir())
}

fn crowd_error(edit: impl FnOnce(&mut Value)) -> String {
    match crowd_with(edit) {
        Ok(_) => panic!("loaded, but should have been refused"),
        Err(e) => e,
    }
}

fn settings(v: &mut Value) -> &mut Value {
    &mut v["shots"][0]["settings"]
}

/// The fixture's step length, s.
const STEP_EVERY: f64 = 0.5;
const FLASH_FOR: f64 = 0.8;
const SUMS: usize = 5;

#[test]
fn the_crowd_fixture_loads_draws_its_glyphs_and_lands_clear() {
    let s = crowd();
    assert_eq!((s.shots.len(), s.steps.len()), (1, 2));
    let mut fonts = Fonts::new();
    assert!(glyph_gaps(&s, &mut fonts).is_empty(), "{:?}", glyph_gaps(&s, &mut fonts));
    assert!(problems(&s, None).is_empty(), "{:?}", problems(&s, None));
    assert!(layout_gaps(&s, &mut fonts).is_empty(), "{:?}", layout_gaps(&s, &mut fonts));
    let words: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    for w in [
        "A CPU is a few math geniuses, one sum after another.",
        "A GPU is a room of kids who each do one sum, all at once.",
        "this desk · diagram: cores aren't equal",
        "NVIDIA CUDA Programming Guide §1.1.2 · RTX 5070 spec · lscpu",
        "CPU · 20 cores",
        "GPU · 6,144 cores",
        "3+4",
        "3+4=7",
        "6+3=9",
    ] {
        assert!(words.iter().any(|x| x == w), "missing \"{w}\" in {words:?}");
    }
}

fn the_crowd(s: &Sheet) -> &Crowd {
    match &s.shots[0].pattern {
        Pattern::Crowd(c) => c,
        _ => panic!("the fixture's shot is a crowd"),
    }
}

/// The frame's colour at (x, y) px.
fn px(f: &Frame, x: f32, y: f32) -> [u8; 3] {
    let i = (y as usize * f.w as usize + x as usize) * 3;
    [f.rgb[i], f.rgb[i + 1], f.rgb[i + 2]]
}

fn coral(c: [u8; 3]) -> bool {
    c[0] as i32 - c[2] as i32 > 50 && c[0] as i32 - c[1] as i32 > 30
}

/// How many pixels in `b` (grown by `grow` px) pass `test`.
fn count_in(f: &Frame, b: Bbox, grow: f32, test: impl Fn([u8; 3]) -> bool) -> usize {
    let (x0, y0, x1, y1) = ((b.0 - grow).max(0.0) as usize, (b.1 - grow).max(0.0) as usize, (b.2 + grow) as usize, (b.3 + grow) as usize);
    (y0..y1.min(f.h as usize)).flat_map(|y| (x0..x1.min(f.w as usize)).map(move |x| (x, y))).filter(|&(x, y)| test(px(f, x as f32, y as f32))).count()
}

#[test]
fn the_crowd_has_its_cores_and_its_field() {
    let s = crowd();
    let c = the_crowd(&s);
    let l = c.lay(&mut Fonts::new(), &s);
    assert_eq!((c.cores(), l.squares.len()), (20, 20));
    assert_eq!((c.dots(), l.dots.len()), (96 * 64, 6144));
    assert_eq!(l.sums.len(), SUMS);
}

#[test]
fn the_labels_are_drawn_at_their_size_inside_their_box() {
    let s = crowd();
    let c = the_crowd(&s);
    let l = c.lay(&mut Fonts::new(), &s);
    let strings: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    let mut r = Renderer::new();
    let (before, after) = (r.frame(&s, s.shots[0].at("cpu") - 0.05), r.frame(&s, 7.5));
    for (p, words) in [(&l.cpu_label, "CPU · 20 cores"), (&l.gpu_label, "GPU · 6,144 cores")] {
        assert_eq!(p.text, words);
        assert!(strings.contains(&p.text), "{words} is in the sheet's strings");
        assert!(p.size >= s.layout.small && p.size == 40.0, "{words} at {} px", p.size);
        let bright = |c: [u8; 3]| c.iter().all(|&v| v > 120);
        assert_eq!(count_in(&before, p.bbox, 0.0, bright), 0, "{words} before its group");
        assert!(count_in(&after, p.bbox, 0.0, bright) > 200, "{words} is drawn in its box");
    }
}

#[test]
fn the_mark_carries_one_sum_at_a_time_then_rests_on_the_last() {
    let s = crowd();
    let (c, shot) = (the_crowd(&s), &s.shots[0]);
    let l = c.lay(&mut Fonts::new(), &s);
    let steps = shot.at("steps");
    let mut r = Renderer::new();
    let marked = |f: &Frame| -> Vec<usize> { l.sums.iter().enumerate().filter(|(_, (_, b))| count_in(f, *b, 3.0, coral) > 20).map(|(k, _)| k).collect() };
    let before = r.frame(&s, steps - 0.02);
    assert!(marked(&before).is_empty() && c.marked(shot, steps - 0.02).is_none(), "no mark before the steps");
    assert_eq!(count_in(&before, (0.0, 0.0, 1080.0, 1920.0), 0.0, coral), 0, "nothing is coral before the mark");
    for k in 0..SUMS {
        let t = steps + k as f64 * STEP_EVERY + 0.3;
        assert_eq!(marked(&r.frame(&s, t)), vec![k], "at step {k}");
        assert_eq!(c.marked(shot, t), Some(k));
    }
    // After the last step it rests on the last sum.
    let last = steps + (SUMS - 1) as f64 * STEP_EVERY;
    for t in [last + 0.3, last + 1.3] {
        assert_eq!(marked(&r.frame(&s, t)), vec![SUMS - 1]);
    }
    // Or leaves, as the settings say, and the frame then holds.
    let s2 = crowd_with(|v| settings(v)["sums"]["leave"] = json!(true)).unwrap();
    let (a, b) = (r.frame(&s2, last + STEP_EVERY + 0.3), r.frame(&s2, last + STEP_EVERY + 0.8));
    assert!(marked(&a).is_empty() && the_crowd(&s2).marked(&s2.shots[0], last + STEP_EVERY + 0.3).is_none());
    assert_eq!(diff(&a.rgb, &b.rgb), 0);
}

#[test]
fn every_dot_lights_at_once_then_settles_to_bone() {
    // No vignette or shoulder, so one colour reads the same everywhere.
    let s = crowd_with(|v| v["post"] = json!({})).unwrap();
    let (c, shot) = (the_crowd(&s), &s.shots[0]);
    let l = c.lay(&mut Fonts::new(), &s);
    let flash = shot.at("flash");
    let mut r = Renderer::new();
    let colours = |f: &Frame| -> Vec<[u8; 3]> { l.dots.iter().map(|&(x, y)| px(f, x, y)).collect() };
    let rest = colours(&r.frame(&s, flash - 0.02));
    assert!(rest.iter().all(|&p| p == rest[0]) && !coral(rest[0]), "every dot rests in bone: {:?}", rest[0]);
    let lit = colours(&r.frame(&s, flash + 0.05));
    assert!(lit.iter().all(|&p| p == lit[0]), "no dot early, none late");
    assert!(coral(lit[0]), "the flash is coral: {:?}", lit[0]);
    let settled = colours(&r.frame(&s, flash + FLASH_FOR + 0.02));
    assert_eq!(settled, rest, "back to the resting bone");
    assert_eq!(c.dot_colour(&s, shot, flash + FLASH_FOR), c.dot_colour(&s, shot, flash - 0.5));
}

#[test]
fn a_sum_works_out_its_answer() {
    let got: Vec<Option<String>> = ["3+4", "9 - 12", "6×7", "8÷2", "7÷2", "3+x", "+4"].iter().map(|s| super::super::patterns::crowd::answer(s)).collect();
    assert_eq!(got, [Some("=7".into()), Some("=−3".into()), Some("=42".into()), Some("=4".into()), None, None, None]);
    // Sums whose answer won't fit refuse instead of panicking.
    let edge: Vec<Option<String>> = ["-9223372036854775808÷-1", "-9223372036854775808-0", "-9223372036854775807-1"].iter().map(|s| super::super::patterns::crowd::answer(s)).collect();
    assert_eq!(edge, [None, None, None]);
}

#[test]
fn the_labels_are_drawn_on_their_group_cue_and_refused_under_the_smallest_type() {
    let s = crowd();
    let changed = crowd_with(|v| settings(v)["gpu"]["label"] = json!("GPU · 6,145 cores")).unwrap();
    let mut r = Renderer::new();
    let gpu = s.shots[0].at("gpu");
    // Before the field's cue its label isn't drawn; after, the words show.
    assert_eq!(diff(&r.frame(&s, gpu - 0.05).rgb, &r.frame(&changed, gpu - 0.05).rgb), 0);
    assert!(diff(&r.frame(&s, 7.5).rgb, &r.frame(&changed, 7.5).rgb) > 0, "the GPU label is drawn");
    let changed = crowd_with(|v| settings(v)["cpu"]["label"] = json!("CPU · 21 cores")).unwrap();
    assert!(diff(&r.frame(&s, 7.5).rgb, &r.frame(&changed, 7.5).rgb) > 0, "the CPU label is drawn");
    // Every size the pattern sets is checked against layout.small.
    for (group, key) in [("cpu", "label_size"), ("gpu", "label_size"), ("sums", "size")] {
        let e = crowd_error(|v| settings(v)[group][key] = json!(30));
        assert!(e.contains(&format!("settings.{group}.{key} is 30 px, below the smallest type")), "{e}");
    }
}

#[test]
fn a_crowd_refuses_counts_and_shapes_out_of_range_in_words() {
    // CPU cores: 1 to 64.
    for n in [1, 64] {
        crowd_with(|v| settings(v)["cpu"]["count"] = json!(n)).unwrap_or_else(|e| panic!("{n} cores: {e}"));
    }
    for n in [0, 65] {
        let e = crowd_error(|v| settings(v)["cpu"]["count"] = json!(n));
        assert!(e.contains(&format!("settings.cpu.count is {n}")) && e.contains("1 to 64"), "{e}");
    }
    // The field's shape and count agree when both are given.
    let e = crowd_error(|v| {
        settings(v)["gpu"]["rows"] = json!(63);
        settings(v)["gpu"]["count"] = json!(6144);
    });
    assert!(e.contains("settings.gpu.count") && e.contains("6144") && e.contains("96 × 63"), "{e}");
    // A field from 1 × 1 up to 20,000 dots.
    crowd_with(|v| {
        settings(v)["gpu"]["cols"] = json!(1);
        settings(v)["gpu"]["rows"] = json!(1);
    })
    .expect("a 1 × 1 field loads");
    crowd_with(|v| {
        settings(v)["gpu"]["cols"] = json!(200);
        settings(v)["gpu"]["rows"] = json!(100);
    })
    .expect("20,000 dots load");
    let e = crowd_error(|v| {
        settings(v)["gpu"]["cols"] = json!(20001);
        settings(v)["gpu"]["rows"] = json!(1);
    });
    assert!(e.contains("settings.gpu") && e.contains("20001") && e.contains("1 to 20000"), "{e}");
    let e = crowd_error(|v| settings(v)["gpu"]["cols"] = json!(0));
    assert!(e.contains("settings.gpu.cols is 0"), "{e}");
    // A shape too big to multiply names the real cols and rows, never a wrapped count.
    let e = crowd_error(|v| {
        settings(v)["gpu"]["cols"] = json!(1u64 << 40);
        settings(v)["gpu"]["rows"] = json!(1u64 << 40);
        settings(v)["gpu"].as_object_mut().unwrap().remove("count");
    });
    assert!(e.contains("settings.gpu") && e.contains("1099511627776 × 1099511627776") && e.contains("1 to 20000") && !e.contains(&usize::MAX.to_string()), "{e}");
    // A row wider than the whole field is refused, not cut to one row.
    let e = crowd_error(|v| {
        let g = settings(v)["gpu"].as_object_mut().unwrap();
        g.remove("rows");
        g.insert("cols".into(), json!(100));
        g.insert("count".into(), json!(50));
    });
    assert!(e.contains("settings.gpu.cols is 100") && e.contains("50 dots"), "{e}");
    crowd_with(|v| {
        let g = settings(v)["gpu"].as_object_mut().unwrap();
        g.remove("rows");
        g.insert("cols".into(), json!(50));
        g.insert("count".into(), json!(50));
    })
    .expect("a row as wide as the field loads");
    // Sums: 1 to 8.
    for n in [1, 8] {
        crowd_with(|v| settings(v)["sums"]["items"] = json!(vec!["1+1"; n])).unwrap_or_else(|e| panic!("{n} sums: {e}"));
    }
    for n in [0, 9] {
        let e = crowd_error(|v| settings(v)["sums"]["items"] = json!(vec!["1+1"; n]));
        assert!(e.contains(&format!("settings.sums.items has {n} sums")) && e.contains("1 to 8"), "{e}");
    }
    // A beat and the flash take a while.
    for key in ["step_every", "flash_for"] {
        let e = crowd_error(|v| settings(v)[key] = json!({ "for": 0 }));
        assert!(e.contains(&format!("settings.{key} is 0 s")) && e.contains("above 0"), "{e}");
    }
    // Unknown fields and missing cues, as the other patterns word them.
    let e = crowd_error(|v| settings(v)["cpu"]["wobble"] = json!(1));
    assert!(e.contains("settings.cpu has an unknown field \"wobble\""), "{e}");
    let e = crowd_error(|v| {
        v["shots"][0]["cues"].as_object_mut().unwrap().remove("flash");
        v["steps"][1]["cues"].as_array_mut().unwrap().retain(|c| c != "crowd.flash");
        v["steps"][1]["sounds"] = json!([]);
    });
    assert!(e.contains("needs a cue \"flash\""), "{e}");
}

#[test]
fn a_crowd_group_off_the_frame_or_over_the_other_is_named() {
    let named = |edit: &dyn Fn(&mut Value), what: &str| {
        let s = crowd_with(edit).expect("loads; the check names it");
        let gaps = layout_gaps(&s, &mut Fonts::new());
        assert!(gaps.iter().any(|g| g.starts_with("S1 \"crowd\": ") && g.contains(what)), "{what}: {gaps:?}");
    };
    named(&|v| settings(v)["gpu"]["x"] = json!(1000), "past Shorts' right edge");
    named(&|v| settings(v)["gpu"]["y"] = json!(1600), "bottom quarter");
    named(&|v| settings(v)["cpu"]["y"] = json!(-200), "off the frame");
    named(&|v| settings(v)["gpu"]["y"] = json!(400), "overlap");
    // The label alone past the edge is named too, by its words.
    named(&|v| settings(v)["gpu"]["label"] = json!("GPU · 6,144 cores, each one a small adder with its own lane"), "\"GPU · 6,144 cores, each one a small adder with its own lane\"");
}

#[test]
fn one_thock_per_cpu_step_and_one_chime_on_the_flash() {
    let s = crowd();
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let events = synth::events(&stepped, &plan);
    let shot = &stepped.shots[0];
    let frame = 1.0 / 30.0;
    let thocks: Vec<f64> = events.iter().filter(|e| e.voice == "thock").map(|e| e.at).collect();
    assert_eq!(thocks.len(), SUMS, "one thock per sum");
    for (k, at) in thocks.iter().enumerate() {
        let want = shot.at("steps") + k as f64 * STEP_EVERY;
        assert!((at - want).abs() <= frame, "thock {k} at {at}, step at {want}");
    }
    let chimes: Vec<f64> = events.iter().filter(|e| e.voice == "chime").map(|e| e.at).collect();
    assert_eq!(chimes.len(), 1, "one chime");
    assert!((chimes[0] - shot.at("flash")).abs() <= frame);
    assert_eq!(events.len(), SUMS + 1, "no other sounds: {events:?}");
}

#[test]
fn a_crowd_holds_between_beats_after_its_last_step_and_after_the_flash() {
    let s = crowd();
    let shot = &s.shots[0];
    let (steps, flash) = (shot.at("steps"), shot.at("flash"));
    let mut r = Renderer::new();
    // Inside each beat's hold, after the mark has arrived: nothing moves.
    for k in 0..SUMS - 1 {
        let t = steps + k as f64 * STEP_EVERY;
        let (a, b) = (r.frame(&s, t + 0.3), r.frame(&s, t + STEP_EVERY - 0.02));
        assert_eq!(diff(&a.rgb, &b.rgb), 0, "beat {k} moves while held");
        // And the next beat does change the frame.
        let next = r.frame(&s, t + STEP_EVERY + 0.3);
        assert!(diff(&b.rgb, &next.rgb) > 0, "beat {} doesn't step", k + 1);
    }
    // After the last step it stops and holds.
    let last = steps + (SUMS - 1) as f64 * STEP_EVERY;
    assert!(shot.at("kids") > last + 1.3, "the fixture leaves a second's hold");
    assert_eq!(diff(&r.frame(&s, last + 0.3).rgb, &r.frame(&s, last + 1.3).rgb), 0);
    // After the flash settles, frames a second apart are the same.
    assert_eq!(diff(&r.frame(&s, flash + FLASH_FOR + 0.05).rgb, &r.frame(&s, flash + FLASH_FOR + 1.05).rgb), 0);
    // The flash itself changes the frame.
    assert!(diff(&r.frame(&s, flash - 0.02).rgb, &r.frame(&s, flash + 0.05).rgb) > 0);
    // Held steps hold still.
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    for (i, st) in plan.steps.iter().enumerate() {
        assert_eq!(diff(&r.frame(&stepped, st.to + 0.06).rgb, &r.frame(&stepped, st.hold).rgb), 0, "step {} moves while held", i + 1);
    }
}
