//! What the reader is opened on (10.10b-2c): the centre's work link, or a
//! web link on one of its source lines. Ctrl+Shift+W and the palette's two
//! link rows take the source outlined in the notes first (a source line's
//! first link, kept or not), then the work's link. The palette takes the
//! notes' keys, so the source outlined when a box opened is kept here
//! (`Reader::left`) until the box is gone.

use super::super::reading::Target;
use super::super::{Modal, Scene};

/// What Ctrl+Shift+W says on a page that cites a web link, nothing outlined.
const HOW: &str = "Tab to a source's link, then Enter reads it here";

/// What the open reader was opened for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::scene) enum OpenedFor {
    /// The centre's `link:`.
    Work,
    /// A link on the centre's source line N, from 1.
    Source(usize),
}

impl OpenedFor {
    /// The header's kind line.
    pub(super) fn kind_line(self) -> String {
        match self {
            OpenedFor::Work => "Work · web page".into(),
            OpenedFor::Source(number) => format!("Source {number} · web page"),
        }
    }
}

/// The source's link outlined when a box took the notes' keys, and the
/// page it's on.
pub(in crate::scene) struct Left {
    page: String,
    link: String,
    number: usize,
}

impl Scene {
    /// The web link of the notes' current stop: a source's link, or a
    /// source line's first.
    fn web_link_at_stop(&self) -> Option<(String, usize)> {
        match &self.notes_target()?.what {
            Target::SourceLink(source) => Some((source.link.clone(), source.number)),
            Target::Source(number) => {
                let source = self.thought().sources.get(number.checked_sub(1)?)?;
                Some((delve::web::links_in(source).into_iter().next()?, *number))
            }
            Target::Link(_) | Target::Url(_) | Target::File(_) | Target::PdfCite(_) => None,
        }
    }

    /// The source's link outlined now, or when the open box opened.
    fn web_outlined(&self) -> Option<(String, usize)> {
        if self.notes_hold_keys() {
            return self.web_link_at_stop();
        }
        self.docs.web.left.as_ref().filter(|l| l.page == self.focus).map(|l| (l.link.clone(), l.number))
    }

    /// Before the notes' keys settle (`settle_keys`): the outlined source's
    /// link is kept while a box has the keys, and goes with the box.
    pub(in crate::scene) fn web_keep_outlined(&mut self) {
        if !self.modal_is_open(Modal::Find) {
            self.docs.web.left = None;
        } else if self.notes_keys {
            self.docs.web.left = self.web_link_at_stop().map(|(link, number)| Left { page: self.focus.clone(), link, number });
        }
    }

    /// `settle_keys` for a row the palette just closed on: the source kept
    /// for it stays for the row to run on.
    pub fn settle_keys_for_row(&mut self) {
        let left = self.docs.web.left.take();
        self.settle_keys();
        self.docs.web.left = left;
    }

    /// After the palette's row ran: the source kept for it goes, though the
    /// row opened another box.
    pub fn web_row_ran(&mut self) {
        self.docs.web.left = None;
    }

    /// The link Ctrl+Shift+W (and the palette's rows) act on, and what for;
    /// None once it has said why there's none.
    pub(super) fn web_link_here(&mut self) -> Option<(String, OpenedFor)> {
        if let Some((link, number)) = self.web_outlined() {
            return Some((link, OpenedFor::Source(number)));
        }
        let thought = self.thought();
        let no_work_link = thought.work.as_ref().is_none_or(|w| w.link.trim().is_empty());
        if no_work_link && thought.sources.iter().any(|s| !delve::web::links_in(s).is_empty()) {
            self.say(HOW.into(), true);
            return None;
        }
        Some((self.work_link()?, OpenedFor::Work))
    }

    /// How many times the reader opened or read again: a held key that
    /// opened it is spent (`App::repeat_dropped`).
    pub fn web_openings(&self) -> u64 {
        self.docs.web.gen
    }

    /// Whether the palette's two link rows act here (else they're dimmed,
    /// and running one says why): as `web_link_here` finds it.
    pub(in crate::scene) fn web_link_is_here(&self) -> bool {
        self.web_outlined().is_some() || self.thought().work.as_ref().is_some_and(|w| delve::web::only_web(w.link.trim()).is_ok())
    }
}
