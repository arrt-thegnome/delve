//! What the reader's thread sends back (`worker.rs`): the PDF opened or
//! not, its page labels, each page's characters, its pixels or why it
//! didn't draw, and the thread gone. Moved from `pdf_pane.rs` (merge review round 1).

use std::time::{Duration, Instant};

use super::super::Scene;
use super::worker::Done;

/// How long `pdf_wait` waits at most.
const CEILING: Duration = Duration::from_secs(10);

impl Scene {
    /// Shots and tests: waits (up to ten seconds) for the open, the labels
    /// and the pages asked for (not while held); the next frame shows
    /// them. False: the ceiling came first (`pdf_waiting_on` says what).
    pub fn pdf_wait(&mut self) -> bool {
        #[cfg(test)]
        let ceiling = self.pdf_pane.ceiling.unwrap_or(CEILING);
        #[cfg(not(test))]
        let ceiling = CEILING;
        let end = Instant::now() + ceiling;
        while self.pdf_waiting_on().is_some() {
            // Landed, nothing more asked: the next frame uploads them.
            if self.pdf_pane.pane.as_ref().is_some_and(|p| {
                (!p.cache.landed.is_empty() || !p.thumbs.landed.is_empty())
                    && p.asked.is_empty()
                    && p.thumbs_asked.is_empty()
                    && p.labels_in >= p.sizes.len()
                    && !p.search.as_ref().is_some_and(|f| f.searching)
            }) {
                break;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            self.pdf_receive(Some(left));
        }
        true
    }

    /// What `pdf_wait` still waits on: the open, the labels, or pages
    /// (None: nothing; pages held for a shot aren't waited on).
    pub(super) fn pdf_waiting_on(&self) -> Option<&'static str> {
        let p = self.pdf_pane.pane.as_ref().filter(|p| p.busy())?;
        if !p.opened {
            Some("the open")
        } else if p.labels_in < p.sizes.len() {
            Some("the labels")
        } else if p.search.as_ref().is_some_and(|f| f.searching) {
            Some("the find")
        } else if p.held {
            None
        } else if p.asked.is_empty() && !p.thumbs_asked.is_empty() {
            Some("the thumbnails")
        } else {
            Some("the pages")
        }
    }

    /// Takes in what the worker sent (waiting up to `wait` for the first).
    /// True: something came.
    pub(super) fn pdf_receive(&mut self, wait: Option<Duration>) -> bool {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return false };
        let mut came = Vec::new();
        let mut gone = false;
        if let Some(wait) = wait {
            match pane.worker.done.recv_timeout(wait) {
                Ok(d) => came.push(d),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => gone = true,
            }
        }
        while !gone {
            match pane.worker.done.try_recv() {
                Ok(d) => came.push(d),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => gone = true,
            }
        }
        let any = !came.is_empty();
        for done in came {
            self.pdf_take(done);
        }
        // Once a poll, so the pages whose characters came together are
        // named in one line.
        self.pdf_marks_tell();
        if gone {
            self.pdf_worker_gone();
        }
        any
    }

    pub(super) fn pdf_take(&mut self, done: Done) {
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        match done {
            Done::Opened { title, sizes, outline } => {
                pane.labels = vec![None; sizes.len()];
                (pane.title, pane.sizes, pane.outline, pane.opened) = (title, sizes, outline, true);
                self.pdf_opened();
                // Its highlights file (`marks.rs`).
                self.pdf_reload();
                self.pdf_apply_pending_jump();
            }
            Done::Failed(why) => {
                let path = delve::files::files_dir(&self.dir).join(&pane.name);
                self.pdf_pane.pane = None;
                self.pdf_fall_back(path, &why);
            }
            Done::Labels { from, labels } => {
                for (i, label) in labels.into_iter().enumerate() {
                    if let Some(slot) = pane.labels.get_mut(from - 1 + i) {
                        *slot = label;
                    }
                    pane.labels_in = pane.labels_in.max(from + i);
                }
                self.pdf_apply_pending_jump();
            }
            Done::Chars { page, glyphs } => {
                pane.chars.insert(page, glyphs);
                pane.marks_find(page);
                self.pdf_apply_pending_jump();
            }
            Done::Page { page, width, out } => {
                pane.asked.retain(|j| *j != (page, width));
                match out {
                    Ok(bitmap) => pane.cache.landed.push((page, width, bitmap)),
                    // Said once; never asked for again (`draw.rs`).
                    Err(why) => {
                        if pane.failed.insert(page, why.clone()).is_none() {
                            let label = pane.label(page).map(|l| format!(" (p. {l})")).unwrap_or_default();
                            let words = format!("Page {page}{label} didn't draw: {}", why.trim_end_matches('.'));
                            self.say(words, true);
                        }
                        self.pdf_apply_pending_jump();
                    }
                }
            }
            Done::Thumb { page, width, out } => {
                pane.thumbs_asked.retain(|j| *j != (page, width));
                match out {
                    Ok(bitmap) => pane.thumbs.landed.push((page, width, bitmap)),
                    Err(_) => {
                        pane.thumbs_failed.insert(page);
                    }
                }
            }
            Done::FindChunk { gen, hits, done, skipped } => {
                self.pdf_find_take_chunk(gen, hits, done, skipped);
            }
        }
        self.pdf_greet();
    }

    /// The worker's thread ended (it can't, but for a panic): nothing
    /// waits on it any more.
    pub(super) fn pdf_worker_gone(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_mut() else { return };
        if !pane.opened {
            let path = delve::files::files_dir(&self.dir).join(&pane.name);
            self.pdf_pane.pane = None;
            self.pdf_fall_back(path, "the PDF reader stopped");
            return;
        }
        if pane.stopped {
            return;
        }
        pane.asked.clear();
        pane.thumbs_asked.clear();
        pane.labels_in = pane.sizes.len();
        if let Some(find) = pane.search.as_mut() {
            find.searching = false;
        }
        pane.stopped = true;
        self.say("The PDF reader stopped: Esc, then open the PDF again".into(), true);
    }
}
