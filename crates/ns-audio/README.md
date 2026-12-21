# ns-audio

Audio engine for Delve's explainer kit: decode, playback, mixing, waveform peaks, loudness. A standalone library with no UI and no network.

## API

Everything is re-exported from the crate root (`ns_audio::...`). `cargo doc -p ns-audio --open` has the full docs.

### Decode

| Item | What it does |
|---|---|
| `decode(path) -> Result<AudioBuffer>` | MP3, WAV or FLAC at the file's own rate. Gapless (MP3 encoder delay and padding trimmed). Packets are placed by timestamp, so one that fails to decode becomes silence and later audio stays on the beat. A file where nothing decodes is an error. Limit: in a damaged MP3, frames the demuxer skips are lost (as in ffmpeg); check the duration against Suno's to catch a bad download. |
| `decode_to(path, rate) -> Result<AudioBuffer>` | The same, resampled to `rate` (rubato FFT resampler, delay trimmed). |
| `probe_duration(path) -> Result<f64>` | The file's length in seconds without decoding: it walks the packets' timestamps (about 1 ms for a song). The header's frame count is wrong for MP3s without a Xing header (a stem read 927 s against its real 226.8 s), so this doesn't trust it. Within 10 ms of the decoded length (tested). |
| `AudioBuffer` | Interleaved f32 stereo, shared read-only (`Arc<[f32]>`); clone is cheap. `rate()`, `frames()`, `duration()`, `samples()`, `resampled(rate)`, `from_interleaved(rate, channels, &[f32])`, `from_stereo(rate, Vec<f32>)`. Mono is copied to both sides; past two channels, the first two are kept. |

### Peaks

| Item | What it does |
|---|---|
| `Peaks::load_or_build(audio, cache_dir) -> Result<Peaks>` | Reads `<cache_dir>/<hash>.nspeaks` if it matches the file, else decodes, builds and writes it (atomically). The hash is of the file's bytes, so an edited file gets a new cache. A damaged cache is rebuilt. |
| `Peaks::from_buffer(&AudioBuffer)` | Build without a cache. |
| `peaks.columns(t0, t1, n) -> Vec<Peak>` | `n` columns over source seconds `t0..t1`; `Peak { min, max, rms }`. Picks the coarsest level whose block fits a column. Columns outside the audio are zero. |
| `peaks.duration()`, `peaks.rate()`, `Peaks::cache_file(audio, dir)` | |
| `PEAK_BLOCK_SIZES` | `[64, 256, 1024, 4096, 16384, 65536]` frames per peak. Both channels are folded into one waveform. |

Below 64 frames per pixel, columns repeat the finest block: draw samples from the decoded `AudioBuffer` instead. The song's cache is 2.6 MB, builds in about 0.3 s, loads in 1.5 ms, and 2000 columns take about 35 µs.

### Engine (live playback)

| Item | What it does |
|---|---|
| `Engine::new() -> Result<Engine>` | Opens the default output device at its default rate and starts a silent stream. |
| `Engine::offline(rate)` + `engine.pull(&mut [f32])` | The same engine with no device: pull interleaved stereo as the audio callback would. For tests and tools. |
| `engine.sample_rate()` | Decode clips to this rate. |
| `add_track() -> Result<TrackId>`, `remove_track(id)` | Up to `MAX_TRACKS` (128). Ids are reused after removal. |
| `set_clips(id, Vec<Clip>) -> Result<()>` | Replaces a track's clips. **While playing it crossfades from the old clips to the new over `TAKE_SWAP_FRAMES` (480, 10 ms) without stopping: this is the up/down take swap.** A swap that arrives mid-crossfade waits for it to finish; a newer one replaces it, so fast key repeat plays only the last take. A track that had no clips fades in. Refuses audio at another rate. |
| `maintain()` | Call once per UI frame: frees clip lists the audio thread is done with and sends commands still waiting for queue space. |
| `set_gain_db(id, db)`, `set_mute(id, bool)`, `set_solo(id, bool)` | Ramped over 256 frames. While any track is soloed only soloed tracks play; mute beats solo. |
| `play()`, `pause()`, `seek(t)`, `set_loop(Option<(t0, t1)>)` | Play, pause and seek-while-playing fade over `DECLICK_FRAMES` (128, 2.7 ms) so they don't click. The loop jumps from `t1` to `t0` sample-exactly; starting after `t1` plays on. |
| `position() -> f64` | Playhead in song seconds (see below). |
| `is_playing()`, `loop_range()` | What was last asked for (answers at once). |
| `stats() -> EngineStats` | Callbacks, xruns, stream errors, timing gaps, buffer size, latency. |

`Clip { audio, start, source_in, source_out, fade_in, fade_out, fade_shape, gain_db, muted }`, all times in seconds; `Clip::new(audio, start)` is the whole file. `clip.end()` is its song end time.

