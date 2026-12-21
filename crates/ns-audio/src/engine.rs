//! The playback engine: a cpal output stream driving the [`Mixer`] on the real-time audio
//! thread, controlled from the UI thread through a lock-free `rtrb` queue.
//!
//! Threads and what crosses between them:
//! - UI → audio: commands (`rtrb`, wait-free). Clip lists are built and converted to frames on
//!   the UI thread, so the audio thread only moves `Arc`s.
//! - audio → UI: replaced clip lists to free (a second `rtrb`), and the playhead snapshot
//!   (a seqlock of atomics, written only by the audio thread).
//!
//! The audio callback never allocates, frees, locks, logs or touches files.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{fence, AtomicBool, AtomicI64, AtomicU64, Ordering::*};
use std::sync::Arc;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample, StreamInstant};

use crate::mixer::{ClipList, ClipRt, Cmd, Garbage, Mixer, MAX_BLOCK};
use crate::{db_to_gain, Clip, Error, Result};

/// Most tracks an engine holds (24 stems plus take lanes fit easily).
pub const MAX_TRACKS: usize = 128;

const CMD_CAPACITY: usize = 1024;
// Each command can hand back at most two lists, so this never fills while the UI keeps up.
const GARBAGE_CAPACITY: usize = 4096;

/// A track in an [`Engine`]. Ids are reused after [`Engine::remove_track`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrackId(u32);

impl TrackId {
    /// The track's slot, 0..[`MAX_TRACKS`].
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Counters from the audio thread, for diagnostics and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineStats {
    /// Audio callbacks run so far.
    pub callbacks: u64,
    /// Underruns/overruns the device reported (cpal `ErrorKind::Xrun`).
    pub xruns: u64,
    /// Other stream errors reported by cpal (device lost, etc.).
    pub stream_errors: u64,
    /// Callbacks whose playback timestamp jumped ahead of the previous one by more than half a
    /// buffer beyond the audio it carried (a gap the device didn't report as an xrun).
    pub timing_gaps: u64,
    /// Frames in the most recent callback.
    pub buffer_frames: u64,
    /// Output latency of the most recent callback (playback instant minus callback instant), ms.
    pub latency_ms: f64,
}

/// The playhead as last published by the audio thread.
#[derive(Clone, Copy, Debug, Default)]
struct Snapshot {
    /// Playhead before the last callback rendered (frames).
    frame0: i64,
    /// Playhead after it.
    frame1: i64,
    playing0: bool,
    playing1: bool,
    /// When `frame0` reaches the speaker, ns since the engine's epoch.
    heard_ns: u64,
    /// Generation of the last command applied.
    applied: u64,
}

/// Seqlock: one writer (audio thread), any number of readers; nobody waits on a lock.
#[derive(Default)]
struct Shared {
    seq: AtomicU64,
    frame0: AtomicI64,
    frame1: AtomicI64,
    playing0: AtomicBool,
    playing1: AtomicBool,
    heard_ns: AtomicU64,
    applied: AtomicU64,
    callbacks: AtomicU64,
    xruns: AtomicU64,
    stream_errors: AtomicU64,
    timing_gaps: AtomicU64,
    buffer_frames: AtomicU64,
    latency_ns: AtomicU64,
}

impl Shared {
    fn publish(&self, s: &Snapshot) {
        let seq = self.seq.load(Relaxed);
        self.seq.store(seq.wrapping_add(1), Relaxed);
        fence(Release);
        self.frame0.store(s.frame0, Relaxed);
        self.frame1.store(s.frame1, Relaxed);
        self.playing0.store(s.playing0, Relaxed);
        self.playing1.store(s.playing1, Relaxed);
        self.heard_ns.store(s.heard_ns, Relaxed);
        self.applied.store(s.applied, Relaxed);
        self.seq.store(seq.wrapping_add(2), Release);
    }

