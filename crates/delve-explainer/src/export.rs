//! Frames and videos out of Delve.
//!
//! - **PNGs** (wave 1): numbered `frame-00001.png`, … for any encoder.
//! - **The mp4** (wave 3): the steps as autoplay plays them at a speed,
//!   1080 × 1920 at 30 fps, H.264, the closing fade included, with the step
//!   sounds evened to −14 LUFS (peaks under −1 dB) or no sound track at
//!   all. Made here and only here, by `ffmpeg` fed raw frames on its stdin
//!   (no PNGs on disk) and the mixed sounds as a WAV (`synth::track`). It
//!   runs on its own thread (`Job`), so the window stays free; it never
//!   uploads anything.
//!
//! Linux-only spots, all here (the rule in `references/app-brief.md`):
//! running `ffmpeg`, the videos folder (`~/Videos`), and opening a folder
//! (`open_folder`, `xdg-open`). On another OS this module would find
//! `ffmpeg.exe` or a bundled one, and its own folder and opener; nothing
//! outside it names them.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Instant;

use super::render::{Frame, Renderer};
use super::sheet::Sheet;
use super::synth::{self, Synth};
use super::time::{self, Autoplay, Plan};

/// Where frame `n` (from 1) goes in `dir`.
pub fn frame_path(dir: &Path, n: usize) -> PathBuf {
    dir.join(format!("frame-{n:05}.png"))
}

/// Makes `dir` if it isn't there; refuses a file in its place, and a folder
/// that already holds frames (new ones would mix with the old set, and an
/// encoder reading `frame-%05d.png` would take both).
pub fn prepare_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() && !dir.is_dir() {
        return Err(format!("{} is a file, not a folder for frames", dir.display()));
    }
    if dir.is_dir() {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("can't read the folder {}: {e}", dir.display()))?;
        let has_frames = entries.flatten().any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("frame-") && name.ends_with(".png")
        });
        if has_frames {
            return Err(format!("{} already holds frames (frame-*.png); pick an empty folder so the sets don't mix", dir.display()));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("can't make the folder {}: {e}", dir.display()))
}

pub fn write_frame(dir: &Path, n: usize, frame: &Frame) -> Result<PathBuf, String> {
    let path = frame_path(dir, n);
    frame.save_png(&path)?;
    Ok(path)
}

// ---------------------------------------------------------------- the mp4

/// Frames a second in the video.
pub const FPS: f64 = 30.0;
/// The video's size (vertical: Shorts, Reels, TikTok, X).
pub const SIZE: (u32, u32) = (1080, 1920);
/// The loudness it's evened to, and its highest true peak.
pub const LUFS: f64 = -14.0;
pub const PEAK: f64 = -1.0;
/// The true peak the WAV is held under: below `PEAK`, with room for the
/// AAC encode, which adds a few tenths (−1.0 came out at −0.8).
const PEAK_AIM: f64 = -1.5;

/// The videos folder: `~/Videos/Delve` (made when an export starts).
pub fn videos_folder() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join("Videos").join("Delve")
}

/// Opens a folder in the file manager (detached; nothing waits on it).
pub fn open_folder(dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(target_os = "macos"))]
    let program = "xdg-open";
    Command::new(program).arg(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| format!("can't open {}: {e}", dir.display()))
}

/// The player and the mp4 are 9:16 (`SIZE`); a sheet drawn another shape
/// would be cropped in the player and sheared in the video, so it's
/// refused, in words.
pub fn check_shape(sheet: &Sheet) -> Result<(), String> {
    let (w, h) = SIZE;
    if sheet.width as u64 * h as u64 == sheet.height as u64 * w as u64 {
        Ok(())
    } else {
        Err(format!("this sheet is {}×{}; the player and the video are 9:16 (1080×1920), so it can't play here yet", sheet.width, sheet.height))
    }
}

/// A piece name as a file name: no folders (`/`, `\`), no leading dots,
/// only letters, digits, `-`, `_` and `.`; "explainer" when nothing's left.
/// So a page's `piece:` can never write outside the videos folder.
pub fn safe_stem(piece: &str) -> String {
    let s: String = piece.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' }).collect();
    let s = s.trim_start_matches(['.', '-']).trim_end_matches(['.', '-']).to_string();
    if s.is_empty() { "explainer".into() } else { s }
}

