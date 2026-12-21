//! What the timeline shows, asked: the map's and the rows' rects, the
//! strip, plates, list and side-pane words (for tests and shots), the
//! view's rect, the hand, clicks, the top bar's words and Just changed's
//! lines.

use super::*;

impl Scene {
    /// Each page the map draws now: the centre's plate, then each cell's
    /// plate (not its mark: a slide lands on the plate it becomes).
    pub(in crate::scene) fn map_rects(&self) -> Vec<(String, Rect)> {
        let mut out = vec![(self.focus.clone(), self.layout.hub)];
        for g in &self.layout.groups {
            let list = self.list(g.group);
            out.extend(g.stations.iter().filter_map(|st| list.get(st.index).map(|n| (n.id.clone(), st.plate))));
        }
        out
    }

    /// Each page the open timeline draws now: the question's title and
    /// each shown row's title column. (Meanwhile's pages fade in with the
    /// strip: none of them is the question's.)
    pub(in crate::scene) fn timeline_titles(&mut self) -> Vec<(String, Rect)> {
        let plan = self.timeline_layout();
        let Some(view) = self.timeline_view() else { return Vec::new() };
        let mut out = vec![(view.data.question.clone(), plan.question)];
        out.extend(plan.rows.iter().map(|r| (view.data.rows[r.index].id.clone(), r.title)));
        out
    }

    /// The rows as laid out now, shown ones only (window coordinates).
    #[cfg(test)]
    pub fn timeline_rows(&mut self) -> Vec<(String, Rect)> {
        let plan = self.timeline_layout();
        let view = self.timeline_view().unwrap();
        plan.rows.iter().map(|r| (view.data.rows[r.index].id.clone(), r.rect)).collect()
    }

    /// "ROWS 1–13 OF 24 · ↓ FOR MORE" when rows run past the room.
    #[cfg(test)]
    pub fn timeline_more(&mut self) -> Option<String> {
        let plan = self.timeline_layout();
        more_words(&plan)
    }

    /// Whether Meanwhile's strip is open.
    pub fn timeline_strip_open(&self) -> bool {
        self.timeline_view().is_some_and(|v| v.strip_open)
    }

    /// The selected Meanwhile page, while the strip is open.
    #[cfg(test)]
    pub fn timeline_mw_selected(&self) -> Option<String> {
        self.timeline_view().and_then(|v| v.mw_page()).map(|p| p.id.clone())
    }

    /// The strip as laid out now.
    #[cfg(test)]
    pub fn timeline_strip(&mut self) -> StripShown {
        let plan = self.timeline_layout();
        let view = self.timeline_view().unwrap();
        let words = if plan.strip.small { view.mw.small_words() } else { view.mw.words() };
        StripShown { rect: plan.strip.rect, head: format!("{} · {words}", view.mw.head()), lanes: plan.strip.lanes.len(), top: plan.strip.top.clone() }
    }

    /// The plates as laid out now (6.8b).
    #[cfg(test)]
    pub fn timeline_plates(&mut self) -> Vec<PlateShown> {
        let plan = self.timeline_layout();
        plan.plates
            .into_iter()
            .map(|p| {
                let text = if p.body.from.is_some() { crate::scene::lineage::lines_text(&p.body.lines) } else { p.body.stop.join(" ") };
                PlateShown { row: p.row, from: p.body.from, rect: p.rect, head: p.body.head, text }
            })
            .collect()
    }

    /// The small window's list as laid out now (6.8b): its area and lines
    /// (window coordinates, scrolled).
    #[cfg(test)]
    pub fn timeline_list(&mut self) -> (Rect, Vec<ListShown>) {
        let plan = self.timeline_layout();
        let scroll = self.timeline_view().map_or(0.0, |v| v.list_scroll);
        let Some((area, list)) = plan.list else { return (Rect::default(), Vec::new()) };
        let lines = list.lines().into_iter().map(|(from, to, r, words)| ListShown { from, to, rect: Rect::new(r.x + area.x, r.y + area.y - scroll, r.w, r.h), words }).collect();
        (area, lines)
    }

    /// The side pane's words: (EYEBROW, ...), (TITLE, ...), then its facts.
    #[cfg(test)]
    pub fn timeline_side_words(&mut self) -> Vec<(String, String)> {
        let Some((eyebrow, _, id, facts)) = self.tl_side_content() else { return Vec::new() };
        let title = self.graph.get(&id).map(|t| t.title.clone()).unwrap_or_default();
        let mut out = vec![("EYEBROW".to_string(), eyebrow), ("TITLE".to_string(), title)];
        out.extend(facts.into_iter().map(|(w, pieces)| (w.to_string(), pieces.into_iter().map(|p| p.text).collect::<String>())));
        out
    }

    /// The view's place: the map's, from under the top bar to the machine
    /// panel (or the narrow board); the side pane stays.
    pub(in crate::scene) fn timeline_rect(&self) -> Rect {
        let y = self.layout.top.bottom();
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(self.layout.die.x, y, self.layout.die.w, (floor - y).max(0.0))
    }

    /// Whether the pointer (logical) is on something a click acts on in
    /// the open view: a row or the question, as last drawn, Meanwhile's
    /// top pages, and the closed strip (a click opens it).
    pub(in crate::scene) fn timeline_pointing(&self, x: f32, y: f32) -> Option<bool> {
        let view = self.timeline_view()?;
        let closed_strip = !view.strip_open && view.strip_rect.contains(x, y);
        Some(self.timeline_rect().contains(x, y) && (closed_strip || view.clickable.iter().any(|c| c.contains(x, y))))
    }

