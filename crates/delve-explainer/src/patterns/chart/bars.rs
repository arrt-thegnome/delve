//! A chart's bars: 1 to 4 horizontal bars on one scale, stacked in the
//! plot box. Each grows from 0 to its value on its own cue; one may be
//! coral; a bar with a `to` moves once more, to a new value, while its
//! value's words cross-fade to the new ones.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use super::super::kit::{ease, fin, fin_with, Ctx};
use super::super::cue_name;
use super::{Anchor, Label, Plot};
use crate::canvas::Pen;
use crate::fonts::{Face, Fonts};
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Cue, CueAt, Shot};

/// How many bars a chart takes.
pub const BARS: RangeInclusive<usize> = 1..=4;
/// px from a bar's label to its bar, and from its end to its value's words.
const LABEL_GAP: f32 = 12.0;
const VALUE_GAP: f32 = 20.0;
/// The baseline's reach past the first and last bars, px.
const BASE_OVER: f32 = 10.0;

#[derive(Debug, Clone)]
struct To {
    value: f64,
    value_label: String,
    at: CueAt,
    dur: Length,
}

#[derive(Debug, Clone)]
struct Bar {
    label: String,
    value: f64,
    value_label: String,
    at: CueAt,
    coral: bool,
    to: Option<To>,
}

#[derive(Debug, Clone)]
pub struct Bars {
    max: f64,
    bars: Vec<Bar>,
    grow_for: Length,
    gap: f32,
    thickness: f32,
    /// The bars' labels sit left of the bars (else above them).
    left: bool,
}

/// A time a cue names, plus `after`: `{ "cue", "after" }` fields on `o`.
fn cue_at(o: &Obj, cues: &BTreeMap<String, Cue>, what: &str) -> Result<CueAt, String> {
    Ok(CueAt { cue: cue_name(o, "cue", cues, what)?, after: o.num_or("after", 0.0, "seconds after the cue (a duration)")? })
}

fn words(o: &Obj, key: &str, what: &str) -> Result<String, String> {
    let w = o.str(key, what)?;
    if w.trim().is_empty() {
        return Err(format!("{} is empty; {what}", o.here(key)));
    }
    Ok(w)
}

