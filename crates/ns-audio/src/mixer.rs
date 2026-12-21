//! The mixer: tracks of clips summed into stereo. The same code runs on the real-time audio
//! thread (inside the cpal callback) and offline (mixdown and tests).
//!
//! Real-time rules for everything reachable from [`Mixer::process`] and [`Mixer::apply`]:
//! no allocation or freeing, no locks, no I/O, no logging. Clip lists arrive pre-built as
//! `Arc<[ClipRt]>`; replaced lists leave through a garbage callback so the UI thread frees them.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use crate::{db_to_gain, AudioBuffer, Error, Result};

/// Frames over which a transport change (play, pause, seek while playing) fades out/in
/// (linear), so it doesn't click. 128 frames is 2.7 ms at 48 kHz.
pub const DECLICK_FRAMES: u32 = 128;

/// Frames over which a take swap ([`crate::Engine::set_clips`] while playing) crossfades from
/// the old clips to the new ones, equal-power. 480 frames is 10 ms at 48 kHz.
pub const TAKE_SWAP_FRAMES: u32 = 480;

/// Frames over which a track's gain, mute or solo change ramps (linear; avoids zipper noise).
pub(crate) const GAIN_RAMP_FRAMES: u32 = 256;

/// Largest block the mixer renders at once; longer requests are split.
pub(crate) const MAX_BLOCK: usize = 2048;

/// The curve of a clip's fade in and fade out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FadeShape {
    /// Equal power: gain `sin(x·π/2)` for x from 0 to 1. Keeps loudness steady through a
    /// crossfade of unrelated material. The default.
    #[default]
    EqualPower,
    /// Linear gain `x`. Sums to unity across a crossfade of identical (correlated) material.
    Linear,
}

impl FadeShape {
    #[inline]
    pub(crate) fn gain(self, x: f32) -> f32 {
        match self {
            FadeShape::EqualPower => (x * FRAC_PI_2).sin(),
            FadeShape::Linear => x,
        }
    }
}

/// A region of an audio file placed on a track.
///
/// Times are in seconds and are rounded to the nearest frame. The clip plays
/// `audio[source_in..source_out]` starting at song time `start`. Fades are lengths from each
/// edge; if they overlap they are scaled down to fit the clip.
///
/// Fade gain, for the frame `n` frames into the clip (clip length `len`, fade lengths `fi`, `fo`
/// in frames): fade in `shape(n / fi)` while `n < fi`; fade out `shape((len - n) / fo)` while
/// `len - n <= fo`. So the first frame is silent and the last is `shape(1 / fo)`.
#[derive(Clone, Debug)]
pub struct Clip {
    /// The decoded audio (must be at the engine's / mix's rate).
    pub audio: AudioBuffer,
    /// Song time where the clip begins.
    pub start: f64,
    /// Source time where playback begins.
    pub source_in: f64,
    /// Source time where playback ends (clamped to the file's length).
    pub source_out: f64,
    /// Fade-in length in seconds (0 = none).
    pub fade_in: f64,
    /// Fade-out length in seconds (0 = none).
    pub fade_out: f64,
    /// Curve for both fades.
    pub fade_shape: FadeShape,
    /// Clip gain in dB.
    pub gain_db: f32,
    /// A muted clip is silent (its track still plays its other clips).
    pub muted: bool,
}

impl Clip {
    /// The whole file at song time `start`, no fades, 0 dB.
    pub fn new(audio: AudioBuffer, start: f64) -> Self {
        let source_out = audio.duration();
        Clip {
            audio,
            start,
            source_in: 0.0,
            source_out,
            fade_in: 0.0,
            fade_out: 0.0,
            fade_shape: FadeShape::EqualPower,
            gain_db: 0.0,
            muted: false,
        }
    }

    /// Song time where the clip ends.
    pub fn end(&self) -> f64 {
        self.start + (self.source_out.min(self.audio.duration()) - self.source_in.max(0.0)).max(0.0)
    }

