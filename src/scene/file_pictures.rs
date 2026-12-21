//! Pictures in the text (10.2b-1): an `![[name]]` line naming a PNG,
//! JPEG, WebP or GIF in `files/` draws as the picture itself, at the
//! text's width (never wider than its own pixels, never taller than most
//! of the notes), in a frame with its name and size under it (the
//! mock-up's `figure.inl`). An animated one shows its first frame, still.
//! Every other file, and the `file:` line, stays a chip (`file_chips.rs`).
//!
//! The picture's size comes from the file's header, read when the text is
//! laid out, so a box of the final size holds its place while the pixels
//! are decoded off the window's thread (`Worker`), and the text under it
//! never moves. Decoded pictures are kept by name, size and modified time
//! and the size they draw at, up to `CAP_BYTES` of pixels, the oldest
//! going first. One that can't be read draws as a chip that says why.

use std::collections::HashMap;
use std::time::SystemTime;

use super::file_chips::{size_words, FileChip};
use super::*;

mod decode;
mod worker;
#[cfg(test)]
use decode::decode;
use decode::reason;
use worker::{Newest, Outcome, Worker};

/// The pixels kept, at most: about 64 MB (estimate of a fair share).
const CAP_BYTES: usize = 64 << 20;
/// A picture is no taller than this share of the notes' height.
pub(super) const MOST_OF_NOTES: f32 = 0.7;
/// The frame round the picture, and the caption's room inside it.
const BORDER: f32 = 1.0;
const RADIUS: f32 = 6.0;
const CAPTION_PAD_Y: f32 = 6.0;
const CAPTION_PAD_X: f32 = 10.0;
const LOOK_CAPTION: Look = Look::data(13.0);

/// Whether a file of this name draws as a picture: PNG, JPEG, WebP, GIF.
pub(super) fn draws_as_picture(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif")
}

/// A file as it is on disk now: its name, size and modified time. A
/// change to either is another picture.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Stamp {
    pub name: String,
    pub len: u64,
    modified: Option<SystemTime>,
}

/// `name` in `dir`'s `files/` now, if it's a plain file there.
pub(super) fn stamp(dir: &Path, name: &str) -> Option<Stamp> {
    let meta = delve::files::valid_name(name).then(|| std::fs::metadata(delve::files::files_dir(dir).join(name)).ok()).flatten().filter(|m| m.is_file())?;
    Some(Stamp { name: name.to_string(), len: meta.len(), modified: meta.modified().ok() })
}

/// The stamps of the pictures among `names` (for a cache key: a picture
/// changed on disk lays out and decodes again).
pub(super) fn stamps(dir: &Path, names: &[String]) -> Vec<Option<Stamp>> {
    names.iter().filter(|n| draws_as_picture(n)).map(|n| stamp(dir, n)).collect()
}

/// One decode: the file at the size it draws at, in physical pixels.
type Key = (Stamp, u32, u32);

/// A picture laid out in the text: its file, its drawn size (logical px,
/// and the physical pixels it's decoded to) and its caption.
#[derive(Clone)]
pub(super) struct Inline {
    key: Key,
    pub w: f32,
    pub h: f32,
    caption: Shown,
    /// Said in the box until the pixels come.
    loading: Shown,
}

impl Inline {
    /// The whole piece's height: the frame, the picture, the caption.
    pub(super) fn piece_h(&self) -> f32 {
        BORDER + self.h + CAPTION_PAD_Y * 2.0 + self.caption.h + BORDER
    }
}

enum State {
    Waiting,
    Ready(Picture),
}

struct Entry {
    state: State,
    used: u64,
    bytes: usize,
}

/// The pictures in the text: decoded and waiting, the headers read, the
/// files that couldn't be read. One field on `Scene`.
#[derive(Default)]
pub(super) struct FilePictures {
    entries: HashMap<Key, Entry>,
    headers: HashMap<Stamp, Result<(u32, u32), String>>,
    failed: HashMap<Stamp, String>,
    /// Counts each new failure, for the notes' cache key (a failed one
    /// lays out again as a chip).
    pub failures: u64,
    worker: Option<Worker>,
    newest: Newest,
    pending: usize,
    landed: Vec<(Key, Outcome)>,
    /// Shots and tests: decodes wait here until `hold(false)`.
    held: Option<Vec<(Key, PathBuf)>>,
    tick: u64,
    bytes: usize,
    cap: Option<usize>,
    /// Decodes started (tests).
    pub decodes: usize,
    /// Decodes skipped: a newer size of the same file was asked for first.
    pub skipped: usize,
}

