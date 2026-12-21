//! Multi-resolution waveform peaks, cached on disk per audio file.
//!
//! Like REAPER's `.reapeaks` and Audacity's summary files: min, max and RMS per block, at
//! several block sizes, each level built from the one below. Both channels are folded together
//! (min and max over L and R, RMS over both), since the timeline draws one waveform per clip.
//!
//! Cache file: `<cache_dir>/<hash>.nspeaks`, where `hash` is a 64-bit hash of the audio file's
//! bytes. A changed file gets a new name, so a stale cache is never read. Format (little-endian):
//! magic `NSPEAKS1`, u64 hash, u64 file length, u32 sample rate, u64 frames, u32 level count,
//! then per level u32 block size, u64 count, and `count` × (f32 min, f32 max, f32 rms).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::decode::decode_bytes;
use crate::{AudioBuffer, Error, Result};

/// Block sizes (frames per peak) of the levels, finest first. 64 frames is 750 peaks per second
/// at 48 kHz; 65,536 is about one per 1.4 s.
pub const PEAK_BLOCK_SIZES: [u32; 6] = [64, 256, 1024, 4096, 16_384, 65_536];

const MAGIC: &[u8; 8] = b"NSPEAKS1";

/// One waveform column: the lowest and highest sample and the RMS level, all in -1..1 units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Peak {
    pub min: f32,
    pub max: f32,
    pub rms: f32,
}

struct Level {
    block: u32,
    data: Vec<Peak>,
}

/// The peak cache of one audio file.
pub struct Peaks {
    rate: u32,
    frames: u64,
    levels: Vec<Level>,
}

impl Peaks {
    /// Load the cache for `audio` from `cache_dir`, or build it (decoding the file) and save it.
    /// The cache is keyed by a hash of the file's bytes, so an edited file is rebuilt.
    pub fn load_or_build(audio: impl AsRef<Path>, cache_dir: impl AsRef<Path>) -> Result<Peaks> {
        let audio = audio.as_ref();
        let bytes = fs::read(audio)?;
        let hash = hash_bytes(&bytes);
        let len = bytes.len() as u64;
        let path = cache_path(cache_dir.as_ref(), hash);
        if let Ok(data) = fs::read(&path) {
            if let Ok(p) = Peaks::parse(&data, hash, len) {
                return Ok(p);
            }
        }
        let buf = decode_bytes(bytes, audio.extension().and_then(|e| e.to_str()))?;
        let peaks = Peaks::from_buffer(&buf);
        fs::create_dir_all(cache_dir.as_ref())?;
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(&peaks.serialize(hash, len))?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &path)?;
        Ok(peaks)
    }

    /// The cache file `load_or_build` uses for `audio` in `cache_dir`.
    pub fn cache_file(audio: impl AsRef<Path>, cache_dir: impl AsRef<Path>) -> Result<PathBuf> {
        let bytes = fs::read(audio)?;
        Ok(cache_path(cache_dir.as_ref(), hash_bytes(&bytes)))
    }

    /// Build peaks from decoded audio (no cache).
    pub fn from_buffer(buf: &AudioBuffer) -> Peaks {
        let s = buf.samples();
        let frames = buf.frames();
        let b0 = PEAK_BLOCK_SIZES[0] as usize;
        let mut first = Vec::with_capacity(frames.div_ceil(b0));
        for block in s.chunks(b0 * 2) {
            let (mut lo, mut hi, mut sq) = (f32::MAX, f32::MIN, 0f64);
            for &v in block {
                lo = lo.min(v);
                hi = hi.max(v);
                sq += (v as f64) * (v as f64);
            }
            first.push(Peak { min: lo, max: hi, rms: (sq / block.len() as f64).sqrt() as f32 });
        }
        let mut levels = vec![Level { block: PEAK_BLOCK_SIZES[0], data: first }];
        for &block in &PEAK_BLOCK_SIZES[1..] {
            let below = levels.last().expect("first level");
            let factor = (block / below.block) as usize;
            let data = below
                .data
                .chunks(factor)
                .enumerate()
                .map(|(j, group)| {
                    let first_block = j * factor;
                    combine(group.iter().enumerate().map(|(k, p)| {
                        (*p, block_frames(first_block + k, below.block, frames as u64))
                    }))
                })
                .collect();
            levels.push(Level { block, data });
        }
        Peaks { rate: buf.rate(), frames: frames as u64, levels }
    }

    /// Length of the audio in seconds.
    pub fn duration(&self) -> f64 {
        self.frames as f64 / self.rate as f64
    }

    /// Sample rate of the audio the peaks were built from.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// `n` columns covering source time `t0..t1` (seconds), for drawing one per pixel.
    ///
    /// Uses the coarsest level whose block still fits in a column, so it costs a few blocks per
    /// column at any zoom. Column edges snap outward to that level's blocks. Columns past the
    /// end of the audio are zero. When zoomed in beyond 64 frames per column, neighbouring
    /// columns repeat the same finest block; draw samples from the decoded audio instead.
    pub fn columns(&self, t0: f64, t1: f64, n: usize) -> Vec<Peak> {
        if n == 0 || t1 <= t0 {
            return vec![Peak::default(); n];
        }
        let r = self.rate as f64;
        let spc = (t1 - t0) * r / n as f64;
        let level = self.level_for(spc);
        let b = level.block as f64;
        (0..n)
            .map(|i| {
                let a = t0 * r + i as f64 * spc;
                let z = a + spc;
                if z <= 0.0 || a >= self.frames as f64 {
                    return Peak::default();
                }
                let j0 = (a.max(0.0) / b).floor() as usize;
                if j0 >= level.data.len() {
                    return Peak::default();
                }
                let j1 = ((z / b).ceil() as usize).clamp(j0 + 1, level.data.len());
                combine((j0..j1).map(|j| (level.data[j], block_frames(j, level.block, self.frames))))
            })
            .collect()
    }

    fn level_for(&self, samples_per_column: f64) -> &Level {
        self.levels
            .iter()
            .rev()
            .find(|l| l.block as f64 <= samples_per_column)
            .unwrap_or(&self.levels[0])
    }

    fn serialize(&self, hash: u64, len: u64) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&hash.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&self.rate.to_le_bytes());
        out.extend_from_slice(&self.frames.to_le_bytes());
        out.extend_from_slice(&(self.levels.len() as u32).to_le_bytes());
        for l in &self.levels {
            out.extend_from_slice(&l.block.to_le_bytes());
            out.extend_from_slice(&(l.data.len() as u64).to_le_bytes());
            for p in &l.data {
                out.extend_from_slice(&p.min.to_le_bytes());
                out.extend_from_slice(&p.max.to_le_bytes());
                out.extend_from_slice(&p.rms.to_le_bytes());
            }
        }
        out
    }

    fn parse(data: &[u8], hash: u64, len: u64) -> Result<Peaks> {
        let mut r = Reader { data, pos: 0 };
        if r.take(8)? != MAGIC || r.u64()? != hash || r.u64()? != len {
            return Err(Error::BadPeakCache);
        }
        let rate = r.u32()?;
        let frames = r.u64()?;
        let count = r.u32()? as usize;
        if count != PEAK_BLOCK_SIZES.len() || rate == 0 {
            return Err(Error::BadPeakCache);
        }
        let mut levels = Vec::with_capacity(count);
        for &want in &PEAK_BLOCK_SIZES {
            let block = r.u32()?;
            let n = r.u64()? as usize;
            if block != want || n != (frames as usize).div_ceil(block as usize) {
                return Err(Error::BadPeakCache);
            }
            let raw = r.take(n.checked_mul(12).ok_or(Error::BadPeakCache)?)?;
            let f = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            let data = raw.as_chunks::<12>().0.iter().map(|c| Peak { min: f(&c[0..4]), max: f(&c[4..8]), rms: f(&c[8..12]) }).collect();
            levels.push(Level { block, data });
        }
        if r.pos != data.len() {
            return Err(Error::BadPeakCache);
        }
        Ok(Peaks { rate, frames, levels })
    }
}

