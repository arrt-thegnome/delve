//! The `chart` pattern against its fixture (S4, S6 and S7 of the GPU vs CPU
//! piece): a line that draws itself left to right on a log scale and bends,
//! a bar that shrinks, two bars that compare. Its settings' ranges, refused
//! in words; the check's layout gaps; one sound a step; frames that hold.
//!
//! The geometry here comes from the sheet's own numbers (the plot box, the
//! axes, the points, `max`), not from the pattern, so a test can't agree
//! with a wrong layout by asking the code where it drew.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::super::fonts::Fonts;
use super::super::patterns::chart::Chart;
use super::super::patterns::Pattern;
use super::super::render::{Frame, Renderer};
use super::super::sheet::Sheet;
use super::super::time::Plan;
use super::super::{glyph_gaps, layout_gaps, problems, synth};
use super::{diff, repo};

fn chart_dir() -> PathBuf {
    repo().join("fixtures/explainers/chart")
}

fn chart_value() -> Value {
    serde_json::from_str(&std::fs::read_to_string(chart_dir().join("chart.json")).unwrap()).unwrap()
}

fn chart() -> Sheet {
    Sheet::load(&chart_dir().join("chart.json")).expect("the chart fixture loads")
}

fn chart_with(edit: impl FnOnce(&mut Value)) -> Result<Sheet, String> {
    let mut v = chart_value();
    edit(&mut v);
    Sheet::parse(&v.to_string(), &chart_dir())
}

fn chart_error(edit: impl FnOnce(&mut Value)) -> String {
    match chart_with(edit) {
        Ok(_) => panic!("loaded, but should have been refused"),
        Err(e) => e,
    }
}

/// The fixture's shots, in order.
const SPEED: usize = 0;
const WEEKS: usize = 1;
const DESK: usize = 2;

fn settings(v: &mut Value, shot: usize) -> &mut Value {
    &mut v["shots"][shot]["settings"]
}

/// No vignette, shoulder or bloom, so a colour reads the same everywhere.
fn flat(v: &mut Value) {
    v["post"] = json!({});
}

/// The frame's colour at (x, y) px.
fn px(f: &Frame, x: f32, y: f32) -> [u8; 3] {
    let i = (y as usize * f.w as usize + x as usize) * 3;
    [f.rgb[i], f.rgb[i + 1], f.rgb[i + 2]]
}

fn coral(c: [u8; 3]) -> bool {
    c[0] as i32 - c[2] as i32 > 50 && c[0] as i32 - c[1] as i32 > 30
}

/// Anything drawn over the ink (the ink is about 8, 9, 15).
fn lit(c: [u8; 3]) -> bool {
    c.iter().any(|&v| v > 100)
}

/// The brightest of the 3 × 3 pixels round (x, y): a thin line's centre
/// may fall between two pixels.
fn lit_near(f: &Frame, x: f32, y: f32) -> bool {
    (-1..=1).any(|dy| (-1..=1).any(|dx| lit(px(f, x + dx as f32, y + dy as f32))))
}

/// How many pixels in the box (x0, y0, x1, y1) pass `test`.
fn count_in(f: &Frame, b: (f32, f32, f32, f32), test: impl Fn([u8; 3]) -> bool) -> usize {
    let (x0, y0, x1, y1) = (b.0.max(0.0) as usize, b.1.max(0.0) as usize, (b.2 as usize).min(f.w as usize), (b.3 as usize).min(f.h as usize));
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| test(px(f, x as f32, y as f32))).count()
}

/// The coral pixels outside every box in `keep`.
fn coral_outside(f: &Frame, keep: &[(f32, f32, f32, f32)]) -> usize {
    let mut n = 0;
    for y in 0..f.h as usize {
        for x in 0..f.w as usize {
            let (xf, yf) = (x as f32, y as f32);
            if coral(px(f, xf, yf)) && !keep.iter().any(|b| xf >= b.0 && xf <= b.2 && yf >= b.1 && yf <= b.3) {
                n += 1;
            }
        }
    }
    n
}

/// A shot's cue time, from the sheet.
fn at(s: &Sheet, shot: usize, cue: &str) -> f64 {
    s.shots[shot].at(cue)
}

// ------------------------------------------------------------- the line

/// The fixture's plot box and axes, from its own numbers.
struct Axes {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    x_min: f64,
    x_max: f64,
    y_min: f64,
    y_max: f64,
    log: bool,
}

fn axes(v: &Value) -> Axes {
    let s = &v["shots"][SPEED]["settings"];
    let n = |p: &Value| p.as_f64().unwrap();
    Axes {
        x: n(&s["box"]["x"]) as f32,
        y: n(&s["box"]["y"]) as f32,
        w: n(&s["box"]["w"]) as f32,
        h: n(&s["box"]["h"]) as f32,
        x_min: n(&s["x"]["min"]),
        x_max: n(&s["x"]["max"]),
        y_min: n(&s["y"]["min"]),
        y_max: n(&s["y"]["max"]),
        log: s["y"]["log"].as_bool().unwrap_or(false),
    }
}

