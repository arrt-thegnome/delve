//! The step sounds, made here from the cue sheet's sound events (wave 3).
//!
//! The web prototype synthesised its effects in Python
//! (sine waves and filtered noise, no samples) and played a rendered stem. Delve makes them
//! natively instead, from each step's `sounds` (voice, cue, numbers), so a
//! sheet is the whole piece: nothing to render first, nothing in `media/`
//! (which isn't in git, so not on the laptop), and the sounds follow the
//! steps at any speed. The voices began as the build's, line for line; since
//! the soft-voices change, `thock`, `pluck`, `chime`, `ping` and `bell` start
//! gently (smooth 6-12 ms rises, no hard clicks) with a duller top, and the
//! rest are still the build's. The noise comes from a seeded generator, so
//! it isn't the same noise as numpy's, only the same kind.
//!
//! - `Synth::step_clip`: one step's sounds, from the moment it's arrived at
//!   (the player plays this through `sound::Backend`).
//! - `Synth::track`: every step's sounds at autoplay's times, for export
//!   (mixed here; `export` evens it and writes the WAV through `ns-audio`).
//!
//! Levels: the build's master (a 30 Hz high-pass, a soft limit, peaks at
//! −3 dBFS over the whole piece). The player turns that down to its level
//! (20% the first time); export evens it to −14 LUFS.

use std::f64::consts::PI;

use super::patterns::Pattern;
use super::sheet::Sheet;
use super::time::{Autoplay, Plan};

/// Samples a second.
pub const RATE: u32 = 48_000;

/// Two channels of samples at `RATE`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stereo {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl Stereo {
    pub fn silent(seconds: f64) -> Stereo {
        let n = (seconds.max(0.0) * RATE as f64).ceil() as usize;
        Stereo { l: vec![0.0; n], r: vec![0.0; n] }
    }

    pub fn len(&self) -> usize {
        self.l.len()
    }

    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }

    /// The loudest sample, 0 to 1.
    pub fn peak(&self) -> f32 {
        self.l.iter().chain(&self.r).fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// Mixes `sig` in from `at` seconds, panned (−1 left, 1 right, equal
    /// power); cut at the end, never grown.
    fn add(&mut self, at: f64, sig: &[f64], gain: f64, pan: f64) {
        let i0 = (at.max(0.0) * RATE as f64) as usize;
        if i0 >= self.len() {
            return;
        }
        let a = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let (gl, gr) = (gain * a.cos(), gain * a.sin());
        for (k, s) in sig.iter().enumerate() {
            let i = i0 + k;
            if i >= self.len() {
                break;
            }
            self.l[i] += (s * gl) as f32;
            self.r[i] += (s * gr) as f32;
        }
    }
}

// ---------------------------------------------------------------- noise and filters

/// A seeded generator (splitmix64), so a sound is the same every time.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1105))
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    /// A standard normal sample (Box–Muller).
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (2.0 * PI * v).cos()
    }
    fn noise(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.normal()).collect()
    }
}

/// A two-pole Butterworth section (the build's `butter(2, …)`), low or high pass.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn new(f: f64, high: bool) -> Biquad {
        let f = f.clamp(1.0, RATE as f64 * 0.49);
        let w = 2.0 * PI * f / RATE as f64;
        let (cw, sw) = (w.cos(), w.sin());
        let alpha = sw / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = if high { [(1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0] } else { [(1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0] };
        Biquad { b: [b[0] / a0, b[1] / a0, b[2] / a0], a: [-2.0 * cw / a0, (1.0 - alpha) / a0] }
    }
    fn run(&self, x: &[f64]) -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        x.iter()
            .map(|&x0| {
                let y0 = self.b[0] * x0 + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                y0
            })
            .collect()
    }
}

fn lp(x: &[f64], f: f64) -> Vec<f64> {
    Biquad::new(f, false).run(x)
}

pub(crate) fn hp(x: &[f64], f: f64) -> Vec<f64> {
    Biquad::new(f, true).run(x)
}

fn bp(x: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    lp(&hp(x, lo), hi)
}

fn samples(d: f64) -> usize {
    (d.max(0.0) * RATE as f64) as usize
}

