//! The reader's PDFium thread (one per open PDF): it opens the file
//! itself (no PDFium handle crosses threads), sends its title and every
//! page's size, then renders the pages the pane asks for, the first of its
//! newest list first (each page's characters before its first render's
//! pixels), and reads the printed labels in chunks while it has nothing
//! to render. The window's thread never waits on it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use super::glyphs::Glyph;
use crate::text::Bitmap;

/// Labels read at a time while idle (each loads its page).
#[cfg(feature = "pdf")]
const LABELS_AT_ONCE: usize = 64;
/// Pages searched per worker chunk so main page renders and cancellations stay responsive.
#[cfg(feature = "pdf")]
const FIND_CHUNK: usize = 16;

/// One in-PDF find match: 1-based page and bounding boxes in points from top-left.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(super) struct FindHit {
    pub page: usize,
    pub boxes: Vec<[f32; 4]>,
}

/// What the thread sends back (without the `pdf` feature, only Failed).
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(super) enum Done {
    /// It opened: the title in its metadata, each page's size in points, and
    /// its bookmarks outline (read once on open).
    Opened { title: Option<String>, sizes: Vec<(f32, f32)>, outline: Vec<super::OutlineItem> },
    /// It didn't, and why, in one line.
    Failed(String),
    /// The printed labels of pages `from` (from 1) on.
    Labels { from: usize, labels: Vec<Option<String>> },
    /// Page `page` drawn `width` pixels wide, or why not.
    Page { page: usize, width: u32, out: Result<Bitmap, String> },
    /// Thumbnail for `page` drawn `width` pixels wide (no chars extracted).
    Thumb { page: usize, width: u32, out: Result<Bitmap, String> },
    /// Page `page`'s characters and their boxes (10.2e-1), sent before its
    /// first render's pixels, and again after the pane forgot them.
    Chars { page: usize, glyphs: Vec<Glyph> },
    /// One chunk of `Ctrl+F` find results for generation `gen` (10.2c-4).
    FindChunk { gen: u64, hits: Vec<FindHit>, done: bool, skipped: Vec<usize> },
}

/// The pane's list of pages to render (page, width), newest first, low-priority
/// thumbnails, the ones being rendered now, the pages whose characters it
/// dropped, the active find request, and whether the pane has gone.
#[derive(Default)]
struct Asks {
    list: Vec<(usize, u32)>,
    busy: Option<(usize, u32)>,
    thumbs: Vec<(usize, u32)>,
    busy_thumb: Option<(usize, u32)>,
    forget: Vec<usize>,
    find_gen: u64,
    find_query: Option<String>,
    quit: bool,
}

type Shared = Arc<(Mutex<Asks>, Condvar)>;

pub(super) struct Worker {
    asks: Shared,
    pub done: Receiver<Done>,
}

impl Worker {
    /// Starts the thread on `path` (for tests, `no_pdfium`: the lookup
    /// finds nothing; `stall`: it never answers, until the pane goes).
    pub(super) fn start(path: PathBuf, no_pdfium: bool, stall: bool) -> Worker {
        let asks: Shared = Arc::default();
        let (outbox, done) = channel();
        let shared = asks.clone();
        if stall {
            let _ = std::thread::Builder::new().name("delve-pdf".into()).spawn(move || {
                let _outbox = outbox;
                let (lock, wake) = &*shared;
                let mut asks = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !asks.quit {
                    asks = wake.wait(asks).unwrap_or_else(|e| e.into_inner());
                }
            });
            return Worker { asks, done };
        }
        let spawned = std::thread::Builder::new().name("delve-pdf".into()).spawn(move || run(&path, no_pdfium, &shared, &outbox));
        if let Err(e) = spawned {
            let (outbox, done) = channel();
            let _ = outbox.send(Done::Failed(format!("the PDF reader's thread didn't start: {e}")));
            return Worker { asks, done };
        }
        Worker { asks, done }
    }

