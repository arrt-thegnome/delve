use std::fmt;

/// Everything that can go wrong in ns-audio.
#[derive(Debug)]
pub enum Error {
    /// Reading or writing a file failed.
    Io(std::io::Error),
    /// The file could not be decoded (corrupt, or not audio).
    Decode(String),
    /// The format or codec isn't one we read (MP3, WAV, FLAC).
    Unsupported(String),
    /// No output device, or the device refused the stream.
    Device(String),
    /// A clip's audio is at a different rate from the engine or mix.
    RateMismatch { expected: u32, found: u32 },
    /// The engine already holds [`crate::MAX_TRACKS`] tracks.
    TooManyTracks,
    /// The track id isn't (or is no longer) in the engine.
    UnknownTrack,
    /// [`crate::Engine::pull`] was called on a live (cpal) engine.
    NotOffline,
    /// Writing the WAV file failed.
    Wav(String),
    /// Loudness measurement failed.
    Loudness(String),
    /// A peak cache file is damaged (it is rebuilt automatically by `load_or_build`).
    BadPeakCache,
    /// A render was stopped by its progress callback.
    Cancelled,
}

/// Shorthand for `std::result::Result<T, ns_audio::Error>`.
pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Decode(e) => write!(f, "could not decode audio: {e}"),
            Error::Unsupported(e) => write!(f, "unsupported audio: {e}"),
            Error::Device(e) => write!(f, "audio device: {e}"),
            Error::RateMismatch { expected, found } => {
                write!(f, "audio is {found} Hz but the engine runs at {expected} Hz")
            }
            Error::TooManyTracks => write!(f, "too many tracks (max {})", crate::MAX_TRACKS),
            Error::UnknownTrack => write!(f, "unknown track"),
            Error::NotOffline => write!(f, "pull() only works on an offline engine"),
            Error::Wav(e) => write!(f, "WAV write: {e}"),
            Error::Loudness(e) => write!(f, "loudness: {e}"),
            Error::BadPeakCache => write!(f, "damaged peak cache"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<hound::Error> for Error {
    fn from(e: hound::Error) -> Self {
        Error::Wav(e.to_string())
    }
}
