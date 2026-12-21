//! The crowd's settings, read at load: every count and shape in its range,
//! refused in words with the field's path, as the other patterns do.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use super::super::{cue_ref, need};
use super::{Cpu, Crowd, Gpu, Sum, CORES, DOTS, SUMS};
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Cue, CueAt};

/// A whole number in `range`, worded with the field's path when it isn't.
fn count(o: &Obj, key: &str, range: RangeInclusive<usize>, what: &str) -> Result<usize, String> {
    let n = o.num(key, what)?;
    if n.fract() != 0.0 || n < *range.start() as f64 || n > *range.end() as f64 {
        let span = if *range.end() == usize::MAX { format!("from {}", range.start()) } else { format!("{} to {}", range.start(), range.end()) };
        return Err(format!("{} is {n}; {what} is a whole number, {span}", o.here(key)));
    }
    Ok(n as usize)
}

/// A sum's answer, "=7": two whole numbers and + − × or ÷ (÷ only when it
/// comes out whole).
pub fn answer(sum: &str) -> Option<String> {
    let s: String = sum.chars().filter(|c| !c.is_whitespace()).collect();
    let at = s.char_indices().skip(1).find(|(_, c)| "+-−×x*÷/".contains(*c))?;
    let (a, b) = (s[..at.0].parse::<i64>().ok()?, s[at.0 + at.1.len_utf8()..].parse::<i64>().ok()?);
    let v = match at.1 {
        '+' => a.checked_add(b)?,
        '-' | '−' => a.checked_sub(b)?,
        '×' | 'x' | '*' => a.checked_mul(b)?,
        _ => (a.checked_rem(b)? == 0).then(|| a.checked_div(b))??,
    };
    Some(if v < 0 { format!("=−{}", v.checked_neg()?) } else { format!("={v}") })
}

fn appear(o: &Obj, cues: &BTreeMap<String, Cue>, cue: &str, what: &str) -> Result<(CueAt, Length), String> {
    let at = if o.has("appear") {
        cue_ref(o, "appear", cues, what)?
    } else {
        need(cues, cue, false, what)?;
        CueAt { cue: cue.into(), after: 0.0 }
    };
    Ok((at, Length::setting_or(o, "appear_for", 0.5, "how long the group takes to fade in")?))
}

fn label(o: &Obj, what: &str) -> Result<String, String> {
    let l = o.str("label", what)?;
    if l.trim().is_empty() {
        return Err(format!("{} is empty; a group says what it is in words", o.here("label")));
    }
    Ok(l)
}

/// A beat or the flash: a duration above 0.
fn beat(o: &Obj, key: &str, default: f64, what: &str) -> Result<Length, String> {
    let d = Length::setting_or(o, key, default, what)?;
    if d.secs <= 0.0 {
        return Err(format!("{} is 0 s; {what} takes a while (above 0)", o.here(key)));
    }
    Ok(d)
}

impl Crowd {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Crowd, String> {
        o.known(&["cpu", "sums", "gpu", "step_every", "flash_for"])?;
        need(cues, "steps", false, "the mark's first step")?;
        need(cues, "flash", false, "every dot lighting at once")?;

        let c = o.obj("cpu", "the top group: { \"count\", \"label\" }")?;
        c.known(&["count", "cols", "x", "y", "size", "gap", "label", "label_size", "appear", "appear_for"])?;
        let n = count(&c, "count", CORES, "a CPU group's core count")?;
        let cols = if c.has("cols") { count(&c, "cols", 1..=n, "the squares in a row")? } else if n <= 10 { n } else { n.div_ceil(2) };
        let (cpu_appear, cpu_for) = appear(&c, cues, "cpu", "the top group appearing")?;
        let cpu = Cpu {
            count: n,
            cols,
            x: if c.has("x") { Some(c.num("x", "the group's centre, px from the left")? as f32) } else { None },
            y: c.num_or("y", 300.0, "the group's top, px")? as f32,
            size: c.plus_or("size", 56.0, "a square's side, px")?.max(1.0) as f32,
            gap: c.plus_or("gap", 14.0, "the room between squares, px")? as f32,
            label: label(&c, "the group's words, e.g. \"CPU · 20 cores\"")?,
            label_size: c.plus_or("label_size", 40.0, "the label's size, px")? as f32,
            appear: cpu_appear,
            appear_for: cpu_for,
        };

