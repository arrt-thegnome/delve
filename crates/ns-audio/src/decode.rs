//! Decoding (symphonia) and resampling (rubato) into shared f32 stereo buffers.

use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;

use crate::{Error, Result};

/// Decoded audio: interleaved f32 stereo (L, R, L, R, ...) at one sample rate.
///
/// Cloning is cheap: the samples are shared read-only through an `Arc<[f32]>`, so the audio
/// thread and the UI can hold the same buffer without copying or locking.
#[derive(Clone)]
pub struct AudioBuffer {
    rate: u32,
    samples: Arc<[f32]>,
}

impl std::fmt::Debug for AudioBuffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioBuffer")
            .field("rate", &self.rate)
            .field("frames", &self.frames())
            .finish()
    }
}

impl AudioBuffer {
    /// Wrap interleaved samples with `channels` channels. Mono is copied to both sides; for more
    /// than two channels the first two are kept.
    pub fn from_interleaved(rate: u32, channels: usize, samples: &[f32]) -> Self {
        assert!(channels > 0 && rate > 0, "need at least one channel and a rate");
        let stereo: Vec<f32> = match channels {
            2 => samples.to_vec(),
            1 => samples.iter().flat_map(|&s| [s, s]).collect(),
            n => samples.chunks_exact(n).flat_map(|f| [f[0], f[1]]).collect(),
        };
        Self::from_stereo(rate, stereo)
    }

    /// Wrap an interleaved stereo `Vec` without copying (its length must be even).
    pub fn from_stereo(rate: u32, samples: Vec<f32>) -> Self {
        assert!(samples.len().is_multiple_of(2), "stereo samples must come in pairs");
        AudioBuffer { rate, samples: samples.into() }
    }

    /// Sample rate in Hz.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Number of stereo frames.
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }

    /// Length in seconds.
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }

    /// The interleaved stereo samples.
    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub(crate) fn shared(&self) -> &Arc<[f32]> {
        &self.samples
    }

    /// The same audio at `rate` (a cheap clone when the rate already matches).
    ///
    /// Uses rubato's FFT resampler; the output has `round(frames * rate / self.rate)` frames and
    /// the resampler's delay is trimmed, so it stays in time with the original.
    pub fn resampled(&self, rate: u32) -> Result<AudioBuffer> {
        if rate == self.rate || self.frames() == 0 {
            return Ok(AudioBuffer { rate, samples: self.samples.clone() });
        }
        let frames = self.frames();
        let mut rs = Fft::<f32>::new(self.rate as usize, rate as usize, 1024, 2, FixedSync::Input)
            .map_err(|e| Error::Decode(format!("resampler: {e}")))?;
        let out_len = rs.process_all_needed_output_len(frames);
        let mut out = vec![0f32; out_len * 2];
        let input = InterleavedSlice::new(&self.samples[..], 2, frames)
            .map_err(|e| Error::Decode(format!("resampler input: {e}")))?;
        let mut output = InterleavedSlice::new_mut(&mut out[..], 2, out_len)
            .map_err(|e| Error::Decode(format!("resampler output: {e}")))?;
        let (_, produced) = rs
            .process_all_into_buffer(&input, &mut output, frames, None)
            .map_err(|e| Error::Decode(format!("resample: {e}")))?;
        let want = ((frames as f64) * rate as f64 / self.rate as f64).round() as usize;
        out.truncate(want.min(produced) * 2);
        out.resize(want * 2, 0.0);
        Ok(AudioBuffer::from_stereo(rate, out))
    }
}

/// Decode a whole file (MP3, WAV or FLAC) at its own sample rate.
///
/// Gapless info (LAME/Xing encoder delay and padding) is honoured, so MP3 lengths match
/// `ffprobe`. Each packet is placed by its timestamp, so a packet that fails to decode becomes
/// silence and later audio stays in time. A file where no packet decodes is an error.
///
/// Limit: MP3 timestamps only count frames, so frames the demuxer skips while resyncing past
/// damage are lost (as in ffmpeg) and the rest of a damaged MP3 lands early. Compare the
/// duration with the expected one (e.g. Suno's metadata) to catch a damaged download.
pub fn decode(path: impl AsRef<Path>) -> Result<AudioBuffer> {
    let path = path.as_ref();
    let file = File::open(path)?;
    decode_source(Box::new(file), path.extension().and_then(|e| e.to_str()))
}

/// Decode a file and resample it to `rate` (the engine's output rate).
pub fn decode_to(path: impl AsRef<Path>, rate: u32) -> Result<AudioBuffer> {
    decode(path)?.resampled(rate)
}

