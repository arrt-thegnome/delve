//! The time model: one function, a frame at a time, drives the video, the
//! steps and (in wave 3) autoplay and export.
//!
//! - **Piece time** is the sheet as written: the video's own clock.
//! - **Step time** is the same sheet with each step's cues pushed back
//!   (`Plan`), so every step's moves finish and the frame holds still before
//!   the next step's first move begins. It's still just a sheet: the patterns
//!   don't know which one they're drawing.
//! - **A step** is shown by arriving (playing its moves from the step
//!   before's held frame) or by cutting to its held frame (going back, a
//!   jump, or reduced motion).
//! - **Autoplay** (`Autoplay`) maps wall-clock seconds to step time: each
//!   step plays its moves, then holds long enough to read, at a speed. Export
//!   at that speed samples the same mapping at the frame rate, so the
//!   steps and the video can't drift.

use std::collections::HashMap;

use super::sheet::Sheet;

#[derive(Debug, Clone, PartialEq)]
pub struct Planned {
    pub index: usize,
    pub id: String,
    pub shot: usize,
    pub page: String,
    pub source: String,
    /// Seconds this step's cues are pushed back.
    pub shift: f64,
    /// Step time where arriving starts (the step before's held frame), where
    /// its moves end, and the held frame.
    pub from: f64,
    pub to: f64,
    pub hold: f64,
    /// How long autoplay holds it still to read (at speed 1).
    pub read: f64,
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub steps: Vec<Planned>,
    /// The piece's end in step time.
    pub end: f64,
    shifts: HashMap<(usize, String), f64>,
}

/// Autoplay's hold at 1× when the sheet doesn't give one (decision log,
/// "Explainer player: direction A", Nov 28 2026): 0.9 s plus 0.28 s for
/// each word the step brings on screen (about 215 words a minute), at
/// least 1.5 s. A sheet's own `read` wins over this.
pub fn read_time(words: usize) -> f64 {
    (0.9 + 0.28 * words as f64).max(1.5)
}

/// No hold drops under this at any speed, so even at 2× a line stays up
/// long enough to see (the mock-up's rule, taken with direction A).
pub const HOLD_FLOOR: f64 = 1.2;

/// The player's speeds, slowest first.
pub const SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// "1.5×", "1×", "0.75×".
pub fn speed_words(speed: f64) -> String {
    format!("{}×", trim_speed(speed))
}