        let s = o.obj("sums", "the row of sums: { \"items\": [\"3+4\", …] }")?;
        s.known(&["items", "y", "size", "answers", "leave"])?;
        let items = s.arr("items", "the sums, as text")?;
        if !SUMS.contains(&items.len()) {
            return Err(format!("{} has {} sums; a row has {} to {}", s.here("items"), items.len(), SUMS.start(), SUMS.end()));
        }
        let answers = s.bool_or("answers", false, "whether a sum the mark has left shows its answer")?;
        let mut sums = Vec::new();
        for (i, v) in items.iter().enumerate() {
            let text = v.as_str().filter(|t| !t.trim().is_empty()).ok_or_else(|| format!("{}[{i}] should be a sum, as text (\"3+4\")", s.here("items")))?.to_string();
            let answer = match answers {
                false => None,
                true => Some(answer(&text).ok_or_else(|| format!("{}[{i}] is \"{text}\"; with answers on, a sum is two whole numbers and + − × or ÷", s.here("items")))?),
            };
            sums.push(Sum { text, answer });
        }

        let g = o.obj("gpu", "the field: { \"cols\", \"rows\", \"label\" }")?;
        g.known(&["cols", "rows", "count", "x", "y", "pitch", "dot", "label", "label_size", "appear", "appear_for"])?;
        let whole = |key: &str, what: &str| count(&g, key, 1..=usize::MAX, what);
        let (cols, rows) = (if g.has("cols") { Some(whole("cols", "the dots in a row")?) } else { None }, if g.has("rows") { Some(whole("rows", "the rows of dots")?) } else { None });
        let given = if g.has("count") { Some(whole("count", "the field's dot count")?) } else { None };
        // cols × rows, worded as the two numbers when it's past any field.
        let product = |c: usize, r: usize| c.checked_mul(r).filter(|p| DOTS.contains(p)).ok_or_else(|| format!("{} is {c} × {r} dots, more than a field has; a field has {} to {}", o.here("gpu"), DOTS.start(), DOTS.end()));
        let (gcols, dots) = match (cols, rows, given) {
            (Some(c), Some(r), Some(m)) if c.checked_mul(r) != Some(m) => {
                let p = c.checked_mul(r).map_or_else(|| "more than a field has".to_string(), |p| p.to_string());
                return Err(format!("{} is {m}, but cols × rows is {c} × {r} = {p}; give one or make them agree", g.here("count")));
            }
            (Some(c), Some(r), _) => (c, product(c, r)?),
            (Some(c), None, Some(m)) if c > m => {
                return Err(format!("{} is {c}, wider than the field's {m} dots; a row has at most the field's count", g.here("cols")));
            }
            (Some(c), None, Some(m)) => (c, m),
            (None, None, Some(m)) => (((m as f64 * 1.5).sqrt().ceil() as usize).max(1), m),
            (None, Some(_), _) => return Err(format!("{} gives rows without cols; give cols too", o.here("gpu"))),
            _ => return Err(format!("{} needs cols and rows, or a count", o.here("gpu"))),
        };
        if !DOTS.contains(&dots) {
            return Err(format!("{} is {dots} dots; a field has {} to {}", o.here("gpu"), DOTS.start(), DOTS.end()));
        }
        let (gpu_appear, gpu_for) = appear(&g, cues, "gpu", "the field appearing")?;
        let pitch = g.plus_or("pitch", 7.0, "dot centre to dot centre, px")?.max(1.0) as f32;
        let gpu = Gpu {
            cols: gcols.min(dots),
            count: dots,
            x: if g.has("x") { Some(g.num("x", "the group's centre, px from the left")? as f32) } else { None },
            y: g.num_or("y", 790.0, "the group's top, px")? as f32,
            pitch,
            dot: g.plus_or("dot", 4.0, "a dot's width, px")?.min(pitch as f64) as f32,
            label: label(&g, "the group's words, e.g. \"GPU · 6,144 cores\"")?,
            label_size: g.plus_or("label_size", 40.0, "the label's size, px")? as f32,
            appear: gpu_appear,
            appear_for: gpu_for,
        };

        Ok(Crowd {
            cpu,
            sums,
            sums_y: if s.has("y") { Some(s.num("y", "the sums' baseline, px")? as f32) } else { None },
            sums_size: s.plus_or("size", 40.0, "the sums' size, px")? as f32,
            leave: s.bool_or("leave", false, "whether the mark leaves after the last sum (else it rests there)")?,
            gpu,
            step_every: beat(o, "step_every", 0.5, "one beat (the mark's step)")?,
            flash_for: beat(o, "flash_for", 0.6, "the flash (coral back to bone)")?,
        })
    }
}