fn tt(d: f64) -> impl Iterator<Item = f64> {
    (0..samples(d)).map(|i| i as f64 / RATE as f64)
}

fn env(t: f64, a: f64, decay: f64) -> f64 {
    (t / a).min(1.0) * (-t / decay).exp()
}

/// A smooth start: a raised-cosine ramp from 0 to 1 over `a` seconds, with
/// no kink where it begins or ends (a linear ramp's corners click).
fn rise(t: f64, a: f64) -> f64 {
    if t >= a {
        1.0
    } else {
        0.5 - 0.5 * (PI * t.max(0.0) / a).cos()
    }
}

/// `env` with a smooth start.
fn soft(t: f64, a: f64, decay: f64) -> f64 {
    rise(t, a) * (-t / decay).exp()
}

// ---------------------------------------------------------------- the voices

/// A word landing: a soft wooden knock. The body rises over 8 ms; the tap
/// on top is noise low-passed at 1.8 kHz, rising over 4 ms (it was a 1 ms
/// band-passed click up to 3.5 kHz, at more than twice the level).
fn thock(f: f64, rng: &mut Rng) -> Vec<f64> {
    let d = 0.35;
    let noise = lp(&rng.noise(samples(d)), 1800.0);
    tt(d).zip(noise)
        .map(|(t, n)| {
            let body = (2.0 * PI * f * t * (1.0 + 0.15 * (-t / 0.02).exp())).sin() * soft(t, 0.008, 0.06);
            0.8 * body + 0.15 * n * soft(t, 0.004, 0.015)
        })
        .collect()
}

/// A pen line being drawn: band-passed noise with uneven pressure.
fn scratch(d: f64, rng: &mut Rng) -> Vec<f64> {
    let n = bp(&rng.noise(samples(d)), 1800.0, 6500.0);
    let grain = lp(&rng.noise(samples(d)).iter().map(|v| v.abs()).collect::<Vec<_>>(), 40.0);
    tt(d).zip(n).zip(grain)
        .map(|((t, n), g)| {
            let shape = (t / 0.05).min(1.0) * ((d - t) / 0.08).clamp(0.0, 1.0);
            n * (0.4 + g * 3.0) * shape
        })
        .collect()
}

/// A Karplus–Strong string pluck. The noise that sets the string going is
/// low-passed twice at 1.8 kHz (it was once at 3 kHz) and brought back to
/// its old peak, and the output rises over 6 ms (it started at full level).
fn pluck(f: f64, rng: &mut Rng) -> Vec<f64> {
    let d = 1.6;
    let n = samples(d);
    let p = ((RATE as f64 / f.max(20.0)) as usize).max(2);
    let mut out = vec![0.0; n];
    let raw = rng.noise(p);
    let buf = lp(&lp(&raw, 1800.0), 1800.0);
    let level = peak_of(&lp(&raw, 3000.0)) / peak_of(&buf).max(1e-12);
    for (o, b) in out[..p.min(n)].iter_mut().zip(&buf) {
        *o = b * level;
    }
    for i in p..n {
        out[i] = 0.996 * 0.5 * (out[i - p] + out[i - p + 1]);
    }
    out.iter().enumerate().map(|(i, s)| s * soft(i as f64 / RATE as f64, 0.006, 0.9)).collect()
}

fn peak_of(x: &[f64]) -> f64 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// A small bell: inharmonic partials, the high ones dying first. It rises
/// over 12 ms (it was 2 ms); the 5.40× partial is a third of what it was
/// and the 8.93× one (about 7.9 kHz at 880 Hz) is gone, for a duller top.
fn chime(f: f64, d: f64) -> Vec<f64> {
    tt(d).map(|t| {
        let s: f64 = [(1.0, 1.0, 1.4), (2.76, 0.5, 0.8), (5.40, 0.08, 0.45)].iter().map(|(r, a, dec)| a * (2.0 * PI * f * r * t).sin() * (-t / dec).exp()).sum();
        s * rise(t, 0.012)
    })
    .collect()
}

