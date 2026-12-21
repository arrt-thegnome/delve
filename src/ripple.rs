//! The ripple on the die's dot grid: it answers the
//! pointer and nothing else. As the pointer moves over the die, a ring
//! spreads from it every dot step of travel and fades out over 0.65 s
//! (Ripple), or the dots near it lift and settle 0.6 s after it stops
//! (Wake), or both, softer. Nothing moves while the pointer is still, and
//! nothing loops. The numbers started from the browser mock's and were
//! softened and made fainter on Nov 26 2026 after the user tried it.
//!
//! This keeps the rings and the wake in logical pixels and real time
//! (`Instant`), says when frames are due (only while something fades),
//! and hands the shader one frame's worth (`gpu::Ripple`). The scene says
//! when it may show at all (motion on, no panel with the keys, no zoom).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::gpu;
use crate::settings::{Strength, Style};

/// How long a ring lasts, fading all the way.
/// (many small faint rings that stay with the pointer,
/// not a few big ones lagging behind it.)
pub const LIFE: Duration = Duration::from_millis(650);
/// How fast a ring grows, logical pixels a millisecond (at most about 140 px).
pub const SPEED: f32 = 0.22;
/// Pointer travel between rings, logical pixels: one dot step.
pub const SPACING: f32 = 14.0;
/// The wake settles this long after the pointer stops.
pub const SETTLE: Duration = Duration::from_millis(600);
/// Both styles at once, each this strong.
pub const BOTH: f32 = 0.6;
/// A ring eases in over this long, so it never pops on at the pointer.
/// Short, so the light stays with the pointer rather than catching up.
pub const EASE_IN: Duration = Duration::from_millis(60);
/// The least time between rings (21 ms, about a frame): with at most
/// `gpu::RINGS` alive, a new one never has to push out one that's still
/// fading (that cut looked jerky). Rounded up, so `RINGS` gaps outlast a ring.
pub const GAP: Duration = Duration::from_millis(LIFE.as_millis() as u64 / gpu::RINGS as u64 + 1);

use crate::motion::smooth;

/// The rings spreading and the wake settling.
#[derive(Debug, Clone, Default)]
pub struct Ripples {
    /// Where each ring started and when, oldest first (at most `gpu::RINGS`).
    rings: VecDeque<([f32; 2], Instant)>,
    /// Where the last ring started (None: the next move starts one).
    last: Option<[f32; 2]>,
    /// Where the pointer last moved, and when.
    wake: Option<([f32; 2], Instant)>,
    /// A keyboard sweep's wake lands later than it starts: from this
    /// moment it rises to full as the sweep arrives (None: the pointer's,
    /// at full at once).
    wake_rise: Option<Instant>,
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

impl Ripples {
    /// The pointer moved to `at` over the die.
    pub fn moved(&mut self, at: [f32; 2], now: Instant, style: Style) {
        self.forget(now);
        let spaced = self.rings.back().is_none_or(|(_, start)| now.saturating_duration_since(*start) >= GAP);
        if style.rings() && spaced && self.last.is_none_or(|last| distance(last, at) > SPACING) {
            self.rings.push_back((at, now));
            while self.rings.len() > gpu::RINGS {
                self.rings.pop_front();
            }
            self.last = Some(at);
        }
        if style.wake() {
            self.wake = Some((at, now));
            self.wake_rise = None;
        }
    }

    /// The keyboard moved the selection from `from` to `to` (cell centres),
    /// over `over` (the selection frame's glide): as if the pointer swept
    /// between them. Rings start along the way, each as the sweep passes
    /// it (some start in the future), the last at `to`, and the wake
    /// rises as the sweep comes and settles on `to` once it lands. At most
    /// a quarter of the rings (and half the room left), so the pointer's
    /// own still have room; a long jump spaces them out.
    pub fn travel(&mut self, from: [f32; 2], to: [f32; 2], now: Instant, over: Duration, style: Style) {
        self.forget(now);
        if style.rings() {
            let length = distance(from, to);
            // Never push out a ring still fading (a held arrow key repeats
            // fast): with no room left, only the wake moves.
            // Each step takes at most half the room left, so a held arrow
            // thins out evenly instead of bursting then going quiet.
            let room = gpu::RINGS - self.rings.len().min(gpu::RINGS);
            let share = if room > 1 { room / 2 } else { room };
            let n = ((length / SPACING).ceil() as usize).clamp(1, gpu::RINGS / 4).min(share);
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let at = [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
                self.rings.push_back((at, now + over.mul_f32(t)));
            }
        }
        if style.wake() {
            self.wake = Some((to, now + over));
            self.wake_rise = Some(now);
        }
        // The pointer's next ring counts from where it is, not from here.
        self.last = None;
    }