impl Axes {
    /// A data point on screen: linear x; log or linear y.
    fn map(&self, x: f64, y: f64) -> (f32, f32) {
        let fx = (x - self.x_min) / (self.x_max - self.x_min);
        let fy = if self.log { (y.log10() - self.y_min.log10()) / (self.y_max.log10() - self.y_min.log10()) } else { (y - self.y_min) / (self.y_max - self.y_min) };
        (self.x + fx as f32 * self.w, self.y + self.h - fy as f32 * self.h)
    }
}

fn points(v: &Value) -> Vec<(f64, f64)> {
    v["shots"][SPEED]["settings"]["points"].as_array().unwrap().iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

/// Each segment's midpoint on screen, leaving out those within 8 px of an
/// axis (the axes are drawn there too).
fn mids(a: &Axes, pts: &[(f64, f64)]) -> Vec<(f32, f32)> {
    let s: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| a.map(x, y)).collect();
    s.windows(2).map(|w| ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0)).filter(|&(x, y)| x > a.x + 8.0 && y < a.y + a.h - 8.0).collect()
}

#[test]
fn the_chart_fixture_loads_draws_its_glyphs_and_lands_clear() {
    let s = chart();
    let v = chart_value();
    assert_eq!((s.shots.len(), s.steps.len()), (3, 6));
    assert_eq!(points(&v).len(), 33, "a point a year, 1986 to 2018");
    assert_eq!(v["shots"][WEEKS]["settings"]["bars"].as_array().unwrap().len(), 1);
    assert_eq!(v["shots"][DESK]["settings"]["bars"].as_array().unwrap().len(), 2);
    let mut fonts = Fonts::new();
    assert!(glyph_gaps(&s, &mut fonts).is_empty(), "{:?}", glyph_gaps(&s, &mut fonts));
    assert!(problems(&s, None).is_empty(), "{:?}", problems(&s, None));
    assert!(layout_gaps(&s, &mut fonts).is_empty(), "{:?}", layout_gaps(&s, &mut fonts));
}

#[test]
fn the_points_are_compounded_from_the_published_yearly_rates() {
    // ×1.52 a year to 2002, ×1.23 to 2011, ×1.12 to 2015, ×1.03 to 2018,
    // from 1.0 in 1986, rounded to one decimal.
    let mut want = vec![(1986.0, 1.0)];
    let mut v = 1.0f64;
    for year in 1987..=2018 {
        v *= if year <= 2002 {
            1.52
        } else if year <= 2011 {
            1.23
        } else if year <= 2015 {
            1.12
        } else {
            1.03
        };
        want.push((year as f64, (v * 10.0).round() / 10.0));
    }
    assert_eq!(points(&chart_value()), want);
    assert_eq!((want[16].1, want[32].1), (811.9, 8995.5));
}

/// Every label the pattern draws, as (shot, the words, a JSON pointer to
/// them, the cue time it shows from).
fn labels(s: &Sheet) -> Vec<(usize, String, String, f64)> {
    let v = chart_value();
    let mut out = Vec::new();
    let line = &v["shots"][SPEED]["settings"];
    let appear = at(s, SPEED, "chart");
    for axis in ["x", "y"] {
        for (i, t) in line[axis]["ticks"].as_array().unwrap().iter().enumerate() {
            out.push((SPEED, t["label"].as_str().unwrap().to_string(), format!("/shots/0/settings/{axis}/ticks/{i}/label"), appear));
        }
    }
    out.push((SPEED, line["y"]["title"].as_str().unwrap().into(), "/shots/0/settings/y/title".into(), appear));
    out.push((SPEED, line["bend"]["label"].as_str().unwrap().into(), "/shots/0/settings/bend/label".into(), at(s, SPEED, "bend")));
    for shot in [WEEKS, DESK] {
        for (i, b) in v["shots"][shot]["settings"]["bars"].as_array().unwrap().iter().enumerate() {
            let p = format!("/shots/{shot}/settings/bars/{i}");
            out.push((shot, b["label"].as_str().unwrap().into(), format!("{p}/label"), at(s, shot, "chart")));
            out.push((shot, b["value_label"].as_str().unwrap().into(), format!("{p}/value_label"), at(s, shot, b["cue"].as_str().unwrap())));
            if let Some(to) = b.get("to") {
                out.push((shot, to["value_label"].as_str().unwrap().into(), format!("{p}/to/value_label"), at(s, shot, to["cue"].as_str().unwrap())));
            }
        }
    }
    out
}