/// A glass ping: a star lighting. It rises over 12 ms (it was 2 ms).
fn ping(f: f64) -> Vec<f64> {
    tt(0.9).map(|t| ((2.0 * PI * f * t).sin() + 0.3 * (2.0 * PI * 2.01 * f * t).sin()) * soft(t, 0.012, 0.22)).collect()
}

/// A tick: a short burst of band-passed noise.
fn tick(f: f64, d: f64, rng: &mut Rng) -> Vec<f64> {
    let n = bp(&rng.noise(samples(d)), f * 0.7, f * 1.3);
    tt(d).zip(n).map(|(t, n)| n * env(t, 0.0005, 0.006)).collect()
}

/// A low hour bell. The strike is noise band-passed at 800-2500 Hz rising
/// over 4 ms (it was 1500-5000 Hz over 1 ms), and the whole rises over
/// 10 ms (it was a 3 ms straight ramp).
fn bell(f: f64, d: f64, rng: &mut Rng) -> Vec<f64> {
    let strike = bp(&rng.noise(samples(d)), 800.0, 2500.0);
    let parts = [(0.5, 0.7, 3.5), (1.0, 1.0, 2.6), (1.2, 0.55, 2.0), (1.5, 0.35, 1.6), (2.0, 0.45, 1.2), (2.5, 0.2, 0.7), (3.0, 0.15, 0.5)];
    tt(d).zip(strike)
        .map(|(t, k)| {
            let s: f64 = parts.iter().map(|(r, a, dec)| a * (2.0 * PI * f * r * t).sin() * (-t / dec).exp()).sum();
            (s + 0.3 * k * soft(t, 0.004, 0.012)) * rise(t, 0.010)
        })
        .collect()
}

/// Paper tearing: crackly noise in quick uneven bursts.
fn tear(d: f64, rng: &mut Rng) -> Vec<f64> {
    let n = bp(&rng.noise(samples(d)), 1200.0, 7000.0);
    let bursts = lp(&rng.noise(samples(d)).iter().map(|v| v.abs()).collect::<Vec<_>>(), 120.0);
    tt(d).zip(n).zip(bursts)
        .map(|((t, n), b)| {
            let shape = (t / 0.02).min(1.0) * ((d - t) / 0.05).clamp(0.0, 1.0);
            n * (b * 4.0).powi(2) * shape
        })
        .collect()
}

/// A low sweep under the ridge: a sine gliding up once.
fn sweep(d: f64, rng: &mut Rng) -> Vec<f64> {
    let (f0, f1) = (45.0, 70.0);
    let low = lp(&rng.noise(samples(d)), 300.0);
    let mut ph = 0.0;
    tt(d).zip(low)
        .map(|(t, n)| {
            ph += 2.0 * PI * (f0 + (f1 - f0) * t / d) / RATE as f64;
            let shape = (PI * (t / d).clamp(0.0, 1.0)).sin().powi(2);
            (ph.sin() + 0.4 * (2.0 * ph).sin() + n * 0.5) * shape
        })
        .collect()
}

/// A continent sliding: low noise that swells and settles once.
fn rumble(d: f64, rng: &mut Rng) -> Vec<f64> {
    let n = bp(&rng.noise(samples(d)), 60.0, 400.0);
    tt(d).zip(n).map(|(t, n)| n * (PI * (t / d).clamp(0.0, 1.0)).sin().powf(1.5)).collect()
}

/// The voices a sheet may name.
pub const VOICES: [&str; 11] = ["thock", "scratch", "pluck", "chime", "ping-run", "tick-stripes", "pluck-nodes", "bell", "tear", "sweep", "rumble"];

/// The numbers a sound event may carry (`cue`, `voice` and `after` aside).
/// `hit` is the web draft's onset strength for its audio.json; the synth
/// doesn't read it, but sheets moved across keep it.
pub const SOUND_KEYS: [&str; 10] = ["for", "freq", "gain", "pan", "seed", "count", "every", "semitones", "step_freq", "hit"];

// ---------------------------------------------------------------- events

/// One sound to make: when (step time), which step, and what.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub step: usize,
    pub at: f64,
    pub voice: String,
    /// Its length when it follows a move (scaled with the speed), or its ring.
    pub dur: Option<f64>,
    pub freq: Option<f64>,
    pub gain: f64,
    pub pan: f64,
    pub seed: u64,
}

