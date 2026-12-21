//! The die's ground, the trail (a frame for each level in, round the die)
//! and the scale bar.

use super::*;

impl Scene {
    /// The die's ground: its fill pattern, seal ring and scale bar (these
    /// stay still while the map zooms).
    pub(super) fn die_back(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let s = self.scale;
        let d = self.layout.die;
        let look = self.look();
        let (w, h) = ((d.w * s).round() as u32, (d.h * s).round() as u32);
        if self.fill.as_ref().is_none_or(|(size, _)| *size != (w, h)) {
            self.fill = look.die_fill(w, h, s).map(|mask| ((w, h), gpu.picture(&[mask])));
        }
        // The ripple lifts the pattern's dots, in the shader (`View::ripple`);
        // everything on the die is drawn over them.
        look.die_ground(&self.ctx(), d, self.fill.as_ref().map(|(_, picture)| picture))
    }

    /// The trail: a frame for each level in, round the die, the nearest
    /// named in its top edge (a click goes back out to it), and the scale.
    pub(super) fn trail_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let d = self.layout.die;
        let room = d;
        let bottom = d.bottom();
        // Levels in by parent links from Library (not clicks): an orphan
        // has none.
        let path = self.path.clone();
        let depth = self.depth();
        let levels = depth.unwrap_or(0);
        let margin = (self.layout.inner.x - d.x).min(self.layout.inner.y - d.y);
        let gap = if margin >= 30.0 { 7.0 } else { 3.0 };
        let shown = levels.min(if margin >= 30.0 { 3 } else { 2 });
        // Going in, the name that joins the trail slides in from the right
        // (not on the first frame, not going up or across).
        let now = self.frame_now;
        let above: Vec<String> = path[..levels.min(path.len())].to_vec();
        if let Some(seen) = &self.trail.seen {
            if self.transitions_on() {
                for at in crate::motion::joined(seen, &above) {
                    self.trail.slides.entry(above[at].clone()).or_insert(now);
                }
            }
        }
        self.trail.seen = Some(above);
        self.trail.slides.retain(|_, start| now.saturating_duration_since(*start) < crate::motion::SLIDE);
        let look = self.look();
        let c = self.ctx();
        // At a debrief page stop, the run's way from its centre: its frames
        // and names lit, drawing in with the links (`connects.rs`).
        let way = self.way_on_trail().filter(|_| self.zoom.is_none());
        let way_k = self.connects_level(now);
        for k in 0..shown {
            let on_way = way.is_some_and(|(at, _)| levels - shown + k >= at);
            let lit = if on_way { way_k } else { 0.0 };
            quads.extend(look.trail_frame_lit(&c, room.inset(7.0 + gap * k as f32), k + 1 == shown, lit));
        }
        // The pages above this one on the chain, nearest last, in the top
        // margin (LIBRARY › FAITH): a click goes up to it.
        let header_y = room.y + 7.0 + gap * shown as f32 + 2.0;
        let mut crumb_right = room.x + 12.0 + gap * shown as f32;
        if margin >= 30.0 && levels > 0 {
            let y = header_y;
            let mut x = crumb_right;
            let first = levels.saturating_sub(3);
            for at in first..levels {
                let Some(id) = path.get(at) else { continue };
                let Some(title) = self.graph.get(id).map(|p| p.title.clone()) else { continue };
                let is_home_crumb = self.graph.is_home(id);
                let on_way = way.is_some_and(|(from, _)| at >= from);
                // 12 px: a control the user reads, not just a tag. The run's
                // centre marked ◆ at a debrief stop.
                let title = if way.is_some_and(|(from, _)| at == from) { format!("◆ {title}") } else { title };
                let crumb = self.label_title(&title);
                let (word, _) = self.fitted(gpu, &crumb, self.label_face(LOOK_KEY), 180.0);
                let r = Rect::new(x - 3.0, y - 2.0, word.w + 22.0, word.h + 4.0);
                // Sliding in: drawn right of its place and faint, clicked where it lands.
                let (dx, alpha) = match path.get(at).filter(|_| self.transitions_on()).and_then(|id| self.trail.slides.get(id)) {
                    Some(start) => crate::motion::slide(*start, now),
                    None => (0.0, 1.0),
                };
                let mut icon = if is_home_crumb {
                    look.home_icon(&c, Rect::new(x + dx, y + (word.h - 11.0) / 2.0, 11.0, 11.0), t.bus_parents)
                } else {
                    look.depth(&c, x + dx, y + (word.h - 9.0) / 2.0, 9.0, levels - at)
                };
                for q in &mut icon {
                    q.tint[3] *= alpha;
                }
                quads.extend(icon);
                if on_way && way_k > 0.0 {
                    // Lit: the brightest ink, underlined (words, not colour alone).
                    let ink = crate::motion::breathe(self.label_colour(), t.ink_bright, way_k);
                    self.put(&mut quads, &word, x + dx + 13.0, y, ink, alpha);
                    self.solid(&mut quads, Rect::new(x + dx + 13.0, y + word.h + 1.0, word.w * way_k, 2.0), t.ink_bright, alpha);
                } else {
                    self.put(&mut quads, &word, x + dx + 13.0, y, self.label_colour(), alpha);
                }
                self.button(r, Button::Ancestor(at));
                self.crumbs.push((at, r));
                x += word.w + 34.0;
                if at + 1 < levels {
                    let sep = self.text(gpu, "›", LOOK_KEY);
                    self.put(&mut quads, &sep, x - 18.0, y, t.dim, 1.0);
                }
            }
            crumb_right = x;
            // After the names, the way said in words.
            if let Some((_, steps)) = way {
                let said = self.label(&format!("· THE RUN'S WAY, {steps} STEP{} TO HERE", if steps == 1 { "" } else { "S" }));
                let (words, _) = self.fitted(gpu, &said, self.label_face(LOOK_KEY), (d.right() - x - 30.0).max(0.0));
                // Only where it covers no card (the card's words say it anyway).
                let r = Rect::new(x - 8.0, y - 2.0, words.w, words.h + 4.0);
                let covers = self.layout.groups.iter().flat_map(|g| g.cells.iter()).map(|(_, c)| *c).chain([self.layout.hub]).any(|c| r.x < c.right() && c.x < r.right() && r.y < c.bottom() && c.y < r.bottom());
                if words.w > 0.0 && x + words.w < d.right() - 20.0 && !covers {
                    self.put(&mut quads, &words, x - 8.0, y, t.ink2, 1.0);
                    crumb_right = r.right() + 12.0;
                }
            }
        }
        if margin >= 24.0 && !self.layout.compact {
            let right = d.right() - (12.0 + gap * shown as f32);
            quads.extend(self.map_view_switcher(gpu, header_y, right, crumb_right));
        }
        if !self.layout.compact {
            // Inside the innermost trail frame, clear of its line.
            let inset = if shown > 0 { 7.0 + gap * (shown - 1) as f32 } else { 0.0 };
            quads.extend(self.scale_bar(gpu, room, bottom, inset, &path, depth));
        }
        quads
    }

    /// The map header's view switcher (Map | Timeline | Lineage | PDF), top-right
    /// across from the breadcrumb (and over Timeline/Lineage cover views so it
    /// switches back to Map too). Omitted if it would collide with the
    /// breadcrumb or any card/hub.
    pub(super) fn map_view_switcher(&mut self, gpu: &Gpu, header_y: f32, right: f32, min_x: f32) -> Vec<Quad> {
        const H: f32 = 22.0;
        const GAP: f32 = 4.0;
        const PAD: f32 = 8.0;
        let Some(current) = self.active_map_view() else { return Vec::new() };
        let t = self.theme.clone();
        let face = self.label_face(LOOK_KEY);
        let tl_dim = self.map_view_refused(MapView::Timeline);
        let lin_dim = self.map_view_refused(MapView::Lineage);
        let pdf_dim = self.map_view_refused(MapView::Pdf);
        let tl_key = self.actions.key_for("core.toggle_timeline").map(str::to_string);
        let lin_key = self.actions.key_for("core.toggle_lineage").map(str::to_string);
        let pdf_key = self.actions.key_for("core.toggle_pdf_cover").map(str::to_string);
        let items: [(MapView, String, Option<String>, bool, bool); 4] = [
            (MapView::Map, self.label("MAP"), None, current == MapView::Map, false),
            (MapView::Timeline, self.label("TIMELINE"), tl_key, current == MapView::Timeline, tl_dim),
            (MapView::Lineage, self.label("LINEAGE"), lin_key, current == MapView::Lineage, lin_dim),
            (MapView::Pdf, "PDF".into(), pdf_key, current == MapView::Pdf, pdf_dim),
        ];
        let measured: Vec<(MapView, Shown, Option<Shown>, f32, bool, bool)> = items
            .into_iter()
            .map(|(view, word, key, active, dim)| {
                let w_shown = self.text(gpu, &word, face);
                let k_shown = key.map(|k| self.text(gpu, &k, LOOK_KEY));
                let w = PAD * 2.0 + w_shown.w + k_shown.as_ref().map_or(0.0, |k| 5.0 + k.w);
                (view, w_shown, k_shown, w, active, dim)
            })
            .collect();
        let total_w: f32 = measured.iter().map(|m| m.3).sum::<f32>() + GAP * (measured.len().saturating_sub(1)) as f32;
        let x0 = right - total_w;
        let y = (header_y - 3.0).max(self.layout.die.y + 4.0);
        let all = Rect::new(x0, y, total_w, H);
        if x0 < min_x + 16.0 {
            return Vec::new();
        }
        let covers = current == MapView::Map
            && self
                .layout
                .groups
                .iter()
                .flat_map(|g| g.cells.iter())
                .map(|(_, c)| *c)
                .chain([self.layout.hub])
                .any(|c| all.overlaps(&c));
        if covers {
            return Vec::new();
        }
        let mut quads = Vec::new();
        let mut x = x0;
        for (view, w_shown, k_shown, w, active, dim) in measured {
            let r = Rect::new(x, y, w, H);
            let hovered = !dim && self.bar_hover == Some(Button::MapView(view));
            let lit = active || hovered;
            let border = if active { t.focus } else if hovered { t.ink2 } else { t.ink };
            quads.extend(self.look().word_button(&self.ctx(), r, lit, border));
            let word_ink = if dim { t.dim } else if active || hovered { t.ink_bright } else { t.ink2 };
            self.put(&mut quads, &w_shown, x + PAD, y + (H - w_shown.h) / 2.0, word_ink, 1.0);
            if let Some(k) = k_shown {
                let key_ink = if dim { t.dim } else if hovered { t.ink2 } else { t.dim };
                self.put(&mut quads, &k, x + PAD + w_shown.w + 5.0, y + (H - k.h) / 2.0, key_ink, 1.0);
            }
            self.button(r, Button::MapView(view));
            x += w + GAP;
        }
        quads
    }

    /// The scale bar, bottom right on the die: a tick for each page on the
    /// chain from Library (left) to this one (right), − and + either side,
    /// and under it the name of the page it reads (this one, or the part
    /// under the pointer), with its ×10 per level small after it. A click
    /// on a tick goes up to that page; − up one; + back down. An orphan
    /// shows just its name. Left out where it would cover a cell.
    fn scale_bar(&mut self, gpu: &Gpu, room: Rect, bottom: f32, inset: f32, path: &[String], depth: Option<usize>) -> Vec<Quad> {
        const STEP: f32 = 36.0;
        const KNOB: f32 = 20.0;
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let title = |scene: &Self, id: &str| scene.graph.get(id).map(|p| scene.label_title(&p.title)).unwrap_or_default();
        let down = self.next_down().cloned();
        let can_up = self.can_go_up();
        let hover = self.bar_hover.clone();
        // What the words under it read.
        let (name, level) = match (&hover, depth) {
            (Some(Button::Ancestor(at)), Some(_)) if *at < path.len() => (title(self, &path[*at]), Some(*at)),
            (Some(Button::Up), Some(d)) if d > 0 => (format!("{} {}", self.label("UP TO"), title(self, &path[d - 1])), Some(d - 1)),
            (Some(Button::Down), Some(d)) if down.is_some() => (format!("{} {}", self.label("DOWN TO"), title(self, down.as_deref().unwrap_or(""))), Some(d + 1)),
            _ => (title(self, &self.focus.clone()), depth),
        };
        let number = level.map(|n| match n {
            0..=6 => format!("×{}", 10u64.pow(n as u32)),
            n => format!("×10^{n}"),
        });
        let number = number.map(|n| self.text(gpu, &n, LOOK_KEY));
        // The control row: − ticks +, only with a way up to Library.
        let ticks = if depth.is_some() { path.len() } else { 0 };
        let bar_w = STEP * ticks.saturating_sub(1).max(1) as f32;
        let row_w = if ticks > 0 { KNOB + 8.0 + bar_w + 8.0 + KNOB } else { 0.0 };
        let row_h = if ticks > 0 { KNOB + 6.0 } else { 0.0 };
        let cells: Vec<Rect> = self.layout.groups.iter().flat_map(|g| g.stations.iter().flat_map(|st| [st.plate, st.mark])).collect();
        // A long name is cut shorter before the bar is left out: between
        // two columns of cells there may be room for a short one.
        let mut placed = None;
        for room_for_name in [260.0, 150.0, 90.0] {
            let (shown, _) = self.fitted(gpu, &name, LOOK_BAR_NAME, room_for_name);
            let words_w = shown.w + number.as_ref().map(|n| n.w + 8.0).unwrap_or(0.0);
            let words_h = shown.h.max(17.0);
            let w = row_w.max(words_w);
            let h = row_h + words_h;
            let top = bottom - inset - 10.0 - h;
            // Slide left past any cell it would cover (a full column or row
            // can reach the die's bottom).
            let mut right = room.right() - inset - 14.0;
            let area = |right: f32| Rect::new(right - w - 6.0, top - 4.0, w + 12.0, h + 8.0);
            for _ in 0..cells.len() {
                let Some(hit) = cells.iter().find(|c| c.overlaps(&area(right))) else { break };
                right = hit.x - 8.0;
            }
            if area(right).x >= room.x + inset + 12.0 && !cells.iter().any(|c| c.overlaps(&area(right))) {
                placed = Some((shown, words_w, words_h, top, right));
                break;
            }
        }
        // No clear spot: leave it out (the top bar and trail say the depth).
        let Some((name, words_w, words_h, top, right)) = placed else { return quads };
        if ticks > 0 {
            let look = self.look();
            let c = self.ctx();
            let cy = top + KNOB / 2.0;
            let x0 = right - row_w;
            // −, and + at the far end: greyed (and not buttons) when there's
            // nowhere to go.
            for (x, button, on) in [(x0, Button::Up, can_up), (right - KNOB, Button::Down, down.is_some())] {
                let lit = on && hover.as_ref() == Some(&button);
                quads.extend(look.scale_knob(&c, x, cy, KNOB, on, lit, button == Button::Down));
                if on {
                    self.button(Rect::new(x - 3.0, cy - KNOB / 2.0 - 3.0, KNOB + 6.0, KNOB + 6.0), button);
                }
            }
            let bx = x0 + KNOB + 8.0;
            quads.extend(look.scale_rail(&c, bx, cy, bar_w));
            for at in 0..ticks {
                let x = bx + STEP * at as f32;
                let here = at + 1 == ticks;
                let lit = hover.as_ref() == Some(&Button::Ancestor(at));
                quads.extend(look.scale_tick(&c, x, cy, here, lit));
                if !here {
                    // Tick 0's box stops short of −'s.
                    let left = if at == 0 { x - 5.0 } else { x - STEP / 2.0 };
                    self.button(Rect::new(left, cy - 12.0, x + STEP / 2.0 - left, 24.0), Button::Ancestor(at));
                }
            }
        }
        // The words, right-aligned under the row: the name leads.
        let wy = top + row_h + (words_h - name.h) / 2.0;
        let nx = right - words_w;
        self.put(&mut quads, &name, nx, wy, t.ink, 1.0);
        if let Some(number) = number {
            self.put(&mut quads, &number, right - number.w, top + row_h + (words_h - number.h) / 2.0, t.dim, 1.0);
        }
        quads
    }
}