#[test]
fn every_label_is_among_the_strings_and_drawn_once_it_shows_at_its_size() {
    let s = chart();
    let strings: Vec<String> = s.strings().into_iter().map(|(t, _)| t).collect();
    let v = chart_value();
    for shot in [SPEED, WEEKS, DESK] {
        let size = v["shots"][shot]["settings"]["size"].as_f64().unwrap_or(40.0) as f32;
        assert!(size == 40.0 && size >= s.layout.small, "shot {shot}'s labels at {size} px");
    }
    let mut r = Renderer::new();
    let all = labels(&s);
    assert_eq!(all.len(), 5 + 5 + 1 + 1 + 3 + 4, "every tick, the title, the bend, the bars' labels and values");
    for (shot, words, pointer, shows) in all {
        assert!(strings.contains(&words), "\"{words}\" is in the sheet's strings");
        let changed = chart_with(|v| *v.pointer_mut(&pointer).unwrap() = json!(format!("{words}x"))).unwrap();
        let (before, after) = (shows - 0.05, shows + 1.2);
        assert!(Renderer::showing(&s, before).iter().any(|&(i, _)| i == shot), "the frame before \"{words}\" shows is its own shot's");
        assert_eq!(diff(&r.frame(&s, before).rgb, &r.frame(&changed, before).rgb), 0, "\"{words}\" isn't drawn before its cue");
        assert!(diff(&r.frame(&s, after).rgb, &r.frame(&changed, after).rgb) > 0, "\"{words}\" is drawn after its cue");
    }
    // The one size the pattern sets is checked against the smallest type.
    let e = chart_error(|v| settings(v, SPEED)["size"] = json!(30));
    assert!(e.contains("settings.size is 30 px, below the smallest type"), "{e}");
}

#[test]
fn the_line_passes_through_the_sheets_points_and_nowhere_else() {
    let mut v = chart_value();
    flat(&mut v);
    let s = Sheet::parse(&v.to_string(), &chart_dir()).unwrap();
    let a = axes(&v);
    let f = Renderer::new().frame(&s, at(&s, SPEED, "bend") - 0.05);
    let pts = points(&v);
    // Every point and every segment's midpoint is on the line.
    for &(x, y) in &pts {
        let (sx, sy) = a.map(x, y);
        assert!(lit_near(&f, sx, sy), "the point ({x}, {y}) at ({sx}, {sy}) is on the line");
    }
    for (mx, my) in mids(&a, &pts) {
        assert!(lit_near(&f, mx, my), "the segment's midpoint ({mx}, {my}) is on the line: straight segments");
    }
    // Off the line (12 px above and below each midpoint), nothing.
    for (mx, my) in mids(&a, &pts) {
        for dy in [-12.0, 12.0] {
            assert!(!lit_near(&f, mx, my + dy), "nothing at ({mx}, {}) off the line", my + dy);
        }
    }
}

#[test]
fn the_line_draws_left_to_right_once_then_holds() {
    let mut v = chart_value();
    flat(&mut v);
    let s = Sheet::parse(&v.to_string(), &chart_dir()).unwrap();
    let (a, pts) = (axes(&v), points(&v));
    let (draw, dur) = (at(&s, SPEED, "draw"), s.shots[SPEED].dur("draw"));
    let mut r = Renderer::new();
    let before = r.frame(&s, draw - 0.05);
    for (mx, my) in mids(&a, &pts) {
        assert!(!lit_near(&before, mx, my), "no line at ({mx}, {my}) before the draw");
    }
    // Half way: the pen has crossed half the x span, at an even pace.
    let half = r.frame(&s, draw + dur / 2.0);
    let (x0, x1) = (a.map(pts[0].0, 1.0).0, a.map(pts[pts.len() - 1].0, 1.0).0);
    let pen = x0 + (x1 - x0) / 2.0;
    let (mut left, mut right) = (0, 0);
    for (mx, my) in mids(&a, &pts) {
        if mx < pen - 6.0 {
            assert!(lit_near(&half, mx, my), "drawn left of the pen at ({mx}, {my})");
            left += 1;
        } else if mx > pen + 6.0 {
            assert!(!lit_near(&half, mx, my), "nothing right of the pen at ({mx}, {my})");
            right += 1;
        }
    }
    assert!(left > 10 && right > 10, "{left} left, {right} right");
    // Done: it holds.
    let (done, later) = (r.frame(&s, draw + dur + 0.05), r.frame(&s, draw + dur + 1.05));
    assert!(at(&s, SPEED, "bend") > draw + dur + 1.1, "the fixture holds a second before the bend");
    assert_eq!(diff(&done.rgb, &later.rgb), 0, "the drawn line holds still");
}

#[test]
fn the_bend_shows_on_its_own_cue_on_the_line_and_is_the_only_coral() {
    let mut v = chart_value();
    flat(&mut v);
    let s = Sheet::parse(&v.to_string(), &chart_dir()).unwrap();
    let a = axes(&v);
    let bend = at(&s, SPEED, "bend");
    let mut r = Renderer::new();
    let before = r.frame(&s, bend - 0.05);
    assert_eq!(count_in(&before, (0.0, 0.0, 1080.0, 1920.0), coral), 0, "nothing coral before the bend");
    // 2002 is one of the points: the mark sits on it.
    let (bx, by) = a.map(2002.0, 811.9);
    let after = r.frame(&s, bend + 0.5);
    let mark = (bx - 20.0, by - 20.0, bx + 20.0, by + 20.0);
    assert!(count_in(&after, (bx - 6.0, by - 6.0, bx + 6.0, by + 6.0), coral) > 40, "the coral mark at ({bx}, {by})");
    // Its label sits below and right of it, clear of Shorts' buttons.
    let label = (bx, by, 940.0, by + 260.0);
    assert!(count_in(&after, label, coral) > 200, "the coral label below-right of the mark");
    assert_eq!(coral_outside(&after, &[mark, label]), 0, "the mark and its label are the only coral");
    assert_eq!(diff(&after.rgb, &r.frame(&s, bend + 1.5).rgb), 0, "the bend holds");
    // Between two points: the mark is on the line's own y there.
    let mid = chart_with(|v| {
        flat(v);
        settings(v, SPEED)["bend"]["x"] = json!(2002.5);
    })
    .unwrap();
    let f = r.frame(&mid, bend + 0.5);
    let (p, q) = (a.map(2002.0, 811.9), a.map(2003.0, 998.6));
    let (mx, my) = ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
    assert!(count_in(&f, (mx - 4.0, my - 4.0, mx + 4.0, my + 4.0), coral) > 30, "the mark at ({mx}, {my}), half way along the segment");
}