impl Bars {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Bars, String> {
        let max = o.num("max", "the scale's full width, in the bars' own units")?;
        if max <= 0.0 || !max.is_finite() {
            return Err(format!("{} is {max}; the scale's full width is above 0", o.here("max")));
        }
        let grow_for = Length::setting_or(o, "grow_for", 0.6, "how long a bar takes to grow")?;
        if grow_for.secs <= 0.0 {
            return Err(format!("{} is 0 s; a bar's grow takes a while (above 0)", o.here("grow_for")));
        }
        let items = o.arr("bars", "bars, each { \"label\", \"value\", \"value_label\", \"cue\" }")?;
        if !BARS.contains(&items.len()) {
            return Err(format!("{} has {} bars; a chart has {} to {}", o.here("bars"), items.len(), BARS.start(), BARS.end()));
        }
        let mut bars: Vec<Bar> = Vec::new();
        let mut coral: Option<String> = None;
        for (i, v) in items.iter().enumerate() {
            let path = format!("{}[{i}]", o.here("bars"));
            let b = Obj::new(v, &path)?;
            b.known(&["label", "value", "value_label", "cue", "after", "coral", "to"])?;
            let in_scale = |x: &Obj, key: &str| -> Result<f64, String> {
                let v = x.plus(key, "the bar's value, in the scale's units")?;
                if v > max {
                    return Err(format!("{} is {v}, past {} ({max}); max is at least every bar's value", x.here(key), o.here("max")));
                }
                Ok(v)
            };
            let value = in_scale(&b, "value")?;
            let at = cue_at(&b, cues, "the cue the bar grows on")?;
            let is_coral = b.bool_or("coral", false, "whether this is the one coral bar")?;
            if is_coral {
                if let Some(first) = &coral {
                    return Err(format!("{first} and {path} are both coral; at most one bar is"));
                }
                coral = Some(path.clone());
            }
            let to = match b.opt_obj("to")? {
                None => None,
                Some(t) => {
                    t.known(&["value", "value_label", "cue", "after", "for", "why"])?;
                    let to = To { value: in_scale(&t, "value")?, value_label: words(&t, "value_label", "the new value says itself in words")?, at: cue_at(&t, cues, "the cue the bar moves on")?, dur: Length::on_or(&t, 0.8, "how long the move takes, s")? };
                    if to.dur.secs <= 0.0 {
                        return Err(format!("{} is 0 s; the move takes a while (above 0)", t.here("for")));
                    }
                    let (lands, moves) = (cues[&at.cue].at + at.after + grow_for.secs, cues[&to.at.cue].at + to.at.after);
                    if moves < lands - 1e-6 {
                        return Err(format!("{} moves at {moves:.2} s, before the bar has landed at {lands:.2} s; cue it at or after the landing", b.here("to")));
                    }
                    Some(to)
                }
            };
            bars.push(Bar { label: words(&b, "label", "a bar says what it is in words")?, value, value_label: words(&b, "value_label", "a bar says its value in words")?, at, coral: is_coral, to });
        }
        let left = match o.opt_str("labels", "\"above\" or \"left\"")?.as_deref() {
            None | Some("above") => false,
            Some("left") => true,
            Some(other) => return Err(format!("{} is \"{other}\"; the bars' labels sit \"above\" or \"left\"", o.here("labels"))),
        };
        Ok(Bars { max, bars, grow_for, gap: o.plus_or("gap", 56.0, "the room between bars, px")? as f32, thickness: o.plus_or("thickness", 56.0, "a bar's thickness, px")?.max(1.0) as f32, left })
    }

    pub fn len(&self) -> usize {
        self.bars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bars.is_empty()
    }

    /// When bar `k` has grown to its value.
    pub fn landing(&self, shot: &Shot, k: usize) -> f64 {
        shot.time(&self.bars[k].at) + self.grow_for.secs
    }

    /// Its moves' lengths, for the check: the grow, then each `to`'s.
    pub fn lengths(&self) -> Vec<&Length> {
        std::iter::once(&self.grow_for).chain(self.bars.iter().filter_map(|b| b.to.as_ref().map(|to| &to.dur))).collect()
    }

    /// Bar `k`'s top, px: the bars and their labels stacked, centred in the box.
    fn top(&self, plot: Plot, size: f32, k: usize) -> f32 {
        let head = if self.left { 0.0 } else { super::ROW * size + LABEL_GAP };
        let row = head + self.thickness;
        let n = self.bars.len() as f32;
        let stack = n * row + (n - 1.0) * self.gap;
        plot.1 + (plot.3 - stack) / 2.0 + k as f32 * (row + self.gap) + head
    }

    fn end(&self, plot: Plot, v: f64) -> f32 {
        plot.0 + (v / self.max) as f32 * plot.2
    }

    /// Bar `k` at `t`: its value, how far its first words are in, and how
    /// far its new words are in (None before its cue).
    fn state(&self, shot: &Shot, k: usize, t: f64) -> Option<(f64, f32, f32)> {
        let b = &self.bars[k];
        let t0 = shot.time(&b.at);
        if t < t0 {
            return None;
        }
        let g = fin(t, t0, self.grow_for.secs);
        let mut v = b.value * g;
        let mut moved = 0.0;
        if let Some(to) = &b.to {
            moved = fin_with(t, shot.time(&to.at), to.dur.secs, ease::in_out_cubic);
            v += (to.value - b.value) * moved;
        }
        // The words hand over on one spot without printing over each other:
        // the old fade out in the move's first half, the new in its second.
        let (old, new) = ((1.0 - 2.0 * moved).clamp(0.0, 1.0), (2.0 * moved - 1.0).clamp(0.0, 1.0));
        Some((v, (g * old) as f32, new as f32))
    }