**Fades:** `FadeShape::EqualPower` (default, `sin(x·π/2)`) or `FadeShape::Linear`. For frame `n` of a clip `len` frames long, the fade in is `shape(n / fade_in)` and the fade out is `shape((len − n) / fade_out)`. Overlapping fades are scaled down to fit. Take swaps always crossfade equal-power, since two takes are unrelated audio.

**Solo and mute live on tracks.** Clips have their own gain and a `muted` flag, not solo.

### Offline render and loudness

| Item | What it does |
|---|---|
| `render_buffer(&MixSpec) -> Result<AudioBuffer>` | The mix as samples, through the same mixer the engine plays. |
| `render(&MixSpec, out_wav, Option<LoudnessTarget>) -> Result<RenderReport>` | The mixdown to WAV (`MixSpec.format`: `WavFormat::Float32` default, or `Int24`), optionally normalised. |
| `render_with(&MixSpec, out_wav, Option<LoudnessTarget>, &mut dyn FnMut(RenderStage, f32) -> bool)` | `render` with progress: it's told the stage (`Mixing`, `Measuring`, `Normalising`, `Writing`) and how far along (0–1), and stops with `Error::Cancelled` when the callback answers `false`, removing the half-written file. `render_buffer_with` is the same for `render_buffer`. An export with a progress bar uses it. |
| `measure(path)`, `measure_buffer(&AudioBuffer) -> Result<Loudness>` | EBU R128 integrated loudness (LUFS), true peak (dBTP, 4× oversampled), sample peak (dBFS). |
| `MixSpec { sample_rate, tracks: Vec<TrackSpec>, start, end, format }` | `MixSpec::new(rate)`; `end: None` = the end of the last clip. `TrackSpec { clips, gain_db, mute, solo }`. |
| `LoudnessTarget { lufs, true_peak_ceiling_dbtp, limiter }` | Default −14 LUFS, −1 dBTP, limiter on. |
| `RenderReport` | `measured` (before), `applied_gain_db`, `limiter_max_reduction_db`, `ceiling_limited`, `output` (re-measured from the samples as written), `clipped_samples` (24-bit only), `frames`. |

**Normalising:** a gain change. If that gain would push the true peak over the ceiling, an offline look-ahead peak limiter (20 dB per 5 ms attack, 10 dB per 200 ms release, both channels linked) holds the peaks, and the gain is re-tuned until the output is within 0.05 LU of the target and under the ceiling. With `limiter: false`, the gain stops at the ceiling and `ceiling_limited` is set.

Helpers: `db_to_gain`, `gain_to_db`.

## Threads and real-time safety

- The UI thread owns `Engine`. It turns clips into frames, allocates, and sends commands through a wait-free `rtrb` queue (1024 slots; a UI-side backlog means a full queue never drops a command).
- The audio thread (the cpal callback) owns the mixer. It applies commands at the start of each buffer and renders. It never allocates, frees, locks, logs or does I/O. A test with a counting allocator proves the render and command paths allocate and free nothing.
- Replaced clip lists go back to the UI through a second queue. They are freed by `engine.maintain()`, which the UI calls once per frame (every setter also calls it). After a take swap, this is what frees the old take's audio.
- The playhead comes back through a seqlock of atomics: one writer, readers never block it.

## The playhead

Each callback publishes "frame F reaches the speaker at instant T". T is the wall clock at the callback plus cpal's playback-minus-callback latency.

`position()` extrapolates from that with the wall clock. It wraps into the loop and smooths with a 100 ms time constant (jumps over 30 ms snap). It never steps back while playing, except at a loop wrap or seek. After `play`, `pause` or `seek` it shows the requested spot until the audio thread has applied it. An offline engine returns the rendered position exactly.

On this desktop (PipeWire through ALSA, 48 kHz, 512-frame buffers) latency reads about 43 ms and the playhead keeps real time to 0.01%.

## Tests

`cargo test -p ns-audio`. Set `NS_AUDIO_TEST_DIR` to a folder containing test MP3 files (`t1-001-suno.mp3`, `t1-001-vocals.mp3`) with `ffmpeg`/`ffprobe` on `PATH`. They play no sound: the live test opens the default device and plays silence for about 1.25 s.

`cargo test -p ns-audio -- --ignored audible` plays 5 s of the song at −12 dB on the default device. Run it by hand only.

## Not done here

- **Heard on a real device:** the audible test exists; Bluetooth headphones report their own latency through PipeWire, so verify the playhead against real output on target hardware.
- **Device changes:** a lost or changed device is counted in `stats().stream_errors`, but the engine doesn't reopen itself yet.
- **Streaming decode:** files are decoded whole into RAM (a 3:47 song is 87 MB of f32 stereo). That's fine for v1's songs and stems. 24 long stems would want streaming or f16 later.