impl FilePictures {
    /// Decodes are waiting or under way: frames are due to show them.
    pub(super) fn pending(&self) -> bool {
        self.pending > 0 || !self.landed.is_empty()
    }

    /// Finished decodes onto the GPU; failures noted. Once a frame.
    pub(super) fn poll(&mut self, gpu: &Gpu) {
        self.tick += 1;
        self.receive();
        for (key, out) in std::mem::take(&mut self.landed) {
            match out {
                Ok(None) => {
                    self.entries.remove(&key);
                    self.skipped += 1;
                }
                Ok(Some(bitmap)) => {
                    let bytes = bitmap.data.len();
                    let picture = gpu.picture(std::slice::from_ref(&bitmap));
                    if let Some(old) = self.entries.insert(key.clone(), Entry { state: State::Ready(picture), used: self.tick, bytes }) {
                        self.bytes -= old.bytes;
                    }
                    self.bytes += bytes;
                }
                Err(reason) => {
                    self.entries.remove(&key);
                    self.failed.insert(key.0, reason);
                    self.failures += 1;
                }
            }
        }
        self.trim();
    }

    /// Takes in what the worker has finished. A worker gone (its thread
    /// ended) fails every decode still waiting, so nothing waits forever
    /// (no frames asked for forever); the next decode starts a new one.
    fn receive(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(worker) = &self.worker else { return };
        loop {
            match worker.done.try_recv() {
                Ok(done) => {
                    self.pending = self.pending.saturating_sub(1);
                    self.landed.push(done);
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        self.worker = None;
        let held: Vec<Key> = self.held.iter().flatten().map(|(k, _)| k.clone()).collect();
        // (A key whose result came in this call has its own end already.)
        let ended: Vec<Key> = self.landed.iter().map(|(k, _)| k.clone()).collect();
        let waiting: Vec<Key> = self.entries.iter().filter(|(k, e)| matches!(e.state, State::Waiting) && !held.contains(k) && !ended.contains(k)).map(|(k, _)| k.clone()).collect();
        for key in waiting {
            self.landed.push((key, Err("the decoder stopped".into())));
        }
        self.pending = held.len();
    }

    /// The oldest pictures go while the kept pixels are over the cap, but
    /// never one just landed or drawn last frame (still on screen: dropping
    /// it would only decode it again, over and over).
    fn trim(&mut self) {
        let cap = self.cap.unwrap_or(CAP_BYTES);
        let tick = self.tick;
        while self.bytes > cap {
            let oldest = self.entries.iter().filter(|(_, e)| e.used + 1 < tick && matches!(e.state, State::Ready(_))).min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone());
            let Some(oldest) = oldest else { break };
            if let Some(gone) = self.entries.remove(&oldest) {
                self.bytes -= gone.bytes;
            }
        }
    }

    /// The picture for `key`, if decoded; asks for it if not yet asked.
    /// Until it lands, the same file decoded at another size stands in
    /// (drawn into the new box), so a window being resized never brings
    /// back the loading box.
    fn want(&mut self, key: &Key, path: PathBuf) -> Option<Picture> {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.used = self.tick;
            if let State::Ready(picture) = &entry.state {
                return Some(picture.clone());
            }
            return self.stand_in(key);
        }
        if self.failed.contains_key(&key.0) {
            return None;
        }
        self.entries.insert(key.clone(), Entry { state: State::Waiting, used: self.tick, bytes: 0 });
        if let Ok(mut newest) = self.newest.lock() {
            newest.insert(key.0.clone(), key.clone());
        }
        self.decodes += 1;
        self.pending += 1;
        match &mut self.held {
            Some(held) => held.push((key.clone(), path)),
            None => self.send(key.clone(), path),
        }
        self.stand_in(key)
    }

    /// The same file decoded at another size, the last drawn first.
    fn stand_in(&mut self, key: &Key) -> Option<Picture> {
        let tick = self.tick;
        let entry = self.entries.iter_mut().filter(|(k, e)| k.0 == key.0 && *k != key && matches!(e.state, State::Ready(_))).max_by_key(|(_, e)| e.used).map(|(_, e)| e)?;
        entry.used = tick;
        match &entry.state {
            State::Ready(picture) => Some(picture.clone()),
            State::Waiting => None,
        }
    }

    fn send(&mut self, key: Key, path: PathBuf) {
        let newest = self.newest.clone();
        let worker = self.worker.get_or_insert_with(|| Worker::start(newest));
        if worker.jobs.send((key.clone(), path)).is_err() {
            self.pending -= 1;
            self.landed.push((key, Err("the decoder stopped".into())));
        }
    }

    /// The width and height in the file's header (cached by its stamp).
    fn header(&mut self, path: &Path, stamp: &Stamp) -> Result<(u32, u32), String> {
        if self.headers.len() > 512 {
            self.headers.clear();
        }
        self.headers.entry(stamp.clone()).or_insert_with(|| image::ImageReader::open(path).map_err(|e| e.to_string()).and_then(|r| r.with_guessed_format().map_err(|e| e.to_string())).and_then(|r| r.into_dimensions().map_err(|e| reason(&e, &stamp.name)))).clone()
    }

    /// Shots and tests: decodes wait (`true`) until let go (`false`).
    #[cfg(any(test, feature = "shot-harness"))]
    fn hold(&mut self, on: bool) {
        match (on, self.held.take()) {
            (true, held) => self.held = Some(held.unwrap_or_default()),
            (false, Some(held)) => held.into_iter().for_each(|(key, path)| self.send(key, path)),
            (false, None) => {}
        }
    }

    /// Shots and tests: waits (up to ten seconds) until every decode
    /// asked for has landed; the next frame shows them.
    fn wait(&mut self) {
        let Some(worker) = &self.worker else { return };
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while self.pending > 0 && self.held.as_ref().is_none_or(|h| h.is_empty()) {
            let left = end.saturating_duration_since(std::time::Instant::now());
            match worker.done.recv_timeout(left) {
                Ok(done) => {
                    self.pending -= 1;
                    self.landed.push(done);
                }
                Err(_) => break,
            }
        }
    }

    #[cfg(test)]
    pub(super) fn set_cap(&mut self, bytes: usize) {
        self.cap = Some(bytes);
    }

    /// Tests: the stamps of the pictures kept now, by name.
    #[cfg(test)]
    pub(super) fn kept(&self) -> Vec<String> {
        let mut names: Vec<String> = self.entries.iter().filter(|(_, e)| matches!(e.state, State::Ready(_))).map(|(k, _)| k.0.name.clone()).collect();
        names.sort();
        names
    }
}

impl Scene {
    /// Shots (`--pictures-held`) and tests: pictures stay undecoded
    /// (`true`), their boxes drawn, until let go (`false`).
    #[cfg(any(test, feature = "shot-harness"))]
    pub fn hold_pictures(&mut self, on: bool) {
        self.pictures.hold(on);
    }