    /// Bar `k`'s right end at `t`, px (None before its cue).
    pub fn end_at(&self, plot: Plot, shot: &Shot, k: usize, t: f64) -> Option<f32> {
        self.state(shot, k, t).map(|(v, _, _)| self.end(plot, v))
    }

    pub fn strings(&self) -> Vec<String> {
        let mut out = Vec::new();
        for b in &self.bars {
            out.push(b.label.clone());
            out.push(b.value_label.clone());
            out.extend(b.to.iter().map(|t| t.value_label.clone()));
        }
        out
    }

    #[allow(clippy::too_many_arguments, reason = "a label's words, face, size and the bar it rides")]
    fn value_label(&self, fonts: &mut Fonts, plot: Plot, size: f32, face: Face, k: usize, words: &str, v: f64) -> Label {
        let mid = self.top(plot, size, k) + self.thickness / 2.0;
        let mut l = Label::one(fonts, format!("the value label \"{words}\""), words, face, size, self.end(plot, v) + VALUE_GAP, mid - super::ROW * size / 2.0, Anchor::Left);
        l.words_of_bar = Some(k);
        l
    }

    /// Each bar's label, then its value's words where they rest (and its
    /// new words where they come to rest).
    pub fn labels(&self, fonts: &mut Fonts, plot: Plot, size: f32, face: Face) -> Vec<Label> {
        let mut out = Vec::new();
        for (k, b) in self.bars.iter().enumerate() {
            let top = self.top(plot, size, k);
            let what = format!("the bar label \"{}\"", b.label);
            out.push(match self.left {
                false => Label::one(fonts, what, &b.label, face, size, plot.0, top - LABEL_GAP - super::ROW * size, Anchor::Left),
                true => Label::one(fonts, what, &b.label, face, size, plot.0 - VALUE_GAP, top + self.thickness / 2.0 - super::ROW * size / 2.0, Anchor::Right),
            });
            out.push(self.value_label(fonts, plot, size, face, k, &b.value_label, b.value));
            if let Some(to) = &b.to {
                out.push(self.value_label(fonts, plot, size, face, k, &to.value_label, to.value));
            }
        }
        out
    }

    pub fn draw(&self, cx: &mut Ctx, plot: Plot, a: f32, size: f32, face: Face) {
        let x0 = plot.0;
        if a > 0.0 {
            let (first, last) = (self.top(plot, size, 0), self.top(plot, size, self.bars.len() - 1) + self.thickness);
            let ash = cx.col("ash", a);
            cx.c.line((x0, first - BASE_OVER), (x0, last + BASE_OVER), ash, &Pen::new(2.0));
            let labels = self.labels(cx.fonts, plot, size, face);
            let mut i = 0;
            for b in &self.bars {
                labels[i].draw(cx, face, "bone", 0.9 * a);
                i += 2 + b.to.iter().count();
            }
        }
        for (k, b) in self.bars.iter().enumerate() {
            let Some((v, old, new)) = self.state(cx.shot, k, cx.t) else { continue };
            let (top, end) = (self.top(plot, size, k), self.end(plot, v));
            let col = if b.coral { cx.col("coral", 1.0) } else { cx.col("bone", 0.85) };
            if end > x0 {
                cx.c.fill_rect(x0, top, end - x0, self.thickness, col);
            }
            for (words, alpha) in [(Some(&b.value_label), old), (b.to.as_ref().map(|t| &t.value_label), new)] {
                let Some(words) = words.filter(|_| alpha > 0.0) else { continue };
                // At the bar's end now, which moves with it.
                let l = self.value_label(cx.fonts, plot, size, face, k, words, v);
                l.draw(cx, face, "bone", 0.9 * alpha);
            }
        }
    }
}
