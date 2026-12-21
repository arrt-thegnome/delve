//! Offline render: the engine's mixer run as fast as it can into a buffer or a WAV file.

use std::path::Path;

use crate::loudness::{measure_samples, normalise};
use crate::mixer::{ClipList, ClipRt, Mixer, MAX_BLOCK};
use crate::{db_to_gain, AudioBuffer, Clip, Loudness, LoudnessTarget, Result};

/// The WAV sample format of a mixdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WavFormat {
    /// 24-bit integer PCM (samples past full scale are clipped and counted).
    Int24,
    /// 32-bit float, no clipping. The default.
    #[default]
    Float32,
}

/// One track of a mixdown.
#[derive(Clone, Debug, Default)]
pub struct TrackSpec {
    pub clips: Vec<Clip>,
    pub gain_db: f32,
    pub mute: bool,
    pub solo: bool,
}

/// What to mix down.
#[derive(Clone, Debug)]
pub struct MixSpec {
    /// Output rate; every clip's audio must be at this rate.
    pub sample_rate: u32,
    pub tracks: Vec<TrackSpec>,
    /// Song time to start at (seconds).
    pub start: f64,
    /// Song time to stop at; `None` = the end of the last clip.
    pub end: Option<f64>,
    /// File format for [`render`].
    pub format: WavFormat,
}

impl MixSpec {
    /// An empty mix at `sample_rate`, whole song, float WAV.
    pub fn new(sample_rate: u32) -> Self {
        MixSpec { sample_rate, tracks: Vec::new(), start: 0.0, end: None, format: WavFormat::Float32 }
    }
}

/// What [`render`] did.
#[derive(Clone, Copy, Debug)]
pub struct RenderReport {
    pub frames: usize,
    pub sample_rate: u32,
    /// Loudness of the mix before normalising.
    pub measured: Loudness,
    /// Total gain applied to reach the target (0 without a target). Includes any plain-gain
    /// trim after the limiter, which happens only when `ceiling_limited` is set.
    pub applied_gain_db: f64,
    /// True when the true-peak ceiling, not the loudness target, set the final gain, so the file
    /// is quieter than the target (always possible with the limiter off; with it on, only if
    /// the limiter couldn't hold the true peak).
    pub ceiling_limited: bool,
    /// The limiter's largest gain reduction in dB (0 = the limiter wasn't needed).
    pub limiter_max_reduction_db: f64,
    /// Loudness of the samples as written (re-measured).
    pub output: Loudness,
    /// Samples clipped at full scale (24-bit only).
    pub clipped_samples: u64,
}

/// Render the mix to a buffer, with the same mixer the engine plays through.
pub fn render_buffer(spec: &MixSpec) -> Result<AudioBuffer> {
    render_buffer_with(spec, &mut |_| true)
}

/// [`render_buffer`], telling `progress` how far it is (0 to 1) after each block.
/// `progress` returning false stops it with [`Error::Cancelled`](crate::Error::Cancelled).
pub fn render_buffer_with(spec: &MixSpec, progress: &mut dyn FnMut(f32) -> bool) -> Result<AudioBuffer> {
    let rate = spec.sample_rate;
    let mut mixer = Mixer::new(spec.tracks.len());
    let mut end_frame = 0i64;
    for (i, t) in spec.tracks.iter().enumerate() {
        let rt: Vec<ClipRt> = t.clips.iter().map(|c| c.to_rt(rate)).collect::<Result<_>>()?;
        end_frame = rt.iter().map(ClipRt::end).fold(end_frame, i64::max);
        let list: ClipList = rt.into();
        mixer.setup_track(i, list, db_to_gain(t.gain_db), t.mute, t.solo);
    }
    let start = (spec.start.max(0.0) * rate as f64).round() as i64;
    let end = spec.end.map(|e| (e * rate as f64).round() as i64).unwrap_or(end_frame);
    let frames = (end - start).max(0) as usize;
    let mut out = vec![0f32; frames * 2];
    mixer.start_at(start);
    // Offline there is no audio thread: replaced lists can't occur, but the mixer API wants a
    // place to put them.
    let mut sink = |_g| {};
    let total = out.len().max(1);
    // Asking after every block would cost more than it tells: about 50 times a second of audio.
    const ASK_EVERY: usize = 8;
    for (index, chunk) in out.chunks_mut(MAX_BLOCK * 2).enumerate() {
        mixer.process(chunk, &mut sink);
        if index % ASK_EVERY == ASK_EVERY - 1 && !progress(((index + 1) * MAX_BLOCK * 2).min(total) as f32 / total as f32) {
            return Err(crate::Error::Cancelled);
        }
    }
    if !progress(1.0) {
        return Err(crate::Error::Cancelled);
    }
    Ok(AudioBuffer::from_stereo(rate, out))
}

