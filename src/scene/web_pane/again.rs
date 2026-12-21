//! R try again (step 10.10b-1d), and the palette's `open link in browser`.
//! R reads the open reader's link again through the same path as opening:
//! a new opening number, the reading state, and a request the App starts
//! (`App::pane_took` takes it). It forgets the page kept for that link
//! first, so what R got is what shows next time. Under LOCAL it asks
//! nothing; while reading it asks nothing more. Nothing retries on its own.

use super::{host, State, WebRead};
use crate::scene::Scene;

/// What R, and C (`keep.rs`), say under LOCAL.
pub(super) const LOCAL: &str = "LOCAL is on: Delve fetches nothing from the web";

impl Scene {
    /// R in the reader: read the link again.
    pub(super) fn web_again(&mut self) {
        let local = self.lookup_local();
        let Some(open) = self.docs.web.open.as_ref() else { return };
        if local {
            return self.say(LOCAL.into(), true);
        }
        if matches!(open.state, State::Reading) {
            return self.say(format!("Still reading {}…", host(&open.link)), false);
        }
        let link = open.link.clone();
        let reader = &mut self.docs.web;
        if reader.last.as_ref().is_some_and(|p| p.url == link) {
            reader.last = None;
        }
        reader.gen += 1;
        let gen = reader.gen;
        reader.want = Some(WebRead { gen, url: link.clone() });
        if let Some(open) = reader.open.as_mut() {
            open.gen = gen;
            open.state = State::Reading;
            open.to_end = false;
            open.forget_drawn();
        }
        self.say(format!("Reading {}… · Esc closes", host(&link)), false);
    }

    /// Whether the WEB bank shows `try again R` (a note, or a failed
    /// fetch: not an article, a text page, the reading state or LOCAL's
    /// note), and if so why it's dimmed (LOCAL turned on since).
    pub(in crate::scene) fn web_again_shows(&self) -> Option<Option<String>> {
        let open = self.docs.web.open.as_ref()?;
        let shows = match &open.state {
            State::Read(page) => page.says().is_some(),
            State::Failed(_) => true,
            State::Reading | State::Local => false,
        };
        shows.then(|| self.lookup_local().then(|| LOCAL.to_string()))
    }

    /// `core.open_link_browser`: the open reader's link, else the one
    /// Ctrl+Shift+W would read (`web_link_here`, refused with its words),
    /// for the browser. No reader opens and nothing is fetched.
    pub fn web_browser_link(&mut self) -> Option<String> {
        let link = match self.docs.web.open.as_ref() {
            Some(open) => open.link.clone(),
            None => self.web_link_here()?.0,
        };
        self.say(format!("Opened {} in your browser", host(&link)), false);
        Some(link)
    }
}
