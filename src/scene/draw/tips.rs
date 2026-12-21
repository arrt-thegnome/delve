//! The tooltip (a cut name, whole, over it) and the side panel's heading.

use super::*;

const TIP_LINE: f32 = 19.0;

impl Scene {
    /// The full name of a cut-off cell (or the hub, or a source's words),
    /// over it: what's pointed at, else the selection's. Wrapped to as many
    /// as `TIP_LINES` lines, so a long title is whole even in a small window.
    pub(in crate::scene) fn tooltip_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        // (Only a tip in the window being drawn: the other window's waits
        // for its own frame.)
        let (tip_here, sel_here) = (self.tip.as_ref().is_some_and(|(r, _)| self.here(*r)), self.tip_sel.as_ref().is_some_and(|(r, _)| self.here(*r)));
        let tip = if tip_here { self.tip.take() } else { None };
        let sel = if sel_here { self.tip_sel.take() } else { None };
        let Some((cell, title)) = tip.or(sel) else { return Vec::new() };
        #[cfg(test)]
        {
            self.tip_shown = Some((cell, title.clone()));
        }
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        let window = self.window_of(cell);
        // Wide enough for a source's citation (a tick's tip), not just a name.
        let max = 900.0f32.min(window.w - 40.0);
        let look = self.px(LOOK_PLATE);
        let lines = self.text.wrap(&title, look, max * s, TIP_LINES);
        let shown: Vec<Shown> = lines.iter().map(|l| self.text(gpu, l, LOOK_PLATE)).collect();
        let w = shown.iter().map(|l| l.w).fold(0.0, f32::max) + 20.0;
        let tip_line = TIP_LINE * self.line_k(LOOK_PLATE);
        let h = 28.0 + (shown.len().max(1) - 1) as f32 * tip_line;
        let x = (cell.x + cell.w / 2.0 - w / 2.0).clamp(window.x + 10.0, (window.right() - w - 10.0).max(window.x + 10.0));
        let y = if cell == self.layout.hub {
            // The hub's own: over the hub's top, kept on the die, so it never
            // hides the cells around it, the line under it or the notes.
            let die = self.layout.die;
            (cell.y + 4.0).min(die.bottom() - h - 4.0).max(die.y + 4.0)
        } else if cell.y - h - 6.0 > self.layout.top.bottom() {
            cell.y - h - 6.0
        } else {
            cell.bottom() + 6.0
        };
        quads.extend(self.look().tooltip(&self.ctx(), Rect::new(x, y, w, h)));
        let first_h = shown.first().map_or(0.0, |l| l.h);
        for (i, line) in shown.iter().enumerate() {
            self.put(&mut quads, line, x + 10.0, y + (28.0 - first_h) / 2.0 + i as f32 * tip_line, t.ink_bright, 1.0);
        }
        quads
    }

    /// The side panel's heading: the page's kind and name.
    pub(in crate::scene) fn head_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        // (Its edge runs down the side panel: to the machine panel, or the
        // page window's foot.)
        let mut quads = self.look().heading(&self.ctx(), r, self.layout.side.map_or(self.layout.panel.y, |s| s.bottom()));
        let page = self.thought().clone();
        let (kind, _) = kind_of(&page);
        // ("Open question" where the look sets labels in sentence case.)
        // (A look that engraves its headings keeps them in capitals, after
        // its own name for the panel: "TERMINAL · THE PAGE · OPEN QUESTION".)
        // (Without the look's name on a page an agent made: "Made by"
        // and its model need the room, whole.)
        let look = self.look();
        let words = match look.heading_name().filter(|_| page.model.is_none()) {
            None if page.model.is_some() && look.heading_name().is_some() => {
                if look.engraved_headings() { format!("THE PAGE · {kind}") } else { self.label(&format!("THE PAGE · {kind}")) }
            }
            Some(name) if look.engraved_headings() => format!("{name} · THE PAGE · {kind}"),
            Some(name) => self.label(&format!("{name} · THE PAGE · {kind}")),
            None if look.label_words().sentence && !look.engraved_headings() => self.label(kind),
            None => format!("THE PAGE · {kind}"),
        };
        let tag = self.text(gpu, &words, self.label_face(LOOK_TAG));
        self.put(&mut quads, &tag, r.x + 20.0, r.y + 12.0, self.label_colour(), 1.0);
        // The model that made it, in full.
        if let Some(model) = &page.model {
            let (by, _) = self.fitted(gpu, &format!("{} {model}", self.label("MADE BY")), LOOK_KEY, r.w - 40.0 - tag.w - 12.0);
            self.put(&mut quads, &by, r.x + 20.0 + tag.w + 12.0, r.y + 12.0 + (tag.h - by.h) / 2.0, t.agent, 1.0);
        }
        // The whole title, over as many lines as it needs (the layout grew
        // the heading for them), up to `HEAD_LINES`.
        let head_look = self.titled(LOOK_HEAD);
        let wrapped = if self.page_mode_on() { Vec::new() } else { self.text.wrap(&page.title, self.px(head_look), (r.w - 40.0) * s, plex::HEAD_LINES) };
        let mut y = r.y + 28.0;
        for line in &wrapped {
            let shown = self.text(gpu, line, head_look);
            self.put(&mut quads, &shown, r.x + 20.0, y, t.ink_bright, 1.0);
            y += plex::HEAD_LINE;
        }
        quads.extend(self.look().heading_rule(&self.ctx(), r));
        quads
    }
}
