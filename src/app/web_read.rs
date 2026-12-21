//! The web reader's reads off the loop (10.10b-1b). Ctrl+Shift+W on a work
//! opens the reader and leaves a request on the scene
//! (`Scene::take_web_read`); the App runs `web::read` on its own thread
//! through its fetcher (`CurlFetcher` in the real app, the only part that
//! reaches the network), and the answer comes back down `web_reads` with
//! its request, waking the loop (`AppEvent::WebRead`). Nothing is
//! cancelled: an answer for a reader since closed or opened again is
//! dropped by the scene (`Scene::web_read_answered`).

use std::sync::mpsc;

use delve::web::{self, WebPage};

use super::{App, AppEvent};
use crate::scene::WebRead;

/// A read's request and what came back (or why not).
pub(crate) type Answer =(WebRead, Result<WebPage, String>);

impl App {
    /// A read the reader asked for, started on its own thread.
    pub(super) fn take_web_read(&mut self) {
        let Some(read) = self.scene.take_web_read() else { return };
        let (tx, proxy, fetcher) = (self.web_reads.0.clone(), self.proxy.clone(), self.fetcher.clone());
        // LOCAL was checked on opening; `read` checks it (and `DELVE_LOCAL`) again.
        let local = self.scene.local();
        std::thread::spawn(move || {
            let answer = web::read(&read.url, local, &*fetcher);
            if tx.send((read, answer)).is_ok() {
                if let Some(proxy) = proxy {
                    proxy.send(AppEvent::WebRead);
                }
            }
        });
    }

    /// Every read answered since (true: one came).
    pub(super) fn poll_web_reads(&mut self) -> bool {
        let mut came = false;
        while let Ok(answer) = self.web_reads.1.try_recv() {
            came = true;
            self.land_web_read(answer);
        }
        came
    }

    /// One answer, shown as the scene says.
    pub(super) fn land_web_read(&mut self, (read, answer): Answer) {
        self.scene.web_read_answered(read, answer);
    }
}

/// The channel answers come back on.
pub(super) fn channel() -> (mpsc::Sender<Answer>, mpsc::Receiver<Answer>) {
    mpsc::channel()
}