/// The stages of [`render_with`], for a progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderStage {
    /// Running the mixer; the fraction is how far through the song.
    Mixing,
    /// Measuring the mix's loudness.
    Measuring,
    /// Gain and, if needed, the limiter.
    Normalising,
    /// Writing the WAV file; the fraction is how much is written.
    Writing,
}

/// Render the mix to a WAV file, optionally normalised to `target`, and report the loudness
/// before and after (the "after" is re-measured from the samples as written). Normalising is a
/// gain change, plus a look-ahead peak limiter when the gain alone would push the true peak
/// over the ceiling (see [`LoudnessTarget::limiter`]).
pub fn render(spec: &MixSpec, out_wav: impl AsRef<Path>, target: Option<LoudnessTarget>) -> Result<RenderReport> {
    render_with(spec, out_wav, target, &mut |_, _| true)
}

/// [`render`], telling `progress` the stage and how far through it (0 to 1).
/// `progress` returning false stops it with [`Error::Cancelled`](crate::Error::Cancelled),
/// and a file it had started writing is removed.
pub fn render_with(
    spec: &MixSpec,
    out_wav: impl AsRef<Path>,
    target: Option<LoudnessTarget>,
    progress: &mut dyn FnMut(RenderStage, f32) -> bool,
) -> Result<RenderReport> {
    let out_wav = out_wav.as_ref();
    let buf = render_buffer_with(spec, &mut |done| progress(RenderStage::Mixing, done))?;
    let rate = buf.rate();
    let go_on = |progress: &mut dyn FnMut(RenderStage, f32) -> bool, stage| if progress(stage, 0.0) { Ok(()) } else { Err(crate::Error::Cancelled) };
    go_on(progress, RenderStage::Measuring)?;
    let measured = measure_samples(buf.samples(), rate)?;
    let mut samples = buf.samples().to_vec();
    drop(buf);
    go_on(progress, RenderStage::Normalising)?;
    let (gain_db, limited, reduction) = match &target {
        Some(t) => {
            let n = normalise(&mut samples, rate, &measured, t)?;
            (n.gain_db, n.ceiling_limited, n.limiter_max_reduction_db)
        }
        None => (0.0, false, 0.0),
    };
    go_on(progress, RenderStage::Writing)?;
    let written = write_wav(&mut samples, rate, spec.format, out_wav, progress);
    let clipped = match written {
        Ok(clipped) => clipped,
        Err(error) => {
            let _ = std::fs::remove_file(out_wav);
            return Err(error);
        }
    };
    let output = measure_samples(&samples, rate)?;
    Ok(RenderReport {
        frames: samples.len() / 2,
        sample_rate: rate,
        measured,
        applied_gain_db: gain_db,
        ceiling_limited: limited,
        limiter_max_reduction_db: reduction,
        output,
        clipped_samples: clipped,
    })
}