/// Frames in block `j` of size `block` (the last block may be short).
fn block_frames(j: usize, block: u32, frames: u64) -> u64 {
    let start = j as u64 * block as u64;
    (frames.saturating_sub(start)).min(block as u64)
}

/// Merge blocks: min of mins, max of maxes, frame-weighted RMS.
fn combine(blocks: impl Iterator<Item = (Peak, u64)>) -> Peak {
    let (mut lo, mut hi, mut sq, mut n) = (f32::MAX, f32::MIN, 0f64, 0u64);
    for (p, frames) in blocks {
        lo = lo.min(p.min);
        hi = hi.max(p.max);
        sq += (p.rms as f64).powi(2) * frames as f64;
        n += frames;
    }
    if n == 0 {
        return Peak::default();
    }
    Peak { min: lo, max: hi, rms: (sq / n as f64).sqrt() as f32 }
}

fn cache_path(dir: &Path, hash: u64) -> PathBuf {
    dir.join(format!("{hash:016x}.nspeaks"))
}

/// 64-bit FNV-1a over 8-byte words (and the tail bytes). Not cryptographic; it only has to
/// notice that a file changed.
fn hash_bytes(bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64;
    let (words, tail) = bytes.as_chunks::<8>();
    for w in words {
        h = (h ^ u64::from_le_bytes(*w)).wrapping_mul(PRIME);
    }
    for &b in tail {
        h = (h ^ b as u64).wrapping_mul(PRIME);
    }
    h
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len()).ok_or(Error::BadPeakCache)?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4 bytes")))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::{media, tempdir};

    /// Brute force over the raw samples of the frames `columns` claims to cover.
    fn brute(buf: &AudioBuffer, f0: usize, f1: usize) -> Peak {
        let s = &buf.samples()[f0 * 2..f1 * 2];
        let (lo, hi) = s.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        let rms = (s.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / s.len() as f64).sqrt() as f32;
        Peak { min: lo, max: hi, rms }
    }

    fn check_against_brute(p: &Peaks, buf: &AudioBuffer, t0: f64, t1: f64, n: usize) -> f32 {
        let cols = p.columns(t0, t1, n);
        let r = buf.rate() as f64;
        let spc = (t1 - t0) * r / n as f64;
        let b = p.level_for(spc).block as usize;
        let mut worst = 0f32;
        for (i, c) in cols.iter().enumerate() {
            let a = t0 * r + i as f64 * spc;
            let z = a + spc;
            let j0 = (a.max(0.0) / b as f64).floor() as usize;
            let j1 = ((z / b as f64).ceil() as usize).max(j0 + 1);
            let f0 = j0 * b;
            let f1 = (j1 * b).min(buf.frames());
            if f0 >= f1 {
                assert_eq!(*c, Peak::default());
                continue;
            }
            let want = brute(buf, f0, f1);
            assert_eq!(c.min, want.min, "min, column {i}");
            assert_eq!(c.max, want.max, "max, column {i}");
            worst = worst.max((c.rms - want.rms).abs());
        }
        worst
    }

    #[test]
    fn peaks_match_brute_force_scan_at_every_level() {
        let path = media("t1-001-suno.mp3");
        let buf = crate::decode(&path).unwrap();
        let p = Peaks::from_buffer(&buf);
        let d = buf.duration();
        // Whole song at 1200 px, a 10 s window, a 0.5 s window, a sliver at the very end.
        let mut worst = 0f32;
        for (t0, t1, n) in [(0.0, d, 1200), (60.0, 70.0, 1500), (100.0, 100.5, 900), (d - 0.2, d + 0.3, 400), (0.0, d, 7)] {
            worst = worst.max(check_against_brute(&p, &buf, t0, t1, n));
        }
        println!("peaks: worst RMS error vs brute force {worst:e}");
        assert!(worst < 1e-5);
        assert!((p.duration() - d).abs() < 1e-9);
    }

    #[test]
    fn empty_audio_gives_empty_columns() {
        let p = Peaks::from_buffer(&AudioBuffer::from_stereo(48_000, Vec::new()));
        assert_eq!(p.duration(), 0.0);
        assert_eq!(p.columns(-1.0, 1.0, 10), vec![Peak::default(); 10]);
        assert_eq!(p.columns(0.0, 0.0, 3), vec![Peak::default(); 3]);
    }

    #[test]
    fn cache_is_written_reused_and_rebuilt_when_file_changes() {
        let dir = tempdir("peaks");
        let cache = dir.join("cache");
        let audio = dir.join("tone.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let write = |amp: f32| {
            let mut w = hound::WavWriter::create(&audio, spec).unwrap();
            for i in 0..100_000 {
                let v = ((i as f32 * 0.01).sin() * amp * 32767.0) as i16;
                w.write_sample(v).unwrap();
                w.write_sample(-v).unwrap();
            }
            w.finalize().unwrap();
        };
        write(0.5);
        let built = Peaks::load_or_build(&audio, &cache).unwrap();
        let file = Peaks::cache_file(&audio, &cache).unwrap();
        assert!(file.exists());
        let stamp = fs::metadata(&file).unwrap().modified().unwrap();
        let again = Peaks::load_or_build(&audio, &cache).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), stamp, "reused, not rewritten");
        assert_eq!(built.columns(0.0, 2.0, 50), again.columns(0.0, 2.0, 50));
        assert!((again.columns(0.0, 2.0, 1)[0].max - 0.5).abs() < 0.01);

        write(0.25);
        let changed = Peaks::load_or_build(&audio, &cache).unwrap();
        assert_ne!(Peaks::cache_file(&audio, &cache).unwrap(), file, "new hash, new file");
        assert!((changed.columns(0.0, 2.0, 1)[0].max - 0.25).abs() < 0.01);

        // A damaged cache is rebuilt, not trusted.
        let f2 = Peaks::cache_file(&audio, &cache).unwrap();
        fs::write(&f2, b"NSPEAKS1garbage").unwrap();
        let fixed = Peaks::load_or_build(&audio, &cache).unwrap();
        assert!((fixed.columns(0.0, 2.0, 1)[0].max - 0.25).abs() < 0.01);
    }

    #[test]
    fn song_cache_round_trip() {
        let dir = tempdir("peaks-song");
        let path = media("t1-001-suno.mp3");
        let t = std::time::Instant::now();
        let built = Peaks::load_or_build(&path, &dir).unwrap();
        let build_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let loaded = Peaks::load_or_build(&path, &dir).unwrap();
        let load_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let cols = loaded.columns(0.0, loaded.duration(), 2000);
        let col_us = t.elapsed().as_secs_f64() * 1e6;
        let size = fs::metadata(Peaks::cache_file(&path, &dir).unwrap()).unwrap().len();
        println!("song peaks: build {build_ms:.0} ms, load {load_ms:.1} ms, 2000 columns {col_us:.0} us, cache {} KB", size / 1024);
        assert_eq!(cols, built.columns(0.0, built.duration(), 2000));
    }
}