    /// The pages wanted now, newest first; the one being rendered isn't
    /// asked again.
    pub(super) fn ask(&self, mut list: Vec<(usize, u32)>) {
        let (lock, wake) = &*self.asks;
        if let Ok(mut asks) = lock.lock() {
            let busy = asks.busy;
            list.retain(|job| Some(*job) != busy);
            asks.list = list;
            wake.notify_one();
        }
    }

    /// Low-priority thumbnails wanted now, in order; the one being rendered
    /// isn't asked again.
    pub(super) fn ask_thumbs(&self, mut list: Vec<(usize, u32)>) {
        let (lock, wake) = &*self.asks;
        if let Ok(mut asks) = lock.lock() {
            let busy = asks.busy_thumb;
            list.retain(|job| Some(*job) != busy);
            asks.thumbs = list;
            wake.notify_one();
        }
    }

    /// The pane dropped these pages' characters: the next render of each
    /// sends them again.
    pub(super) fn forget(&self, pages: &[usize]) {
        if let Ok(mut asks) = self.asks.0.lock() {
            asks.forget.extend_from_slice(pages);
        }
    }

    /// Starts or cancels an in-PDF find for generation `gen` (`None` cancels).
    pub(super) fn find(&self, gen: u64, query: Option<String>) {
        let (lock, wake) = &*self.asks;
        if let Ok(mut asks) = lock.lock() {
            asks.find_gen = gen;
            asks.find_query = query;
            wake.notify_one();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, wake) = &*self.asks;
        if let Ok(mut asks) = lock.lock() {
            asks.quit = true;
        }
        wake.notify_one();
    }
}

#[cfg(feature = "pdf")]
enum Work {
    Page(usize, u32),
    FindStart(u64, Option<String>),
    FindChunk,
    Thumb(usize, u32),
    Labels,
}

#[cfg(feature = "pdf")]
struct ActiveFind {
    gen: u64,
    query: delve::pdf::FindQuery,
    next_page: usize,
}

/// The next job in priority order: (1) main page render, (2) start/cancel find
/// when `find_gen` changes, (3) find chunk, (4) low-priority thumbnail render,
/// (5) chunk of labels while `labels_left`. Err: gone.
#[cfg(feature = "pdf")]
fn next(shared: &Shared, labels_left: bool, seen_find_gen: u64, find_active: bool) -> Result<Work, ()> {
    let (lock, wake) = &**shared;
    let mut asks = lock.lock().map_err(drop)?;
    loop {
        if asks.quit {
            return Err(());
        }
        if !asks.list.is_empty() {
            let job = asks.list.remove(0);
            asks.busy = Some(job);
            return Ok(Work::Page(job.0, job.1));
        }
        if asks.find_gen != seen_find_gen {
            return Ok(Work::FindStart(asks.find_gen, asks.find_query.clone()));
        }
        if find_active {
            return Ok(Work::FindChunk);
        }
        if !asks.thumbs.is_empty() {
            let job = asks.thumbs.remove(0);
            asks.busy_thumb = Some(job);
            return Ok(Work::Thumb(job.0, job.1));
        }
        if labels_left {
            return Ok(Work::Labels);
        }
        asks = wake.wait(asks).map_err(drop)?;
    }
}

