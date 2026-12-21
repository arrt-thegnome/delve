//! A changed page becomes eligible only after its new claim has been drawn.

use super::*;

impl Scene {
    /// Compare with the last acknowledged title, including a change back
    /// to the title the run had at opening. Keep the same layout on reread.
    pub(in crate::scene::debrief_pane) fn target_renamed(&self) -> bool {
        let Some(pane) = self.debrief.as_ref() else { return false };
        let Some(id) = pane.page_of(pane.stop()) else { return false };
        if self.target_changed(id) {
            return self.graph.get(id).is_some_and(|page| pane.target.shown.get(id).is_none_or(|was| was.page.title != page.title));
        }
        pane.target.reread.as_ref().is_some_and(|r| r.id == id && r.renamed)
    }

    /// The stop was drawn: a page a decision was refused on has now been
    /// read again.
    pub(in crate::scene::debrief_pane) fn target_body_drawn(&mut self) {
        // A header-only layout (or a measuring pass), or a title with the
        // text out of sight under it, never proves the user had a chance to
        // read the new text: its first line has to show.
        let Some(id) = self.debrief.as_ref().and_then(|p| p.target.again.as_ref()) else { return };
        if !self.stop_page().is_ok_and(|shown| shown == *id) {
            return;
        }
        let renamed = self.target_renamed();
        let Some(pane) = self.debrief.as_mut() else { return };
        let Some(first) = pane.drawn.as_ref().and_then(|(_, pieces, _)| pieces.first()) else { return };
        let room = pane.body_sel.clip.h;
        if renamed && room >= 20.0 {
            let limit = &mut pane.target.title_scroll.limit;
            *limit = limit.max(pane.scroll + room * 0.75).min(first.y);
        }
        if (renamed || pane.scroll <= 0.0) && first.y >= pane.scroll && first.y + first.shown.h.min(20.0) <= pane.scroll + room {
            self.target_drawn();
        }
    }

    /// The display has acknowledged this specific stop, not a preview or
    /// a different stop that happened to be open when the key was pressed.
    pub(in crate::scene::debrief_pane) fn target_drawn(&mut self) {
        let Some(id) = self.debrief.as_ref().and_then(|p| p.target.again.clone()) else { return };
        if !self.stop_page().is_ok_and(|shown| shown == id) {
            return;
        }
        let Some(print) = Print::of(&self.graph, &id) else { return };
        let renamed = self.target_renamed();
        let news = self.debrief.as_ref().and_then(|p| p.target.shown.get(&id)).map(|was| was.link_news(&print, self)).unwrap_or_default();
        let Some(pane) = self.debrief.as_mut() else { return };
        pane.target.again = None;
        pane.target.changed.retain(|c| *c != id);
        pane.target.reread = Some(Reread { id: id.clone(), news, renamed });
        pane.target.shown.insert(id, print);
    }
}