impl Event {
    /// Its sound at `speed` (a move's sound is as long as the move).
    fn signal(&self, speed: f64) -> Vec<f64> {
        let speed = speed.max(0.05);
        let mut rng = Rng::new(self.seed);
        let moving = |d: f64| d / speed;
        match self.voice.as_str() {
            "thock" => thock(self.freq.unwrap_or(190.0), &mut rng),
            "scratch" => scratch(moving(self.dur.unwrap_or(0.4)), &mut rng),
            "pluck" => pluck(self.freq.unwrap_or(392.0), &mut rng),
            "chime" => chime(self.freq.unwrap_or(880.0), self.dur.unwrap_or(2.6)),
            "ping" => ping(self.freq.unwrap_or(880.0)),
            "tick" => tick(self.freq.unwrap_or(3200.0), 0.06, &mut rng),
            "bell" => bell(self.freq.unwrap_or(196.0), self.dur.unwrap_or(5.5), &mut rng),
            "tear" => tear(moving(self.dur.unwrap_or(0.5)), &mut rng),
            "sweep" => sweep(moving(self.dur.unwrap_or(2.0)), &mut rng),
            "rumble" => rumble(moving(self.dur.unwrap_or(2.0)), &mut rng),
            _ => Vec::new(),
        }
    }

    /// One voice's samples at its defaults (bar `freq` and `seed`), at 1×,
    /// for the tests that measure the voices.
    #[cfg(test)]
    pub(crate) fn voice(voice: &str, freq: Option<f64>, seed: u64) -> Vec<f64> {
        Event { step: 0, at: 0.0, voice: voice.into(), dur: None, freq, gain: 1.0, pan: 0.0, seed }.signal(1.0)
    }
}

fn param(p: &std::collections::BTreeMap<String, f64>, k: &str) -> Option<f64> {
    p.get(k).copied().filter(|v| v.is_finite())
}

