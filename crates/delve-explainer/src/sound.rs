//! The player's sound: on or off, its level, and where it goes.
//!
//! Playback sits behind `Backend`, one small trait. Two backends:
//! - `Device`, the window's: the `ns-audio` engine (cpal, the
//!   default output). It opens the device only
//!   the first time a sound plays, so nothing touches the audio device
//!   until M; if it can't open, it stays silent and says why.
//! - `Silent`, for tests and headless shots: keeps what it was asked to
//!   play (tests read it) and makes no sound.
//!
//! Rules (decision log, "Explainer player: direction A", Nov 28 2026):
//! - sound is **off every time Delve opens**, whatever it was before;
//! - the first time it's turned on, it's at **20%** of the prototype's
//!   level (about −14 dB, so near −27.5 LUFS, quiet in the room);
//! - ↓ ↑ move it in 5% steps, 5% to 100% (M is the way to silence);
//! - the level he sets is kept in the settings file; on/off never is.

use std::sync::Arc;

use super::synth::{Stereo, RATE};

/// The level the first time sound goes on, in percent of the prototype's.
pub const FIRST_LEVEL: u8 = 20;
pub const LEVEL_STEP: u8 = 5;
pub const LEVEL_MIN: u8 = 5;
pub const LEVEL_MAX: u8 = 100;

/// One clip to play: samples and the gain to play them at.
#[derive(Debug, Clone)]
pub struct Clip {
    pub samples: Arc<Stereo>,
    pub gain: f32,
    /// Which step it's for (tests and the log).
    pub step: usize,
}

/// Where sound goes. A real one plays `clip` now, over anything still
/// sounding from before, until `stop`.
pub trait Backend: std::any::Any {
    fn play(&mut self, clip: Clip);
    fn stop(&mut self);
    /// Why nothing is heard, when it isn't (the screen says so).
    fn silent_why(&self) -> Option<String>;
    /// Once a frame while the player is open: housekeeping.
    fn maintain(&mut self) {}
    /// The player closed: let the device go (it opens again at the next
    /// sound), so nothing keeps the output or a Bluetooth link awake.
    fn release(&mut self) {}
}

/// Makes no sound; keeps what it was asked to play.
#[derive(Debug, Default)]
pub struct Silent {
    pub played: Vec<(usize, f32, usize)>,
    pub stops: usize,
}

impl Backend for Silent {
    fn play(&mut self, clip: Clip) {
        self.played.push((clip.step, clip.gain, clip.samples.len()));
    }
    fn stop(&mut self) {
        self.stops += 1;
    }
    fn silent_why(&self) -> Option<String> {
        Some("silent here: no sound device in tests and shots".into())
    }
}

/// How far ahead of what's being heard a new sound starts, beyond the
/// device's own latency and one buffer (the engine's render head runs that
/// far ahead of `position()`, so a clip placed nearer would start in the
/// past and lose its attack). Also the lead before the first callback.
const LEAD: f64 = 0.02;

/// Sounds that can overlap: each plays on its own track, in turn, so a
/// new one never touches one still sounding (a ninth replaces the oldest).
const VOICES_AT_ONCE: usize = 8;

/// The default output, through `ns-audio`'s engine, kept playing: each
/// step sound is a clip on the next of its tracks.
#[derive(Default)]
pub struct Device {
    open: Option<(ns_audio::Engine, Vec<ns_audio::TrackId>)>,
    /// The device wouldn't open (kept until `release`, then tried again).
    failed: Option<String>,
    /// The last sound couldn't play (cleared by the next that does).
    last_error: Option<String>,
    next: usize,
}

impl Device {
    /// Opens nothing yet (see the module's notes).
    pub fn new() -> Device {
        Device::default()
    }

    fn engine(&mut self) -> Option<&mut (ns_audio::Engine, Vec<ns_audio::TrackId>)> {
        if self.open.is_none() && self.failed.is_none() {
            let opened = ns_audio::Engine::new().and_then(|mut e| {
                let tracks = (0..VOICES_AT_ONCE).map(|_| e.add_track()).collect::<ns_audio::Result<Vec<_>>>()?;
                e.play();
                Ok((e, tracks))
            });
            match opened {
                Ok(o) => self.open = Some(o),
                Err(e) => self.failed = Some(format!("no sound device: {e}")),
            }
        }
        self.open.as_mut()
    }
}

