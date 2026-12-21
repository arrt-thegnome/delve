//! The step sounds' voices, measured: how fast each starts (its attack),
//! how much of its first 100 ms is above 4 kHz (its top share), its pitch,
//! length and peak, against the numbers `main` gave before the voices were
//! softened. The voices nobody asked to change are pinned to `main`'s
//! samples by a hash.

use std::f64::consts::PI;

use super::super::synth::{self, Event, RATE};

/// The seed a sheet's first sound gets when it names none.
const SEED: u64 = 1;

fn voice(name: &str) -> Vec<f64> {
    Event::voice(name, None, SEED)
}

/// Seconds from the first sample to where a 1 ms moving RMS envelope first
/// reaches 90% of its peak.
fn attack(x: &[f64]) -> f64 {
    let w = (RATE as usize) / 1000;
    let mut sum = 0.0;
    let mut envl = Vec::with_capacity(x.len());
    for (i, v) in x.iter().enumerate() {
        sum += v * v;
        if i >= w {
            sum -= x[i - w] * x[i - w];
        }
        envl.push((sum.max(0.0) / w as f64).sqrt());
    }
    let peak = envl.iter().cloned().fold(0.0, f64::max);
    envl.iter().position(|e| *e >= 0.9 * peak).unwrap_or(0) as f64 / RATE as f64
}

/// The share of the first 100 ms's energy above 4 kHz.
fn top_share(x: &[f64]) -> f64 {
    let head = &x[..(RATE as usize / 10).min(x.len())];
    let high = synth::hp(head, 4000.0);
    let e = |s: &[f64]| s.iter().map(|v| v * v).sum::<f64>();
    e(&high) / e(head).max(1e-30)
}

/// The strongest frequency in the first 200 ms (a Hann-windowed scan, 1 Hz
/// apart, 40 Hz to 4 kHz).
fn pitch(x: &[f64]) -> f64 {
    let head = &x[..(RATE as usize / 5).min(x.len())];
    let n = head.len() as f64;
    let windowed: Vec<f64> = head.iter().enumerate().map(|(i, v)| v * (0.5 - 0.5 * (2.0 * PI * i as f64 / n).cos())).collect();
    let mut best = (0.0, 0.0);
    for f in 40..4000 {
        let w = 2.0 * PI * f as f64 / RATE as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in windowed.iter().enumerate() {
            re += v * (w * i as f64).cos();
            im += v * (w * i as f64).sin();
        }
        let p = re * re + im * im;
        if p > best.1 {
            best = (f as f64, p);
        }
    }
    best.0
}