#[cfg(feature = "pdf")]
fn run(path: &Path, no_pdfium: bool, shared: &Shared, outbox: &Sender<Done>) {
    use delve::pdf::Pdf;
    let opened = if no_pdfium { Err(delve::pdf::locate(None, Path::new(""), &|_| false, &mut || false).err().unwrap_or_default()) } else { Pdf::open(path) };
    let pdf = match opened {
        Ok(pdf) => pdf,
        Err(why) => {
            let _ = outbox.send(Done::Failed(why));
            return;
        }
    };
    let pages = pdf.pages();
    // A page whose size can't be read draws as a US letter page.
    let sizes = (1..=pages).map(|p| pdf.size(p).unwrap_or((612.0, 792.0))).collect();
    let outline = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf.outline())).unwrap_or_default();
    if outbox.send(Done::Opened { title: pdf.title(), sizes, outline }).is_err() {
        return;
    }
    let mut label_from = 1;
    // The pages whose characters the pane has.
    let mut told = std::collections::HashSet::new();
    let mut seen_find_gen = 0u64;
    let mut active_find: Option<ActiveFind> = None;
    loop {
        let Ok(job) = next(shared, label_from <= pages, seen_find_gen, active_find.is_some()) else { return };
        let sent = match job {
            Work::FindStart(gen, query) => {
                seen_find_gen = gen;
                active_find = None;
                match query {
                    None => Ok(()),
                    Some(words) => match delve::pdf::FindQuery::parse(&words) {
                        Ok(q) if pages > 0 => {
                            active_find = Some(ActiveFind { gen, query: q, next_page: 1 });
                            Ok(())
                        }
                        Ok(_) | Err(_) => outbox.send(Done::FindChunk { gen, hits: Vec::new(), done: true, skipped: Vec::new() }),
                    },
                }
            }
            Work::FindChunk => {
                if let Some(mut f) = active_find.take() {
                    let gen = f.gen;
                    let from = f.next_page;
                    let to = (from + FIND_CHUNK - 1).min(pages);
                    let mut hits = Vec::new();
                    let mut skipped = Vec::new();
                    for page in from..=to {
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf.find_page(page, &f.query))) {
                            Ok(Ok(page_hits)) => {
                                hits.extend(page_hits.into_iter().map(|h| FindHit {
                                    page: h.page,
                                    boxes: h.boxes.into_iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect(),
                                }));
                            }
                            Ok(Err(_)) | Err(_) => skipped.push(page),
                        }
                    }
                    let done = to >= pages;
                    if !done {
                        f.next_page = to + 1;
                        active_find = Some(f);
                    }
                    outbox.send(Done::FindChunk { gen, hits, done, skipped })
                } else {
                    Ok(())
                }
            }
            Work::Page(page, width) => {
                if let Ok(mut asks) = shared.0.lock() {
                    for gone in asks.forget.drain(..) {
                        told.remove(&gone);
                    }
                }
                // A page whose text can't be read sends none: a press
                // there selects nothing.
                if !told.contains(&page) {
                    let glyphs = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf.chars(page))).ok().and_then(Result::ok);
                    if let Some(chars) = glyphs {
                        let glyphs = chars.into_iter().map(|c| Glyph { c: c.c, rect: c.rect.map(|r| [r.left, r.top, r.right, r.bottom]) }).collect();
                        if outbox.send(Done::Chars { page, glyphs }).is_err() {
                            return;
                        }
                        told.insert(page);
                    }
                }
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf.render(page, width)))
                    .unwrap_or_else(|_| Err(format!("page {page} failed to draw")))
                    .map(|rgba| Bitmap { w: rgba.width, h: rgba.height, data: rgba.bytes });
                if let Ok(mut asks) = shared.0.lock() {
                    asks.busy = None;
                }
                outbox.send(Done::Page { page, width, out })
            }
            Work::Thumb(page, width) => {
                let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf.render(page, width)))
                    .unwrap_or_else(|_| Err(format!("thumbnail {page} failed to draw")))
                    .map(|rgba| Bitmap { w: rgba.width, h: rgba.height, data: rgba.bytes });
                if let Ok(mut asks) = shared.0.lock() {
                    asks.busy_thumb = None;
                }
                outbox.send(Done::Thumb { page, width, out })
            }
            Work::Labels => {
                let to = (label_from + LABELS_AT_ONCE - 1).min(pages);
                let labels = (label_from..=to).map(|p| pdf.label(p).ok().flatten()).collect();
                let from = label_from;
                label_from = to + 1;
                outbox.send(Done::Labels { from, labels })
            }
        };
        if sent.is_err() {
            return;
        }
    }
}

/// Built without the `pdf` feature: nothing opens (the pane falls back to
/// the system app before it gets here).
#[cfg(not(feature = "pdf"))]
fn run(_path: &Path, _no_pdfium: bool, _shared: &Shared, outbox: &Sender<Done>) {
    let _ = outbox.send(Done::Failed(super::NO_FEATURE.into()));
}