    /// Convert to frames for the audio thread. Runs on the UI thread (it may allocate).
    pub(crate) fn to_rt(&self, rate: u32) -> Result<ClipRt> {
        if self.audio.rate() != rate {
            return Err(Error::RateMismatch { expected: rate, found: self.audio.rate() });
        }
        let r = rate as f64;
        let frames = self.audio.frames() as i64;
        let src_in = ((self.source_in.max(0.0) * r).round() as i64).min(frames);
        let src_out = ((self.source_out * r).round() as i64).clamp(src_in, frames);
        let len = src_out - src_in;
        let mut fade_in = (self.fade_in.max(0.0) * r).round() as i64;
        let mut fade_out = (self.fade_out.max(0.0) * r).round() as i64;
        if fade_in + fade_out > len {
            let total = (fade_in + fade_out) as f64;
            fade_in = (fade_in as f64 * len as f64 / total).floor() as i64;
            fade_out = len - fade_in;
        }
        Ok(ClipRt {
            audio: self.audio.shared().clone(),
            start: (self.start * r).round() as i64,
            src_in,
            len,
            fade_in,
            fade_out,
            shape: self.fade_shape,
            gain: if self.muted { 0.0 } else { db_to_gain(self.gain_db) },
        })
    }
}

/// A clip in frames, ready for the audio thread.
#[derive(Clone)]
pub(crate) struct ClipRt {
    audio: Arc<[f32]>,
    start: i64,
    src_in: i64,
    len: i64,
    fade_in: i64,
    fade_out: i64,
    shape: FadeShape,
    gain: f32,
}

impl ClipRt {
    pub fn end(&self) -> i64 {
        self.start + self.len
    }
}

pub(crate) type ClipList = Arc<[ClipRt]>;

/// Something the audio thread hands back to the UI thread to free.
pub(crate) type Garbage = ClipList;

/// One change to the mixer, sent UI → audio.
pub(crate) enum Cmd {
    AddTrack(usize),
    RemoveTrack(usize),
    SetClips(usize, ClipList),
    SetGain(usize, f32),
    SetMute(usize, bool),
    SetSolo(usize, bool),
    Play,
    Pause,
    Seek(i64),
    SetLoop(Option<(i64, i64)>),
}

#[derive(Default)]
struct Track {
    active: bool,
    clips: Option<ClipList>,
    /// A take-swap crossfade is running: `prev` (or silence, if `None`) fades out while
    /// `clips` fades in.
    xfading: bool,
    prev: Option<ClipList>,
    xfade_pos: u32,
    /// A swap that arrived mid-crossfade; it starts when the running one ends. A newer swap
    /// replaces it (fast up/down key repeat only plays the last one).
    next: Option<ClipList>,
    gain: f32,
    mute: bool,
    solo: bool,
    cur_gain: f32,
    ramp_target: f32,
    ramp_step: f32,
    ramp_left: u32,
}

impl Track {
    fn target(&self, any_solo: bool) -> f32 {
        if self.mute || (any_solo && !self.solo) {
            0.0
        } else {
            self.gain
        }
    }

    fn drop_clips(&mut self, garbage: &mut impl FnMut(Garbage)) {
        if let Some(c) = self.clips.take() {
            garbage(c);
        }
        if let Some(c) = self.prev.take() {
            garbage(c);
        }
        if let Some(c) = self.next.take() {
            garbage(c);
        }
        self.xfading = false;
    }
}

/// A transport change waiting for the declick fade-out to finish.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pending {
    None,
    /// Stop, then (optionally) move the playhead.
    Pause(Option<i64>),
    /// Jump, then fade back in.
    Seek(i64),
}

/// The mixer state. Construct on the UI thread (it preallocates), then move it to the audio
/// thread.
pub(crate) struct Mixer {
    tracks: Vec<Track>,
    playhead: i64,
    playing: bool,
    loop_range: Option<(i64, i64)>,
    /// Master declick position, 0..=DECLICK_FRAMES, and its direction.
    master_pos: u32,
    master_up: bool,
    pending: Pending,
    gains: Vec<f32>,
    gains_old: Vec<f32>,
}

impl Mixer {
    pub fn new(max_tracks: usize) -> Self {
        let mut tracks = Vec::with_capacity(max_tracks);
        tracks.resize_with(max_tracks, Track::default);
        Mixer {
            tracks,
            playhead: 0,
            playing: false,
            loop_range: None,
            master_pos: 0,
            master_up: false,
            pending: Pending::None,
            gains: vec![0.0; MAX_BLOCK],
            gains_old: vec![0.0; MAX_BLOCK],
        }
    }

    /// The next frame to be rendered, in song frames.
    pub fn playhead(&self) -> i64 {
        self.playhead
    }

    /// Whether the transport is running (including a fade-out still in progress).
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Set up a track directly, with no ramps (offline render). Not real-time safe.
    pub fn setup_track(&mut self, idx: usize, clips: ClipList, gain: f32, mute: bool, solo: bool) {
        self.tracks[idx] = Track { active: true, clips: Some(clips), gain, mute, solo, ..Track::default() };
        let any_solo = self.any_solo();
        for t in &mut self.tracks {
            t.cur_gain = t.target(any_solo);
            t.ramp_target = t.cur_gain;
            t.ramp_left = 0;
        }
    }