    /// When a frame is due to put decoded pictures in their boxes (no
    /// motion: each appears when it's ready). Hidden or not: the page window
    /// draws on its own and asks for it too (`App::draw_page`).
    pub fn pictures_due(&self, now: Instant) -> Option<Instant> {
        // (And the PDF reader's: opening, labels, pages to land.)
        (self.pictures.pending() || self.pdf_pending()).then(|| now + std::time::Duration::from_millis(30))
    }

    /// Shots and tests: waits for the pictures (and the PDF reader's pages)
    /// asked for. True when there were any: the next frame shows them.
    pub fn pictures_wait(&mut self) -> bool {
        let any = self.pictures.pending() || self.pdf_pending();
        self.pictures.wait();
        self.pdf_wait();
        any
    }

    /// `name` laid out as a picture `width` wide at most and `max_h` tall:
    /// None when it isn't a picture's name or `files/` doesn't hold it,
    /// Err(why) when it can't be shown (it then draws as a chip).
    pub(super) fn inline_picture(&mut self, gpu: &Gpu, name: &str, width: f32, max_h: f32) -> Option<Result<Inline, String>> {
        if !draws_as_picture(name) {
            return None;
        }
        let stamp = stamp(&self.dir, name)?;
        if let Some(why) = self.pictures.failed.get(&stamp) {
            return Some(Err(why.clone()));
        }
        let path = delve::files::files_dir(&self.dir).join(name);
        let (iw, ih) = match self.pictures.header(&path, &stamp) {
            Ok((w, h)) if w > 0 && h > 0 => (w as f32, h as f32),
            Ok(_) => return Some(Err("it has no pixels".into())),
            Err(why) => return Some(Err(why)),
        };
        let s = self.scale;
        // As wide as the text, never wider than its own pixels; no taller
        // than most of the notes (narrower then, keeping its shape).
        let mut w = (width - 2.0 * BORDER).min(iw);
        let mut h = w * ih / iw;
        if h > max_h.max(16.0) {
            h = max_h.max(16.0);
            w = h * iw / ih;
        }
        let (pw, ph) = ((w * s).round().max(1.0), (h * s).round().max(1.0));
        let caption = format!("{name} · {}", size_words(stamp.len));
        let (caption, _) = self.fitted(gpu, &caption, LOOK_CAPTION, width - 2.0 * CAPTION_PAD_X);
        let loading = self.text(gpu, "loading…", LOOK_CAPTION);
        Some(Ok(Inline { key: (stamp, pw as u32, ph as u32), w: pw / s, h: ph / s, caption, loading }))
    }

