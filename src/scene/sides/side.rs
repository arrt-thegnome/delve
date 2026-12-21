//! The Sides view's words beside it: the side pane (the chosen crux, or
//! On no crux, or No stance), the top bar's, Just changed's, and what
//! tests ask of the layout.

use super::*;

const LOOK_EYEBROW: Look = Look::data(13.0);
const LOOK_TITLE: Look = Look::read(19.0).bold();
const LOOK_KEY: Look = Look::data(13.0);
const LOOK_BODY: Look = Look::read(15.0).for_reading();
const LOOK_ITEM: Look = Look::read(14.0);
/// The facts' word column (the mock-up's `.kv`).
const KEY_W: f32 = 124.0;

/// What the side pane shows of the chosen row.
struct Pane {
    eyebrow: String,
    agent: bool,
    title: String,
    facts: Vec<(&'static str, String, Rgb)>,
    settles: String,
    list_head: &'static str,
    /// Each card on the row: its title, its tail ("for · documented") and
    /// the tail's ink.
    items: Vec<(String, String, Rgb)>,
}

impl Scene {
    fn sd_pane(&self) -> Option<Pane> {
        let view = self.sides_view()?;
        let t = &self.theme;
        let data = &view.data;
        let cards = layout::row_cards(data, view.row);
        let side = |want: Side| {
            let list: Vec<&Card> = cards.iter().filter(|(s, _)| *s == want).map(|(_, c)| *c).collect();
            let (read, all) = list.iter().fold((0, 0), |(r, a), c| (r + c.read, a + c.sources));
            format!("{} page{} · {read} of {all} read", list.len(), if list.len() == 1 { "" } else { "s" })
        };
        let items = cards.iter().map(|(s, c)| {
            let (word, label, ink) = draw::foot(t, c, *s);
            (c.title.clone(), format!("{word}{label}"), ink)
        });
        let items: Vec<(String, String, Rgb)> = items.collect();
        let pane = match data.cruxes.get(view.row) {
            Some(crux) => {
                let mut facts = vec![("FOR", side(Side::For), t.ink), ("AGAINST", side(Side::Against), t.ink)];
                if crux.agent {
                    let model = self.graph.get(&crux.id).and_then(|p| p.model.clone()).unwrap_or_else(|| "an agent".into());
                    facts.push(("MADE BY", model, t.agent));
                    facts.push(("WAITING", "for you, on the map".into(), t.agent));
                }
                Pane { eyebrow: "THE CRUX".into(), agent: crux.agent, title: crux.title.clone(), facts, settles: crux.settles.clone(), list_head: "ON THIS CRUX", items }
            }
            None if view.row == data.cruxes.len() => {
                let title = if data.cruxes.is_empty() { NO_CRUXES } else { ON_NO_CRUX };
                Pane { eyebrow: "ON NO CRUX".into(), agent: false, title: title.into(), facts: vec![("FOR", side(Side::For), t.ink), ("AGAINST", side(Side::Against), t.ink)], settles: String::new(), list_head: "ON THIS ROW", items }
            }
            None => Pane { eyebrow: "NO STANCE".into(), agent: false, title: NO_STANCE.into(), facts: vec![("PAGES", side(Side::NoStance), t.ink)], settles: String::new(), list_head: "ON THIS ROW", items },
        };
        Some(pane)
    }

