//! EBU R128 loudness (the `ebur128` crate) and normalising to a target.

use std::path::Path;

use ebur128::{EbuR128, Mode};

use crate::{AudioBuffer, Error, Result};

/// Loudness of a file or buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    /// EBU R128 integrated loudness in LUFS (`-inf` for silence).
    pub integrated_lufs: f64,
    /// True peak (4× oversampled), dBTP, the louder channel.
    pub true_peak_dbtp: f64,
    /// Highest absolute sample, dBFS.
    pub sample_peak_dbfs: f64,
}

/// What a mixdown is normalised to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoudnessTarget {
    /// Target integrated loudness, LUFS (streaming services use about -14).
    pub lufs: f64,
    /// The true peak may not go above this, dBTP (-1 is the usual ceiling).
    pub true_peak_ceiling_dbtp: f64,
    /// When the target needs more gain than the ceiling allows: `true` limits the peaks so the
    /// target is still reached; `false` stops the gain at the ceiling (quieter than the target).
    pub limiter: bool,
}

impl Default for LoudnessTarget {
    /// -14 LUFS, -1 dBTP, limiter on.
    fn default() -> Self {
        LoudnessTarget { lufs: -14.0, true_peak_ceiling_dbtp: -1.0, limiter: true }
    }
}

/// Measure a file (decoded at its own rate).
pub fn measure(path: impl AsRef<Path>) -> Result<Loudness> {
    measure_buffer(&crate::decode(path)?)
}

/// Measure decoded audio.
pub fn measure_buffer(buf: &AudioBuffer) -> Result<Loudness> {
    measure_samples(buf.samples(), buf.rate())
}

pub(crate) fn measure_samples(stereo: &[f32], rate: u32) -> Result<Loudness> {
    let err = |e: ebur128::Error| Error::Loudness(format!("{e:?}"));
    let mut m = EbuR128::new(2, rate, Mode::I | Mode::TRUE_PEAK | Mode::SAMPLE_PEAK).map_err(err)?;
    m.add_frames_f32(stereo).map_err(err)?;
    let tp = m.true_peak(0).map_err(err)?.max(m.true_peak(1).map_err(err)?);
    let sp = m.sample_peak(0).map_err(err)?.max(m.sample_peak(1).map_err(err)?);
    Ok(Loudness {
        integrated_lufs: m.loudness_global().map_err(err)?,
        true_peak_dbtp: 20.0 * tp.log10(),
        sample_peak_dbfs: 20.0 * sp.log10(),
    })
}

/// EBU R128 short-term loudness (LUFS, a 3 s window) of `buf` from `start`
/// seconds. None when the buffer doesn't hold the whole window, or it's silent.
pub fn short_term(buf: &AudioBuffer, start: f64) -> Option<f64> {
    const WINDOW: f64 = 3.0;
    if !start.is_finite() || start < 0.0 || start + WINDOW > buf.duration() + 1e-9 {
        return None;
    }
    let rate = buf.rate();
    let first = (start * rate as f64).round() as usize;
    let frames = (WINDOW * rate as f64).round() as usize;
    let samples = buf.samples();
    let end = ((first + frames) * 2).min(samples.len());
    let mut m = EbuR128::new(2, rate, Mode::S).ok()?;
    m.add_frames_f32(&samples[first * 2..end]).ok()?;
    m.loudness_shortterm().ok().filter(|lufs| lufs.is_finite())
}

/// The gain (dB) that brings `measured` to `target` without the true peak passing the ceiling,
/// and whether the ceiling is what limited it. Silence gets 0 dB.
pub(crate) fn normalising_gain(measured: &Loudness, target: &LoudnessTarget) -> (f64, bool) {
    if !measured.integrated_lufs.is_finite() {
        return (0.0, false);
    }
    let want = target.lufs - measured.integrated_lufs;
    let room = target.true_peak_ceiling_dbtp - measured.true_peak_dbtp;
    if measured.true_peak_dbtp.is_finite() && want > room {
        (room, true)
    } else {
        (want, false)
    }
}

/// What [`normalise`] did.
pub(crate) struct Normalised {
    pub gain_db: f64,
    pub ceiling_limited: bool,
    pub limiter_max_reduction_db: f64,
}