#[test]
fn a_bend_before_the_pen_reaches_it_is_refused_with_both_times() {
    // The pen reaches 2002 half way through the draw: 1.2 + 3.0 / 2 = 2.7 s.
    let e = chart_error(|v| {
        settings(v, SPEED)["bend"]["cue"] = json!("draw");
        settings(v, SPEED)["bend"]["after"] = json!(0.5);
    });
    assert!(e.contains("settings.bend") && e.contains("1.7") && e.contains("2.7"), "{e}");
    // Exactly when the pen gets there is fine.
    chart_with(|v| {
        settings(v, SPEED)["bend"]["cue"] = json!("draw");
        settings(v, SPEED)["bend"]["after"] = json!(1.5);
    })
    .expect("a bend as the pen reaches it loads");
}

// ------------------------------------------------------------- the bars

/// The bars on screen: each vertical run of lit pixels at least `thick`
/// tall in the column just inside the bars' left end, as (top, bottom).
fn bar_rows(f: &Frame, x0: f32, thick: usize) -> Vec<(usize, usize)> {
    let x = x0 + 6.0;
    let mut out = Vec::new();
    let mut run: Option<usize> = None;
    for y in 0..f.h as usize {
        match (lit(px(f, x, y as f32)), run) {
            (true, None) => run = Some(y),
            (false, Some(top)) => {
                if y - top >= thick {
                    out.push((top, y));
                }
                run = None;
            }
            _ => {}
        }
    }
    out
}

/// Where a bar's run of lit pixels ends along its middle row: its right end, px.
fn bar_end(f: &Frame, x0: f32, row: (usize, usize)) -> f32 {
    let y = ((row.0 + row.1) / 2) as f32;
    let mut x = x0 + 6.0;
    while lit(px(f, x, y)) {
        x += 1.0;
    }
    x
}

fn bar_box(v: &Value, shot: usize) -> (f32, f32, f64) {
    let s = &v["shots"][shot]["settings"];
    (s["box"]["x"].as_f64().unwrap() as f32, s["box"]["w"].as_f64().unwrap() as f32, s["max"].as_f64().unwrap())
}

const GROW_FOR: f64 = 0.6;

#[test]
fn bars_grow_on_their_cues_to_their_value_on_the_shared_scale() {
    let mut v = chart_value();
    flat(&mut v);
    let s = Sheet::parse(&v.to_string(), &chart_dir()).unwrap();
    let (x0, w, max) = bar_box(&v, DESK);
    let end = |value: f64| x0 + (value / max) as f32 * w;
    let (cpu, gpu) = (at(&s, DESK, "cpu"), at(&s, DESK, "gpu"));
    let mut r = Renderer::new();
    assert!(bar_rows(&r.frame(&s, cpu - 0.05), x0, 40).is_empty(), "no bar before the first cue");
    // The CPU bar has landed; the GPU bar isn't drawn yet.
    let one = r.frame(&s, cpu + GROW_FOR + 0.02);
    let rows = bar_rows(&one, x0, 40);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let got = bar_end(&one, x0, rows[0]);
    assert!((got - end(21.0)).abs() <= 1.0, "the CPU bar ends at {got}, want {}", end(21.0));
    assert_eq!(diff(&one.rgb, &r.frame(&s, gpu - 0.05).rgb), 0, "the CPU bar holds");
    assert_eq!(count_in(&one, (0.0, 0.0, 1080.0, 1920.0), coral), 0, "nothing coral before the GPU bar");
    // Both have landed, on one scale; the GPU bar is the only coral.
    let two = r.frame(&s, gpu + GROW_FOR + 0.02);
    let rows = bar_rows(&two, x0, 40);
    assert_eq!(rows.len(), 2, "{rows:?}");
    let ends: Vec<f32> = rows.iter().map(|&row| bar_end(&two, x0, row)).collect();
    assert!((ends[0] - end(21.0)).abs() <= 1.0 && (ends[1] - end(177.0)).abs() <= 1.0, "{ends:?}");
    let gpu_bar = (x0 - 1.0, rows[1].0 as f32 - 1.0, ends[1] + 1.0, rows[1].1 as f32 + 1.0);
    let mid = (rows[1].0 + rows[1].1) as f32 / 2.0;
    assert!(coral(px(&two, x0 + 20.0, mid)), "the GPU bar is coral");
    assert!(!coral(px(&two, x0 + 20.0, (rows[0].0 + rows[0].1) as f32 / 2.0)), "the CPU bar isn't");
    assert_eq!(coral_outside(&two, &[gpu_bar]), 0, "the coral bar is the only coral");
    assert_eq!(diff(&two.rgb, &r.frame(&s, gpu + GROW_FOR + 1.02).rgb), 0, "held frames hold");
}