/// "1.5", "1", "0.75" (for file names: "1.5x").
pub fn trim_speed(speed: f64) -> String {
    let s = format!("{:.2}", speed);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// "1:35": whole seconds, rounded.
pub fn mmss(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Plan {
    /// The plan for a sheet (its steps were checked when it loaded).
    pub fn new(sheet: &Sheet) -> Plan {
        let mut steps: Vec<Planned> = Vec::new();
        let mut shift = 0.0f64;
        for (i, s) in sheet.steps.iter().enumerate() {
            if i > 0 {
                let prev = &sheet.steps[i - 1];
                let prev_shift = steps[i - 1].shift;
                // This step's first move starts at least `margin` after the last one's have all finished.
                shift = shift.max(prev.settle + prev_shift + sheet.margin - s.start);
            }
            let words: usize = s
                .cues
                .iter()
                .flat_map(|(si, c)| sheet.shots[*si].text.iter().filter(move |item| item.at.cue == *c))
                .map(|item| item.text.split_whitespace().count())
                .sum();
            steps.push(Planned {
                index: i,
                id: s.id.clone(),
                shot: s.shot,
                page: s.page.clone(),
                source: s.source.clone(),
                shift,
                from: 0.0,
                to: s.settle + shift,
                hold: 0.0,
                read: s.read.unwrap_or_else(|| read_time(words)),
            });
        }
        let n = steps.len();
        for i in 0..n {
            steps[i].hold = match sheet.steps.get(i + 1) {
                Some(next) => next.start + steps[i + 1].shift - 0.001,
                None => steps[i].to + sheet.margin,
            };
            steps[i].from = if i > 0 { steps[i - 1].hold } else { 0.0 };
        }
        let mut shifts = HashMap::new();
        for (s, p) in sheet.steps.iter().zip(&steps) {
            for (si, c) in &s.cues {
                shifts.insert((*si, c.clone()), p.shift);
            }
        }
        let last = steps.last().map_or(0.0, |s| s.shift);
        Plan { end: sheet.end + last, steps, shifts }
    }

    /// The sheet in step time: every cue's `at` moved by its step's shift;
    /// durations untouched.
    pub fn step_sheet(&self, sheet: &Sheet) -> Sheet {
        let mut out = sheet.clone();
        for (si, shot) in out.shots.iter_mut().enumerate() {
            for (name, cue) in shot.cues.iter_mut() {
                cue.at += self.shifts.get(&(si, name.clone())).copied().unwrap_or(0.0);
            }
        }
        for (step, p) in out.steps.iter_mut().zip(&self.steps) {
            step.start += p.shift;
            step.settle += p.shift;
        }
        out.end = self.end;
        out
    }

    pub fn held(&self, i: usize) -> f64 {
        self.steps[i.min(self.steps.len() - 1)].hold
    }

    /// The step time to show `elapsed` seconds after arriving at step `i`:
    /// its moves play once from the step before's held frame, then it holds.
    /// Reduced motion cuts straight to the held frame.
    pub fn arriving(&self, i: usize, elapsed: f64, reduced: bool) -> f64 {
        let s = &self.steps[i.min(self.steps.len() - 1)];
        if reduced || elapsed >= s.to - s.from {
            s.hold
        } else {
            s.from + elapsed.max(0.0)
        }
    }

    /// The step a step time belongs to.
    #[allow(dead_code, reason = "tested; the player tracks its step itself")]
    pub fn step_at(&self, t: f64) -> usize {
        self.steps.iter().rposition(|s| t >= s.from).unwrap_or(0)
    }

    /// Step `i`'s moves (from the step before's held frame to its settle), in
    /// seconds at 1×.
    pub fn moves(&self, i: usize) -> f64 {
        let s = &self.steps[i.min(self.steps.len() - 1)];
        (s.to - s.from).max(0.0)
    }

    /// Arriving at step `i` at `speed`: the step time `elapsed` wall seconds
    /// after arriving (its moves played `speed` times as fast).
    pub fn arriving_at(&self, i: usize, elapsed: f64, speed: f64, reduced: bool) -> f64 {
        self.arriving(i, elapsed * speed.max(0.05), reduced)
    }

    /// The closing fade after the last step's held frame: from there to the
    /// piece's end, in step time (autoplay and export play it; stepping by
    /// hand stops at the held frame).
    pub fn closing(&self) -> (f64, f64) {
        let last = self.steps.last().map_or(0.0, |s| s.hold);
        (last, self.end.max(last))
    }

}

/// One stretch of autoplay: wall seconds [wall, wall + len) show step time
/// from `t0` to `t1` (equal when holding still).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub step: usize,
    pub wall: f64,
    pub len: f64,
    pub t0: f64,
    pub t1: f64,
}

/// Autoplay at a speed: each step plays its moves, then holds to read; the
/// whole thing scaled by the speed, no hold under `HOLD_FLOOR`. After the
/// last step's hold it plays the piece's closing fade (decision log, Nov 28
/// 2026) and ends on its last frame. Reduced motion skips the moves (each
/// step cuts in, the fade too) and keeps the reading holds.
#[derive(Debug, Clone)]
pub struct Autoplay {
    pub stretches: Vec<Stretch>,
    pub length: f64,
    pub speed: f64,
    /// When the closing fade starts (none if the piece has none).
    pub closing: Option<f64>,
}

impl Autoplay {
    pub fn new(plan: &Plan, speed: f64, reduced: bool) -> Autoplay {
        let speed = speed.max(0.05);
        let mut wall = 0.0;
        let mut stretches = Vec::new();
        for s in &plan.steps {
            if !reduced && s.to > s.from {
                let len = (s.to - s.from) / speed;
                stretches.push(Stretch { step: s.index, wall, len, t0: s.from, t1: s.to });
                wall += len;
            }
            let len = (s.read / speed).max(HOLD_FLOOR);
            stretches.push(Stretch { step: s.index, wall, len, t0: s.hold, t1: s.hold });
            wall += len;
        }
        let (from, to) = plan.closing();
        let mut closing = None;
        if let Some(last) = plan.steps.last().filter(|_| to > from) {
            // Reduced motion: the fade is a cut to its end (no time).
            let len = if reduced { 0.0 } else { (to - from) / speed };
            closing = Some(wall);
            stretches.push(Stretch { step: last.index, wall, len, t0: from, t1: to });
            wall += len;
        }
        Autoplay { stretches, length: wall, speed, closing }
    }

    /// When step `i` starts (its moves, or its hold under reduced motion).
    pub fn start_of(&self, i: usize) -> f64 {
        self.stretches.iter().find(|s| s.step == i).map_or(0.0, |s| s.wall)
    }

    /// The wall time a step time of step `i` is shown (for its sounds): in
    /// its moves' stretch, clamped to the stretch; past them, its hold's start.
    pub fn wall_of(&self, i: usize, t: f64) -> f64 {
        let mine: Vec<&Stretch> = self.stretches.iter().filter(|s| s.step == i).collect();
        for s in &mine {
            if s.t1 > s.t0 && t <= s.t1 {
                let k = ((t - s.t0) / (s.t1 - s.t0)).clamp(0.0, 1.0);
                return s.wall + k * s.len;
            }
        }
        mine.iter().find(|s| s.t1 == s.t0).or(mine.first()).map_or(0.0, |s| s.wall)
    }

    /// The closing fade is playing (or has played) at `wall`.
    pub fn in_closing(&self, wall: f64) -> bool {
        self.closing.is_some_and(|at| wall >= at)
    }

    /// The step and step time at `wall` seconds into autoplay.
    pub fn at(&self, wall: f64) -> (usize, f64) {
        let wall = wall.clamp(0.0, self.length);
        let s = self.stretches.iter().rev().find(|s| wall >= s.wall).or(self.stretches.first()).copied().unwrap_or(Stretch { step: 0, wall: 0.0, len: 0.0, t0: 0.0, t1: 0.0 });
        let k = if s.len > 0.0 && wall < self.length { ((wall - s.wall) / s.len).clamp(0.0, 1.0) } else { 1.0 };
        // At a stretch's end exactly its own end time (no rounding short of
        // the piece's end: the export's last frame is the fade's black).
        (s.step, if k >= 1.0 { s.t1 } else { s.t0 + (s.t1 - s.t0) * k })
    }
}