fn peak(x: &[f64]) -> f64 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// FNV-1a over the samples rounded to 1e-6, so another machine's maths
/// library (its `exp`, `cos` and `ln` may differ in the last bit) gives the
/// same hash while any real change to a voice still moves it.
fn hash(x: &[f64]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in x {
        for b in ((v * 1e6).round() as i64).to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

/// One voice's numbers on `main` before the soft-voices change.
struct Before {
    name: &'static str,
    attack: f64,
    top: f64,
    pitch: f64,
    len: usize,
    peak: f64,
}

// Taken on `main` at 0b4fc9e (Dec 10 2026) by `print_the_voices_numbers`
// below: default frequencies and lengths, seed 1, gain 1.
const BEFORE_THOCK: Before = Before { name: "thock", attack: 0.003646, top: 2.248117e-3, pitch: 188.0, len: 16800, peak: 0.859272 };
const BEFORE_PLUCK: Before = Before { name: "pluck", attack: 0.002000, top: 8.571493e-2, pitch: 395.0, len: 76800, peak: 0.963961 };
const BEFORE_CHIME: Before = Before { name: "chime", attack: 0.002583, top: 5.805747e-2, pitch: 880.0, len: 124800, peak: 1.838003 };
const BEFORE_PING: Before = Before { name: "ping", attack: 0.002500, top: 4.792824e-3, pitch: 880.0, len: 43200, peak: 1.179085 };
const BEFORE_BELL: Before = Before { name: "bell", attack: 0.019938, top: 2.423743e-4, pitch: 196.0, len: 264000, peak: 2.518173 };
const SOFTENED: [Before; 5] = [BEFORE_THOCK, BEFORE_PLUCK, BEFORE_CHIME, BEFORE_PING, BEFORE_BELL];

// The voices left alone, as `main` made them: `hash` of their rounded
// samples, re-taken after the rounding went in (these five voices and their
// helpers didn't change, so the values are `main`'s).
const BEFORE_UNCHANGED: [(&str, u64); 5] = [
    ("scratch", 0x4748_964b_fa3e_6da2),
    ("tick", 0xe328_30e5_dc1a_d39d),
    ("tear", 0xad77_bec9_d06e_4d35),
    ("sweep", 0x7b4e_ac64_8f17_e7ab),
    ("rumble", 0x8440_0994_43ee_fdfb),
];

/// Its attack is at least `min_attack` and its top share at most
/// `top_cut` of what it was.
fn starts_and_tops(b: &Before, min_attack: f64, top_cut: f64) {
    let x = voice(b.name);
    let (a, t) = (attack(&x), top_share(&x));
    assert!(a >= min_attack, "{}: attack {:.2} ms (was {:.2}), want at least {:.0} ms", b.name, a * 1000.0, b.attack * 1000.0, min_attack * 1000.0);
    assert!(t <= b.top * top_cut, "{}: top share {t:.3e}, want at most {top_cut} of {:.3e}", b.name, b.top);
}

#[test]
fn thock_starts_softly_with_a_duller_top() {
    starts_and_tops(&BEFORE_THOCK, 0.005, 0.5);
}

#[test]
fn pluck_starts_softly_with_a_duller_top() {
    starts_and_tops(&BEFORE_PLUCK, 0.004, 0.5);
}

#[test]
fn chime_starts_softly_with_a_duller_top() {
    starts_and_tops(&BEFORE_CHIME, 0.010, 0.5);
}

#[test]
fn ping_starts_softly_and_its_top_holds() {
    // Not halved, only kept: ping's top share on `main` is all the 4 kHz
    // high-pass's skirt over its two sines (880 Hz alone gives 2.3e-3 of
    // its 4.8e-3), with no click in it to take out. Halving it would mean
    // dropping the 2.01x partial, which makes it another voice.
    starts_and_tops(&BEFORE_PING, 0.008, 1.0);
}

#[test]
fn bell_starts_softly_with_a_duller_top() {
    starts_and_tops(&BEFORE_BELL, 0.008, 0.5);
}

#[test]
fn softened_voices_keep_their_pitch_and_length() {
    for b in &SOFTENED {
        let x = voice(b.name);
        let p = pitch(&x);
        assert!((p / b.pitch - 1.0).abs() <= 0.03, "{}: pitch {p} Hz, was {} Hz", b.name, b.pitch);
        assert_eq!(x.len(), b.len, "{}: length", b.name);
    }
}

#[test]
fn softened_voices_keep_their_level_within_3_db() {
    for b in &SOFTENED {
        let db = 20.0 * (peak(&voice(b.name)) / b.peak).log10();
        assert!(db.abs() <= 3.0, "{}: peak moved {db:.2} dB", b.name);
    }
}

#[test]
fn every_voice_is_the_same_for_a_seed_and_noisy_ones_differ_by_seed() {
    let noisy = ["thock", "scratch", "pluck", "tick", "bell", "tear", "sweep", "rumble"];
    for name in ["thock", "scratch", "pluck", "chime", "ping", "tick", "bell", "tear", "sweep", "rumble"] {
        let (a, b) = (Event::voice(name, None, 7), Event::voice(name, None, 7));
        assert!(!a.is_empty(), "{name} is silent");
        assert_eq!(a, b, "{name} differs for the same seed");
        if noisy.contains(&name) {
            assert_ne!(a, Event::voice(name, None, 8), "{name} is the same for another seed");
        }
    }
}

#[test]
fn the_other_voices_are_unchanged_from_main() {
    for (name, want) in BEFORE_UNCHANGED {
        assert_eq!(hash(&voice(name)), want, "{name} changed");
    }
}

#[test]
fn a_sheet_with_a_thock_a_pluck_and_a_chime_checks_clean_and_peaks_at_minus_3() {
    use super::super::problems;
    use super::super::sheet::Sheet;
    use super::super::time::{Autoplay, Plan};
    let dir = super::repo().join("fixtures/explainers/crowd");
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("crowd.json")).unwrap()).unwrap();
    let steps = v["steps"].as_array_mut().unwrap();
    let last = steps.last_mut().unwrap();
    last["sounds"].as_array_mut().unwrap().push(serde_json::json!({ "cue": "crowd.flash", "after": 0.3, "voice": "pluck", "gain": 0.3 }));
    let s = Sheet::parse(&v.to_string(), &dir).expect("the sheet loads");
    assert!(problems(&s, None).is_empty(), "{:?}", problems(&s, None));
    let plan = Plan::new(&s);
    let stepped = plan.step_sheet(&s);
    let events = synth::events(&stepped, &plan);
    for want in ["thock", "pluck", "chime"] {
        assert!(events.iter().any(|e| e.voice == want), "no {want}: {events:?}");
    }
    let track = synth::Synth::new(&stepped, &plan).track(&Autoplay::new(&plan, 1.0, false));
    let db = 20.0 * (track.peak() as f64).log10();
    assert!((db + 3.0).abs() <= 0.1, "the track peaks at {db:.2} dBFS");
}

/// Prints every voice's numbers (how the `BEFORE_*` values were taken).
#[test]
#[ignore]
fn print_the_voices_numbers() {
    for name in ["thock", "pluck", "chime", "ping", "bell", "scratch", "tick", "tear", "sweep", "rumble"] {
        let x = voice(name);
        println!("{name}: attack {:.6} top {:.6e} pitch {} len {} peak {:.6} hash {:#018x}", attack(&x), top_share(&x), pitch(&x), x.len(), peak(&x), hash(&x));
    }
}