    /// The side pane while the view is open: the chosen crux (or row), its
    /// sides' pages and reads, who made it, what would settle it, and the
    /// pages on it, as far as they fit; What's running stays under it.
    pub(in crate::scene) fn sides_side_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(side) = self.layout.side else { return Vec::new() };
        let Some(pane) = self.sd_pane() else { return Vec::new() };
        let t = self.theme.clone();
        let board_top = if self.layout.board.y > side.y { self.layout.board.y } else { side.bottom() };
        let area = Rect::new(side.x, side.y, side.w, (board_top - side.y).max(0.0));
        let mut quads = self.look().notes(&self.ctx(), area);
        let (x, w) = (area.x + 16.0, area.w - 32.0);
        let bottom = area.bottom() - 10.0;
        let mut y = area.y + 12.0;
        let lh = self.sd_line_h(LOOK_KEY);
        // The eyebrow and how to go back.
        let e = self.text(gpu, &self.label(&pane.eyebrow), LOOK_EYEBROW);
        self.put(&mut quads, &e, x, y, t.ink2, 1.0);
        let mut ex = x + e.w;
        if pane.agent {
            // A tail inside the label: low, as "The crux · agent's".
            let tail = if self.look().label_words().sentence { crate::looks::lower_case(" · AGENT'S") } else { " · AGENT'S".to_string() };
            let a = self.text(gpu, &tail, LOOK_EYEBROW);
            self.put(&mut quads, &a, ex, y, t.agent, 1.0);
            ex += a.w;
        }
        let hint = self.label("B OR ESC: THE MAP");
        if self.sd_measure(&hint, LOOK_EYEBROW) + 20.0 < x + w - ex {
            let h = self.text(gpu, &hint, LOOK_EYEBROW);
            self.put(&mut quads, &h, x + w - h.w, y, t.dim, 1.0);
        }
        y += lh + 6.0;
        let th = self.sd_line_h(LOOK_TITLE);
        for line in self.sd_wrap(&pane.title, LOOK_TITLE, w, 4) {
            let shown = self.text(gpu, &line, LOOK_TITLE);
            self.put(&mut quads, &shown, x, y, t.ink, 1.0);
            y += th;
        }
        y += 8.0;
        for (key, value, ink) in &pane.facts {
            if y + lh > bottom {
                return quads;
            }
            let k = self.text(gpu, key, LOOK_KEY);
            self.put(&mut quads, &k, x, y, t.ink2, 1.0);
            let (v, _) = self.fitted(gpu, value, LOOK_KEY, w - KEY_W);
            self.put(&mut quads, &v, x + KEY_W, y, *ink, 1.0);
            y += lh + 2.0;
        }
        if !pane.settles.is_empty() {
            y += 8.0;
            let bl = self.sd_line_h(LOOK_BODY);
            let room = ((bottom - y) / bl).floor().max(0.0) as usize;
            // Wrapped with room for the lead drawn bold (wider than the wrap's).
            let extra = (self.sd_measure(SETTLE, LOOK_BODY.bold()) - self.sd_measure(SETTLE, LOOK_BODY)).max(0.0);
            let lines = self.sd_wrap(&format!("{SETTLE} {}", pane.settles), LOOK_BODY, w - extra, room.min(5));
            for (i, line) in lines.iter().enumerate() {
                match line.strip_prefix(SETTLE).filter(|_| i == 0) {
                    Some(rest) => {
                        let lead = self.text(gpu, SETTLE, LOOK_BODY.bold());
                        self.put(&mut quads, &lead, x, y, t.notes, 1.0);
                        let (shown, _) = self.fitted(gpu, rest, LOOK_BODY, (w - lead.w).max(0.0));
                        self.put(&mut quads, &shown, x + lead.w, y, t.notes, 1.0);
                    }
                    None => {
                        let shown = self.text(gpu, line, LOOK_BODY);
                        self.put(&mut quads, &shown, x, y, t.notes, 1.0);
                    }
                }
                y += bl;
            }
        }
        y += 12.0;
        if y + 2.0 * lh > bottom {
            return quads;
        }
        let head = self.text(gpu, &self.heading_label(pane.list_head), LOOK_KEY.bold());
        self.put(&mut quads, &head, x, y, t.ink, 1.0);
        y += lh + 4.0;
        let il = self.sd_line_h(LOOK_ITEM).max(lh) + 8.0;
        let n = pane.items.len();
        for (i, (title, tail, ink)) in pane.items.iter().enumerate() {
            // The last line that fits says how many are left, when some are.
            let left = n - i;
            if y + il > bottom || (left > 1 && y + 2.0 * il > bottom) {
                let (more, _) = self.fitted(gpu, &format!("+{left} more on this row"), LOOK_KEY, w);
                self.put(&mut quads, &more, x, y + 4.0, t.ink2, 1.0);
                break;
            }
            let tw = self.sd_measure(tail, LOOK_KEY).min(w * 0.5);
            let (tl, _) = self.fitted(gpu, tail, LOOK_KEY, tw);
            self.put(&mut quads, &tl, x + w - tl.w, y + 4.0, *ink, 1.0);
            let (name, _) = self.fitted(gpu, title, LOOK_ITEM, (w - tl.w - 8.0).max(0.0));
            self.put(&mut quads, &name, x, y + 4.0, t.ink2, 1.0);
            self.solid(&mut quads, Rect::new(x, y + il - 1.0, w, 1.0), t.rule, 1.0);
            y += il;
        }
        quads
    }