    fn read(&self) -> Snapshot {
        loop {
            let s1 = self.seq.load(Acquire);
            if s1 % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let snap = Snapshot {
                frame0: self.frame0.load(Relaxed),
                frame1: self.frame1.load(Relaxed),
                playing0: self.playing0.load(Relaxed),
                playing1: self.playing1.load(Relaxed),
                heard_ns: self.heard_ns.load(Relaxed),
                applied: self.applied.load(Relaxed),
            };
            fence(Acquire);
            if self.seq.load(Relaxed) == s1 {
                return snap;
            }
        }
    }
}

/// Everything the audio thread owns.
struct AudioSide {
    mixer: Mixer,
    cmds: rtrb::Consumer<(u64, Cmd)>,
    garbage: rtrb::Producer<Garbage>,
    shared: Arc<Shared>,
    scratch: Vec<f32>,
    applied: u64,
    rate: u32,
    epoch: Instant,
    last_playback: Option<StreamInstant>,
    last_frames: u64,
}

impl AudioSide {
    fn drain_commands(&mut self) {
        let garbage = &mut self.garbage;
        let mut give_back = |g: Garbage| {
            if let Err(rtrb::PushError::Full(g)) = garbage.push(g) {
                // Never free on the audio thread; leaking is the lesser evil (and can't happen
                // while the UI drains the queue on every call).
                std::mem::forget(g);
            }
        };
        while let Ok((gen, cmd)) = self.cmds.pop() {
            self.mixer.apply(cmd, &mut give_back);
            self.applied = gen;
        }
    }

    /// Render `data` (interleaved, `channels` wide) and publish the playhead.
    fn render<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T], channels: usize, heard_ns: u64) {
        self.drain_commands();
        let frame0 = self.mixer.playhead();
        let playing0 = self.mixer.playing();
        let garbage = &mut self.garbage;
        let mut give_back = |g: Garbage| {
            if let Err(rtrb::PushError::Full(g)) = garbage.push(g) {
                std::mem::forget(g);
            }
        };
        for chunk in data.chunks_mut(MAX_BLOCK * channels) {
            let n = chunk.len() / channels;
            let stereo = &mut self.scratch[..n * 2];
            self.mixer.process(stereo, &mut give_back);
            for (out, lr) in chunk.chunks_exact_mut(channels).zip(stereo.as_chunks::<2>().0) {
                if channels == 1 {
                    out[0] = T::from_sample(0.5 * (lr[0] + lr[1]));
                } else {
                    out[0] = T::from_sample(lr[0]);
                    out[1] = T::from_sample(lr[1]);
                    for s in &mut out[2..] {
                        *s = T::from_sample(0.0f32);
                    }
                }
            }
        }
        self.shared.publish(&Snapshot {
            frame0,
            frame1: self.mixer.playhead(),
            playing0,
            playing1: self.mixer.playing(),
            heard_ns,
            applied: self.applied,
        });
        self.shared.callbacks.fetch_add(1, Relaxed);
    }

    /// The cpal data callback.
    fn callback<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T], channels: usize, info: &OutputCallbackInfo) {
        let ts = info.timestamp();
        let latency = ts.playback.saturating_duration_since(ts.callback);
        let frames = (data.len() / channels.max(1)) as u64;
        if let Some(prev) = self.last_playback {
            let carried = self.last_frames as f64 / self.rate as f64;
            let step = ts.playback.saturating_duration_since(prev).as_secs_f64();
            let slack = (0.5 * frames as f64 / self.rate as f64).max(0.002);
            if step > carried + slack {
                self.shared.timing_gaps.fetch_add(1, Relaxed);
            }
        }
        self.last_playback = Some(ts.playback);
        self.last_frames = frames;
        self.shared.buffer_frames.store(frames, Relaxed);
        self.shared.latency_ns.store(latency.as_nanos() as u64, Relaxed);
        let heard = self.epoch.elapsed() + latency;
        self.render(data, channels, heard.as_nanos() as u64);
    }
}

/// UI-side playhead smoothing state.
#[derive(Clone, Copy, Default)]
struct Smooth {
    valid: bool,
    last_ns: u64,
    last_out: f64,
}

enum Backend {
    /// Held only to keep the stream running; dropping it stops playback.
    Live { _stream: cpal::Stream },
    Offline(Box<AudioSide>),
}

/// The UI thread's ends of the queues, before a backend is attached.
struct UiParts {
    rate: u32,
    cmds: rtrb::Producer<(u64, Cmd)>,
    garbage: rtrb::Consumer<Garbage>,
    shared: Arc<Shared>,
    epoch: Instant,
}

/// Plays tracks of clips. Owned by the UI thread.
///
/// Every setter returns at once; the change reaches the audio thread at its next buffer.
/// `Engine` is not `Send` with a live stream (cpal streams aren't on every platform): create
/// and keep it on one thread.
pub struct Engine {
    rate: u32,
    cmds: rtrb::Producer<(u64, Cmd)>,
    garbage: rtrb::Consumer<Garbage>,
    backlog: VecDeque<(u64, Cmd)>,
    gen: u64,
    shared: Arc<Shared>,
    epoch: Instant,
    used: Vec<bool>,
    playing: bool,
    loop_range: Option<(f64, f64)>,
    /// A transport change not yet applied by the audio thread: (generation, position to show).
    pending: Cell<Option<(u64, f64)>>,
    /// After a transport change, the playhead doesn't go below this until it passes it.
    floor: Cell<Option<f64>>,
    smooth: Cell<Smooth>,
    backend: Backend,
}