    /// The Files pane's preview (10.2b-3): picture file `name` drawn small
    /// in `r` (its shape kept, at the top, centred across), from the same
    /// cache; a box of its size until it's decoded. False when it can't be
    /// shown (not a picture, gone, or unreadable): the pane draws its mark.
    pub(super) fn preview_picture(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, name: &str, r: Rect) -> bool {
        let Some(Ok(pic)) = self.inline_picture(gpu, name, r.w + 2.0 * BORDER, r.h) else { return false };
        let t = self.theme.clone();
        let s = self.scale;
        let (px, py) = (((r.x + (r.w - pic.w) / 2.0) * s).round(), (r.y * s).round());
        let (pw, ph) = (pic.key.1 as f32, pic.key.2 as f32);
        let path = delve::files::files_dir(&self.dir).join(name);
        match self.pictures.want(&pic.key, path) {
            Some(picture) => quads.push(Quad::picture(px, py, pw, ph, &picture, crate::theme::NO_TINT, 1.0)),
            None => quads.push(Quad::rounded(px, py, pw, ph, (2.0 * s).round(), t.cell, 1.0)),
        }
        true
    }

    /// Draws a chip or a picture laid out in `r` (logical px). A picture's
    /// frame, its pixels (or a box of their size saying it's loading, until
    /// they're decoded; no fade), and its name and size under it.
    pub(super) fn file_piece_quads(&mut self, quads: &mut Vec<Quad>, chip: &FileChip, r: Rect, alpha: f32) {
        let Some(pic) = &chip.picture else {
            self.chip_quads(quads, chip, r, alpha);
            return;
        };
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let line = s.max(1.0).round();
        quads.push(Quad::rounded(round(r.x), round(r.y), round(r.w), round(r.h), round(RADIUS), t.board, alpha));
        // Centred (a small one), whole physical pixels.
        let (px, py) = (round(r.x + (r.w - pic.w) / 2.0), round(r.y + BORDER));
        let (pw, ph) = (pic.key.1 as f32, pic.key.2 as f32);
        let path = delve::files::files_dir(&self.dir).join(&chip.name);
        match self.pictures.want(&pic.key, path) {
            Some(picture) => {
                let mut q = Quad::picture(px, py, pw, ph, &picture, crate::theme::NO_TINT, alpha);
                q.shape[0] = round(RADIUS - BORDER);
                quads.push(q);
            }
            None => {
                quads.push(Quad::rounded(px, py, pw, ph, round(RADIUS - BORDER), t.cell, alpha));
                let words = &pic.loading;
                if words.w + 16.0 <= pic.w && words.h + 8.0 <= pic.h {
                    self.put(quads, words, r.x + (r.w - words.w) / 2.0, r.y + BORDER + (pic.h - words.h) / 2.0, t.ink2, alpha);
                }
            }
        }
        quads.push(Quad::outline(round(r.x), round(r.y), round(r.w), round(r.h), round(RADIUS), line, 0.0, t.cell_edge, alpha));
        self.put(quads, &pic.caption, r.x + CAPTION_PAD_X, r.y + BORDER + pic.h + CAPTION_PAD_Y, t.ink2, alpha);
    }
}

#[cfg(test)]
mod tests;