    /// The top bar's words: the question's title, its counts, its cruxes'
    /// count, and whether they're an agent's.
    pub(in crate::scene) fn sides_top_words(&self) -> Option<(String, String, String, bool)> {
        let view = self.sides_view()?;
        let title = self.graph.get(&view.data.question).map(|t| t.title.clone()).unwrap_or_default();
        let (counts, cruxes, agent) = draw::head_words(&view.data);
        Some((title, format!("{counts} · "), cruxes, agent))
    }

    /// Just changed's lines while the view is open: the newest message
    /// (unless it's the opening's), then "Sides of TITLE:", the question's
    /// pages and cruxes, and the cruxes waiting (the mock-up's three).
    pub(in crate::scene) fn sides_screen_lines(&mut self, width: f32, lines: usize) -> Option<Vec<crate::scene::panel::ScreenLine>> {
        use crate::scene::panel::ScreenLine;
        let view = self.sides_view()?;
        let t = self.theme.clone();
        let d = &view.data;
        let pages = d.plate.for_.pages + d.plate.against.pages + d.no_stance_count;
        let n = d.cruxes.len();
        let title = self.graph.get(&d.question).map(|q| q.title.clone()).unwrap_or_default();
        let head = format!("Sides of {title}:");
        let mut counts = vec![head.clone(), format!("{pages} page{} · {n} crux{} · B: the map", if pages == 1 { "" } else { "s" }, if n == 1 { "" } else { "es" })];
        let waiting = d.cruxes.iter().filter(|c| c.agent).count();
        if waiting > 0 {
            let whose = if waiting == n { format!("{n} {}, AN AGENT'S", if n == 1 { "CRUX" } else { "CRUXES" }) } else { format!("{waiting} OF {n} CRUXES AN AGENT'S") };
            counts.push(format!("{whose}, WAITING"));
        }
        let look = self.px(crate::scene::panel::LOOK_SCREEN);
        let s = self.scale;
        let lines = lines.max(1);
        let mut out: Vec<ScreenLine> = match &self.said {
            Some(said) if said.text != head => {
                let colour = if said.error { t.alarm } else { t.new_ink };
                self.text.wrap(&said.text, look, width * s, lines.saturating_sub(1).max(1)).into_iter().map(|text| ScreenLine { text, colour }).collect()
            }
            _ => Vec::new(),
        };
        for line in counts {
            let room = lines.saturating_sub(out.len());
            if room == 0 {
                break;
            }
            out.extend(self.text.wrap(&line, look, width * s, room).into_iter().map(|text| ScreenLine { text, colour: t.notes }));
        }
        out.truncate(lines);
        Some(out)
    }

    /// The side pane's words: (EYEBROW, ...), (TITLE, ...), its facts,
    /// (SETTLES, ...), then (ON, "title · tail") per page.
    #[cfg(test)]
    pub fn sides_side_words(&mut self) -> Vec<(String, String)> {
        let Some(p) = self.sd_pane() else { return Vec::new() };
        let mut out = vec![("EYEBROW".to_string(), p.eyebrow), ("TITLE".to_string(), p.title)];
        out.extend(p.facts.into_iter().map(|(k, v, _)| (k.to_string(), v)));
        out.push(("SETTLES".to_string(), p.settles));
        out.extend(p.items.into_iter().map(|(title, tail, _)| ("ON".to_string(), format!("{title} · {tail}"))));
        out
    }
}