/// Bring interleaved stereo `samples` to `target` in place.
///
/// If plain gain would push the true peak over the ceiling: with `target.limiter` on, a
/// look-ahead peak limiter holds the peaks while the gain reaches the target (repeated until
/// both the loudness, within 0.05 LU, and the true peak hold); with it off, the gain stops at
/// the ceiling and `ceiling_limited` is set.
pub(crate) fn normalise(samples: &mut [f32], rate: u32, measured: &Loudness, target: &LoudnessTarget) -> Result<Normalised> {
    let (plain, limited) = normalising_gain(measured, target);
    if !limited || !target.limiter {
        apply_gain(samples, plain);
        return Ok(Normalised { gain_db: plain, ceiling_limited: limited, limiter_max_reduction_db: 0.0 });
    }
    let original = samples.to_vec();
    let ceiling = target.true_peak_ceiling_dbtp;
    let mut gain = target.lufs - measured.integrated_lufs;
    // The limiter works on sample peaks; true peaks between samples can be a little higher,
    // so it aims this far under the ceiling (raised if the true peak still gets over).
    let mut margin = 0.3;
    let mut reduction = 0.0;
    let mut output = *measured;
    // The gain actually in `samples` (`gain` may already hold the next pass's guess).
    let mut applied = gain;
    for _ in 0..8 {
        samples.copy_from_slice(&original);
        apply_gain(samples, gain);
        applied = gain;
        reduction = limit(samples, rate, ceiling - margin);
        output = measure_samples(samples, rate)?;
        if output.true_peak_dbtp > ceiling {
            margin += output.true_peak_dbtp - ceiling + 0.05;
            continue;
        }
        if (output.integrated_lufs - target.lufs).abs() > 0.05 {
            gain += target.lufs - output.integrated_lufs;
            continue;
        }
        break;
    }
    let mut trimmed = false;
    if output.true_peak_dbtp > ceiling {
        // Never leave the ceiling broken: trim whatever is left with plain gain. The file then
        // sits under the target, which the report flags.
        let trim = ceiling - output.true_peak_dbtp;
        apply_gain(samples, trim);
        applied += trim;
        trimmed = true;
    }
    Ok(Normalised { gain_db: applied, ceiling_limited: trimmed, limiter_max_reduction_db: reduction })
}

fn apply_gain(samples: &mut [f32], db: f64) {
    if db != 0.0 {
        let g = 10f64.powf(db / 20.0) as f32;
        samples.iter_mut().for_each(|s| *s *= g);
    }
}

/// Offline look-ahead peak limiter on interleaved stereo (both channels share one gain).
/// Holds every sample at or below `threshold_dbfs`; gain reduction ramps in over up to 5 ms
/// before a peak (20 dB per 5 ms) and recovers at 10 dB per 200 ms. Returns the largest gain
/// reduction in dB.
pub(crate) fn limit(samples: &mut [f32], rate: u32, threshold_dbfs: f64) -> f64 {
    let thr = 10f64.powf(threshold_dbfs / 20.0) as f32;
    let frames = samples.len() / 2;
    let attack = (20.0 / (0.005 * rate as f64)) as f32;
    let release = (10.0 / (0.200 * rate as f64)) as f32;
    // Needed gain per frame, dB (0 = none), then the attack ramp backwards from each peak.
    let mut g: Vec<f32> = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|f| {
            let p = f[0].abs().max(f[1].abs());
            if p > thr { 20.0 * (thr / p).log10() } else { 0.0 }
        })
        .collect();
    for n in (0..frames.saturating_sub(1)).rev() {
        g[n] = g[n].min(g[n + 1] + attack);
    }
    // Release forwards.
    for n in 1..frames {
        g[n] = g[n].min(g[n - 1] + release);
    }
    let mut most = 0f32;
    for (f, &db) in samples.as_chunks_mut::<2>().0.iter_mut().zip(&g) {
        if db < 0.0 {
            let lin = 10f32.powf(db / 20.0);
            f[0] = (f[0] * lin).clamp(-thr, thr);
            f[1] = (f[1] * lin).clamp(-thr, thr);
            most = most.min(db);
        }
    }
    -(most as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_sine_at_minus_20_dbfs_reads_minus_20_lufs() {
        // EBU Tech 3341 test 1: a 1 kHz stereo sine at -23 dBFS reads -23 LUFS. So -20 → -20.
        let rate = 48_000;
        let amp = 10f32.powf(-20.0 / 20.0);
        let s: Vec<f32> = (0..rate * 5).flat_map(|i| {
            let v = (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate as f32).sin() * amp;
            [v, v]
        }).collect();
        let l = measure_samples(&s, rate).unwrap();
        println!("{l:?}");
        assert!((l.integrated_lufs - (-20.0)).abs() < 0.1, "{}", l.integrated_lufs);
        assert!((l.true_peak_dbtp - (-20.0)).abs() < 0.1);
        assert!((l.sample_peak_dbfs - (-20.0)).abs() < 0.01);
    }

    #[test]
    fn ceiling_limits_gain() {
        let m = Loudness { integrated_lufs: -20.0, true_peak_dbtp: -3.0, sample_peak_dbfs: -3.0 };
        let (g, lim) = normalising_gain(&m, &LoudnessTarget::default());
        assert_eq!((g, lim), (2.0, true));
        let m = Loudness { integrated_lufs: -9.0, true_peak_dbtp: 0.5, sample_peak_dbfs: 0.0 };
        assert_eq!(normalising_gain(&m, &LoudnessTarget::default()), (-5.0, false));
    }
}