/// `<piece>-<speed>x-<date>.mp4` in `dir`, numbered (`-2`, `-3`…) when
/// taken. The piece goes through `safe_stem`.
pub fn video_path(dir: &Path, piece: &str, speed: f64, date: &str) -> PathBuf {
    let stem = format!("{}-{}x-{date}", safe_stem(piece), time::trim_speed(speed));
    let first = dir.join(format!("{stem}.mp4"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem}-{n}.mp4"))).find(|p| !p.exists()).unwrap_or(first)
}

/// How many frames, and how long, an export at `speed` is.
pub fn frames_for(play: &Autoplay) -> usize {
    ((play.length * FPS).round() as usize).max(1)
}

/// The wall time frame `k` of `frames` shows: `k / FPS`, except the last,
/// which shows the very end, so the video ends on the closing fade's black
/// (a frame earlier the end card still shows faintly).
pub fn frame_wall(play: &Autoplay, k: usize, frames: usize) -> f64 {
    if k + 1 >= frames { play.length } else { k as f64 / FPS }
}

/// What an export made.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub path: PathBuf,
    pub bytes: u64,
    pub seconds: f64,
    pub frames: usize,
    pub sound: bool,
}

/// What to export.
#[derive(Debug, Clone)]
pub struct Ask {
    pub sheet: PathBuf,
    pub speed: f64,
    pub sound: bool,
    pub out: PathBuf,
}

/// An export running on its own thread.
pub struct Job {
    pub frames: usize,
    done: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    rx: Receiver<Result<Made, String>>,
    pub result: Option<Result<Made, String>>,
    pub started: Instant,
}

impl Job {
    /// Starts it: the folder is made, and the file name is chosen now.
    pub fn start(ask: Ask) -> Result<Job, String> {
        let sheet = Sheet::load(&ask.sheet)?;
        check_shape(&sheet)?;
        let plan = Plan::new(&sheet);
        let play = Autoplay::new(&plan, ask.speed, false);
        let frames = frames_for(&play);
        if let Some(dir) = ask.out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
        }
        let done = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (d, s) = (done.clone(), stop.clone());
        std::thread::Builder::new()
            .name("delve-explainer-export".into())
            .spawn(move || {
                let _ = tx.send(run(&ask, &d, &s));
            })
            .map_err(|e| format!("can't start the export: {e}"))?;
        Ok(Job { frames, done, stop, rx, result: None, started: Instant::now() })
    }

    /// Frames made so far.
    pub fn made(&self) -> usize {
        self.done.load(Ordering::Relaxed).min(self.frames)
    }

    pub fn percent(&self) -> u8 {
        if self.result.as_ref().is_some_and(|r| r.is_ok()) {
            return 100;
        }
        ((self.made() * 100) / self.frames.max(1)).min(99) as u8
    }

    /// Seconds left, from the pace so far (None until a few frames are made).
    pub fn left(&self) -> Option<f64> {
        let made = self.made();
        (made >= 10).then(|| self.started.elapsed().as_secs_f64() / made as f64 * (self.frames - made) as f64)
    }

    pub fn running(&self) -> bool {
        self.result.is_none()
    }

    /// Stops it; the half-made file is removed.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Checks for its end (true once, when it ends).
    pub fn poll(&mut self) -> bool {
        if self.result.is_some() {
            return false;
        }
        match self.rx.try_recv() {
            Ok(r) => {
                self.result = Some(r);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.result = Some(Err("the export stopped without a word".into()));
                true
            }
        }
    }

    /// Waits for it (the command line).
    pub fn wait(&mut self) -> Result<Made, String> {
        if self.result.is_none() {
            self.result = Some(self.rx.recv().unwrap_or_else(|_| Err("the export stopped without a word".into())));
        }
        self.result.clone().unwrap_or_else(|| Err("no result".into()))
    }
}

/// The hidden file the video is made in, beside where it goes.
fn partial(out: &Path) -> PathBuf {
    let name = out.file_name().map_or_else(|| "export.mp4".into(), |n| n.to_string_lossy().into_owned());
    out.with_file_name(format!(".{name}.part"))
}

fn ffmpeg() -> Command {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-nostdin", "-loglevel", "error"]);
    c
}

fn no_ffmpeg(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        "ffmpeg isn't installed, and the export needs it (install ffmpeg via your package manager)".into()
    } else {
        format!("can't run ffmpeg: {e}")
    }
}

/// The sound track as a WAV evened to `LUFS` with true peaks under
/// `PEAK_AIM`: `ns-audio`'s render (one gain, a look-ahead limiter only if
/// the gain would push a peak over; re-measured as written). Stops when
/// `stop` is set, removing what it wrote.
fn write_evened(wav: &Path, track: &synth::Stereo, length: f64, stop: &AtomicBool) -> Result<(), String> {
    let mut lr = Vec::with_capacity(track.len() * 2);
    for i in 0..track.len() {
        lr.push(track.l[i]);
        lr.push(track.r[i]);
    }
    let audio = ns_audio::AudioBuffer::from_stereo(synth::RATE, lr);
    let mut spec = ns_audio::MixSpec::new(synth::RATE);
    spec.tracks.push(ns_audio::TrackSpec { clips: vec![ns_audio::Clip::new(audio, 0.0)], ..Default::default() });
    spec.end = Some(length);
    let target = ns_audio::LoudnessTarget { lufs: LUFS, true_peak_ceiling_dbtp: PEAK_AIM, limiter: true };
    match ns_audio::render_with(&spec, wav, Some(target), &mut |_, _| !stop.load(Ordering::Relaxed)) {
        // Too quiet to measure (all under the −70 LUFS gate): ns-audio
        // leaves it as it was, so it isn't −14 LUFS and isn't said to be.
        Ok(r) if !r.output.integrated_lufs.is_finite() => Err("the sound track is too quiet to bring up to −14 LUFS; export it with sound off (M)".into()),
        Ok(_) => Ok(()),
        Err(ns_audio::Error::Cancelled) => Err("Export stopped; nothing was saved.".into()),
        Err(e) => Err(format!("can't make the sound track: {e}")),
    }
}