/// Writes interleaved stereo as a WAV. For 24-bit, the samples are left as
/// written (quantised) and the clipped ones counted. Stops if `progress` says so.
fn write_wav(samples: &mut [f32], rate: u32, format: WavFormat, out: &Path, progress: &mut dyn FnMut(RenderStage, f32) -> bool) -> Result<u64> {
    let total = samples.len().max(1);
    let step = (rate as usize * 2 * 5).max(1); // five seconds of audio between asks
    let mut clipped = 0u64;
    match format {
        WavFormat::Float32 => {
            let ws = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
            let mut w = hound::WavWriter::create(out, ws)?;
            for (index, chunk) in samples.chunks(step).enumerate() {
                for &s in chunk {
                    w.write_sample(s)?;
                }
                if !progress(RenderStage::Writing, ((index + 1) * step).min(total) as f32 / total as f32) {
                    return Err(crate::Error::Cancelled);
                }
            }
            w.finalize()?;
        }
        WavFormat::Int24 => {
            let ws = hound::WavSpec { channels: 2, sample_rate: rate, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::create(out, ws)?;
            const FULL: f32 = 8_388_607.0;
            for (index, chunk) in samples.chunks_mut(step).enumerate() {
                for s in chunk.iter_mut() {
                    if s.abs() > 1.0 {
                        clipped += 1;
                    }
                    let q = (s.clamp(-1.0, 1.0) * FULL).round();
                    *s = q / FULL;
                    w.write_sample(q as i32)?;
                }
                if !progress(RenderStage::Writing, ((index + 1) * step).min(total) as f32 / total as f32) {
                    return Err(crate::Error::Cancelled);
                }
            }
            w.finalize()?;
        }
    }
    Ok(clipped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::{media, tempdir};
    use crate::FadeShape;
    use std::process::Command;

    const RATE: u32 = 48_000;

    fn constant(frames: usize, l: f32, r: f32) -> AudioBuffer {
        AudioBuffer::from_stereo(RATE, (0..frames).flat_map(|_| [l, r]).collect())
    }

    fn track(clips: Vec<Clip>) -> TrackSpec {
        TrackSpec { clips, ..TrackSpec::default() }
    }

    #[test]
    fn fades_follow_their_curves() {
        let src = constant(48_000, 1.0, 0.5);
        let mut c = Clip::new(src, 0.25);
        c.source_in = 0.1;
        c.source_out = 0.6; // 0.5 s = 24000 frames, song 0.25 .. 0.75
        c.fade_in = 0.1; // 4800 frames
        c.fade_out = 0.05; // 2400 frames
        for shape in [FadeShape::EqualPower, FadeShape::Linear] {
            c.fade_shape = shape;
            let mut spec = MixSpec::new(RATE);
            spec.tracks.push(track(vec![c.clone()]));
            spec.end = Some(1.0);
            let out = render_buffer(&spec).unwrap();
            let s = out.samples();
            assert_eq!(out.frames(), 48_000);
            let start = 12_000;
            for f in 0..48_000usize {
                let want = if f < start || f >= start + 24_000 {
                    0.0
                } else {
                    let n = (f - start) as f32;
                    let mut g = 1.0;
                    if n < 4800.0 {
                        g *= shape.gain(n / 4800.0);
                    }
                    let from_end = 24_000.0 - n;
                    if from_end <= 2400.0 {
                        g *= shape.gain(from_end / 2400.0);
                    }
                    g
                };
                assert!((s[f * 2] - want).abs() < 1e-6, "{shape:?} frame {f}: {} vs {want}", s[f * 2]);
                assert!((s[f * 2 + 1] - want * 0.5).abs() < 1e-6);
            }
            // Spot values: halfway through the fade in.
            let mid = s[(start + 2400) * 2];
            let expect = if shape == FadeShape::Linear { 0.5 } else { std::f32::consts::FRAC_1_SQRT_2 };
            assert!((mid - expect).abs() < 1e-6);
        }
    }

    #[test]
    fn gain_mute_and_solo_in_the_mix() {
        let a = constant(4800, 0.5, 0.5);
        let b = constant(4800, 0.25, 0.25);
        let c = constant(4800, 0.125, 0.125);
        let mut spec = MixSpec::new(RATE);
        let mut ca = Clip::new(a, 0.0);
        ca.gain_db = -6.0;
        spec.tracks.push(TrackSpec { clips: vec![ca], gain_db: 6.0, ..Default::default() });
        spec.tracks.push(track(vec![Clip::new(b, 0.0)]));
        spec.tracks.push(track(vec![Clip::new(c, 0.0)]));
        let v = |spec: &MixSpec| render_buffer(spec).unwrap().samples()[1000];
        assert!((v(&spec) - 0.875).abs() < 1e-6, "clip -6 dB and track +6 dB cancel: {}", v(&spec));
        spec.tracks[1].mute = true;
        assert!((v(&spec) - 0.625).abs() < 1e-6);
        spec.tracks[2].solo = true;
        assert!((v(&spec) - 0.125).abs() < 1e-6, "solo: only track 3");
        spec.tracks[1].solo = true; // soloed but muted
        assert!((v(&spec) - 0.125).abs() < 1e-6, "mute wins over solo");
        spec.tracks[2].solo = false;
        spec.tracks[1].mute = false;
        spec.tracks[1].clips[0].muted = true;
        assert!(v(&spec).abs() < 1e-6, "muted clip on the only soloed track");
        spec.tracks[1].solo = false;
        spec.tracks[0].gain_db = 0.0;
        assert!((v(&spec) - (0.5 * db_to_gain(-6.0) + 0.125)).abs() < 1e-6);
    }

    fn ffmpeg_integrated(path: &Path) -> f64 {
        let out = Command::new("ffmpeg")
            .args(["-hide_banner", "-nostats", "-i"])
            .arg(path)
            .args(["-af", "ebur128=peak=true", "-f", "null", "-"])
            .output()
            .expect("ffmpeg runs");
        let text = String::from_utf8_lossy(&out.stderr);
        let summary = text.rsplit("Summary:").next().expect("ebur128 summary");
        let line = summary.lines().find(|l| l.trim_start().starts_with("I:")).expect("I: line");
        line.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    #[test]
    fn mixdown_normalised_to_minus_14_matches_ffmpeg() {
        let dir = tempdir("render");
        let song = crate::decode_to(media("t1-001-suno.mp3"), RATE).unwrap();
        let vocals = crate::decode_to(media("t1-001-vocals.mp3"), RATE).unwrap();
        // 1. The song alone (-16.3 LUFS, peaks near 0 dBTP): reaching -14 / -1 dBTP needs the
        //    limiter. 2. The song with its vocal stem doubled 6 dB under, at -3 dB.
        let mut alone = MixSpec::new(RATE);
        alone.tracks.push(track(vec![Clip::new(song.clone(), 0.0)]));
        let mut doubled = alone.clone();
        doubled.tracks[0].gain_db = -3.0;
        doubled.tracks.push(TrackSpec { clips: vec![Clip::new(vocals, 0.0)], gain_db: -6.0, ..Default::default() });
        let target = LoudnessTarget::default();
        for (name, mut spec) in [("song", alone), ("song+vocals", doubled)] {
            for format in [WavFormat::Float32, WavFormat::Int24] {
                spec.format = format;
                let wav = dir.join(format!("mix-{name}-{format:?}.wav"));
                let rep = render(&spec, &wav, Some(target)).unwrap();
                let ff = ffmpeg_integrated(&wav);
                println!(
                    "{name} {format:?}: measured {:.2} LUFS / {:.2} dBTP; applied {:+.2} dB, limiter {:.2} dB max; \
                     output {:.2} LUFS / {:.2} dBTP; ffmpeg ebur128 I = {ff:.1} LUFS",
                    rep.measured.integrated_lufs, rep.measured.true_peak_dbtp, rep.applied_gain_db,
                    rep.limiter_max_reduction_db, rep.output.integrated_lufs, rep.output.true_peak_dbtp
                );
                assert!(!rep.ceiling_limited);
                assert!((rep.output.integrated_lufs - target.lufs).abs() < 0.5, "ours on target");
                assert!((ff - target.lufs).abs() < 0.5, "ffmpeg agrees it's on target: {ff}");
                assert!((ff - rep.output.integrated_lufs).abs() < 0.2, "we agree with ffmpeg");
                assert!(rep.output.true_peak_dbtp <= target.true_peak_ceiling_dbtp + 0.01);
                assert_eq!(rep.clipped_samples, 0);
                assert!((rep.frames as f64 / RATE as f64 - song.duration()).abs() < 0.02);
            }
        }
        // Measuring the source file directly also agrees with ffmpeg.
        let src = media("t1-001-suno.mp3");
        let ours = crate::measure(&src).unwrap();
        let ff = ffmpeg_integrated(&src);
        println!("song: ns-audio {:.2} LUFS, {:.2} dBTP; ffmpeg {ff:.1} LUFS", ours.integrated_lufs, ours.true_peak_dbtp);
        assert!((ours.integrated_lufs - ff).abs() < 0.2);
    }

    #[test]
    fn quiet_mix_with_a_transient_limiter_on_and_off() {
        // A quiet mix with a big transient: reaching -14 LUFS would pass -1 dBTP.
        let mut v: Vec<f32> = (0..48_000 * 4).flat_map(|i| { let s = (i as f32 * 0.0576).sin() * 0.02; [s, s] }).collect();
        v[100_000] = 0.9;
        v[100_001] = 0.9;
        let mut spec = MixSpec::new(RATE);
        spec.tracks.push(track(vec![Clip::new(AudioBuffer::from_stereo(RATE, v), 0.0)]));
        let dir = tempdir("ceiling");
        let off = LoudnessTarget { limiter: false, ..LoudnessTarget::default() };
        let rep = render(&spec, dir.join("off.wav"), Some(off)).unwrap();
        assert!(rep.ceiling_limited);
        assert_eq!(rep.limiter_max_reduction_db, 0.0);
        assert!((rep.output.true_peak_dbtp - (-1.0)).abs() < 0.05, "{:?}", rep.output);
        assert!(rep.output.integrated_lufs < -14.5);

        let rep = render(&spec, dir.join("on.wav"), Some(LoudnessTarget::default())).unwrap();
        println!("transient: limiter {:.1} dB, output {:?}", rep.limiter_max_reduction_db, rep.output);
        assert!(!rep.ceiling_limited);
        assert!(rep.limiter_max_reduction_db > 1.0);
        assert!(rep.output.true_peak_dbtp <= -1.0 + 1e-6);
        assert!((rep.output.integrated_lufs - (-14.0)).abs() < 0.1);
    }

    #[test]
    fn limiter_holds_samples_under_threshold_and_ramps() {
        let mut v: Vec<f32> = (0..48_000).flat_map(|i| { let s = (i as f32 * 0.05).sin() * 0.5; [s, s] }).collect();
        for k in 20_000..20_050 {
            v[k * 2] *= 1.9;
            v[k * 2 + 1] *= 1.9;
        }
        let red = crate::loudness::limit(&mut v, RATE, -3.0);
        let thr = 10f32.powf(-3.0 / 20.0);
        assert!(v.iter().all(|s| s.abs() <= thr + 1e-6));
        assert!((red - 20.0 * (0.95f64 / thr as f64).log10()).abs() < 0.05, "reduction {red}");
        // Untouched well away from the peak.
        assert!(((v[1000 * 2]) - (1000.0f32 * 0.05).sin() * 0.5).abs() < 1e-7);
    }

    #[test]
    fn render_with_reports_stages_and_a_stop_leaves_no_file() {
        let dir = tempdir("render-with");
        let mut spec = MixSpec::new(RATE);
        spec.tracks.push(track(vec![Clip::new(constant(RATE as usize * 30, 0.1, 0.1), 0.0)]));
        let mut seen = Vec::new();
        let out = dir.join("whole.wav");
        let rep = render_with(&spec, &out, Some(LoudnessTarget::default()), &mut |stage, done| {
            assert!((0.0..=1.0).contains(&done), "{done}");
            if seen.last() != Some(&stage) {
                seen.push(stage);
            }
            true
        })
        .unwrap();
        assert_eq!(seen, [RenderStage::Mixing, RenderStage::Measuring, RenderStage::Normalising, RenderStage::Writing]);
        assert!(out.exists() && rep.frames == RATE as usize * 30);

        // Stopped while mixing, and while writing: an error, and no file either way.
        for stop_at in [RenderStage::Mixing, RenderStage::Writing] {
            let out = dir.join(format!("{stop_at:?}.wav"));
            let result = render_with(&spec, &out, None, &mut |stage, _| stage != stop_at);
            assert!(matches!(result, Err(crate::Error::Cancelled)), "{stop_at:?}: {result:?}");
            assert!(!out.exists(), "{stop_at:?} left a file");
        }
    }
}