#[test]
fn a_bar_shrinks_to_its_new_value_and_its_words_cross_fade() {
    let mut v = chart_value();
    flat(&mut v);
    let s = Sheet::parse(&v.to_string(), &chart_dir()).unwrap();
    let (x0, w, max) = bar_box(&v, WEEKS);
    let end = |value: f64| x0 + (value / max) as f32 * w;
    let (grow, shrink) = (at(&s, WEEKS, "grow"), at(&s, WEEKS, "shrink"));
    let dur = v["shots"][WEEKS]["settings"]["bars"][0]["to"]["for"].as_f64().unwrap();
    let mut r = Renderer::new();
    let relabel = |old: &str, new: &str| {
        chart_with(|v| {
            flat(v);
            let b = &mut settings(v, WEEKS)["bars"][0];
            b["value_label"] = json!(old);
            b["to"]["value_label"] = json!(new);
        })
        .unwrap()
    };
    // Before the shrink: at its first value, with its first words.
    let landed = r.frame(&s, grow + GROW_FOR + 0.02);
    let rows = bar_rows(&landed, x0, 40);
    assert_eq!(rows.len(), 1);
    assert!((bar_end(&landed, x0, rows[0]) - end(21.0)).abs() <= 1.0);
    let held = r.frame(&s, shrink - 0.05);
    assert_eq!(diff(&landed.rgb, &held.rgb), 0, "it holds until the shrink");
    assert!(diff(&held.rgb, &r.frame(&relabel("weekz", "about a day"), shrink - 0.05).rgb) > 0, "\"weeks\" is drawn");
    assert_eq!(diff(&held.rgb, &r.frame(&relabel("weeks", "about a dax"), shrink - 0.05).rgb), 0, "\"about a day\" isn't, yet");
    // During it the words never print over each other: the old words go in
    // the first half, the new come in the second.
    for (part, old_drawn, new_drawn) in [(0.25, true, false), (0.75, false, true)] {
        let t = shrink + part * dur;
        let f = r.frame(&s, t);
        assert_eq!(diff(&f.rgb, &r.frame(&relabel("weekz", "about a day"), t).rgb) > 0, old_drawn, "\"weeks\" at {part} of the move");
        assert_eq!(diff(&f.rgb, &r.frame(&relabel("weeks", "about a dax"), t).rgb) > 0, new_drawn, "\"about a day\" at {part} of the move");
    }
    // After it: at the new value, with the new words only.
    let t = shrink + dur + 0.05;
    let done = r.frame(&s, t);
    let rows = bar_rows(&done, x0, 40);
    let got = bar_end(&done, x0, rows[0]);
    assert!(rows.len() == 1 && (got - end(1.0)).abs() <= 1.0, "ends at {got}, want {}", end(1.0));
    assert!(diff(&done.rgb, &r.frame(&relabel("weeks", "about a dax"), t).rgb) > 0, "\"about a day\" is drawn");
    assert_eq!(diff(&done.rgb, &r.frame(&relabel("weekz", "about a day"), t).rgb), 0, "\"weeks\" is gone");
    assert_eq!(diff(&done.rgb, &r.frame(&s, t + 1.0).rgb), 0, "held frames hold");
}

// ------------------------------------------------------------- settings

