//! The web reader's keeps off the loop (10.10b-2d-1). `C` in the reader
//! leaves a request on the scene (`Scene::take_web_keep`); the App makes the
//! copy on its own thread with `web::keep::make`, through its fetcher (a PDF
//! link's file) and its printer (`ChromiumPrinter` in the real app, the only
//! part that starts a browser), and the copy's name comes back down
//! `web_keeps` with its request, waking the loop (`AppEvent::WebKept`).
//! Nothing is cancelled: the scene writes the record whatever the reader
//! shows by then (`Scene::web_keep_answered`).

use std::sync::{mpsc, Arc};

use delve::web::keep::{self, Made};
use delve::web::Printer;

use super::{App, AppEvent};
use crate::scene::WebKeep;

/// A keep's request, and the copy made (or why not).
pub(crate) type Answer = (WebKeep, Result<Made, String>);

/// What prints a web page for the App.
pub(crate) type SharedPrinter = Arc<dyn Printer + Send + Sync>;

/// The App's printer at start: an installed Chromium or Chrome; in tests,
/// none (a test that keeps a page sets its own fake).
pub(super) fn printer() -> SharedPrinter {
    #[cfg(not(test))]
    return Arc::new(delve::web::ChromiumPrinter::new());
    #[cfg(test)]
    return Arc::new(NoBrowser);
}

/// Tests' default printer: refuses, so no test starts a browser.
#[cfg(test)]
struct NoBrowser;

#[cfg(test)]
impl Printer for NoBrowser {
    fn print_pdf(&self, _url: &str, _out: &std::path::Path) -> Result<(), String> {
        Err("no browser in tests".into())
    }
}

impl App {
    /// A copy the reader's `C` asked for, made on its own thread.
    pub(super) fn take_web_keep(&mut self) {
        let Some(keep) = self.scene.take_web_keep() else { return };
        let (tx, proxy) = (self.web_keeps.0.clone(), self.proxy.clone());
        let (fetcher, printer) = (self.fetcher.clone(), self.printer.clone());
        // LOCAL was checked on `C`; `make` checks it (and `DELVE_LOCAL`)
        // again. (So was the work's `file:`, and `attach` asks once more.)
        let local = self.scene.local();
        // Read now, from the library `C` was pressed in: another may be open
        // when the copy lands.
        let spoken = delve::files::spoken_for(&self.scene.graph, &keep.key.dir);
        std::thread::spawn(move || {
            let answer = keep::make(&keep.key.dir, &keep.title, &keep.page, None, &spoken, local, &*fetcher, &*printer);
            if tx.send((keep, answer)).is_ok() {
                if let Some(proxy) = proxy {
                    proxy.send(AppEvent::WebKept);
                }
            }
        });
    }

    /// Every keep finished since (true: one came).
    pub(super) fn poll_web_keeps(&mut self) -> bool {
        let mut came = false;
        while let Ok((keep, answer)) = self.web_keeps.1.try_recv() {
            came = true;
            self.scene.web_keep_answered(keep, answer);
        }
        came
    }
}

/// The channel copies come back on.
pub(super) fn channel() -> (mpsc::Sender<Answer>, mpsc::Receiver<Answer>) {
    mpsc::channel()
}
