//! The add box's DOI and ISBN lookups off the loop (10.10a-2b). Enter on
//! LOOK UP leaves a request on the scene (`Scene::take_lookup`); the App
//! runs each on its own thread through `ingest::gather` and its fetcher
//! (`CurlFetcher` in the real app, the only part that reaches the
//! network), and the answer comes back down `lookups` with its request,
//! waking the loop (`AppEvent::LookedUp`). Nothing is cancelled: an answer
//! that comes after Esc or a page change still lands on the page it was
//! started from (`Scene::lookup_answered`).

use std::sync::{mpsc, Arc};

use delve::ingest::{self, Fetcher, Gathered, IngestOptions};

use super::{App, AppEvent};
use crate::scene::LookupRequest;

/// A lookup's request and what it found (or why not).
pub(super) type Answer = (LookupRequest, Result<Gathered, String>);

/// The fetcher the App looks things up with.
pub(super) type SharedFetcher = Arc<dyn Fetcher + Send + Sync>;

/// The App's fetcher at start: the system `curl`; in tests, none (a test
/// that looks something up sets its own fake).
pub(super) fn fetcher() -> SharedFetcher {
    #[cfg(not(test))]
    return Arc::new(ingest::lookup::CurlFetcher);
    #[cfg(test)]
    return Arc::new(NoNetwork);
}

/// Tests' default fetcher: refuses, so no test reaches the network.
#[cfg(test)]
struct NoNetwork;

#[cfg(test)]
impl Fetcher for NoNetwork {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        Err("no network in tests".into())
    }
}

impl App {
    /// A lookup Enter asked for, started on its own thread (after a key or
    /// a click, in either window).
    pub(super) fn take_lookup(&mut self) {
        let Some(request) = self.scene.take_lookup() else { return };
        let (tx, proxy, fetcher) = (self.lookups.0.clone(), self.proxy.clone(), self.fetcher.clone());
        // LOCAL was checked on Enter; `gather` checks `DELVE_LOCAL` again.
        let options = IngestOptions { under: None, dry_run: false, local_only: self.scene.local() };
        std::thread::spawn(move || {
            let answer = ingest::gather(&request.target, &options, &*fetcher);
            if tx.send((request, answer)).is_ok() {
                if let Some(proxy) = proxy {
                    proxy.send(AppEvent::LookedUp);
                }
            }
        });
    }

    /// Every lookup answered since, each to its page (true: one came).
    pub(super) fn poll_lookups(&mut self) -> bool {
        let mut came = false;
        while let Ok(answer) = self.lookups.1.try_recv() {
            came = true;
            self.land_lookup(answer);
        }
        came
    }

    /// One answer, written as the scene says.
    pub(super) fn land_lookup(&mut self, (request, answer): Answer) {
        self.scene.lookup_answered(request, answer);
    }
}

/// The channel answers come back on.
pub(super) fn channel() -> (mpsc::Sender<Answer>, mpsc::Receiver<Answer>) {
    mpsc::channel()
}