#[test]
fn a_chart_refuses_settings_out_of_range_in_words() {
    let ok = |edit: &dyn Fn(&mut Value), what: &str| {
        chart_with(edit).unwrap_or_else(|e| panic!("{what}: {e}"));
    };
    let refused = |edit: &dyn Fn(&mut Value), words: &[&str]| {
        let e = chart_error(edit);
        assert!(words.iter().all(|w| e.contains(w)), "want {words:?} in: {e}");
    };
    // The kind.
    refused(&|v| settings(v, SPEED)["kind"] = json!("pie"), &["settings.kind is \"pie\"", "line", "bars"]);
    refused(&|v| settings(v, SPEED).as_object_mut().unwrap().remove("kind").map(|_| ()).unwrap(), &["settings.kind is missing"]);
    // Points: 2 to 2,000.
    let line = |n: usize| -> Value { json!((0..n).map(|i| json!([1986.0 + 32.0 * i as f64 / (n.max(2) - 1) as f64, 1.0 + i as f64 % 9000.0])).collect::<Vec<_>>()) };
    let bend_off = |v: &mut Value| {
        settings(v, SPEED).as_object_mut().unwrap().remove("bend");
    };
    for n in [2, 2000] {
        ok(
            &|v| {
                bend_off(v);
                settings(v, SPEED)["points"] = line(n);
            },
            &format!("{n} points"),
        );
    }
    for n in [1, 2001] {
        refused(
            &|v| {
                bend_off(v);
                settings(v, SPEED)["points"] = line(n);
            },
            &[&format!("settings.points has {n} points"), "2 to 2000"],
        );
    }
    // x rises strictly: a repeat names both indexes.
    refused(&|v| settings(v, SPEED)["points"][4][0] = json!(1989), &["settings.points[4]", "points[3]", "1989"]);
    // A log scale takes nothing at or below 0.
    refused(
        &|v| {
            settings(v, SPEED)["y"]["min"] = json!(0.001);
            settings(v, SPEED)["points"][3][1] = json!(0);
        },
        &["settings.points[3]", "log"],
    );
    refused(&|v| settings(v, SPEED)["y"]["min"] = json!(0), &["settings.y.min", "log"]);
    // A point outside the axes is named.
    refused(&|v| settings(v, SPEED)["points"][32][1] = json!(20000), &["settings.points[32]", "20000", "outside"]);
    refused(&|v| settings(v, SPEED)["points"][0][0] = json!(1980), &["settings.points[0]", "1980", "outside"]);
    // Ticks: 2 to 12 a side.
    let ticks = |n: usize| -> Value { json!((0..n).map(|i| json!({ "at": 1986.0 + 32.0 * i as f64 / (n.max(2) - 1) as f64, "label": format!("{i}") })).collect::<Vec<_>>()) };
    for n in [2, 12] {
        ok(&|v| settings(v, SPEED)["x"]["ticks"] = ticks(n), &format!("{n} ticks"));
    }
    for n in [1, 13] {
        refused(&|v| settings(v, SPEED)["x"]["ticks"] = ticks(n), &[&format!("settings.x.ticks has {n} ticks"), "2 to 12"]);
    }
    // The draw takes a while.
    refused(&|v| settings(v, SPEED)["draw"] = json!({ "cue": "draw", "for": 0 }), &["settings.draw", "0 s", "above 0"]);
    // A draw setting without a cue takes the `draw` cue, as the bend takes `bend`.
    ok(&|v| settings(v, SPEED)["draw"] = json!({ "for": 2.0 }), "draw with no cue");
    ok(&|v| settings(v, SPEED)["draw"] = json!({ "after": 0.1 }), "draw with no cue, its for from the cue");
    // Bars: 1 to 4.
    let bars = |n: usize| -> Value { json!((0..n).map(|i| json!({ "label": format!("bar {i}"), "value": 10, "value_label": "10", "cue": "cpu" })).collect::<Vec<_>>()) };
    for n in [1, 4] {
        ok(&|v| settings(v, DESK)["bars"] = bars(n), &format!("{n} bars"));
    }
    for n in [0, 5] {
        refused(&|v| settings(v, DESK)["bars"] = bars(n), &[&format!("settings.bars has {n} bars"), "1 to 4"]);
    }
    // max: above 0 and at least every bar's values, both named.
    refused(&|v| settings(v, DESK)["max"] = json!(0), &["settings.max is 0", "above 0"]);
    refused(&|v| settings(v, DESK)["max"] = json!(170), &["settings.bars[1]", "177", "settings.max", "170"]);
    refused(&|v| settings(v, WEEKS)["bars"][0]["to"]["value"] = json!(30), &["settings.bars[0].to.value", "30", "settings.max", "21"]);
    ok(&|v| settings(v, DESK)["max"] = json!(177), "max at the biggest bar");
    // At most one coral bar.
    refused(&|v| settings(v, DESK)["bars"][0]["coral"] = json!(true), &["settings.bars[0]", "settings.bars[1]", "coral"]);
    // The grow and the shrink take a while.
    refused(&|v| settings(v, DESK)["grow_for"] = json!({ "for": 0 }), &["settings.grow_for is 0 s", "above 0"]);
    refused(&|v| settings(v, WEEKS)["bars"][0]["to"]["for"] = json!(0), &["settings.bars[0].to.for is 0 s", "above 0"]);
    // Unknown fields, as the other patterns word them.
    refused(&|v| settings(v, DESK)["bars"][0]["wobble"] = json!(1), &["settings.bars[0] has an unknown field \"wobble\""]);
    refused(&|v| settings(v, SPEED)["wobble"] = json!(1), &["settings has an unknown field \"wobble\""]);
}

#[test]
fn a_chart_label_off_the_frame_or_over_another_is_named() {
    let named = |edit: &dyn Fn(&mut Value), shot: &str, what: &str| {
        let s = chart_with(edit).expect("loads; the check names it");
        let gaps = layout_gaps(&s, &mut Fonts::new());
        assert!(gaps.iter().any(|g| g.starts_with(shot) && g.contains(what)), "{what}: {gaps:?}");
    };
    // The bend label at x 2016: past Shorts' right edge.
    named(&|v| settings(v, SPEED)["bend"]["x"] = json!(2016), "S1 \"speed\": ", "past Shorts' right edge");
    // A box low on the frame: the x ticks' labels in the bottom quarter.
    named(&|v| settings(v, SPEED)["box"]["y"] = json!(700), "S1 \"speed\": ", "bottom quarter");
    // A box hard left: the y ticks' labels run off the frame.
    named(&|v| settings(v, SPEED)["box"]["x"] = json!(60), "S1 \"speed\": ", "off the frame");
    // Two tick labels over each other.
    named(
        &|v| {
            settings(v, SPEED)["x"]["ticks"][1]["at"] = json!(1987);
        },
        "S1 \"speed\": ",
        "over",
    );
    // A bar at max whose value label runs past the right edge.
    named(&|v| settings(v, DESK)["max"] = json!(177), "S3 \"desk\": ", "\"177 words/s\"");
    named(&|v| settings(v, DESK)["max"] = json!(177), "S3 \"desk\": ", "past Shorts' right edge");
    // A bar's words too long for the frame.
    named(&|v| settings(v, WEEKS)["bars"][0]["label"] = json!("training a model on one card, then two, then four, then many"), "S2 \"weeks\": ", "off the frame");
}