fn run(ask: &Ask, done: &AtomicUsize, stop: &AtomicBool) -> Result<Made, String> {
    let sheet = Sheet::load(&ask.sheet)?;
    let plan = Plan::new(&sheet);
    let stepped = plan.step_sheet(&sheet);
    let play = Autoplay::new(&plan, ask.speed, false);
    let frames = frames_for(&play);
    let part = partial(&ask.out);
    let wav = ask.out.with_file_name(format!(".{}.wav", ask.out.file_stem().map_or_else(|| "export".into(), |s| s.to_string_lossy().into_owned())));
    let clean = || {
        let _ = std::fs::remove_file(&part);
        let _ = std::fs::remove_file(&wav);
    };
    // A sheet that makes no sound (no `sounds`, or none it can play) gets
    // no track: silence can't be evened to a loudness. `Made.sound` says.
    let mut sound = false;
    if ask.sound {
        let track = Synth::new(&stepped, &plan).track(&play);
        if track.peak() > 0.0 {
            if let Err(e) = write_evened(&wav, &track, play.length, stop) {
                clean();
                return Err(e);
            }
            sound = true;
        }
    }
    let (w, h) = SIZE;
    let mut cmd = ffmpeg();
    cmd.args(["-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "-"]);
    if sound {
        cmd.arg("-i").arg(&wav);
    }
    cmd.args(["-map", "0:v"]);
    cmd.args(["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p"]);
    if sound {
        cmd.args(["-map", "1:a", "-ar", "48000", "-c:a", "aac", "-b:a", "192k"]);
    }
    cmd.args(["-movflags", "+faststart", "-f", "mp4"]).arg(&part);
    let mut child = match cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            clean();
            return Err(no_ffmpeg(e));
        }
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        clean();
        return Err("ffmpeg took no frames".into());
    };
    let mut r = Renderer::new();
    // Stopped (C), or ffmpeg stopped reading (its own words come later).
    let mut stopped = false;
    let mut pipe = None;
    for k in 0..frames {
        if stop.load(Ordering::Relaxed) {
            stopped = true;
            break;
        }
        let (_, t) = play.at(frame_wall(&play, k, frames));
        let f = r.frame_sized(&stepped, t, w);
        if let Err(e) = stdin.write_all(&f.rgb) {
            pipe = Some(e);
            break;
        }
        done.store(k + 1, Ordering::Relaxed);
    }
    drop(stdin);
    if stopped {
        let _ = child.kill();
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            clean();
            return Err(format!("ffmpeg: {e}"));
        }
    };
    if stopped {
        clean();
        return Err("Export stopped; nothing was saved.".into());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let last = said.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim);
    if let Some(e) = pipe {
        clean();
        // ffmpeg's own reason ("No space left on device") beats the pipe's.
        return Err(match last {
            Some(why) => format!("ffmpeg failed: {why}"),
            None => format!("ffmpeg stopped taking frames: {e}"),
        });
    }
    if !out.status.success() {
        clean();
        return Err(format!("ffmpeg failed: {}", last.unwrap_or("no reason given")));
    }
    let _ = std::fs::remove_file(&wav);
    if let Err(e) = std::fs::rename(&part, &ask.out) {
        clean();
        return Err(format!("can't name the video {}: {e}", ask.out.display()));
    }
    let bytes = std::fs::metadata(&ask.out).map(|m| m.len()).unwrap_or(0);
    Ok(Made { path: ask.out.clone(), bytes, seconds: play.length, frames, sound })
}

/// "14 MB", "820 KB".
pub fn size_words(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{} KB", (bytes / 1000).max(1))
    }
}

/// `~/Videos/…` for a path under the home folder.
pub fn tilde(path: &Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) if path.starts_with(&home) => format!("~/{}", path.strip_prefix(&home).map(|p| p.display().to_string()).unwrap_or_default()),
        _ => path.display().to_string(),
    }
}

/// Which piece a sheet is (its file's stem, as the name of the video).
pub fn piece_name(sheet: &Path) -> String {
    sheet.file_stem().map_or_else(|| "explainer".into(), |s| s.to_string_lossy().into_owned())
}