    /// The pointer left the die: what's spreading goes on fading, and the
    /// next move back in starts a ring.
    pub fn left(&mut self) {
        self.last = None;
    }

    /// Everything stops at once (motion off, a panel has the keys, a zoom).
    pub fn clear(&mut self) {
        *self = Ripples::default();
    }

    /// Drops the rings that have faded.
    fn forget(&mut self, now: Instant) {
        self.rings.retain(|(_, start)| crate::motion::pending(*start, now, LIFE));
        if self.wake.is_some_and(|(_, at)| !crate::motion::pending(at, now, SETTLE)) {
            self.wake = None;
        }
    }

    /// Something is still fading: frames are due.
    pub fn busy(&self, now: Instant) -> bool {
        self.rings.iter().any(|(_, start)| crate::motion::pending(*start, now, LIFE)) || self.wake.is_some_and(|(_, at)| crate::motion::pending(at, now, SETTLE))
    }

    /// Shots: rings and a wake made up, `ago` before now each.
    pub fn pretend(&mut self, rings: &[([f32; 2], Duration)], wake: Option<([f32; 2], Duration)>, now: Instant) {
        self.clear();
        for (at, ago) in rings {
            self.rings.push_back((*at, now.checked_sub(*ago).unwrap_or(now)));
        }
        self.wake = wake.map(|(at, ago)| (at, now.checked_sub(ago).unwrap_or(now)));
    }