/// A file's playable length in seconds, without decoding it, so a UI can lay out a song
/// before its waveform is built. It reads the packets' timestamps (no audio is decoded), so
/// it's right even for MP3s with no LAME/Xing header, whose header length is only a guess.
/// Encoder delay and padding are excluded, as [`decode`] trims them.
pub fn probe_duration(path: impl AsRef<Path>) -> Result<f64> {
    let path = path.as_ref();
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| Error::Unsupported(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Error::Unsupported("no audio track".into()))?;
    let track_id = track.id;
    let rate = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .and_then(|p| p.sample_rate)
        .ok_or_else(|| Error::Unsupported("unknown sample rate".into()))?;
    let ticks = |tb: Option<symphonia::core::units::TimeBase>| {
        tb.map_or(1.0 / rate as f64, |tb| tb.numer.get() as f64 / tb.denom.get() as f64)
    };
    let seconds_per_tick = ticks(track.time_base);
    // From the first packet's audio to the end of the last one, trims applied.
    let (mut first, mut end): (Option<i64>, i64) = (None, 0);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        let pts = packet.pts.get();
        let start = pts.saturating_add(packet.trim_start.get() as i64);
        let stop = pts.saturating_add(packet.dur.get() as i64).saturating_sub(packet.trim_end.get() as i64);
        first.get_or_insert(start);
        end = end.max(stop);
    }
    let first = first.ok_or_else(|| Error::Decode("no audio packets".into()))?;
    Ok(((end - first).max(0) as f64 * seconds_per_tick).max(0.0))
}

/// Decode from bytes already in memory (used by the peak cache, which reads the file once).
pub(crate) fn decode_bytes(bytes: Vec<u8>, ext: Option<&str>) -> Result<AudioBuffer> {
    decode_source(Box::new(Cursor::new(bytes)), ext)
}