    /// Start playing at `frame` at full level, with no fade-in (offline render).
    pub fn start_at(&mut self, frame: i64) {
        self.playhead = frame;
        self.playing = true;
        self.master_pos = DECLICK_FRAMES;
        self.master_up = true;
        self.pending = Pending::None;
    }

    fn any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.active && t.solo)
    }

    /// Point every track's gain ramp at its new target.
    fn retarget(&mut self) {
        let any_solo = self.any_solo();
        for t in self.tracks.iter_mut().filter(|t| t.active) {
            let target = t.target(any_solo);
            if target == t.ramp_target && (t.ramp_left > 0 || t.cur_gain == target) {
                continue;
            }
            t.ramp_target = target;
            t.ramp_step = (target - t.cur_gain) / GAIN_RAMP_FRAMES as f32;
            t.ramp_left = GAIN_RAMP_FRAMES;
        }
    }

    /// Apply one command. Real-time safe; anything replaced goes to `garbage`.
    pub fn apply(&mut self, cmd: Cmd, garbage: &mut impl FnMut(Garbage)) {
        let mut retarget = false;
        match cmd {
            Cmd::AddTrack(i) => {
                let t = &mut self.tracks[i];
                t.drop_clips(garbage);
                *t = Track { active: true, gain: 1.0, cur_gain: 1.0, ramp_target: 1.0, ..Track::default() };
                retarget = true;
            }
            Cmd::RemoveTrack(i) => {
                let t = &mut self.tracks[i];
                t.drop_clips(garbage);
                t.active = false;
                retarget = true;
            }
            Cmd::SetClips(i, clips) => {
                let t = &mut self.tracks[i];
                if !self.playing {
                    t.drop_clips(garbage);
                    t.clips = Some(clips);
                } else if t.xfading {
                    // Mid-crossfade: queue it rather than cut the running fade (a click).
                    if let Some(old) = t.next.replace(clips) {
                        garbage(old);
                    }
                } else {
                    // Take swap while playing: crossfade from the old list (or from silence).
                    t.prev = t.clips.replace(clips);
                    t.xfading = true;
                    t.xfade_pos = 0;
                }
            }
            Cmd::SetGain(i, g) => {
                self.tracks[i].gain = g;
                retarget = true;
            }
            Cmd::SetMute(i, m) => {
                self.tracks[i].mute = m;
                retarget = true;
            }
            Cmd::SetSolo(i, s) => {
                self.tracks[i].solo = s;
                retarget = true;
            }
            Cmd::Play => {
                if !self.playing {
                    self.playing = true;
                    self.master_pos = 0;
                    self.master_up = true;
                    self.pending = Pending::None;
                } else {
                    match self.pending {
                        Pending::Pause(Some(f)) => self.pending = Pending::Seek(f),
                        Pending::Pause(None) => {
                            self.pending = Pending::None;
                            self.master_up = true;
                        }
                        Pending::Seek(_) | Pending::None => {}
                    }
                }
            }
            Cmd::Pause => {
                if self.playing {
                    self.master_up = false;
                    self.pending = match self.pending {
                        Pending::Seek(f) => Pending::Pause(Some(f)),
                        Pending::Pause(s) => Pending::Pause(s),
                        Pending::None => Pending::Pause(None),
                    };
                }
            }
            Cmd::Seek(f) => {
                if self.playing {
                    self.master_up = false;
                    self.pending = match self.pending {
                        Pending::Pause(_) => Pending::Pause(Some(f)),
                        _ => Pending::Seek(f),
                    };
                } else {
                    self.playhead = f;
                }
            }
            Cmd::SetLoop(r) => self.loop_range = r.filter(|(a, b)| b > a),
        }
        if retarget {
            self.retarget();
        }
    }

    /// Render interleaved stereo into `out` (overwritten), advancing the playhead.
    /// Real-time safe.
    pub fn process(&mut self, out: &mut [f32], garbage: &mut impl FnMut(Garbage)) {
        out.fill(0.0);
        let frames = out.len() / 2;
        let mut done = 0;
        while done < frames && self.playing {
            // A transport change whose fade-out has finished.
            if !self.master_up && self.master_pos == 0 {
                match self.pending {
                    Pending::Pause(seek) => {
                        self.playing = false;
                        if let Some(f) = seek {
                            self.playhead = f;
                        }
                        self.pending = Pending::None;
                        break;
                    }
                    Pending::Seek(f) => {
                        self.playhead = f;
                        self.master_up = true;
                        self.pending = Pending::None;
                    }
                    Pending::None => self.master_up = true,
                }
            }
            let mut len = (frames - done).min(MAX_BLOCK);
            if let Some((_, le)) = self.loop_range {
                if self.playhead < le {
                    len = len.min((le - self.playhead) as usize);
                }
            }
            let fading = if self.master_up { self.master_pos < DECLICK_FRAMES } else { self.master_pos > 0 };
            if fading {
                let left = if self.master_up { DECLICK_FRAMES - self.master_pos } else { self.master_pos };
                len = len.min(left as usize);
            }
            let chunk = &mut out[done * 2..(done + len) * 2];
            self.mix(chunk, len, garbage);
            if fading {
                for f in chunk.as_chunks_mut::<2>().0 {
                    if self.master_up {
                        self.master_pos += 1;
                    } else {
                        self.master_pos -= 1;
                    }
                    let g = self.master_pos as f32 / DECLICK_FRAMES as f32;
                    f[0] *= g;
                    f[1] *= g;
                }
            }
            self.playhead += len as i64;
            done += len;
            if let Some((ls, le)) = self.loop_range {
                if self.playhead == le {
                    self.playhead = ls;
                }
            }
        }
    }

    /// Sum every audible track into `out` (`len` frames from the playhead).
    fn mix(&mut self, out: &mut [f32], len: usize, garbage: &mut impl FnMut(Garbage)) {
        let playhead = self.playhead;
        for t in self.tracks.iter_mut().filter(|t| t.active) {
            // Per-frame track gain (ramped).
            let mut silent = t.cur_gain == 0.0 && t.ramp_left == 0;
            for g in &mut self.gains[..len] {
                if t.ramp_left > 0 {
                    t.ramp_left -= 1;
                    t.cur_gain = if t.ramp_left == 0 { t.ramp_target } else { t.cur_gain + t.ramp_step };
                    silent = false;
                }
                *g = t.cur_gain;
            }
            if t.xfading {
                let x0 = t.xfade_pos;
                let n = (TAKE_SWAP_FRAMES - x0).min(len as u32) as usize;
                for i in 0..len {
                    let x = ((x0 as usize + i) as f32 / TAKE_SWAP_FRAMES as f32).min(1.0);
                    let g = self.gains[i];
                    self.gains_old[i] = if i < n { g * FadeShape::EqualPower.gain(1.0 - x) } else { 0.0 };
                    self.gains[i] = g * FadeShape::EqualPower.gain(x);
                }
                if let (Some(prev), false) = (&t.prev, silent) {
                    mix_list(prev, out, playhead, &self.gains_old[..n]);
                }
                t.xfade_pos += n as u32;
                if t.xfade_pos >= TAKE_SWAP_FRAMES {
                    if let Some(p) = t.prev.take() {
                        garbage(p);
                    }
                    t.xfading = false;
                }
            }
            if let (Some(clips), false) = (&t.clips, silent) {
                mix_list(clips, out, playhead, &self.gains[..len]);
            }
            // A queued swap starts at the next block, from the list that just finished fading in.
            if !t.xfading {
                if let Some(n) = t.next.take() {
                    t.prev = t.clips.replace(n);
                    t.xfading = true;
                    t.xfade_pos = 0;
                }
            }
        }
    }
}

/// Add every clip in `list` into `out`, frames `playhead .. playhead + gains.len()`, times the
/// per-frame `gains`.
fn mix_list(list: &[ClipRt], out: &mut [f32], playhead: i64, gains: &[f32]) {
    let end = playhead + gains.len() as i64;
    for c in list {
        if c.gain == 0.0 {
            continue;
        }
        let a = playhead.max(c.start);
        let b = end.min(c.end());
        if a >= b {
            continue;
        }
        for t in a..b {
            let i = (t - playhead) as usize;
            let rel = t - c.start;
            let mut g = c.gain * gains[i];
            if rel < c.fade_in {
                g *= c.shape.gain(rel as f32 / c.fade_in as f32);
            }
            let from_end = c.len - rel;
            if from_end <= c.fade_out {
                g *= c.shape.gain(from_end as f32 / c.fade_out as f32);
            }
            let s = ((c.src_in + rel) * 2) as usize;
            out[i * 2] += c.audio[s] * g;
            out[i * 2 + 1] += c.audio[s + 1] * g;
        }
    }
}