/// Every step's sounds, at step time (`stepped` is `plan.step_sheet`).
/// A run (`ping-run`, `tick-stripes`) is spread into its single sounds;
/// their spacing, in step time, scales with the speed like everything else.
pub fn events(stepped: &Sheet, plan: &Plan) -> Vec<Event> {
    let mut out = Vec::new();
    for (i, step) in stepped.steps.iter().enumerate() {
        for (k, s) in step.sounds.iter().enumerate() {
            let Some((shot_id, cue)) = s.cue.split_once('.') else { continue };
            let Some(si) = stepped.shots.iter().position(|sh| sh.id == shot_id) else { continue };
            let shot = &stepped.shots[si];
            let at = shot.at(cue) + s.after;
            let p = &s.params;
            let gain = param(p, "gain").unwrap_or(1.0);
            let pan = param(p, "pan").unwrap_or(0.0);
            let seed = param(p, "seed").map_or((i * 64 + k) as u64 + 1, |v| v as u64);
            let one = |voice: &str, at: f64, freq: Option<f64>, pan: f64, seed: u64| Event { step: i, at, voice: voice.into(), dur: param(p, "for"), freq, gain, pan, seed };
            match s.voice.as_str() {
                "ping-run" => {
                    let count = param(p, "count").unwrap_or(1.0).max(1.0) as usize;
                    let every = param(p, "every").unwrap_or(0.2);
                    let f = param(p, "freq").unwrap_or(880.0);
                    let semis = param(p, "semitones").unwrap_or(1.0);
                    for n in 0..count {
                        out.push(one("ping", at + n as f64 * every, Some(f * 2f64.powf(n as f64 * semis / 12.0)), pan + 0.05 * n as f64, seed + n as u64));
                    }
                }
                "tick-stripes" => {
                    let spread = shot.dur(cue);
                    let reversals = match &shot.pattern {
                        Pattern::Ridge(r) => r.reversals().to_vec(),
                        _ => Vec::new(),
                    };
                    let f = param(p, "freq").unwrap_or(2400.0);
                    let step_f = param(p, "step_freq").unwrap_or(200.0);
                    for (n, r) in reversals.iter().enumerate() {
                        out.push(one("tick", at + r * spread, Some(f + step_f * n as f64), pan, seed + n as u64));
                    }
                }
                "pluck-nodes" => {
                    // One pluck each time a loop's dot reaches a node on this pass.
                    let reaches = match &shot.pattern {
                        Pattern::Loop(l) => l.pass_on(cue).map(|ps| ps.reaches.clone()).unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    let f = param(p, "freq").unwrap_or(392.0);
                    let semis = param(p, "semitones").unwrap_or(2.0);
                    for (n, (_, off)) in reaches.iter().enumerate() {
                        out.push(one("pluck", at + off, Some(f * 2f64.powf(n as f64 * semis / 12.0)), pan, seed + n as u64));
                    }
                }
                voice => out.push(one(voice, at, param(p, "freq"), pan, seed)),
            }
        }
    }
    let _ = plan;
    out
}

// ---------------------------------------------------------------- mixing

/// The sheet's sounds, ready to mix at any speed.
#[derive(Debug, Clone)]
pub struct Synth {
    pub events: Vec<Event>,
    /// The build's master gain: the whole piece's peaks at −3 dBFS.
    master: f32,
    /// Each step's arrival (its `from`, step time).
    from: Vec<f64>,
}

/// The build's master: a 30 Hz high-pass, a soft limit, its gain.
fn master_out(mix: &mut Stereo, gain: f32) {
    for ch in [&mut mix.l, &mut mix.r] {
        let x: Vec<f64> = ch.iter().map(|v| *v as f64).collect();
        let y = hp(&x, 30.0);
        for (o, v) in ch.iter_mut().zip(y) {
            *o = (((v * 1.4).tanh() / 1.4) as f32 * gain).clamp(-1.0, 1.0);
        }
    }
}

impl Synth {
    pub fn new(stepped: &Sheet, plan: &Plan) -> Synth {
        let events = events(stepped, plan);
        let from = plan.steps.iter().map(|s| s.from).collect();
        let mut s = Synth { events, master: 1.0, from };
        // The peak of every sound at its step time, at 1×.
        let end = s.events.iter().map(|e| e.at).fold(0.0, f64::max) + 6.0;
        let mut all = Stereo::silent(end);
        for e in &s.events {
            all.add(e.at, &e.signal(1.0), e.gain, e.pan);
        }
        master_out(&mut all, 1.0);
        let peak = all.peak();
        s.master = if peak > 1e-6 { 10f32.powf(-3.0 / 20.0) / peak } else { 1.0 };
        s
    }

    /// Step `i`'s sounds from the moment it's arrived at, at `speed`
    /// (empty when it has none).
    pub fn step_clip(&self, i: usize, speed: f64) -> Stereo {
        let speed = speed.max(0.05);
        let mine: Vec<&Event> = self.events.iter().filter(|e| e.step == i).collect();
        if mine.is_empty() {
            return Stereo::default();
        }
        let from = self.from.get(i).copied().unwrap_or(0.0);
        let sigs: Vec<(f64, Vec<f64>, &Event)> = mine.iter().map(|e| (((e.at - from) / speed).max(0.0), e.signal(speed), *e)).collect();
        let len = sigs.iter().map(|(at, sig, _)| at + sig.len() as f64 / RATE as f64).fold(0.0, f64::max);
        let mut out = Stereo::silent(len);
        for (at, sig, e) in &sigs {
            out.add(*at, sig, e.gain, e.pan);
        }
        master_out(&mut out, self.master);
        out
    }

    /// Every step's sounds at autoplay's times, as long as autoplay, fading
    /// out with the picture's closing fade.
    pub fn track(&self, play: &Autoplay) -> Stereo {
        let mut out = Stereo::silent(play.length);
        for e in &self.events {
            out.add(play.wall_of(e.step, e.at), &e.signal(play.speed), e.gain, e.pan);
        }
        master_out(&mut out, self.master);
        if let Some(at) = play.closing {
            let (a, n) = ((at * RATE as f64) as usize, out.len());
            let span = n.saturating_sub(a).max(1) as f32;
            for i in a.min(n)..n {
                let k = 1.0 - (i - a) as f32 / span;
                out.l[i] *= k;
                out.r[i] *= k;
            }
        }
        out
    }
}