impl Engine {
    /// Open the default output device at its default rate and start the (silent) stream.
    pub fn new() -> Result<Engine> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| Error::Device("no default output device".into()))?;
        let supported = device.default_output_config().map_err(|e| Error::Device(e.to_string()))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let rate = config.sample_rate;
        let channels = config.channels as usize;
        let (ui, mut side) = Engine::parts(rate);
        let err_shared = ui.shared.clone();
        let on_error = move |e: cpal::Error| {
            if e.kind() == ErrorKind::Xrun {
                err_shared.xruns.fetch_add(1, Relaxed);
            } else {
                err_shared.stream_errors.fetch_add(1, Relaxed);
            }
        };
        macro_rules! build {
            ($t:ty) => {
                device.build_output_stream(
                    config.clone(),
                    move |data: &mut [$t], info: &OutputCallbackInfo| side.callback(data, channels, info),
                    on_error,
                    None,
                )
            };
        }
        let stream = match format {
            SampleFormat::F32 => build!(f32),
            SampleFormat::I16 => build!(i16),
            SampleFormat::I32 => build!(i32),
            SampleFormat::U16 => build!(u16),
            SampleFormat::F64 => build!(f64),
            other => return Err(Error::Device(format!("unsupported sample format {other}"))),
        }
        .map_err(|e| Error::Device(e.to_string()))?;
        stream.play().map_err(|e| Error::Device(e.to_string()))?;
        Ok(Engine::assemble(ui, Backend::Live { _stream: stream }))
    }

    /// An engine with no device: you pull audio from it with [`Engine::pull`]. Same mixer, same
    /// command path; used for tests and anything that wants the engine's output as samples.
    pub fn offline(sample_rate: u32) -> Engine {
        let (ui, side) = Engine::parts(sample_rate);
        Engine::assemble(ui, Backend::Offline(Box::new(side)))
    }

    fn parts(rate: u32) -> (UiParts, AudioSide) {
        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(CMD_CAPACITY);
        let (gb_tx, gb_rx) = rtrb::RingBuffer::new(GARBAGE_CAPACITY);
        let shared = Arc::new(Shared::default());
        let epoch = Instant::now();
        let side = AudioSide {
            mixer: Mixer::new(MAX_TRACKS),
            cmds: cmd_rx,
            garbage: gb_tx,
            shared: shared.clone(),
            scratch: vec![0.0; MAX_BLOCK * 2],
            applied: 0,
            rate,
            epoch,
            last_playback: None,
            last_frames: 0,
        };
        let ui = UiParts { rate, cmds: cmd_tx, garbage: gb_rx, shared, epoch };
        (ui, side)
    }

    fn assemble(ui: UiParts, backend: Backend) -> Engine {
        Engine {
            rate: ui.rate,
            cmds: ui.cmds,
            garbage: ui.garbage,
            backlog: VecDeque::new(),
            gen: 0,
            shared: ui.shared,
            epoch: ui.epoch,
            used: vec![false; MAX_TRACKS],
            playing: false,
            loop_range: None,
            pending: Cell::new(None),
            floor: Cell::new(None),
            smooth: Cell::new(Smooth::default()),
            backend,
        }
    }

    /// The output sample rate. Decode clips to this rate ([`crate::decode_to`]).
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Housekeeping: free the clip lists the audio thread has finished with (after a take swap
    /// that is the old take's audio) and send any commands still waiting for queue space.
    /// Call it once per UI frame. Every setter also does this.
    pub fn maintain(&mut self) {
        self.flush();
    }

    /// Free anything the audio thread handed back, then push queued commands.
    fn flush(&mut self) {
        while let Ok(g) = self.garbage.pop() {
            drop(g);
        }
        while let Some(item) = self.backlog.pop_front() {
            match self.cmds.push(item) {
                Ok(()) => {}
                Err(rtrb::PushError::Full(item)) => {
                    self.backlog.push_front(item);
                    break;
                }
            }
        }
    }

    fn send(&mut self, cmd: Cmd) -> u64 {
        self.gen += 1;
        self.backlog.push_back((self.gen, cmd));
        self.flush();
        self.gen
    }

    fn check(&self, track: TrackId) -> Result<usize> {
        let i = track.index();
        if i < MAX_TRACKS && self.used[i] {
            Ok(i)
        } else {
            Err(Error::UnknownTrack)
        }
    }

    /// Add an empty track at 0 dB, unmuted, not soloed.
    pub fn add_track(&mut self) -> Result<TrackId> {
        let i = self.used.iter().position(|u| !u).ok_or(Error::TooManyTracks)?;
        self.used[i] = true;
        self.send(Cmd::AddTrack(i));
        Ok(TrackId(i as u32))
    }

    /// Remove a track and its clips.
    pub fn remove_track(&mut self, track: TrackId) -> Result<()> {
        let i = self.check(track)?;
        self.used[i] = false;
        self.send(Cmd::RemoveTrack(i));
        Ok(())
    }

    /// Replace a track's clips. While playing, the old clips crossfade into the new ones over
    /// [`crate::TAKE_SWAP_FRAMES`] (equal power) without stopping: this is the take swap.
    /// Every clip's audio must be at [`Engine::sample_rate`].
    pub fn set_clips(&mut self, track: TrackId, clips: Vec<Clip>) -> Result<()> {
        let i = self.check(track)?;
        let rt: Vec<ClipRt> = clips.iter().map(|c| c.to_rt(self.rate)).collect::<Result<_>>()?;
        let list: ClipList = rt.into();
        self.send(Cmd::SetClips(i, list));
        Ok(())
    }

    /// Track gain in dB (ramped over a few ms).
    pub fn set_gain_db(&mut self, track: TrackId, db: f32) -> Result<()> {
        let i = self.check(track)?;
        self.send(Cmd::SetGain(i, db_to_gain(db)));
        Ok(())
    }

    /// Mute or unmute a track.
    pub fn set_mute(&mut self, track: TrackId, mute: bool) -> Result<()> {
        let i = self.check(track)?;
        self.send(Cmd::SetMute(i, mute));
        Ok(())
    }

    /// Solo or unsolo a track. While any track is soloed, only soloed tracks are heard.
    pub fn set_solo(&mut self, track: TrackId, solo: bool) -> Result<()> {
        let i = self.check(track)?;
        self.send(Cmd::SetSolo(i, solo));
        Ok(())
    }

    fn transport(&mut self, cmd: Cmd, show: f64) {
        let gen = self.send(cmd);
        self.pending.set(Some((gen, show)));
        self.floor.set(Some(show));
        self.smooth.set(Smooth::default());
    }

    /// Start playing from the current position (fades in over [`crate::DECLICK_FRAMES`]).
    pub fn play(&mut self) {
        let at = self.position();
        self.playing = true;
        self.transport(Cmd::Play, at);
    }

    /// Stop playing, keeping the position (fades out over [`crate::DECLICK_FRAMES`]).
    pub fn pause(&mut self) {
        let at = self.position();
        self.playing = false;
        self.transport(Cmd::Pause, at);
    }

    /// Move the playhead to song time `t` (seconds, clamped at 0). While playing it fades out,
    /// jumps, and fades back in.
    pub fn seek(&mut self, t: f64) {
        let t = t.max(0.0);
        let frame = (t * self.rate as f64).round() as i64;
        self.transport(Cmd::Seek(frame), t);
    }

    /// Loop between song times `t0` and `t1` (or stop looping with `None`). When the playhead
    /// reaches `t1` it jumps to `t0`; starting after `t1` plays on without looping.
    pub fn set_loop(&mut self, range: Option<(f64, f64)>) {
        let range = range.filter(|(a, b)| b > a).map(|(a, b)| (a.max(0.0), b));
        self.loop_range = range;
        let r = self.rate as f64;
        self.send(Cmd::SetLoop(range.map(|(a, b)| ((a * r).round() as i64, (b * r).round() as i64))));
    }

    /// The current loop range.
    pub fn loop_range(&self) -> Option<(f64, f64)> {
        self.loop_range
    }

    /// Whether the transport is playing (what was last asked for, so it answers at once).
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// The playhead in song seconds: the moment now leaving the speakers.
    ///
    /// Computed from cpal's playback timestamp (when the buffer's first frame reaches the
    /// device), extrapolated with the wall clock between buffers, and smoothed (100 ms time
    /// constant, jumps over 30 ms snap) so it moves evenly at the UI's frame rate. Never goes
    /// backwards while playing except at a loop wrap or seek. An offline engine returns the
    /// rendered position exactly.
    pub fn position(&self) -> f64 {
        let snap = self.shared.read();
        let r = self.rate as f64;
        if let Some((gen, show)) = self.pending.get() {
            if snap.applied < gen {
                return show;
            }
            self.pending.set(None);
        }
        if matches!(self.backend, Backend::Offline(_)) || !snap.playing1 || !snap.playing0 {
            self.smooth.set(Smooth::default());
            return snap.frame1 as f64 / r;
        }
        let now_ns = self.epoch.elapsed().as_nanos() as u64;
        let mut raw = snap.frame0 as f64 / r + (now_ns as f64 - snap.heard_ns as f64) / 1e9;
        if let Some((ls, le)) = self.loop_range {
            if (snap.frame0 as f64 / r) < le && raw >= le {
                raw = ls + (raw - le) % (le - ls);
            }
        }
        let raw = raw.max(0.0);
        if let Some(fl) = self.floor.get() {
            if raw < fl {
                self.smooth.set(Smooth { valid: true, last_ns: now_ns, last_out: fl });
                return fl;
            }
            self.floor.set(None);
        }
        let s = self.smooth.get();
        let out = if !s.valid {
            raw
        } else {
            let dt = now_ns.saturating_sub(s.last_ns) as f64 / 1e9;
            let predicted = s.last_out + dt;
            let err = raw - predicted;
            if err.abs() > 0.030 {
                raw
            } else {
                (predicted + err * (dt / 0.100).min(1.0)).max(s.last_out)
            }
        };
        self.smooth.set(Smooth { valid: true, last_ns: now_ns, last_out: out });
        out
    }

    /// Diagnostics from the audio thread.
    pub fn stats(&self) -> EngineStats {
        let s = &self.shared;
        EngineStats {
            callbacks: s.callbacks.load(Relaxed),
            xruns: s.xruns.load(Relaxed),
            stream_errors: s.stream_errors.load(Relaxed),
            timing_gaps: s.timing_gaps.load(Relaxed),
            buffer_frames: s.buffer_frames.load(Relaxed),
            latency_ms: s.latency_ns.load(Relaxed) as f64 / 1e6,
        }
    }

    /// Offline engines only: render the next `out.len() / 2` frames of interleaved stereo,
    /// exactly as the audio callback would.
    pub fn pull(&mut self, out: &mut [f32]) -> Result<()> {
        self.flush();
        match &mut self.backend {
            Backend::Offline(side) => side.render(out, 2, 0),
            Backend::Live { .. } => return Err(Error::NotOffline),
        }
        self.flush();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioBuffer, FadeShape, DECLICK_FRAMES, TAKE_SWAP_FRAMES};

    const RATE: u32 = 48_000;

    /// A ramp source: frame i holds (i, -i) scaled, so any output frame tells which source
    /// frame it came from.
    fn ramp(frames: usize, scale: f32) -> AudioBuffer {
        let v: Vec<f32> = (0..frames).flat_map(|i| [i as f32 * scale, -(i as f32) * scale]).collect();
        AudioBuffer::from_stereo(RATE, v)
    }

    fn constant(frames: usize, v: f32) -> AudioBuffer {
        AudioBuffer::from_stereo(RATE, vec![v; frames * 2])
    }

    fn pull(e: &mut Engine, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        e.pull(&mut out).unwrap();
        out
    }

    #[test]
    fn seek_and_loop_wrap() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        let src = ramp(RATE as usize * 4, 1e-6);
        e.set_clips(t, vec![Clip::new(src, 0.0)]).unwrap();
        // Seek while paused applies at once (no fade).
        e.seek(1.0);
        e.play();
        let out = pull(&mut e, 1000);
        // After the declick fade-in, output frame k is source frame 48000 + k.
        for k in DECLICK_FRAMES as usize..1000 {
            assert!((out[k * 2] - (48_000 + k) as f32 * 1e-6).abs() < 1e-9, "frame {k}");
        }
        assert!((e.position() - (1.0 + 1000.0 / RATE as f64)).abs() < 1e-9);

        // Loop 1.5 s .. 1.6 s: a long pull wraps several times, exactly at the loop end.
        e.seek(1.5);
        let _ = pull(&mut e, 2 * DECLICK_FRAMES as usize); // fade out, jump, fade in
        assert_eq!(e.position(), 1.5 + (DECLICK_FRAMES as f64) / RATE as f64);
        e.set_loop(Some((1.5, 1.6)));
        let out = pull(&mut e, 24_000);
        let mut wraps = 0;
        let mut prev = out[0];
        for f in out.as_chunks::<2>().0.iter().skip(1) {
            if f[0] < prev {
                wraps += 1;
                assert!((prev - 76_799.0 * 1e-6).abs() < 1e-9, "wrapped at loop end, from {prev}");
                assert!((f[0] - 72_000.0 * 1e-6).abs() < 1e-9, "to loop start, got {}", f[0]);
            }
            prev = f[0];
        }
        assert_eq!(wraps, 5, "24000 frames over a 4800-frame loop");
        let p = e.position();
        assert!((1.5..1.6).contains(&p), "position stays in the loop: {p}");

        // Seek while playing: fade out over DECLICK frames, then the new place, fading in.
        e.set_loop(None);
        e.seek(3.0);
        let out = pull(&mut e, 1000);
        let k = 2 * DECLICK_FRAMES as usize + 10;
        let expect = (144_000 + k - DECLICK_FRAMES as usize) as f32 * 1e-6;
        assert!((out[k * 2] - expect).abs() < 1e-9, "after seek: {} vs {expect}", out[k * 2]);
        // The fade-out before the jump falls steadily to zero (no click).
        for k in 0..DECLICK_FRAMES as usize - 1 {
            assert!(out[(k + 1) * 2] <= out[k * 2], "fade-out step {k}");
        }
        assert!(out[(DECLICK_FRAMES as usize - 1) * 2].abs() < 1e-9);
    }

    /// Largest sample-to-sample jump in the left channel.
    fn max_step(out: &[f32]) -> f32 {
        out.as_chunks::<2>().0.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0f32, f32::max)
    }

    #[test]
    fn rapid_double_swap_and_swap_from_empty_do_not_click() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        let n = RATE as usize;
        // Three takes at different constant levels: any cut would be a big step.
        let take = |v: f32| AudioBuffer::from_stereo(RATE, vec![v; n * 2]);
        let (a, b, c) = (take(0.6), take(-0.5), take(0.3));
        e.play();
        // Swap from an empty track while playing: fades in.
        let mut out = pull(&mut e, 1000);
        e.set_clips(t, vec![Clip::new(a, 0.0)]).unwrap();
        out.extend(pull(&mut e, 9000));
        // Two swaps 100 frames apart (key repeat): B starts fading in, C waits for it to finish.
        e.set_clips(t, vec![Clip::new(b, 0.0)]).unwrap();
        out.extend(pull(&mut e, 100));
        e.set_clips(t, vec![Clip::new(c, 0.0)]).unwrap();
        out.extend(pull(&mut e, 5000));
        let step = max_step(&out);
        // A full-level cut would step 0.6..1.1; a 480-frame equal-power fade steps < 0.005.
        println!("double swap: largest sample step {step:.4}");
        assert!(step < 0.01, "click: step {step}");
        // It ends on the last take asked for.
        assert!((out[out.len() - 2] - 0.3).abs() < 1e-6);
        // B fully faded in before C started: at the end of B's fade the level is B's.
        let b_done = 10_000 + TAKE_SWAP_FRAMES as usize - 1;
        assert!((out[b_done * 2] - (-0.5)).abs() < 0.01, "{}", out[b_done * 2]);
        // Old takes are handed back and freed by maintain().
        e.maintain();
        assert!(e.garbage.is_empty());
    }

    #[test]
    fn pause_keeps_position_and_play_resumes() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        e.set_clips(t, vec![Clip::new(ramp(RATE as usize, 1e-6), 0.0)]).unwrap();
        e.play();
        let _ = pull(&mut e, 4800);
        e.pause();
        assert!(!e.is_playing());
        let _ = pull(&mut e, 4800);
        let stop = e.position();
        assert!((stop - (4800.0 + DECLICK_FRAMES as f64) / RATE as f64).abs() < 1e-9, "{stop}");
        let out = pull(&mut e, 4800);
        assert!(out.iter().all(|&s| s == 0.0), "silent while paused");
        assert_eq!(e.position(), stop);
        e.play();
        let out = pull(&mut e, 1000);
        let k = 500;
        let expect = (4800 + DECLICK_FRAMES as usize + k) as f32 * 1e-6;
        assert!((out[k * 2] - expect).abs() < 1e-9);
    }

    #[test]
    fn take_swap_while_playing_has_no_gap() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        // Two takes of the same range: uncorrelated noise-like sources (two sines).
        let n = RATE as usize * 2;
        let a: Vec<f32> = (0..n).flat_map(|i| { let s = (i as f32 * 0.031).sin() * 0.5; [s, s] }).collect();
        let b: Vec<f32> = (0..n).flat_map(|i| { let s = (i as f32 * 0.047).cos() * 0.5; [s, s] }).collect();
        let (a, b) = (AudioBuffer::from_stereo(RATE, a), AudioBuffer::from_stereo(RATE, b));
        e.set_clips(t, vec![Clip::new(a.clone(), 0.0)]).unwrap();
        e.play();
        let mut out = pull(&mut e, 10_000);
        // Swap mid-playback (the user's up/down gesture) and keep pulling.
        e.set_clips(t, vec![Clip::new(b.clone(), 0.0)]).unwrap();
        assert!(e.is_playing());
        out.extend(pull(&mut e, 10_000));
        // Before the swap: take A. After the crossfade: exactly take B. No silent stretch.
        for k in 1000..10_000 {
            assert!((out[k * 2] - a.samples()[k * 2]).abs() < 1e-6);
        }
        for k in 10_000 + TAKE_SWAP_FRAMES as usize..20_000 {
            assert!((out[k * 2] - b.samples()[k * 2]).abs() < 1e-6, "frame {k}");
        }
        for k in 10_000..10_000 + TAKE_SWAP_FRAMES as usize {
            let x = (k - 10_000) as f32 / TAKE_SWAP_FRAMES as f32;
            let want = a.samples()[k * 2] * FadeShape::EqualPower.gain(1.0 - x)
                + b.samples()[k * 2] * FadeShape::EqualPower.gain(x);
            assert!((out[k * 2] - want).abs() < 1e-5, "crossfade frame {k}");
        }
        // RMS in 5 ms windows never drops near zero across the swap.
        let min_rms = out[2 * 9_000..2 * 11_000]
            .chunks(480)
            .map(|w| (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt())
            .fold(f32::MAX, f32::min);
        println!("take swap: min 5 ms RMS around the swap {min_rms:.3} (takes are 0.354)");
        assert!(min_rms > 0.25, "no gap: {min_rms}");
        assert_eq!(e.position(), 20_000.0 / RATE as f64);
    }

    #[test]
    fn gain_mute_solo_ramp_without_clicks() {
        let mut e = Engine::offline(RATE);
        let t1 = e.add_track().unwrap();
        let t2 = e.add_track().unwrap();
        e.set_clips(t1, vec![Clip::new(constant(RATE as usize, 0.5), 0.0)]).unwrap();
        e.set_clips(t2, vec![Clip::new(constant(RATE as usize, 0.25), 0.0)]).unwrap();
        e.play();
        let out = pull(&mut e, 1000);
        assert!((out[999 * 2] - 0.75).abs() < 1e-6);
        e.set_solo(t2, true).unwrap();
        let out = pull(&mut e, 1000);
        assert!((out[999 * 2] - 0.25).abs() < 1e-6, "solo t2 only: {}", out[999 * 2]);
        // The change ramps: each step is small.
        let max_step = out.as_chunks::<2>().0.windows(2).map(|w| (w[1][0] - w[0][0]).abs()).fold(0f32, f32::max);
        assert!(max_step < 0.01, "ramped, step {max_step}");
        e.set_mute(t2, true).unwrap();
        let out = pull(&mut e, 1000);
        assert!(out[999 * 2].abs() < 1e-6, "soloed track muted: silence");
        e.set_solo(t2, false).unwrap();
        e.set_gain_db(t1, -6.0).unwrap();
        let out = pull(&mut e, 1000);
        assert!((out[999 * 2] - 0.5 * db_to_gain(-6.0)).abs() < 1e-6);
        e.remove_track(t1).unwrap();
        let out = pull(&mut e, 1000);
        assert!(out[999 * 2].abs() < 1e-6);
        assert!(e.set_mute(t1, false).is_err(), "removed track is unknown");
    }

    #[test]
    fn rate_mismatch_is_refused() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        let other = AudioBuffer::from_stereo(44_100, vec![0.0; 100]);
        assert!(matches!(e.set_clips(t, vec![Clip::new(other, 0.0)]), Err(Error::RateMismatch { .. })));
    }

    // ---- The audio thread must not allocate. A counting allocator watches one thread. ----

    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::AtomicUsize;

    struct Counting;
    static ALLOCS: AtomicUsize = AtomicUsize::new(0);
    thread_local!(static WATCH: Cell<bool> = const { Cell::new(false) });

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if WATCH.with(|w| w.get()) {
                ALLOCS.fetch_add(1, SeqCst);
            }
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            if WATCH.with(|w| w.get()) {
                ALLOCS.fetch_add(1, SeqCst);
            }
            unsafe { System.dealloc(p, l) }
        }
    }

    #[global_allocator]
    static GLOBAL: Counting = Counting;

    #[test]
    fn audio_side_never_allocates_or_frees() {
        let mut e = Engine::offline(RATE);
        let t = e.add_track().unwrap();
        let t2 = e.add_track().unwrap();
        let a = constant(RATE as usize, 0.1);
        let b = constant(RATE as usize, 0.2);
        let mut fade = Clip::new(a.clone(), 0.0);
        fade.fade_in = 0.01;
        fade.fade_out = 0.2;
        e.set_clips(t, vec![fade]).unwrap();
        e.set_clips(t2, vec![Clip::new(b.clone(), 0.1)]).unwrap();
        e.set_loop(Some((0.0, 0.5)));
        e.play();
        let mut buf = vec![0.0f32; 1024 * 2];
        let Backend::Offline(side) = &mut e.backend else { unreachable!() };
        let before = ALLOCS.load(SeqCst);
        WATCH.with(|w| w.set(true));
        for _ in 0..50 {
            side.render(&mut buf, 2, 0);
        }
        WATCH.with(|w| w.set(false));
        assert_eq!(ALLOCS.load(SeqCst), before, "render allocated");

        // Commands applied on the audio side, including a take swap and track removal: the
        // replaced lists go back to the UI to free.
        e.set_clips(t, vec![Clip::new(b.clone(), 0.0)]).unwrap();
        // Two more swaps while that one is fading: queue, then replace the queued one.
        e.set_clips(t, vec![Clip::new(a.clone(), 0.0)]).unwrap();
        e.set_clips(t, vec![Clip::new(b, 0.0)]).unwrap();
        e.set_gain_db(t2, -3.0).unwrap();
        e.seek(0.25);
        e.remove_track(t2).unwrap();
        e.pause();
        let Backend::Offline(side) = &mut e.backend else { unreachable!() };
        let before = ALLOCS.load(SeqCst);
        WATCH.with(|w| w.set(true));
        for _ in 0..10 {
            side.render(&mut buf, 2, 0);
        }
        WATCH.with(|w| w.set(false));
        assert_eq!(ALLOCS.load(SeqCst), before, "commands allocated or freed on the audio side");
        e.flush(); // the UI frees them here
    }

    // ---- Live cpal stream, silent. ----

    #[test]
    fn live_stream_plays_silence_and_position_tracks_real_time() {
        let mut e = match Engine::new() {
            Ok(e) => e,
            Err(err) => panic!("no output device for the live test: {err}"),
        };
        // No tracks: the engine plays silence.
        e.play();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let w0 = Instant::now();
        let p0 = e.position();
        let mut last = p0;
        let mut backwards = 0;
        while w0.elapsed().as_secs_f64() < 1.0 {
            std::thread::sleep(std::time::Duration::from_millis(8));
            let p = e.position();
            if p < last {
                backwards += 1;
            }
            last = p;
        }
        let wall = w0.elapsed().as_secs_f64();
        let p1 = e.position();
        let s = e.stats();
        let drift = (p1 - p0) / wall - 1.0;
        println!(
            "live: rate {} Hz, {} callbacks, buffer {} frames, latency {:.1} ms, xruns {}, errors {}, gaps {}, \
             position advanced {:.4} s in {:.4} s wall ({:+.2}%), backwards steps {}",
            e.sample_rate(), s.callbacks, s.buffer_frames, s.latency_ms, s.xruns, s.stream_errors,
            s.timing_gaps, p1 - p0, wall, drift * 100.0, backwards
        );
        assert!(s.callbacks > 10, "callback runs");
        assert!(drift.abs() < 0.02, "position at real time: {:+.2}%", drift * 100.0);
        assert_eq!(s.xruns, 0, "no underruns");
        assert_eq!(s.stream_errors, 0);
        assert_eq!(backwards, 0, "playhead never steps back");
        e.pause();
    }

    /// Audible: plays 5 s of the song on the default device. Run by hand only:
    /// `cargo test -p ns-audio -- --ignored audible`.
    #[test]
    #[ignore = "plays sound on the speakers"]
    fn audible_song_playback() {
        let mut e = Engine::new().unwrap();
        let song = crate::decode_to(crate::decode::tests::media("t1-001-suno.mp3"), e.sample_rate()).unwrap();
        let t = e.add_track().unwrap();
        e.set_gain_db(t, -12.0).unwrap();
        e.set_clips(t, vec![Clip::new(song, 0.0)]).unwrap();
        e.seek(30.0);
        e.play();
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            println!("position {:.3}", e.position());
        }
        e.pause();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