#[test]
fn a_chart_label_or_box_in_the_strip_and_source_band_is_named() {
    // The strip's band starts at foot_y − 98 (1332 here); the fixture's box
    // ends at 1250, so an x title under its ticks reaches into it.
    let s = chart_with(|v| settings(v, SPEED)["x"]["title"] = json!("year")).unwrap();
    let gaps = layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.starts_with("S1 \"speed\": ") && g.contains("the x title") && g.contains("strip")), "{gaps:?}");
    // A box whose own bottom reaches into the band is named too.
    let s = chart_with(|v| settings(v, WEEKS)["box"]["h"] = json!(800)).unwrap();
    let gaps = layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.starts_with("S2 \"weeks\": ") && g.contains("plot box") && g.contains("strip")), "{gaps:?}");
}

#[test]
fn an_x_title_that_lands_clear_is_no_gap() {
    let s = chart_with(|v| {
        settings(v, SPEED)["x"]["title"] = json!("year");
        settings(v, SPEED)["box"]["h"] = json!(680);
    })
    .unwrap();
    let gaps = layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(s.strings().iter().any(|(t, _)| t == "year"));
}

#[test]
fn a_bars_old_and_new_words_sharing_a_spot_are_no_gap_but_others_still_are() {
    // A small move: "weeks" at 21 and its new words at 20 rest on the same
    // spot, on purpose (they cross-fade there).
    let s = chart_with(|v| settings(v, WEEKS)["bars"][0]["to"]["value"] = json!(20)).unwrap();
    let gaps = layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.is_empty(), "{gaps:?}");
    // Another bar's words on a spot still count: thin bars packed tight put
    // the CPU bar's value words over the GPU bar's label above its bar.
    let s = chart_with(|v| {
        settings(v, DESK)["gap"] = json!(1);
        settings(v, DESK)["thickness"] = json!(10);
        settings(v, DESK)["bars"][0]["value"] = json!(1);
    })
    .unwrap();
    let gaps = layout_gaps(&s, &mut Fonts::new());
    assert!(gaps.iter().any(|g| g.starts_with("S3 \"desk\": ") && g.contains("over each other")), "{gaps:?}");
}

// ------------------------------------------------- the pattern's own API
// (These name types the build adds, so they landed with the code, not in
// the red commit.)

fn the_chart(s: &Sheet, shot: usize) -> &Chart {
    match &s.shots[shot].pattern {
        Pattern::Chart(c) => c,
        _ => panic!("shot {shot} is a chart"),
    }
}

#[test]
fn the_fixtures_charts_are_a_line_of_33_points_and_bars_of_one_and_two() {
    let s = chart();
    assert_eq!(the_chart(&s, SPEED).line().map(|l| l.points().len()), Some(33));
    assert_eq!(the_chart(&s, WEEKS).bars().map(|b| b.len()), Some(1));
    assert_eq!(the_chart(&s, DESK).bars().map(|b| b.len()), Some(2));
    // Every label the pattern lays out is at the set size.
    let mut fonts = Fonts::new();
    for shot in [SPEED, WEEKS, DESK] {
        for l in the_chart(&s, shot).labels(&mut fonts, &s) {
            assert!(l.size == 40.0 && l.size >= s.layout.small, "{} at {} px", l.what, l.size);
        }
    }
}

#[test]
fn the_drawn_line_is_exactly_the_points_mapped_through_the_axes() {
    let s = chart();
    let v = chart_value();
    let (c, shot) = (the_chart(&s, SPEED), &s.shots[SPEED]);
    let (line, plot) = (c.line().unwrap(), c.plot(&s));
    let a = axes(&v);
    let want: Vec<(f32, f32)> = points(&v).iter().map(|&(x, y)| a.map(x, y)).collect();
    let done = shot.at("draw") + shot.dur("draw");
    let got = line.vertices(plot, shot, done + 0.01);
    assert_eq!(got.len(), want.len(), "no vertex added, none dropped");
    for (g, w) in got.iter().zip(&want) {
        assert!((g.0 - w.0).abs() < 0.01 && (g.1 - w.1).abs() < 0.01, "{g:?} vs {w:?}");
    }
    // Half way: the points left of the pen, then the pen's own place on its segment.
    let half = line.vertices(plot, shot, shot.at("draw") + shot.dur("draw") / 2.0);
    let pen = (a.x + a.w / 2.0, 0.0);
    assert!(half[..half.len() - 1].iter().all(|p| p.0 <= pen.0) && (half[half.len() - 1].0 - pen.0).abs() < 0.01);
    assert!(line.vertices(plot, shot, shot.at("draw") - 0.01).is_empty());
    // On a log scale, 1,000 sits halfway between 10 and 100,000.
    let wide = chart_with(|v| {
        settings(v, SPEED)["y"]["max"] = json!(100000);
        settings(v, SPEED)["y"]["ticks"] = json!([{ "at": 10, "label": "10" }, { "at": 100000, "label": "100,000" }]);
    })
    .unwrap();
    let (c, plot) = (the_chart(&wide, SPEED), the_chart(&wide, SPEED).plot(&wide));
    let l = c.line().unwrap();
    let (y10, y1k, y100k) = (l.map(plot, 1990.0, 10.0).1, l.map(plot, 1990.0, 1000.0).1, l.map(plot, 1990.0, 100000.0).1);
    assert!((y1k - (y10 + y100k) / 2.0).abs() < 0.01, "{y10} {y1k} {y100k}");
}