    /// This frame's ripple for the shader, in physical pixels (`s` the UI
    /// scale): each ring's radius and what's left of it, the wake's, the
    /// strength, the colour and the dot grid (`grid`: the fill picture's
    /// left and top on screen, from `silicon::fill_grid`).
    pub fn view(&self, now: Instant, style: Style, strength: Strength, s: f32, (colour, gain): ([u8; 3], f32), grid: [f32; 5]) -> gpu::Ripple {
        let mut out = gpu::Ripple { k: strength.k() * if style == Style::Both { BOTH } else { 1.0 }, scale: s, colour, gain, grid, ..gpu::Ripple::default() };
        if style == Style::Off {
            out.k = 0.0;
            return out;
        }
        if style.rings() {
            for (at, start) in &self.rings {
                let Some(age) = now.checked_duration_since(*start) else { continue };
                if age >= LIFE || out.count >= gpu::RINGS {
                    continue;
                }
                let ms = age.as_secs_f32() * 1000.0;
                // How strong it is now: eased in, then eased out to nothing.
                let left = 1.0 - age.as_secs_f32() / LIFE.as_secs_f32();
                let level = smooth(age.as_secs_f32() / EASE_IN.as_secs_f32()) * smooth(left);
                out.rings[out.count] = [at[0] * s, at[1] * s, ms * SPEED * s, level];
                out.count += 1;
            }
        }
        if let (true, Some((at, moved))) = (style.wake(), self.wake) {
            let since = now.saturating_duration_since(moved).as_secs_f32();
            let mut left = smooth(1.0 - since / SETTLE.as_secs_f32());
            // Not landed yet: rising with the sweep.
            if let Some(rise) = self.wake_rise.filter(|_| now < moved) {
                let whole = moved.saturating_duration_since(rise).as_secs_f32().max(1e-3);
                left = smooth(now.saturating_duration_since(rise).as_secs_f32() / whole);
            }
            out.wake = [at[0] * s, at[1] * s, left];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: [f32; 5] = [0.0, 0.0, 14.0, 5.0, 4.0];
    const COLOUR: ([u8; 3], f32) = ([1, 2, 3], 0.55);

    #[test]
    fn a_ring_every_dot_step_of_travel() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut r = Ripples::default();
        r.moved([0.0, 0.0], t0, Style::Ripple);
        assert_eq!(r.rings.len(), 1, "the first move starts one");
        r.moved([8.0, 0.0], ms(100), Style::Ripple);
        r.moved([14.0, 0.0], ms(100), Style::Ripple);
        assert_eq!(r.rings.len(), 1, "not yet a dot step from it");
        r.moved([15.0, 0.0], ms(100), Style::Ripple);
        assert_eq!(r.rings.len(), 2);
        // Too soon after the last: none, however far it went.
        r.moved([300.0, 0.0], ms(110), Style::Ripple);
        assert_eq!(r.rings.len(), 2, "within the gap");
        // Many: a steady sweep keeps a ring about every frame.
        let mut steady = Ripples::default();
        for i in 0..60u64 {
            steady.moved([20.0 * i as f32, 0.0], ms(i * 25), Style::Ripple);
        }
        assert!(steady.rings.len() >= 20, "{}", steady.rings.len());
        // A fast sweep: a ring each gap at most, so none is ever pushed
        // out while still fading.
        let mut fast = Ripples::default();
        for i in 0..90u64 {
            fast.moved([80.0 * i as f32, 0.0], ms(i * 10), Style::Ripple);
            let now = ms(i * 10);
            assert!(fast.rings.iter().all(|(_, s)| now.saturating_duration_since(*s) < LIFE), "only live rings");
        }
        assert!(fast.rings.len() <= gpu::RINGS);
        let starts: Vec<Instant> = fast.rings.iter().map(|(_, s)| *s).collect();
        assert!(starts.windows(2).all(|w| w[1].duration_since(w[0]) >= GAP));
        // Leaving the die and coming back starts one at once (once the gap's passed).
        let mut back = Ripples::default();
        back.moved([0.0, 0.0], t0, Style::Ripple);
        back.left();
        back.moved([10.0, 0.0], ms(200), Style::Ripple);
        assert_eq!(back.rings.len(), 2);
        // Wake alone starts no rings.
        let mut wake = Ripples::default();
        wake.moved([0.0, 0.0], t0, Style::Wake);
        assert!(wake.rings.is_empty() && wake.wake.is_some());
    }

    #[test]
    fn a_keyboard_move_sweeps_from_cell_to_cell() {
        let t0 = Instant::now();
        let over = Duration::from_millis(120);
        let mut r = Ripples::default();
        r.travel([0.0, 0.0], [98.0, 0.0], t0, over, Style::Both);
        assert_eq!(r.rings.len(), 7, "a ring each dot step");
        let (last, start) = *r.rings.back().unwrap();
        assert_eq!(last, [98.0, 0.0], "the last at the new cell");
        assert_eq!(start, t0 + over, "as the sweep lands");
        assert!(r.rings.iter().all(|(_, s)| *s > t0), "each as the sweep passes it");
        assert_eq!(r.wake, Some(([98.0, 0.0], t0 + over)), "the wake settles on the new cell");
        // Only rings that have started show; frames run until the last fades.
        let v = r.view(t0 + Duration::from_millis(60), Style::Both, Strength::Faint, 1.0, COLOUR, GRID);
        assert!(v.count > 0 && v.count < 7, "{}", v.count);
        assert!(r.busy(t0 + over + LIFE - Duration::from_millis(1)) && !r.busy(t0 + over + LIFE));
        // The wake rises as the sweep comes, full as it lands, then settles.
        let wake_at = |ms: u64| r.view(t0 + Duration::from_millis(ms), Style::Both, Strength::Faint, 1.0, COLOUR, GRID).wake[2];
        assert!(wake_at(5) < 0.05, "not at full on the keypress: {}", wake_at(5));
        assert!(wake_at(30) < wake_at(60) && wake_at(60) < wake_at(90), "rising");
        assert!((wake_at(120) - 1.0).abs() < 1e-3, "full as it lands");
        assert!(wake_at(400) < 1.0, "settling");
        // The pointer's own wake is full at once.
        let mut p = Ripples::default();
        p.moved([0.0, 0.0], t0, Style::Wake);
        assert!((p.view(t0, Style::Wake, Strength::Faint, 1.0, COLOUR, GRID).wake[2] - 1.0).abs() < 1e-3);
        // A long jump: a quarter of the rings at most, spaced out.
        let mut far = Ripples::default();
        far.travel([0.0, 0.0], [2000.0, 0.0], t0, over, Style::Ripple);
        assert_eq!(far.rings.len(), gpu::RINGS / 4);
        assert!(far.wake.is_none(), "Ripple alone: no wake");
        // A held arrow key: never pushes out a ring still fading, and
        // thins out evenly (each step takes half the room left).
        let mut held = Ripples::default();
        let mut added = Vec::new();
        for i in 0..10u64 {
            let before = held.rings.len();
            held.travel([0.0, 0.0], [300.0, 0.0], t0 + Duration::from_millis(i * 30), over, Style::Ripple);
            assert!(held.rings.len() <= gpu::RINGS);
            added.push(held.rings.len() - before);
        }
        assert_eq!(held.rings.front().unwrap().1, t0 + over.mul_f32(1.0 / 8.0), "the first ring kept");
        assert!(added.windows(2).all(|w| w[1] <= w[0]) && added.iter().filter(|&&n| n > 0).count() >= 5, "{added:?}");
        // Wake alone: no rings.
        let mut wake = Ripples::default();
        wake.travel([0.0, 0.0], [50.0, 0.0], t0, over, Style::Wake);
        assert!(wake.rings.is_empty() && wake.wake.is_some());
    }

    #[test]
    fn frames_only_while_something_fades() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut r = Ripples::default();
        assert!(!r.busy(t0), "at rest: no frames");
        r.moved([0.0, 0.0], t0, Style::Ripple);
        let life = LIFE.as_millis() as u64;
        assert!(r.busy(ms(1)) && r.busy(ms(life - 1)), "while the ring fades");
        assert!(!r.busy(ms(life)), "gone: no more");
        let mut w = Ripples::default();
        w.moved([0.0, 0.0], t0, Style::Wake);
        assert!(w.busy(ms(599)) && !w.busy(ms(600)), "the wake settles in 0.6 s");
        // A frame rate from it: about every frame while the longer of the
        // two lasts, then none.
        let mut both = Ripples::default();
        both.moved([0.0, 0.0], t0, Style::Both);
        let busy = (0..200).filter(|i| both.busy(ms(i * 10))).count() as u64;
        assert_eq!(busy, life.max(600).div_ceil(10));
        both.clear();
        assert!(!both.busy(t0));
    }

