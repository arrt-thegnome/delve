//! Polish 5f (Dec 9 2026): what moves page mode's centre. Find, the chat,
//! history, deep links, the review list, Strays and Dupes all move it with
//! `Scene::go`, as they move the map's, and page mode stays on with the
//! new page in the middle. Here: what a new centre resets, and a centre
//! that's gone. Declared in `page_mode.rs`.

use super::Scene;

impl Scene {
    /// `page_mode_layout`'s first step, on every layout. The centre moved
    /// (any way: they all go through `go`): the new page starts fresh, as
    /// the map's does, its links column at the top (or scrolled to a link
    /// chosen on arrival, as the review list and Dupes choose one). The
    /// centre's page is gone (a reload after a write deleted it; the map
    /// falls back to the root): page mode closes saying why, as a view
    /// does (`cover_reload`), and the map shows. True when it closed.
    /// The app's own write took it away (`own_write`: a batch Del, a
    /// merge, Put back all): the new centre is the page the map goes on
    /// to, and page mode stays on, as for a move.
    pub(super) fn page_centre_check(&mut self) -> bool {
        let Some(page) = self.page_mode.as_mut() else { return false };
        if page.centre == self.focus {
            return false;
        }
        if page.centre.is_empty() || page.own_write || self.graph.thoughts.contains_key(&page.centre) {
            page.centre = self.focus.clone();
            page.scroll = 0.0;
            page.follow = true;
            // (Last frame's rows were the old page's links.)
            page.rows.clear();
            return false;
        }
        let page = self.page_mode.take().expect("checked");
        if !page.props_before {
            self.close_properties();
        }
        self.keys_to_map();
        // A write's line under it (Ctrl+Z's "Undid: …") stays: the close adds to it.
        let why = "Page mode closed: its page is gone";
        let under = self.said.as_ref().filter(|s| self.last_change.as_ref().is_some_and(|c| s.text.starts_with(c.as_str())));
        let (text, error) = under.map_or((why.to_string(), false), |s| (format!("{} · {why}", s.text), s.error));
        self.say(text, error);
        // (Laid out again as the map: the layout so far knew page mode.)
        self.relayout();
        true
    }

    /// `done`'s reload, after the app's own write: a centre that write
    /// took away follows the map in page mode (`page_centre_check`); one
    /// taken away from outside, or by Ctrl+Z, closes it.
    pub(in crate::scene) fn reload_own_write(&mut self) {
        if let Some(page) = self.page_mode.as_mut() {
            page.own_write = true;
        }
        self.reload();
        if let Some(page) = self.page_mode.as_mut() {
            page.own_write = false;
        }
    }
}

#[cfg(feature = "shot-harness")]
impl Scene {
    /// `--page-mode find:WORDS`: page mode on the focus with its last link
    /// chosen (the links column scrolled to it), then Find (Ctrl+K) for
    /// WORDS and Enter on its first result: page mode on the new centre,
    /// starting fresh.
    pub(super) fn shot_page_find(&mut self, gpu: &crate::gpu::Gpu, words: &str, now: std::time::Instant) -> Result<(), String> {
        if let Some(last) = self.page_order().last().copied() {
            self.page_select(last);
            self.frame(gpu, now);
        }
        let was = self.focus.clone();
        self.find = Some(super::super::Find::with_query(super::super::Mode::Go, words));
        self.find_choose(now);
        if self.focus == was {
            return Err(format!("--page-mode find:{words}: Find found no other page"));
        }
        Ok(())
    }
}

/// Tests' windows on page mode's centre.
#[cfg(test)]
impl Scene {
    /// The page the text was last laid out from (its notes' cache).
    pub fn test_notes_page(&self) -> Option<String> {
        self.notes.as_ref().map(|n| n.key.0.clone())
    }

    /// The links column's scroll (logical px), in page mode.
    pub fn test_page_links_scroll(&self) -> Option<f32> {
        self.page_mode.as_ref().map(|p| p.scroll)
    }
}