    /// A click while the view is open (window coordinates, logical): a
    /// row's page becomes the centre, on the map; the question's title
    /// selects the question. Nothing under the view is clicked.
    pub(in crate::scene) fn timeline_click(&mut self, x: f32, y: f32, now: Instant) {
        if !self.timeline_rect().contains(x, y) {
            return;
        }
        let plan = self.timeline_layout();
        if plan.question.contains(x, y) {
            return self.timeline_select(None);
        }
        // Meanwhile: a top page becomes the centre; elsewhere on the
        // closed strip, it opens; elsewhere on the open one, nothing.
        if let Some((id, _)) = plan.strip.top.iter().find(|(_, r)| r.contains(x, y)) {
            return self.timeline_centre(&id.clone(), now);
        }
        if plan.strip.rect.contains(x, y) {
            if !plan.strip.open {
                self.open_strip();
            }
            return;
        }
        // The small window's list (6.8b): a page's item makes it the centre.
        if let Some((area, list)) = plan.list.as_ref().filter(|(area, _)| area.contains(x, y)) {
            let scroll = self.timeline_view().map_or(0.0, |v| v.list_scroll);
            let hit = list.items().find(|(_, r)| Rect::new(r.x + area.x, r.y + area.y - scroll, r.w, r.h).contains(x, y)).map(|(id, _)| id.to_string());
            if let Some(id) = hit {
                self.timeline_centre(&id, now);
            }
            return;
        }
        let hit = plan.rows.iter().find(|r| r.rect.contains(x, y)).map(|r| r.index);
        if let Some(i) = hit {
            let id = self.timeline_view().map(|v| v.data.rows[i].id.clone()).unwrap_or_default();
            self.timeline_centre(&id, now);
        }
    }

    /// Whether a click at (x, y) (logical) is on What's running while the
    /// view is open: it goes to the board's buttons, as on the map.
    pub(in crate::scene) fn timeline_board_click(&self, x: f32, y: f32) -> bool {
        self.timeline_view().is_some() && self.layout.board.contains(x, y) && !self.timeline_rect().contains(x, y)
    }

    /// A What's running button pressed while the view is open. The ones
    /// that act on the board itself work beside the view; the rest open
    /// something on the map (a debrief, the run log, the review list), so
    /// the view goes back to the map first and they show there.
    pub(in crate::scene) fn timeline_press(&mut self, button: Button, now: Instant) {
        if !matches!(button, Button::BoardFold | Button::Close(_) | Button::Keep(_) | Button::PutBack(_)) {
            self.close_timeline(now);
        }
        self.press(button, now);
    }

    /// The top bar's words: the question's title and its counts; with the
    /// lineage layer on (6.8b), its drawn lines' pushed, pulled and unsaid.
    pub(in crate::scene) fn timeline_top_words(&self) -> Option<(String, String, Option<[usize; 3]>)> {
        let view = self.timeline_view()?;
        let title = self.graph.get(&view.data.question).map(|t| t.title.clone()).unwrap_or_default();
        let push = view.layer.as_ref().filter(|_| view.lines).map(|l| l.tally(&view.data)).map(|k| [k.pushed, k.pulled, k.unsaid]);
        Some((title, view.data.counts_words(), push))
    }

    /// Just changed's lines while the view is open: the newest message,
    /// then the question's pages and how to centre one.
    pub(in crate::scene) fn timeline_screen_lines(&mut self, width: f32, lines: usize) -> Option<Vec<crate::scene::panel::ScreenLine>> {
        let view = self.timeline_view()?;
        let t = self.theme.clone();
        // The question's pages; the layer's LINEAGE rows said apart (6.8a).
        let k = view.data.count(Group::Lineage);
        let n = view.data.rows.len() - k;
        let undated = view.data.count(Group::NoDate);
        let m = view.mw.pages.len();
        let lineage = if k > 0 { format!(" · {k} LINEAGE") } else { String::new() };
        // One line each, as the mock-up's Just changed (its line 3).
        let mut counts = vec![format!("{n} PAGE{} · {undated} UNDATED{lineage}", if n == 1 { "" } else { "S" }),format!("MEANWHILE {m} PAGE{}", if m == 1 { "" } else { "S" }), "ENTER MAKES A PAGE THE CENTRE".to_string()];
        // The layer on (6.8b): its lines' how-known and carrier tally first.
        if let Some(layer) = view.layer.as_ref().filter(|_| view.lines) {
            counts.insert(0, layer.tally(&view.data).known_line());
        }
        let (first, colour) = match &self.said {
            Some(said) => (said.text.clone(), if said.error { t.alarm } else { t.new_ink }),
            None => ("TIMELINE · T BACK TO THE MAP".to_string(), t.ink2),
        };
        let s = self.scale;
        let look = self.px(crate::scene::panel::LOOK_SCREEN);
        let lines = lines.max(1);
        let message = self.text.wrap(&first, look, width * s, lines.saturating_sub(1).max(1));
        let mut out: Vec<crate::scene::panel::ScreenLine> = message.into_iter().map(|text| crate::scene::panel::ScreenLine { text, colour }).collect();
        for line in counts {
            let room = lines.saturating_sub(out.len());
            if room == 0 {
                break;
            }
            out.extend(self.text.wrap(&line, look, width * s, room).into_iter().map(|text| crate::scene::panel::ScreenLine { text, colour: t.notes }));
        }
        out.truncate(lines);
        Some(out)
    }
}
