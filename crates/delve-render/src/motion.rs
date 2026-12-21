//! The small motions brought in from the Silicon mockup, as plain parts the
//! scene draws with (and the tests check without a window):
//! - **reels**: a counter's digits roll like a drum, and a changed line
//!   rolls in from below, only when the value changes while you watch;
//! - **the idle pulse**: the buses breathe, slowly brightening a little
//!   and settling back, with its toggle kept in `~/.local/state/delve/pulse`;
//! - **lights**: blinks in steps, never fades; the "new" light on pages an
//!   agent made, until they're visited (kept in memory only);
//! - **the redraw rate**: how soon the next frame is needed for what moves.
//!
//! Every motion stops when the desktop's animations are off; the words on
//! screen say every state anyway.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A counter's drum or a line rolling in (the mockup's 420 to 520 ms,
/// trimmed: the user found long motion busy).
pub const ROLL: Duration = Duration::from_millis(400);
/// A trail name sliding in from the right.
pub const SLIDE: Duration = Duration::from_millis(400);
/// How far right a trail name starts, in logical pixels.
pub const SLIDE_FROM: f32 = 18.0;
/// A confirmed review row's trace filling in.
pub const FILL: Duration = Duration::from_millis(400);

/// The idle pulse is a breath: every bus slowly brightens a little toward
/// the glow colour and settles back, once every `IDLE_BREATH` seconds.
/// Nothing travels along the lines (moving spots caught the user's eye, Nov 26
/// 2026; the travelling heartbeat is in git history).
pub const IDLE_BREATH: f32 = 5.0;
/// How much the buses change at the top of a breath, as a contrast ratio
/// against themselves at rest: the same small change on every bus in both
/// palettes (a fixed blend showed far more on the light one's dark lines).
pub const IDLE_RATIO: f32 = 1.35;
/// The breath's glow round each bus at the top of a breath: how strong its
/// inner layer is (the outer is half that) and how much wider the outer
/// layer is than the bus, logical pixels. Nothing at rest.
pub const IDLE_GLOW: f32 = 0.14;
pub const IDLE_GLOW_WIDTH: f32 = 8.0;

/// Frames a second while the die breathes (a slow change needs few).
pub const IDLE_FPS: f32 = 10.0;

/// Frames a second for an agent's pulses while another window has the
/// keyboard (at the screen's rate otherwise).
pub const AGENT_AWAY_FPS: f32 = 20.0;
/// A key tapped faster than a frame still shows its cap sunk this long
/// after it's let go (the press's only light since the outline went).
pub const TAP_SINK: Duration = Duration::from_millis(90);

/// The register's current bit, the "new" light and the sync lamp.
pub const REGISTER_BLINK: f32 = 2.0;
pub const NEW_BLINK: f32 = 1.1;
pub const SYNC_BLINK: f32 = 0.5;
/// The sync lamp blinks this many times when sending starts.
pub const SYNC_BLINKS: f32 = 4.0;

fn progress(start: Instant, now: Instant, length: Duration) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0)
}

/// 0 to 1, overshooting a little before it settles (the mockup's
/// cubic-bezier(.3, 1.35, .5, 1)).
pub fn back_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.2;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Fast, then a long soft landing (the mockup's slide-in, cubic-bezier(.16, 1, .3, 1)).
pub fn soft_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// A line rolling in: how far below its place it is, in line heights (1
/// at the start, a little above at about 0.7, 0 when settled).
pub fn roll_offset(t: f32) -> f32 {
    1.0 - back_out(t)
}

// ---- reels ----

/// One piece of a counter's words while its digits roll.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    /// Words that stay as they are.
    Still(String),
    /// A digit rolling from one to the other.
    Digit { from: u8, to: u8 },
}

