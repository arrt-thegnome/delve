//! The decode thread (one, started on the first picture): the newest size
//! asked for of each file decoded, the older ones skipped, a decoder's
//! panic made that file's failure.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use super::decode::decode;
use super::{Key, Stamp};
use crate::text::Bitmap;

/// A decode's end: the pixels, `Ok(None)` when it was skipped (a newer
/// size of the same file was asked for before it started), or why not.
pub(super) type Outcome = Result<Option<Bitmap>, String>;

/// The newest size asked for of each file: the worker skips the others.
pub(super) type Newest = Arc<Mutex<HashMap<Stamp, Key>>>;

/// The decode thread: files in, pixels (or why not) out.
pub(super) struct Worker {
    pub jobs: Sender<(Key, PathBuf)>,
    pub done: Receiver<(Key, Outcome)>,
}

impl Worker {
    pub(super) fn start(newest: Newest) -> Worker {
        let (jobs, inbox) = channel::<(Key, PathBuf)>();
        let (outbox, done) = channel();
        // It ends when the scene (its sender) goes.
        let _ = std::thread::Builder::new().name("delve-pictures".into()).spawn(move || {
            for (key, path) in inbox {
                let wanted = newest.lock().map(|n| n.get(&key.0) == Some(&key)).unwrap_or(true);
                // A panic in a decoder is that file's failure, not the thread's end.
                let out = if wanted {
                    std::panic::catch_unwind(|| decode(&path, key.1, key.2)).unwrap_or_else(|_| Err("the decoder failed on it".into())).map(Some)
                } else {
                    Ok(None)
                };
                if outbox.send((key, out)).is_err() {
                    break;
                }
            }
        });
        Worker { jobs, done }
    }
}