    #[test]
    fn the_shader_gets_eased_levels_and_the_strengths() {
        let t0 = Instant::now();
        let mut r = Ripples::default();
        r.moved([100.0, 50.0], t0, Style::Both);
        let half = LIFE / 2;
        let at = t0 + half;
        let v = r.view(at, Style::Ripple, Strength::Faint, 2.0, COLOUR, GRID);
        assert_eq!(v.count, 1);
        let [x, y, radius, left] = v.rings[0];
        assert_eq!((x, y), (200.0, 100.0), "in physical pixels");
        assert!((radius - half.as_millis() as f32 * SPEED * 2.0).abs() < 0.5, "{radius}");
        assert!((left - 0.5).abs() < 0.01, "half-way: smoothstep(0.5) {left}");
        assert_eq!(v.k, 0.2);
        assert_eq!(v.wake[2], 0.0, "Ripple alone: no wake");
        // Eased in, quickly: weak for a moment, never popping on.
        let born = r.view(t0 + Duration::from_millis(5), Style::Ripple, Strength::Faint, 1.0, COLOUR, GRID);
        assert!(born.rings[0][3] < 0.05, "{}", born.rings[0][3]);
        let both = r.view(at, Style::Both, Strength::Strong, 1.0, COLOUR, GRID);
        assert!((both.k - 0.7 * BOTH).abs() < 1e-6);
        let wake_left = smooth(1.0 - half.as_secs_f32() / SETTLE.as_secs_f32());
        assert!((both.wake[2] - wake_left).abs() < 0.01, "the wake, eased");
        let wake = r.view(at, Style::Wake, Strength::Medium, 1.0, COLOUR, GRID);
        assert_eq!((wake.count, wake.k), (0, 0.4));
        assert!(!r.view(at, Style::Off, Strength::Strong, 1.0, COLOUR, GRID).any(), "Off: nothing");
        assert!(!r.view(t0 + LIFE, Style::Ripple, Strength::Faint, 1.0, COLOUR, GRID).any(), "faded: nothing");
        assert!(!Ripples::default().view(t0, Style::Both, Strength::Strong, 1.0, COLOUR, GRID).any());
    }
}