/// How `old` becomes `new` as a drum: the same words with only digits
/// changed, piece by piece. None when anything else changed (then the line
/// rolls in whole).
pub fn drum(old: &str, new: &str) -> Option<Vec<Piece>> {
    let (a, b): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    if a.len() != b.len() || a == b {
        return None;
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (x, y) in a.iter().zip(&b) {
        if x == y {
            match pieces.last_mut() {
                Some(Piece::Still(s)) => s.push(*y),
                _ => pieces.push(Piece::Still(y.to_string())),
            }
        } else {
            let (Some(from), Some(to)) = (x.to_digit(10), y.to_digit(10)) else { return None };
            pieces.push(Piece::Digit { from: from as u8, to: to as u8 });
        }
    }
    Some(pieces)
}

/// Where a drum turning from digit `from` to `to` is, `e` of the way (the
/// eased progress, which overshoots a little): the short way round, so 9
/// to 0 is one step on, not nine back. Digit places past 9 or below 0 are
/// read round the drum (`digit_at`).
pub fn drum_at(from: u8, to: u8, e: f32) -> f32 {
    let mut step = (to as i32 - from as i32).rem_euclid(10);
    if step > 5 {
        step -= 10;
    }
    from as f32 + step as f32 * e
}

/// The digit at place `k` on the drum (any whole number, read round it).
pub fn digit_at(k: f32) -> u32 {
    (k as i64).rem_euclid(10) as u32
}

/// The clock that pulses and blinks run on wraps after this many seconds:
/// a whole number of every period (the 5 s breath, 2, 1.1 and 0.5 s), so
/// nothing jumps.
pub const CLOCK_WRAP: f32 = 3960.0;

/// A value on screen rolling from what it was.
#[derive(Debug, Clone, PartialEq)]
pub struct Roll {
    pub from: String,
    /// 0 to 1.
    pub t: f32,
}

/// Each reel's last value, so only a change rolls: the first sight of a
/// value, or one seen after `forget_page`, stays still.
#[derive(Debug, Default)]
pub struct Reels {
    /// Each reel's last value and the frame it was last drawn in.
    last: HashMap<String, (String, u64)>,
    rolling: HashMap<String, (String, Instant)>,
    /// Shots only: every reel seen first rolls as if it changed then.
    pretend: Option<Instant>,
    /// Counts frames (`next_frame`), so a reel that wasn't drawn last
    /// frame (another layout's, say) starts fresh when it's back.
    frame: u64,
}

/// A reel whose value belongs to the page on the die (cleared when it changes).
pub const PAGE: &str = "page:";

impl Reels {
    /// The reel `key` shows `value` now. Returns how it's rolling, if it
    /// is. With `motion` off, the value is noted and nothing rolls.
    /// `value` is the whole value, not the words cut to fit: a resize
    /// that cuts it differently isn't a change.
    pub fn see(&mut self, key: &str, value: &str, now: Instant, motion: bool) -> Option<Roll> {
        let frame = self.frame;
        let (changed, start) = match self.last.get(key) {
            // Drawn last frame (or this one) with another value: a change.
            Some((old, seen)) if *seen + 1 >= frame && old != value => (Some(old.clone()), now),
            Some((_, seen)) if *seen + 1 >= frame => (None, now),
            // Not drawn last frame: back after a while, so it starts fresh.
            Some(_) => {
                self.rolling.remove(key);
                (None, now)
            }
            None => (self.pretend.map(|_| made_up_before(value)), self.pretend.unwrap_or(now)),
        };
        self.last.insert(key.to_string(), (value.to_string(), frame));
        if let Some(from) = changed {
            if motion {
                self.rolling.insert(key.to_string(), (from, start));
            } else {
                self.rolling.remove(key);
            }
        }
        if !motion {
            return None;
        }
        let (from, start) = self.rolling.get(key)?;
        let t = progress(*start, now, ROLL);
        if t >= 1.0 {
            self.rolling.remove(key);
            return None;
        }
        Some(Roll { from: from.clone(), t })
    }

    /// A new frame is being drawn.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// The page on the die changed: its reels start fresh, without rolling.
    pub fn forget_page(&mut self) {
        self.last.retain(|k, _| !k.starts_with(PAGE));
        self.rolling.retain(|k, _| !k.starts_with(PAGE));
    }

    /// True while a reel rolls (so frames keep coming).
    pub fn busy(&self, now: Instant) -> bool {
        self.rolling.values().any(|(_, start)| progress(*start, now, ROLL) < 1.0)
    }

    /// Shots: every reel rolls as though it had just changed at `start`.
    pub fn pretend_from(&mut self, start: Instant) {
        self.pretend = Some(start);
    }
}

/// A shot's made-up earlier value: each digit one less (so a drum shows),
/// or, with no digits, nothing (so the line rolls in).
fn made_up_before(value: &str) -> String {
    if value.chars().any(|c| c.is_ascii_digit()) {
        value.chars().map(|c| c.to_digit(10).map(|d| char::from_digit((d + 9) % 10, 10).unwrap_or(c)).unwrap_or(c)).collect()
    } else {
        String::new()
    }
}

// ---- the trail ----

/// The names joining the trail: when `new` (the chain of pages above the
/// one you're on) goes deeper than `old` along the same way, the ones past
/// its end, by place. Nothing otherwise (going up, or across).
pub fn joined(old: &[String], new: &[String]) -> Vec<usize> {
    if new.len() > old.len() && new.starts_with(old) {
        (old.len()..new.len()).collect()
    } else {
        Vec::new()
    }
}

/// Where a sliding name is: (pixels right of its place, opacity).
pub fn slide(start: Instant, now: Instant) -> (f32, f32) {
    let e = soft_out(progress(start, now, SLIDE));
    (SLIDE_FROM * (1.0 - e), e)
}

/// How much of a confirmed review row's trace is filled, 0 to 1.
pub fn fill(start: Instant, now: Instant) -> f32 {
    let t = progress(start, now, FILL);
    // Ease in and out, like the mockup's cubic-bezier(.4, 0, .2, 1).
    t * t * (3.0 - 2.0 * t)
}

// ---- lights ----

/// A light blinking in steps with `period`, from `start` (clock seconds):
/// on for the first half of each period, off for the second.
pub fn blink_on(t: f32, start: f32, period: f32) -> bool {
    let k = ((t - start) / period).rem_euclid(1.0);
    k < 0.5
}

/// When a blinking light next turns on or off (clock seconds).
pub fn next_edge(t: f32, start: f32, period: f32) -> f32 {
    let half = period * 0.5;
    let n = ((t - start) / half).floor() + 1.0;
    start + n * half
}

/// The "new" lights: pages an agent made in a run, until you visit them.
/// In memory for the session; nothing is written.
#[derive(Debug, Default)]
pub struct NewLights {
    visited: HashSet<String>,
}

impl NewLights {
    /// You went to `id`: its light goes out.
    pub fn visit(&mut self, id: &str) {
        self.visited.insert(id.to_string());
    }

    /// Whether `id`, which an agent made, still shows its light.
    pub fn lit(&self, id: &str) -> bool {
        !self.visited.contains(id)
    }
}

// ---- the idle pulse ----

/// How far into its breath the die is at clock `t` seconds: 0 at rest, 1
/// at the top, easing in and out (a cosine), once every `IDLE_BREATH`.
pub fn breath(t: f32) -> f32 {
    (1.0 - (std::f32::consts::TAU * t / IDLE_BREATH).cos()) / 2.0
}

fn lin(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn lum(c: [u8; 3]) -> f32 {
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// A bus's colour `k` of the way (0 to 1) from `metal` to `glow`, mixed in
/// linear light as the GPU blends.
pub fn breathe(metal: [u8; 3], glow: [u8; 3], k: f32) -> [u8; 3] {
    let srgb = |l: f32| {
        let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
        (c.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    let k = k.clamp(0.0, 1.0);
    std::array::from_fn(|i| srgb(lin(metal[i]) * (1.0 - k) + lin(glow[i]) * k))
}

/// How far toward `glow` a bus in `metal` goes at the top of a breath, so
/// it changes by `IDLE_RATIO` (contrast) and no more.
pub fn breath_top(metal: [u8; 3], glow: [u8; 3]) -> f32 {
    lift_top(metal, glow, IDLE_RATIO)
}

/// How far toward `glow` a line in `metal` goes to change by `ratio`
/// (contrast against itself), and no more.
pub fn lift_top(metal: [u8; 3], glow: [u8; 3], ratio: f32) -> f32 {
    let (lm, lg) = (lum(metal), lum(glow));
    if (lg - lm).abs() < 1e-4 {
        return 0.0;
    }
    // Brighter glow: up by the ratio; darker glow: down by it.
    let target = if lg > lm { ratio * (lm + 0.05) - 0.05 } else { (lm + 0.05) / ratio - 0.05 };
    ((target - lm) / (lg - lm)).clamp(0.0, 1.0)
}

/// Where the idle pulse was kept on or off before the settings file:
/// `$XDG_STATE_HOME/delve/pulse`, or `~/.local/state/delve/pulse`. Read
/// only, so the choice carries over (`settings::read`).
pub fn pulse_file() -> PathBuf {
    crate::theme::state_file().with_file_name("pulse")
}

/// Whether the idle pulse is on. Missing, unreadable or anything but "off": on.
pub fn read_pulse(path: &Path) -> bool {
    std::fs::read_to_string(path).map(|text| text.trim() != "off").unwrap_or(true)
}

/// Writes the old pulse file. Delve keeps the pulse in the settings file
/// now (`settings.rs`) and only reads this one; the tests (here and the
/// program's settings tests, across the crate line since refactor 2c)
/// write it to show it still carries over.
#[doc(hidden)]
pub fn write_pulse(path: &Path, on: bool) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    std::fs::write(path, if on { "on\n" } else { "off\n" }).map_err(|e| format!("can't write {}: {e}", path.display()))
}

// ---- attention: one-shot motions that answer what the user did ----
//
// Each plays once and is quick (0.3 s or less; nothing loops), and only
// with motion on. With motion off, what's lit is lit at once and the rest
// is a plain cut. Decided Nov 26 2026 (moving pulses caught the user's eye;
// motion should make the map easier to read).

/// Pointing at a card: its way back to the page lights up (and the rest
/// dims a little), fading in and out over this.
pub const HOVER: Duration = Duration::from_millis(120);
/// How much the lit way changes toward the brightest ink at full (a
/// contrast ratio, as the breath's `IDLE_RATIO`), and how much wider it
/// is drawn (logical pixels): a heavier line reads as lit in both palettes.
pub const HOVER_RATIO: f32 = 1.7;
pub const HOVER_WIDEN: f32 = 2.0;
/// The other cards' and traces' strength while one is pointed at.
pub const HOVER_DIM: f32 = 0.8;
/// The selection's frame sliding from the old card to the new one.
pub const GLIDE: Duration = Duration::from_millis(120);
/// "You are here": a ring closing onto the page's plate once, from this
/// far outside it (logical pixels).
pub const ARRIVE: Duration = Duration::from_millis(300);
pub const ARRIVE_FROM: f32 = 28.0;
/// The card for the page you came from glows and fades out over this.
pub const CAME_FROM: Duration = Duration::from_millis(600);
/// L: the map and the lineage view swap with a fade and a settle this
/// far (logical pixels), once (mock-up B's 0.24 s).
pub const SWAP: Duration = Duration::from_millis(240);
pub const SWAP_FROM: f32 = 10.0;
/// A new link's trace growing from the bus to the card.
pub const DRAW_IN: Duration = Duration::from_millis(300);
/// A NEW light blinks this many times when it first shows, then stays lit
/// until its page is visited (as the sync lamp blinks a set number).
pub const NEW_BLINKS: f32 = 3.0;
/// The fold cell of agent pages lights once when a new one lands in it
/// (a reload brings it), easing out to rest over this.
pub const FOLD_LIGHT: Duration = Duration::from_millis(300);
/// A hot bus's trunk warming from copper once, on arriving at its page
/// (the user's warm trunk, Nov 29 2026), then steady. Within `ARRIVE`, so the
/// arrival's frames carry it.
pub const HOT_WARM: Duration = Duration::from_millis(300);
/// A link's trace changing from its old build to its new one.
pub const RELABEL: Duration = Duration::from_millis(300);
/// Ctrl+K: cards that don't match fade to this strength, over `FIND_FADE`.
/// 60%, not the brief's 35%: Find's box already lays a veil over the
/// window, and under both the light palette's cards went unreadable.
pub const FIND_FADE: Duration = Duration::from_millis(150);
pub const FIND_DIM: f32 = 0.6;
/// A lens change: cards fading back (or forward) over this.
pub const LENS_FADE: Duration = Duration::from_millis(200);
/// A column with more than fits nudges once: a few pixels and back.
pub const NUDGE: Duration = Duration::from_millis(400);
pub const NUDGE_BY: f32 = 6.0;
/// The cut edge of a column with more: its last row's plates fade this
/// much toward the die at the very edge (their words stay at full strength).
pub const OVERFLOW_FADE: f32 = 0.85;

/// Where a one-shot motion of `length` from `start` is at `now`, 0 to 1:
/// None before it starts and once it's over.
pub fn playing(start: Instant, now: Instant, length: Duration) -> Option<f32> {
    if now < start {
        return None;
    }
    let t = progress(start, now, length);
    (t < 1.0).then_some(t)
}

/// True until a motion of `length` from `start` is over (it may not have
/// started yet): frames keep coming.
pub fn pending(start: Instant, now: Instant, length: Duration) -> bool {
    now < start + length
}

/// Ease in and out (smoothstep), 0 to 1.
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One rectangle `e` of the way to another, as (x, y, w, h).
pub fn between(a: [f32; 4], b: [f32; 4], e: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * e)
}

/// The nudge's offset, `t` of the way through (0 to 1): out to `NUDGE_BY`
/// and back, easing at both ends.
pub fn nudge(t: f32) -> f32 {
    NUDGE_BY * (std::f32::consts::PI * t.clamp(0.0, 1.0)).sin().powi(2)
}

/// Something lit while the pointer is on it (a card, a source tick, a
/// source line, or the Find box being open, with `K = ()`), fading in and
/// out over `length`. Moving straight from one thing to another switches
/// at once and stays lit; only lighting up from nothing, and going back to
/// nothing, fade. Worked out from timestamps, so frames are needed only
/// while it fades (`busy`).
#[derive(Debug, Clone)]
pub struct Lit<K> {
    key: Option<K>,
    up: bool,
    from: f32,
    since: Option<Instant>,
    length: Duration,
}

impl<K: Clone + PartialEq> Lit<K> {
    pub fn new(length: Duration) -> Self {
        Lit { key: None, up: false, from: 0.0, since: None, length }
    }

    /// The pointer is on `want` now (None: nothing). With `motion` off it
    /// is lit, or out, at once.
    pub fn set(&mut self, want: Option<K>, now: Instant, motion: bool) {
        let up = want.is_some();
        if let Some(key) = want {
            self.key = Some(key);
        }
        if up != self.up {
            self.from = self.level(now);
            self.since = Some(now);
            self.up = up;
        }
        if !motion {
            self.since = None;
            self.from = if up { 1.0 } else { 0.0 };
        }
        if !up && self.level(now) <= 0.0 {
            self.key = None;
        }
    }

    /// What the pointer is on, as last set (None while fading out).
    pub fn wanted(&self) -> Option<&K> {
        self.key.as_ref().filter(|_| self.up)
    }

    /// How lit, 0 to 1 (linear; ease it where it's drawn).
    pub fn level(&self, now: Instant) -> f32 {
        let target = if self.up { 1.0 } else { 0.0 };
        let Some(since) = self.since else { return target };
        let d = now.saturating_duration_since(since).as_secs_f32() / self.length.as_secs_f32();
        if self.up { (self.from + d).min(1.0) } else { (self.from - d).max(0.0) }
    }

    /// What's lit and how much, while anything is.
    pub fn now(&self, now: Instant) -> Option<(&K, f32)> {
        let level = self.level(now);
        if level <= 0.0 {
            return None;
        }
        self.key.as_ref().map(|k| (k, level))
    }

    /// True while it fades (frames keep coming).
    pub fn busy(&self, now: Instant) -> bool {
        let level = self.level(now);
        self.since.is_some() && if self.up { level < 1.0 } else { level > 0.0 }
    }

    /// Out at once (a new page: what was lit isn't there any more).
    pub fn clear(&mut self) {
        *self = Lit::new(self.length);
    }

    /// Shots: lit from `start`, fading in.
    pub fn pretend(&mut self, key: K, start: Instant) {
        *self = Lit { key: Some(key), up: true, from: 0.0, since: Some(start), length: self.length };
    }
}

// ---- the redraw rate ----

/// What moves on screen now, for deciding when the next frame is due.
#[derive(Debug, Clone, Default)]
pub struct Moving {
    /// The zoom, a reel, a sliding name or a filling trace: every frame.
    pub tween: bool,
    /// An agent's pulses (moving dashes).
    pub agent_pulse: bool,
    /// Another window has the keyboard (the pulses slow to 20 a second).
    pub away: bool,
    /// The buses breathe (the idle pulse is on, the window has the keyboard
    /// and there are buses).
    pub breathing: bool,
    /// Lights blinking: (start, period), clock seconds; and the end, if
    /// they stop on their own.
    pub blinks: Vec<(f32, f32, Option<f32>)>,
}

/// How many seconds after clock `t` the next frame is due: 0 for the next
/// one the screen offers, None when nothing moves (wait for input).
pub fn wait(t: f32, moving: &Moving) -> Option<f32> {
    // An agent's pulses travel, so they take every frame the screen offers:
    // at 20 a second they held for 3 or 4 frames and jumped (the user's
    // recording, Nov 29 2026). About 1.6 ms a frame at 2560x1400. With
    // another window on the keyboard, 20 a second is enough.
    if moving.tween || (moving.agent_pulse && !moving.away) {
        return Some(0.0);
    }
    let mut soonest: Option<f32> = None;
    let mut take = |s: f32| soonest = Some(soonest.map_or(s, |x: f32| x.min(s)));
    if moving.agent_pulse {
        take(1.0 / AGENT_AWAY_FPS);
    }
    if moving.breathing {
        take(1.0 / IDLE_FPS);
    }
    for &(start, period, end) in &moving.blinks {
        if end.is_some_and(|end| t >= end) {
            continue;
        }
        let edge = next_edge(t, start, period);
        let edge = end.map_or(edge, |end| edge.min(end));
        take((edge - t).max(0.0));
    }
    soonest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_start_and_end_where_they_should() {
        assert!(back_out(0.0).abs() < 1e-6 && (back_out(1.0) - 1.0).abs() < 1e-6);
        assert!((0..=100).map(|i| back_out(i as f32 / 100.0)).fold(0.0, f32::max) > 1.02, "it overshoots a little");
        assert!((0..=100).map(|i| back_out(i as f32 / 100.0)).fold(0.0, f32::max) < 1.15, "only a little");
        assert!((roll_offset(0.0) - 1.0).abs() < 1e-6 && roll_offset(1.0).abs() < 1e-6);
        assert_eq!(soft_out(1.0), 1.0);
        let start = Instant::now();
        assert_eq!(slide(start, start), (SLIDE_FROM, 0.0));
        assert_eq!(slide(start, start + SLIDE), (0.0, 1.0));
        assert_eq!(fill(start, start), 0.0);
        assert_eq!(fill(start, start + FILL * 2), 1.0);
    }

    #[test]
    fn a_drum_turns_only_changed_digits() {
        assert_eq!(drum("3 for · 1 against", "4 for · 1 against"), Some(vec![Piece::Digit { from: 3, to: 4 }, Piece::Still(" for · 1 against".into())]));
        assert_eq!(drum("REVIEW 19", "REVIEW 20"), Some(vec![Piece::Still("REVIEW ".into()), Piece::Digit { from: 1, to: 2 }, Piece::Digit { from: 9, to: 0 }]));
        assert_eq!(drum("REVIEW 9", "REVIEW 10"), None, "a longer number rolls in whole");
        assert_eq!(drum("SYNC · SENDING", "SYNC · UP TO DATE"), None);
        assert_eq!(drum("1 LABEL", "2 LABELS"), None);
        assert_eq!(drum("7", "7"), None);
        // The short way round: 0 to 9 is one step back, 9 to 0 one on.
        assert_eq!(drum_at(0, 9, 1.0), -1.0);
        assert_eq!(drum_at(9, 0, 1.0), 10.0);
        assert_eq!(drum_at(3, 4, 0.5), 3.5);
        assert_eq!((digit_at(-1.0), digit_at(10.0), digit_at(4.0)), (9, 0, 4));
        for p in [IDLE_BREATH, REGISTER_BLINK, NEW_BLINK, SYNC_BLINK] {
            assert!(((CLOCK_WRAP / p) - (CLOCK_WRAP / p).round()).abs() < 1e-3, "the wrap is a whole number of {p} s");
        }
    }

    #[test]
    fn only_a_change_while_watching_rolls() {
        let mut reels = Reels::default();
        let t0 = Instant::now();
        assert_eq!(reels.see("review", "REVIEW 3", t0, true), None, "the first sight stays still");
        assert_eq!(reels.see("review", "REVIEW 3", t0, true), None);
        let roll = reels.see("review", "REVIEW 2", t0 + Duration::from_millis(10), true).expect("a change rolls");
        assert_eq!(roll.from, "REVIEW 3");
        assert!(reels.busy(t0 + Duration::from_millis(200)));
        let mid = reels.see("review", "REVIEW 2", t0 + Duration::from_millis(210), true).expect("still rolling");
        assert!(mid.t > 0.4 && mid.t < 0.6);
        assert_eq!(reels.see("review", "REVIEW 2", t0 + Duration::from_secs(1), true), None, "settled");
        assert!(!reels.busy(t0 + Duration::from_secs(1)));
        // A page's reels start fresh on a new page: no roll.
        assert_eq!(reels.see("page:hub", "1 for · 0 against", t0, true), None);
        reels.forget_page();
        assert_eq!(reels.see("page:hub", "5 for · 2 against", t0, true), None, "a page change doesn't roll");
        assert_eq!(reels.see("review", "REVIEW 2", t0, true), None, "the rest are kept");
        // Motion off: noted, never rolling.
        assert_eq!(reels.see("review", "REVIEW 1", t0 + Duration::from_secs(2), false), None);
        assert_eq!(reels.see("review", "REVIEW 1", t0 + Duration::from_secs(2), true), None, "and not later either");
        // A reel not drawn last frame (another layout's) is fresh when it's back.
        let mut away = Reels::default();
        assert_eq!(away.see("sync-narrow", "SYNC OFF", t0, true), None);
        away.next_frame();
        away.next_frame();
        assert_eq!(away.see("sync-narrow", "SYNC · UP TO DATE", t0, true), None, "back after a while: no roll");
        away.next_frame();
        assert!(away.see("sync-narrow", "SYNC · SENDING", t0, true).is_some(), "drawn last frame: a change rolls");
        // Shots make one up.
        let mut shot = Reels::default();
        shot.pretend_from(t0);
        let roll = shot.see("hub", "3 for · 1 against", t0 + Duration::from_millis(100), true).expect("pretend rolls");
        assert_eq!(roll.from, "2 for · 0 against");
        assert_eq!(shot.see("sync", "SYNC · UP TO DATE", t0 + Duration::from_millis(100), true).map(|r| r.from), Some(String::new()));
    }

    #[test]
    fn trail_names_join_only_going_in() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(joined(&p(&["library"]), &p(&["library", "faith"])), vec![1]);
        assert_eq!(joined(&p(&[]), &p(&["library"])), vec![0]);
        assert!(joined(&p(&["library", "faith"]), &p(&["library"])).is_empty(), "going up");
        assert!(joined(&p(&["library", "faith"]), &p(&["library", "power"])).is_empty(), "across");
        assert!(joined(&p(&["library", "faith"]), &p(&["library", "power", "x"])).is_empty(), "elsewhere");
    }

    #[test]
    fn the_new_light_goes_out_on_a_visit() {
        let mut lights = NewLights::default();
        assert!(lights.lit("bernays"));
        lights.visit("bernays");
        assert!(!lights.lit("bernays"));
        assert!(lights.lit("macy"), "others stay lit");
    }

    #[test]
    fn blinks_step_and_say_when_they_change() {
        assert!(blink_on(0.0, 0.0, 2.0));
        assert!(blink_on(0.99, 0.0, 2.0));
        assert!(!blink_on(1.0, 0.0, 2.0));
        assert!(blink_on(2.0, 0.0, 2.0));
        assert!((next_edge(0.2, 0.0, 2.0) - 1.0).abs() < 1e-5);
        assert!((next_edge(1.0, 0.0, 2.0) - 2.0).abs() < 1e-5);
        assert!((next_edge(0.1, 0.05, 1.1) - 0.6).abs() < 1e-5);
    }

    #[test]
    fn the_buses_breathe_slowly_and_smoothly() {
        // At rest at 0, at the top halfway through, back at rest after 5 s.
        assert!(breath(0.0) < 1e-6);
        assert!((breath(IDLE_BREATH / 2.0) - 1.0).abs() < 1e-6);
        assert!(breath(IDLE_BREATH) < 1e-5);
        // Smooth: no step bigger than a frame's worth of a gentle ease.
        let step = (0..500).map(|i| (breath((i + 1) as f32 / IDLE_FPS) - breath(i as f32 / IDLE_FPS)).abs()).fold(0.0, f32::max);
        assert!(step < 0.07, "{step}");
        // The same across the clock's wrap.
        assert!((breath(0.3) - breath(CLOCK_WRAP + 0.3)).abs() < 1e-3);
        // The colour: the bus's own at rest, the glow at 1, between in between.
        let (metal, glow) = ([0x5b, 0xa8, 0xe0], [0xff, 0xff, 0xff]);
        assert_eq!(breathe(metal, glow, 0.0), metal);
        assert_eq!(breathe(metal, glow, 1.0), glow);
        let k = breath_top(metal, glow);
        assert!(k > 0.0 && k < 0.5, "{k}");
        let mid = breathe(metal, glow, k);
        assert!((0..3).all(|i| mid[i] >= metal[i] && mid[i] <= glow[i]) && mid != metal, "{mid:?}");
        // The top of a breath is IDLE_RATIO brighter, whatever the bus.
        for bus in [[0x2a, 0x6a, 0x9a], [0xd8, 0xa6, 0x3c], [0x9a, 0x1f, 0x6a]] {
            let top = breathe(bus, glow, breath_top(bus, glow));
            let r = (lum(top) + 0.05) / (lum(bus) + 0.05);
            assert!((r - IDLE_RATIO).abs() < 0.03, "{bus:?}: {r}");
        }
    }

    #[test]
    fn the_pulse_toggle_is_kept_and_missing_means_on() {
        let dir = delve::testdir::TestDir::unmade("pulse");
        let path = dir.join("delve/pulse");
        assert!(read_pulse(&path), "missing: on");
        write_pulse(&path, false).unwrap();
        assert!(!read_pulse(&path));
        write_pulse(&path, true).unwrap();
        assert!(read_pulse(&path));
        std::fs::write(&path, "nonsense").unwrap();
        assert!(read_pulse(&path), "anything but off: on");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_lit_thing_fades_in_and_out_and_then_asks_for_nothing() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut lit: Lit<u32> = Lit::new(HOVER);
        assert!(lit.now(t0).is_none() && !lit.busy(t0), "nothing at first");
        lit.set(Some(7), t0, true);
        assert!(lit.busy(ms(60)));
        let (key, level) = lit.now(ms(60)).unwrap();
        assert_eq!(*key, 7);
        assert!((level - 0.5).abs() < 0.01, "{level}");
        assert_eq!(lit.level(ms(200)), 1.0);
        assert!(!lit.busy(ms(200)), "held still while pointed at: no frames");
        // Straight across to another: switches at once, stays lit.
        lit.set(Some(8), ms(300), true);
        assert_eq!(lit.now(ms(300)).map(|(k, l)| (*k, l)), Some((8, 1.0)));
        assert!(!lit.busy(ms(300)));
        // Away: fades out from where it was, still drawing the last one.
        lit.set(None, ms(400), true);
        assert_eq!(lit.now(ms(460)).map(|(k, _)| *k), Some(8));
        assert!(lit.busy(ms(460)));
        assert!(lit.now(ms(530)).is_none() && !lit.busy(ms(530)), "out and quiet");
        // Back before it's out: from where it got to, not from nothing.
        let mut back: Lit<u32> = Lit::new(HOVER);
        back.set(Some(1), t0, true);
        back.set(None, ms(120), true);
        back.set(Some(1), ms(180), true);
        assert!((back.level(ms(180)) - 0.5).abs() < 0.01);
        // Motion off: lit and out at once, never busy.
        let mut still: Lit<u32> = Lit::new(HOVER);
        still.set(Some(3), t0, false);
        assert_eq!(still.level(t0), 1.0);
        assert!(!still.busy(t0));
        still.set(None, t0, false);
        assert!(still.now(t0).is_none() && !still.busy(t0));
        // A frame rate: frames only while it fades.
        let mut frames: Lit<u32> = Lit::new(HOVER);
        frames.set(Some(1), t0, true);
        let busy = (0..100).filter(|i| frames.busy(ms(i * 10))).count();
        assert!((11..=13).contains(&busy), "{busy}");
    }

    #[test]
    fn one_shot_motions_play_once_and_stop() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        for length in [HOVER, GLIDE, ARRIVE, CAME_FROM, DRAW_IN, RELABEL, FIND_FADE, LENS_FADE, NUDGE] {
            assert_eq!(playing(t0, t0, length), Some(0.0));
            assert!(playing(t0, t0 + length / 2, length).is_some_and(|t| (t - 0.5).abs() < 0.01));
            assert_eq!(playing(t0, t0 + length, length), None, "over: nothing drawn");
            assert!(pending(t0, t0 + length / 2, length));
            assert!(!pending(t0, t0 + length, length), "over: no more frames");
            assert!(length <= Duration::from_millis(600), "quick");
        }
        // One that starts later (the arrival waits for the zoom).
        assert_eq!(playing(ms(250), ms(100), ARRIVE), None);
        assert!(pending(ms(250), ms(100), ARRIVE), "frames keep coming until it plays");
        // A frame rate from them: only while each plays, then none.
        let moving = |now: Instant| Moving { tween: pending(t0, now, GLIDE), ..Moving::default() };
        assert_eq!(wait(0.05, &moving(ms(50))), Some(0.0));
        assert_eq!(wait(0.2, &moving(ms(200))), None);
        // The glide lands exactly on the new card; the nudge goes out and back.
        let (a, b) = ([0.0, 0.0, 10.0, 10.0], [100.0, 50.0, 20.0, 30.0]);
        assert_eq!(between(a, b, 0.0), a);
        assert_eq!(between(a, b, 1.0), b);
        assert!(smooth(0.0) == 0.0 && smooth(1.0) == 1.0 && (smooth(0.5) - 0.5).abs() < 1e-6);
        assert!(nudge(0.0).abs() < 1e-6 && nudge(1.0).abs() < 1e-4, "back where it was");
        assert!((nudge(0.5) - NUDGE_BY).abs() < 1e-4);
        assert!((0.55..=0.7).contains(&FIND_DIM), "matches stand out; the rest stay readable under Find's veil");
        assert!(GLIDE.as_millis() == 120 && ARRIVE.as_millis() == 300 && HOVER.as_millis() == 120);
    }

    /// Frames a second over a minute, drawing whenever `wait` says.
    fn frames_a_second(moving: &Moving) -> f32 {
        let (mut t, mut frames) = (0.0f32, 0u32);
        while t < 60.0 {
            match wait(t, moving) {
                Some(s) => {
                    t += s.max(1.0 / 144.0) + 0.002;
                    frames += 1;
                }
                None => break,
            }
        }
        frames as f32 / 60.0
    }

    #[test]
    fn breathing_costs_about_ten_frames_a_second() {
        let on = frames_a_second(&Moving { breathing: true, ..Moving::default() });
        let off = frames_a_second(&Moving::default());
        let blink = frames_a_second(&Moving { blinks: vec![(0.0, NEW_BLINK, None)], ..Moving::default() });
        println!("breathing: {on:.1}/s; off: {off:.1}/s; a new light alone: {blink:.1}/s");
        assert!((9.0..=10.5).contains(&on), "{on}");
        assert_eq!(off, 0.0);
        assert!(blink < 2.0, "{blink}");
    }

    #[test]
    fn frames_come_only_as_fast_as_what_moves() {
        let none = Moving::default();
        assert_eq!(wait(0.0, &none), None, "nothing moving: wait for input");
        assert_eq!(wait(0.0, &Moving { tween: true, ..Moving::default() }), Some(0.0));
        let agent = Moving { agent_pulse: true, ..Moving::default() };
        assert_eq!(wait(0.0, &agent), Some(0.0), "an agent's pulses: every frame");
        let away = Moving { agent_pulse: true, away: true, ..Moving::default() };
        assert!((wait(0.0, &away).unwrap() - 1.0 / AGENT_AWAY_FPS).abs() < 1e-6, "another window on the keyboard: 20 a second");
        // Breathing: 10 a second, steadily.
        let idle = Moving { breathing: true, ..Moving::default() };
        assert!((wait(0.5, &idle).unwrap() - 1.0 / IDLE_FPS).abs() < 1e-6);
        assert!((wait(3.0, &idle).unwrap() - 1.0 / IDLE_FPS).abs() < 1e-6);
        // A blink: only at its edges.
        let blink = Moving { blinks: vec![(0.0, 2.0, None)], ..Moving::default() };
        assert!((wait(0.25, &blink).unwrap() - 0.75).abs() < 1e-5);
        // One that ends stops asking.
        let ending = Moving { blinks: vec![(0.0, 0.5, Some(2.0))], ..Moving::default() };
        assert!((wait(1.9, &ending).unwrap() - 0.1).abs() < 1e-4);
        assert_eq!(wait(2.1, &ending), None);
        // The soonest wins.
        let both = Moving { breathing: true, blinks: vec![(0.0, 2.0, None)], ..Moving::default() };
        assert!((wait(1.5, &both).unwrap() - 1.0 / IDLE_FPS).abs() < 1e-4);
        let blink_first = Moving { blinks: vec![(0.0, 2.0, None)], ..Moving::default() };
        assert!((wait(1.95, &blink_first).unwrap() - 0.05).abs() < 1e-4);
    }
}
