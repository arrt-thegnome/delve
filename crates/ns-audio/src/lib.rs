//! Audio for Delve's explainer kit: decode, playback, mixing, waveform peaks, loudness. No UI, no network.
//!
//! The pieces, in the order a UI uses them:
//!
//! - [`decode`] / [`decode_to`] read MP3, WAV or FLAC into an [`AudioBuffer`]: f32 stereo,
//!   shared read-only (`Arc<[f32]>`), resampled to the engine's rate when needed.
//! - [`Peaks::load_or_build`] gives a waveform peak cache per file; [`Peaks::columns`] returns
//!   one `(min, max, rms)` per pixel column at any zoom.
//! - [`Engine`] plays tracks of [`Clip`]s through cpal. The UI thread talks to the real-time
//!   audio thread through a lock-free queue; [`Engine::position`] is the smoothed playhead.
//! - [`render`] / [`render_buffer`] run the same mixer offline to a WAV file (the mixdown),
//!   optionally normalised to a [`LoudnessTarget`]; [`measure`] reports EBU R128 loudness.
//!
//! See `README.md` in this crate for the full API and the design notes.

mod decode;
mod engine;
mod error;
mod loudness;
mod mixer;
mod peaks;
mod render;

pub use decode::{decode, decode_to, probe_duration, AudioBuffer};
pub use engine::{Engine, EngineStats, TrackId, MAX_TRACKS};
pub use error::{Error, Result};
pub use loudness::{measure, measure_buffer, short_term, Loudness, LoudnessTarget};
pub use mixer::{Clip, FadeShape, DECLICK_FRAMES, TAKE_SWAP_FRAMES};
pub use peaks::{Peak, Peaks, PEAK_BLOCK_SIZES};
pub use render::{render, render_buffer, render_buffer_with, render_with, MixSpec, RenderReport, RenderStage, TrackSpec, WavFormat};

/// Crate name, used by the app's version line.
pub const NAME: &str = "ns-audio";

/// Convert decibels to a linear gain factor.
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Convert a linear gain factor to decibels (`-inf` for 0).
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.log10()
}