/// Synth samples as an `ns-audio` buffer at `rate`.
fn buffer(s: &Stereo, rate: u32) -> Result<ns_audio::AudioBuffer, String> {
    let mut lr = Vec::with_capacity(s.len() * 2);
    for i in 0..s.len() {
        lr.push(s.l[i]);
        lr.push(s.r[i]);
    }
    ns_audio::AudioBuffer::from_stereo(RATE, lr).resampled(rate).map_err(|e| e.to_string())
}

impl Backend for Device {
    fn play(&mut self, clip: Clip) {
        if clip.samples.is_empty() || clip.gain <= 0.0 {
            return;
        }
        let Some((engine, _)) = self.engine() else { return };
        let rate = engine.sample_rate();
        let st = engine.stats();
        // The render head is ahead of what's heard by the latency and up
        // to a buffer; before the first callback neither is known.
        let ahead = if st.callbacks > 0 { st.latency_ms.max(0.0) / 1000.0 + st.buffer_frames as f64 / rate.max(1) as f64 } else { 0.0 };
        let at = engine.position() + ahead + LEAD;
        let audio = match buffer(&clip.samples, rate) {
            Ok(a) => a,
            Err(e) => {
                self.last_error = Some(format!("can't play a step sound: {e}"));
                return;
            }
        };
        let mut c = ns_audio::Clip::new(audio, at);
        c.gain_db = ns_audio::gain_to_db(clip.gain);
        let k = self.next % VOICES_AT_ONCE;
        self.next = self.next.wrapping_add(1);
        let Some((engine, tracks)) = self.open.as_mut() else { return };
        self.last_error = engine.set_clips(tracks[k], vec![c]).err().map(|e| format!("can't play a step sound: {e}"));
    }

    fn stop(&mut self) {
        if let Some((engine, tracks)) = self.open.as_mut() {
            for t in tracks.iter() {
                let _ = engine.set_clips(*t, Vec::new());
            }
        }
    }

    fn silent_why(&self) -> Option<String> {
        if let Some(why) = self.failed.clone().or_else(|| self.last_error.clone()) {
            return Some(why);
        }
        // Lost after opening (headphones gone, the device unplugged): cpal
        // counts it; the player's next open tries the device again.
        let (engine, _) = self.open.as_ref()?;
        (engine.stats().stream_errors > 0).then(|| "the sound device stopped; close and reopen the player to try again".into())
    }

    fn release(&mut self) {
        self.open = None;
        self.failed = None;
        self.last_error = None;
    }

    fn maintain(&mut self) {
        if let Some((engine, _)) = self.open.as_mut() {
            engine.maintain();
        }
    }
}

/// On or off, and the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub on: bool,
    /// Percent of the prototype's level, `LEVEL_MIN` to `LEVEL_MAX`.
    pub level: u8,
}

impl Level {
    /// At open: off, with the kept level (or the first one).
    pub fn at_open(kept: u8) -> Level {
        Level { on: false, level: kept.clamp(LEVEL_MIN, LEVEL_MAX) }
    }

    pub fn toggle(&mut self) {
        self.on = !self.on;
    }

    /// ↓: why not, when it can't.
    pub fn quieter_refused(&self) -> Option<&'static str> {
        if !self.on {
            Some("sound is off: M")
        } else if self.level <= LEVEL_MIN {
            Some("quietest; M mutes")
        } else {
            None
        }
    }

    pub fn louder_refused(&self) -> Option<&'static str> {
        if !self.on {
            Some("sound is off: M")
        } else if self.level >= LEVEL_MAX {
            Some("loudest")
        } else {
            None
        }
    }

    pub fn quieter(&mut self) -> bool {
        if self.quieter_refused().is_some() {
            return false;
        }
        self.level = self.level.saturating_sub(LEVEL_STEP).max(LEVEL_MIN);
        true
    }

    pub fn louder(&mut self) -> bool {
        if self.louder_refused().is_some() {
            return false;
        }
        self.level = (self.level + LEVEL_STEP).min(LEVEL_MAX);
        true
    }

    /// The gain a clip plays at: the level as a fraction (20% is −14 dB).
    pub fn gain(&self) -> f32 {
        if self.on { self.level as f32 / 100.0 } else { 0.0 }
    }
}