#[test]
fn the_bend_mark_sits_on_the_line_and_its_label_is_the_only_other_coral() {
    let s = chart_with(flat).unwrap();
    let (c, shot) = (the_chart(&s, SPEED), &s.shots[SPEED]);
    let (line, plot) = (c.line().unwrap(), c.plot(&s));
    let a = axes(&chart_value());
    let (mx, my) = line.bend_mark(plot).unwrap();
    let want = a.map(2002.0, 811.9);
    assert!((mx - want.0).abs() < 0.01 && (my - want.1).abs() < 0.01);
    let label = c.labels(&mut Fonts::new(), &s).into_iter().find(|l| l.what.starts_with("the bend label")).unwrap();
    let f = Renderer::new().frame(&s, line.bend_time(shot).unwrap() + 0.5);
    let grow = |b: (f32, f32, f32, f32)| (b.0 - 2.0, b.1 - 2.0, b.2 + 2.0, b.3 + 2.0);
    assert_eq!(coral_outside(&f, &[(mx - 18.0, my - 18.0, mx + 18.0, my + 18.0), grow(label.bbox)]), 0);
    assert_eq!(label.rows.len(), 2, "the fixture's bend label sits on two rows: {:?}", label.rows);
}

#[test]
fn a_bar_lands_where_its_value_says() {
    let s = chart();
    let (c, shot) = (the_chart(&s, DESK), &s.shots[DESK]);
    let (bars, plot) = (c.bars().unwrap(), c.plot(&s));
    for (k, value) in [(0, 21.0), (1, 177.0)] {
        let t = bars.landing(shot, k);
        assert!(bars.end_at(plot, shot, k, t - GROW_FOR - 0.01).is_none(), "bar {k} isn't drawn before its cue");
        let end = bars.end_at(plot, shot, k, t).unwrap();
        assert!((end - (plot.0 + (value / 180.0) as f32 * plot.2)).abs() < 0.01, "bar {k} ends at {end}");
    }
}

// ------------------------------------------------------------- sound

#[test]
fn one_sound_a_step_on_its_move() {
    let s = chart();
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let events = synth::events(&stepped, &plan);
    let frame = 1.0 / 30.0;
    let sounds = |step: usize| -> Vec<&synth::Event> { events.iter().filter(|e| e.step == step).collect() };
    for k in 0..s.steps.len() {
        assert!(sounds(k).len() <= 1, "step {} has {} sounds", k + 1, sounds(k).len());
    }
    let (speed, weeks, desk) = (&stepped.shots[SPEED], &stepped.shots[WEEKS], &stepped.shots[DESK]);
    // The line's draw: one scratch on the draw, as long as the draw.
    let e = sounds(0);
    assert!(e.len() == 1 && e[0].voice == "scratch" && (e[0].at - speed.at("draw")).abs() <= frame, "{e:?}");
    assert_eq!(e[0].dur, Some(speed.dur("draw")));
    // The bend: one pluck on it.
    let e = sounds(1);
    assert!(e.len() == 1 && e[0].voice == "pluck" && (e[0].at - speed.at("bend")).abs() <= frame, "{e:?}");
    // The first bar grows silent; the shrink chimes as it lands.
    assert!(sounds(2).is_empty());
    let e = sounds(3);
    assert!(e.len() == 1 && e[0].voice == "chime" && (e[0].at - (weeks.at("shrink") + 1.0)).abs() <= frame, "{e:?}");
    // Each desk bar plucks as it lands (its cue plus the grow).
    for (k, cue) in [(4, "cpu"), (5, "gpu")] {
        let e = sounds(k);
        assert!(e.len() == 1 && ["pluck", "chime"].contains(&e[0].voice.as_str()) && (e[0].at - (desk.at(cue) + GROW_FOR)).abs() <= frame, "{e:?}");
    }
}

#[test]
fn every_held_step_holds_still() {
    let s = chart();
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let mut r = Renderer::new();
    for (i, st) in plan.steps.iter().enumerate() {
        assert_eq!(diff(&r.frame(&stepped, st.to + 0.06).rgb, &r.frame(&stepped, st.hold).rgb), 0, "step {} moves while held", i + 1);
    }
}