fn decode_source(src: Box<dyn MediaSource>, ext: Option<&str>) -> Result<AudioBuffer> {
    let mss = MediaSourceStream::new(src, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| Error::Unsupported(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Error::Unsupported("no audio track".into()))?;
    let track_id = track.id;
    let time_base = track.time_base;
    // Frame count in time-base ticks; with the 1/rate time bases of MP3, WAV and FLAC that's
    // frames. Only used as a safety cap on padding.
    let num_frames = track.num_frames;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| Error::Unsupported("no audio codec parameters".into()))?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| Error::Unsupported(e.to_string()))?;

    let mut stereo: Vec<f32> = Vec::new();
    let mut scratch: Vec<f32> = Vec::new();
    let mut rate: Option<u32> = params.sample_rate;
    let (mut decoded, mut skipped) = (0u64, 0u64);
    // Where the first packet's audio starts, in timebase ticks.
    let mut base: Option<i64> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        // Keep everything in time (on the beat): if the demuxer skipped damaged frames, or a
        // packet failed to decode, the packet's timestamp says where its audio belongs, and the
        // hole is filled with silence instead of pulling later audio earlier.
        let start = packet.pts.get().saturating_add(packet.trim_start.get() as i64);
        let base = *base.get_or_insert(start);
        if let (Some(tb), Some(r)) = (time_base, rate) {
            let secs = (start - base) as f64 * tb.numer.get() as f64 / tb.denom.get() as f64;
            let target = (secs * r as f64).round() as i64;
            let have = (stereo.len() / 2) as i64;
            // Never pad past the track's known length (a bad timestamp mustn't balloon memory).
            let cap = num_frames.map_or(i64::MAX, |n| n as i64 + r as i64);
            if target > have + 1 && target <= cap {
                stereo.resize(target as usize * 2, 0.0);
            }
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(SymError::DecodeError(_)) => {
                skipped += 1;
                continue;
            }
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        decoded += 1;
        let spec = buf.spec();
        rate.get_or_insert(spec.rate());
        let ch = spec.channels().count().max(1);
        scratch.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut scratch);
        match ch {
            2 => stereo.extend_from_slice(&scratch),
            1 => stereo.extend(scratch.iter().flat_map(|&s| [s, s])),
            n => stereo.extend(scratch.chunks_exact(n).flat_map(|f| [f[0], f[1]])),
        }
    }
    if decoded == 0 && skipped > 0 {
        return Err(Error::Decode(format!("none of the file's {skipped} packets decoded")));
    }
    let rate = rate.ok_or_else(|| Error::Decode("unknown sample rate".into()))?;
    Ok(AudioBuffer::from_stereo(rate, stereo))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    pub fn media(name: &str) -> PathBuf {
        let dir = std::env::var_os("NS_AUDIO_TEST_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("test-media"));
        dir.join(name)
    }

    pub fn ffprobe_duration(path: &Path) -> f64 {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
            .arg(path)
            .output()
            .expect("ffprobe runs");
        String::from_utf8_lossy(&out.stdout).trim().parse().expect("ffprobe duration")
    }

    #[test]
    fn decodes_song_and_vocals_within_10ms_of_ffprobe() {
        for name in ["t1-001-suno.mp3", "t1-001-vocals.mp3"] {
            let path = media(name);
            let buf = decode(&path).unwrap();
            let ours = buf.duration();
            let theirs = ffprobe_duration(&path);
            println!("{name}: ns-audio {ours:.4} s, ffprobe {theirs:.4} s, rate {}", buf.rate());
            assert!((ours - theirs).abs() < 0.010, "{name}: {ours} vs {theirs}");
            assert!(buf.samples().iter().any(|&s| s.abs() > 0.1), "{name} has signal");
        }
    }

    #[test]
    fn probe_duration_matches_the_decoded_length_without_decoding() {
        for name in ["t1-001-suno.mp3", "stems/2 Drums.mp3"] {
            let path = media(name);
            let started = std::time::Instant::now();
            let probed = probe_duration(&path).unwrap();
            let took = started.elapsed();
            let decoded = decode(&path).unwrap().duration();
            println!("{name}: probed {probed:.4} s in {took:?}, decoded {decoded:.4} s");
            assert!((probed - decoded).abs() < 0.010, "{name}: {probed} vs {decoded}");
            assert!(took.as_millis() < 200, "{name}: probing took {took:?}");
        }
        let dir = tempdir("probe");
        let wav = dir.join("half.wav");
        write_wav(&wav, 48_000, 2, 24_000, |_, _| 0.0);
        assert_eq!(probe_duration(&wav).unwrap(), 0.5);
        assert!(probe_duration(dir.join("missing.wav")).is_err());
    }

    fn write_wav(path: &Path, rate: u32, channels: u16, frames: usize, f: impl Fn(usize, u16) -> f32) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..frames {
            for c in 0..channels {
                w.write_sample(f(i, c)).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    #[test]
    fn decodes_wav_and_flac_and_resamples_441_to_48() {
        let dir = tempdir("decode");
        let wav = dir.join("tone.wav");
        let rate = 44_100;
        let frames = rate as usize * 2;
        let tone = |i: usize| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate as f32).sin() * 0.5;
        write_wav(&wav, rate, 1, frames, |i, _| tone(i));

        let native = decode(&wav).unwrap();
        assert_eq!(native.rate(), 44_100);
        assert_eq!(native.frames(), frames);
        assert!((native.samples()[200] - tone(100)).abs() < 1e-6, "mono copied to both sides");

        // FLAC via ffmpeg (if present), checked against the WAV it came from.
        let flac = dir.join("tone.flac");
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&wav)
            .args(["-sample_fmt", "s32"])
            .arg(&flac)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        assert!(ok, "ffmpeg makes the FLAC test file");
        let f = decode(&flac).unwrap();
        assert_eq!(f.frames(), frames);
        let max_err = f.samples().iter().zip(native.samples()).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(max_err < 1e-4, "flac matches wav, err {max_err}");

        let up = decode_to(&wav, 48_000).unwrap();
        assert_eq!(up.rate(), 48_000);
        assert_eq!(up.frames(), 96_000);
        // Same tone, in time: compare against the ideal 1 kHz sine at 48 kHz mid-file.
        let ideal = |i: usize| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin() * 0.5;
        let err = (20_000..70_000).map(|i| (up.samples()[i * 2] - ideal(i)).abs()).fold(0f32, f32::max);
        println!("resample 44.1k -> 48k: max error vs ideal sine {err:.5}");
        assert!(err < 0.01, "resampled tone is in time and in tune, err {err}");
    }

    #[test]
    fn damaged_mp3_decodes_like_ffmpeg_and_garbage_is_an_error() {
        let dir = tempdir("damaged");
        let src = media("t1-001-suno.mp3");
        let mut bytes = std::fs::read(&src).unwrap();
        // Scribble over 4 KB in the middle (several frames' data).
        let mid = bytes.len() / 2;
        for (i, b) in bytes[mid..mid + 4096].iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37) ^ 0x5a;
        }
        let damaged = dir.join("damaged.mp3");
        std::fs::write(&damaged, &bytes).unwrap();
        let good = decode(&src).unwrap();
        let bad = decode(&damaged).unwrap();
        // MP3 timestamps only count frames, so frames the demuxer skips while resyncing past
        // damage are lost for good; ffmpeg loses them too. Check we match ffmpeg, not better.
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&damaged)
            .args(["-f", "f32le", "-ac", "2", "-"])
            .output()
            .expect("ffmpeg runs");
        let ff = out.stdout.len() as f64 / 8.0 / 48_000.0;
        println!(
            "damaged mp3: ns-audio {:.4} s, ffmpeg {ff:.4} s, undamaged {:.4} s",
            bad.duration(),
            good.duration()
        );
        assert!((bad.duration() - ff).abs() < 0.030, "same loss as ffmpeg");
        assert!(bad.duration() < good.duration());

        let junk = dir.join("junk.mp3");
        std::fs::write(&junk, vec![0x5au8; 50_000]).unwrap();
        assert!(decode(&junk).is_err());
    }

    /// A test's scratch folder, deleted when the test ends (pass or fail).
    /// `/tmp` is held in RAM here, and the render tests write ~290 MB a run.
    pub struct TempDir(PathBuf);

    impl std::ops::Deref for TempDir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl AsRef<Path> for TempDir {
        fn as_ref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn tempdir(tag: &str) -> TempDir {
        let d = std::env::temp_dir().join(format!("ns-audio-test-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        TempDir(d)
    }
}
