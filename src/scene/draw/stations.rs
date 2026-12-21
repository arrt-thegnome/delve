//! The die's stations: each page's plate (a card on the map, with its
//! words, marks and lights), and the arrival ring once the zoom lands.

use super::*;

const LOOK_PLATE_SMALL: Look = Look::read(13.0);

impl Scene {
    /// "You are here": once the zoom lands, a soft ring closes onto the
    /// page's plate, and the card for the page you came from glows and
    /// fades, so the way back shows.
    pub(in crate::scene) fn arrival_quads(&self, now: Instant) -> Vec<Quad> {
        use crate::motion::{playing, smooth, soft_out, ARRIVE, ARRIVE_FROM, CAME_FROM};
        let mut quads = Vec::new();
        let Some((start, came)) = self.arrived.as_ref().filter(|_| self.transitions_on() && self.zoom.is_none()) else { return quads };
        let (look, c) = (self.look(), self.ctx());
        let edge = |r: Rect, width: f32, alpha: f32| look.edge(&c, r, 0.01, width, c.t.focus, alpha);
        if let Some(p) = playing(*start, now, ARRIVE) {
            let ring = self.layout.hub.inset(-5.0 - ARRIVE_FROM * (1.0 - soft_out(p)));
            // In quickly, then gone as it reaches the plate's own ring.
            let a = (p * 5.0).min(1.0) * (1.0 - p).sqrt();
            quads.extend(edge(ring, 2.0, 0.9 * a));
            quads.extend(edge(ring.inset(-4.0), 1.0, 0.35 * a));
        }
        let plate = came.as_ref().and_then(|id| {
            self.layout.groups.iter().find_map(|g| g.stations.iter().find(|st| self.list(g.group).get(st.index).is_some_and(|n| &n.id == id)).map(|st| st.plate))
        });
        if let (Some(p), Some(plate)) = (playing(*start, now, CAME_FROM), plate) {
            let a = 1.0 - smooth(p);
            quads.extend(edge(plate.inset(-3.0), 2.0, 0.9 * a));
            quads.extend(edge(plate.inset(-7.0), 2.0, 0.35 * a));
        }
        quads
    }

    /// One neighbour: its trace, its mark, its plate with name and words.
    /// `lit` (0 to 1): the pointer is on it, so its trace is lit. `cut`:
    /// it's in the last row of a side with more than fits, its plate fading
    /// toward the die at the top (true) or bottom edge; its words don't.
    pub(super) fn station_quads(&mut self, gpu: &Gpu, group: Group, st: &Station, n: &Neighbour, lit: f32, cut: Option<bool>) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        // The fold of agent pages on a long bus (`fold.rs`).
        if n.id == crate::scene::fold::FOLD_ID {
            return self.fold_quads(gpu, group, st, lit, cut);
        }
        let Some(page) = self.graph.get(&n.id).cloned() else { return quads };
        let selection = Selection::Cell(group, st.index);
        let selected = self.selection == selection;
        // While the selection's frame glides here, it carries the edge.
        let ringed = selected && self.glide_rect(self.frame_now).is_none();
        let hovered = self.hover == Some(selection);
        // Outside the lens: dashed, its words at 55%. Just after the lens
        // changed, a card whose fading changed goes there over a moment
        // (its words fade; the outline turns halfway).
        let faded_now = !self.in_lens(&page);
        let lens_fade = self.lens_change.as_ref().filter(|_| self.hover_motion_on()).and_then(|(old, start)| {
            let before = !in_lens_of(old.as_deref(), &self.graph, &page);
            let p = crate::motion::playing(*start, self.frame_now, crate::motion::LENS_FADE)?;
            (before != faded_now).then_some((before, crate::motion::smooth(p)))
        });
        // Words outside the lens at 55%.
        let strength = |faded: bool| if faded { 0.55 } else { 1.0 };
        let (faded, alpha) = match lens_fade {
            Some((before, e)) => (if e < 0.5 { before } else { faded_now }, lerp(strength(before), strength(faded_now), e)),
            None => (faded_now, strength(faded_now)),
        };
        let (look, c) = (self.look(), self.ctx());
        let mut bus = group_metal(&t, group);
        if lit > 0.0 {
            bus = crate::motion::breathe(bus, t.ink_bright, lit * crate::motion::lift_top(bus, t.ink_bright, crate::motion::HOVER_RATIO));
            quads.extend(look.halo(&c, &[st.port, st.pin], 3.0, bus, lit));
        }
        // The trace: siblings share a parent, so theirs is plain metal.
        let (trace, words) = trace_of(n);
        let now = self.frame_now;
        let live = self.signals_traces_on();
        // A link that just appeared: its trace grows from the bus to the mark.
        // A trace is short, so the card fades in with it (from a quarter).
        let drawing = self.drawing_in.get(&n.id).filter(|_| live).and_then(|start| crate::motion::playing(*start, now, crate::motion::DRAW_IN)).map(crate::motion::soft_out);
        let pin = match drawing {
            Some(e) => [lerp(st.port[0], st.pin[0], e), lerp(st.port[1], st.pin[1], e)],
            None => st.pin,
        };
        if group == Group::Siblings {
            quads.extend(look.sibling_wire(&c, st.port, pin, bus));
        } else {
            // A label just changed: the old build fades out as the new one fades in.
            let change = self.relabels.get(&pair(&self.focus, &n.id)).filter(|_| live).and_then(|(old, start)| crate::motion::playing(*start, now, crate::motion::RELABEL).map(|p| (*old, p)));
            match change {
                Some((old, p)) => {
                    let e = crate::motion::smooth(p);
                    // A short trace: a glow round it fading out draws the eye.
                    let mut glow = look.trace_glow(&c, st.port, pin);
                    dim(&mut glow, 0.45 * (1.0 - e));
                    quads.extend(glow);
                    let mut before = look.trace(&c, st.port, pin, old, bus);
                    dim(&mut before, 1.0 - e);
                    let mut after = look.trace(&c, st.port, pin, trace, bus);
                    dim(&mut after, e);
                    quads.extend(before);
                    quads.extend(after);
                }
                None => quads.extend(look.trace(&c, st.port, pin, trace, bus)),
            }
        }
        let card_from = quads.len();
        let mini = self.mini(&n.id);
        let is_home = self.graph.is_home(&page.id);
        let (kind, outline) = kind_of(&page);
        if is_home && super::hub::is_plain_home_page(&page) {
            quads.extend(super::hub::home_port_badge_quads(look, &c, st.mark, selected));
        } else {
            quads.extend(look.kind_mark(&c, st.mark, mini, kind, outline, page.proposed, selected));
        }
        let state = PlateState { selected, hovered, ringed, proposed: page.proposed };
        let inks = look.plate_inks(&t, state);
        let (ink, ink2) = (inks.ink, inks.ink2);
        let p = st.plate;
        quads.extend(look.plate(&c, Plate { rect: p, outline, fill: inks.fill, edge: inks.edge, width: inks.width, dashed: faded }));
        if is_home {
            quads.extend(look.home_plate_crest(&c, p));
        }
        if let Some(top) = cut {
            quads.extend(look.plate_cut(&c, p, top));
        }
        // The page's own links as chip legs, with their counts (`legs.rs`).
        // The jump legs go on the plate's edge away from its mark, which
        // sits on the trace's side: the left edge, the right for a cell
        // beside the centre (its mark and trace are on its left).
        if look.legs() {
            self.legs_quads(gpu, &mut quads, p, mini, group == Group::Siblings, alpha);
        }
        let room = p.w - 16.0;
        // An agent made it in a run and you haven't been there yet: a "new"
        // light (its lamp blinks; the word stays): over the plate's top right
        // corner, clear of the mark, so the kind words keep their room; on a
        // compact plate, inside it, and the name stops short of it.
        let compact = p.h < 60.0;
        let top_room = match (self.is_new(&n.id), compact) {
            (true, true) => room - self.new_light(gpu, &mut quads, p.right() - 5.0, p.y + 4.0, &n.id) - 6.0,
            (true, false) => {
                self.new_light(gpu, &mut quads, p.right(), p.y - 17.0, &n.id);
                room
            }
            _ => room,
        };
        // The bottom line stops short of a work's memory grid (bottom right),
        // and of the jump count box across its bottom corner (`legs.rs`):
        // on the left edge the foot words start past it.
        let jump_box = if look.legs() { crate::scene::legs::jump_box_inside(mini.jumps, self.text.measure(&mini.jumps.to_string(), self.px(LOOK_KEY.bold())) / s) } else { 0.0 };
        let jumps_right = group == Group::Siblings;
        let foot_left = if jumps_right { 0.0 } else { jump_box };
        let bottom_room = if matches!(outline, Outline::Work) { room - 20.0 } else { room } - jump_box;
        // How the look sets a plate's words (Silicon: left, the kind above
        // the name, in capitals).
        let pw = look.plate_words();
        let lower = |w: &str| if look.label_words().sentence { crate::looks::lower_case(w) } else { w.to_string() };
        let name_look = |l: Look| Look { bold: l.bold || pw.bold, ..l };
        // Where a line `w` wide starts in `room` from the plate's left
        // padding: centred, or from the left.
        let at_x = |w: f32, room: f32| if pw.centred { p.x + 8.0 + ((room - w) / 2.0).max(0.0) } else { p.x + 8.0 };
        // A foot line: the same, past the jump count box on the left.
        let at_foot = |w: f32, room: f32| at_x(w, room) + foot_left;
        let mut kind_words = if is_home {
            let home_is_top = self.graph.neighbours(&page.id).parents.is_empty();
            let mut w = if home_is_top {
                "HOME · TOP OF LIBRARY".to_string()
            } else if super::hub::is_plain_home_page(&page) {
                "HOME".to_string()
            } else {
                format!("HOME · {kind}")
            };
            if page.proposed {
                w.push_str(" · AGENT'S");
            }
            w
        } else {
            let mut w = kind.to_string();
            if page.proposed {
                w.push_str(" · AGENT'S");
            }
            lower(&w)
        };
        let kind_ink = if is_home && !selected && !hovered { t.bus_parents } else { ink2 };
        // The counts in words too: on every plate on the user's screen, on the
        // picked one below it (`legs.rs`), only when the whole line fits, so
        // the kind and "agent's" stay whole (the legs' boxes still say them).
        // Where the kind shares a foot line with the link's words (a compact
        // plate, or the kind under the name), that whole line must fit with
        // the link's shortest words too, so the counts never cut the label.
        let tag_face = self.label_face(LOOK_TAG);
        let (stance_prefix, sub_words, neutral_sub) = crate::scene::card_sub::card_sub_words(&page, n, &words, mini, look.legs());
        if look.legs() && crate::scene::legs::words_shown(self.layout.size.0, selected) {
            let counts = crate::scene::legs::count_words(mini.children, mini.jumps).map(|c| lower(&c));
            let one_foot = (compact || pw.kind_under) && group != Group::Siblings;
            let (tail, line_room) = if one_foot {
                (crate::scene::card_sub::shortest_foot_tail(stance_prefix.as_deref(), &sub_words, lower), bottom_room)
            } else {
                (String::new(), top_room)
            };
            let tag = self.px(tag_face);
            let text = &mut self.text;
            kind_words = crate::scene::legs::kind_line_with_counts(&kind_words, counts.as_deref(), |line| text.measure(&format!("{line}{tail}"), tag) <= line_room * s);
        }
        // "· TO READ": least important, so it shows only when it fits whole.
        // (A list's title keeps its own case in a look's sentence case.)
        let list_mark: String = page.on_lists.iter().map(|list| format!(" · {}", self.label_title(self.graph.get(list).map_or(list.as_str(), |l| l.title.as_str())))).collect();
        let fits = |scene: &mut Scene, text: &str| scene.text.measure(text, scene.px(tag_face)) <= room * s;
        // On a foot line (a work page's leaves room for its grid).
        let fits_foot = |scene: &mut Scene, text: &str| scene.text.measure(text, scene.px(tag_face)) <= bottom_room * s;
        // Every branch below draws the link's words in the foot's room (past
        // the jump count box, a work's grid), so they're picked for that
        // room, not the plate's: else a longer one passes and is cut.
        let (stance, words, link_words) =
            crate::scene::card_sub::fit_subline(stance_prefix.as_deref(), &sub_words, &kind_words, compact || pw.kind_under, lower, |line| fits_foot(self, line));
        let stance = stance.as_str();
        let has_sub = group != Group::Siblings && !link_words.is_empty();
        if compact {
            // One line of name, one of words.
            let (name, cut) = self.fitted(gpu, &page.title, name_look(LOOK_PLATE_SMALL), top_room);
            let nx = at_x(name.w, top_room);
            self.put(&mut quads, &name, nx, p.y + 4.0, ink, alpha);
            let mut line = if !has_sub { kind_words } else { format!("{kind_words} · {link_words}") };
            if !list_mark.is_empty() && self.text.measure(&format!("{line}{list_mark}"), self.px(tag_face)) <= bottom_room * s {
                line.push_str(&list_mark);
            }
            let (tag, _) = self.fitted(gpu, &line, tag_face, bottom_room);
            let colour = if selected { ink2 } else if !has_sub || neutral_sub || n.label == Label::None { kind_ink } else { label_ink(&t, n.label) };
            self.put(&mut quads, &tag, at_foot(tag.w, bottom_room), p.bottom() - tag.h - 5.0, colour, alpha);
            if cut {
                self.cut_tip(p, &page.title, hovered, selected);
            }
        } else if pw.kind_under {
            // The name, then right under it the foot: the kind and the link's
            // words in their ink, on one line, or on two when one would cut
            // them and the name keeps its lines. The block sits in the
            // plate's middle (a taller child: the name at the top, its text
            // under it, the foot at the bottom).
            let foot_h = self.text(gpu, "Ag", tag_face).h + 1.0;
            let top = if matches!(outline, Outline::Topic) || is_home { p.y + 8.0 } else { p.y + 6.0 };
            let grown = group == Group::Children && p.h > plex::PLATE_H + 0.5;
            let whole = if !has_sub { kind_words.clone() } else { format!("{kind_words} · {link_words}") };
            let one_fits = self.text.measure(&whole, self.px(tag_face)) <= bottom_room * s;
            let look_name = name_look(LOOK_PLATE);
            // The name's line, taller where the 12 px floor lifted it (`sizes.rs`).
            let title_line = preview::TITLE_LINE * self.line_k(look_name);
            let wrap_for = |scene: &mut Scene, foot_lines: usize| {
                let bottom = if grown { p.bottom() - preview::FOOT } else { p.bottom() - 6.0 - foot_h * foot_lines as f32 - 2.0 };
                let lines = (((bottom - top) / title_line).floor().max(1.0) as usize).min(if grown { preview::TITLE_LINES } else { usize::MAX });
                scene.text.wrap(&page.title, scene.px(look_name), top_room * s, lines)
            };
            // (A taller child's foot keeps to its one line, under its text.)
            // Two lines when one would cut the words (what a page is and how
            // sure its link is matter more than the name's last line, which
            // the tooltip shows whole): the name keeps the two lines it had
            // with the kind above it.
            let foot_lines = if one_fits || !has_sub || grown { 1 } else { 2 };
            let wrapped = wrap_for(self, foot_lines);
            let block = wrapped.len() as f32 * title_line + 2.0 + foot_h * foot_lines as f32;
            let mut y = if grown { top } else { top + ((p.bottom() - 6.0 - top - block) / 2.0).max(0.0) };
            let foot_y = if grown { p.bottom() - 6.0 - foot_h * foot_lines as f32 } else { y + wrapped.len() as f32 * title_line + 2.0 };
            let cut = wrapped.last().is_some_and(|l| l.ends_with('…'));
            for line in &wrapped {
                let shown = self.text(gpu, line, look_name);
                let x = at_x(shown.w, top_room);
                self.put(&mut quads, &shown, x, y, ink, alpha);
                y += title_line;
            }
            if grown {
                let excerpt = preview::cell_excerpt(&self.graph, &page.body);
                let look = preview::LOOK_EXCERPT;
                let excerpt_line = preview::EXCERPT_LINE * self.line_k(look);
                let fit = (((p.bottom() - preview::FOOT - y - 4.0) / excerpt_line).floor().max(0.0) as usize).min(preview::EXCERPT_LINES);
                if fit > 0 && !excerpt.is_empty() {
                    let lines = self.text.wrap(&excerpt, self.px(look), room * s, fit);
                    let mut ey = y + 4.0;
                    for line in &lines {
                        let shown = self.text(gpu, line, look);
                        self.put(&mut quads, &shown, p.x + 8.0, ey, ink2, alpha);
                        ey += excerpt_line;
                    }
                }
            }
            if !has_sub {
                if !list_mark.is_empty() && fits_foot(self, &format!("{kind_words}{list_mark}")) {
                    kind_words.push_str(&list_mark);
                }
                let (tag, _) = self.fitted(gpu, &kind_words, tag_face, bottom_room);
                self.put(&mut quads, &tag, at_foot(tag.w, bottom_room), foot_y, kind_ink, alpha);
            } else {
                let colour = if neutral_sub {
                    ink2
                } else if selected {
                    ink
                } else if trace == Trace::Agent {
                    t.agent
                } else {
                    label_ink(&t, n.label)
                };
                if foot_lines == 2 {
                    // The list mark, least important: on the kind line when it fits whole.
                    if !list_mark.is_empty() && fits_foot(self, &format!("{kind_words}{list_mark}")) {
                        kind_words.push_str(&list_mark);
                    }
                    let (kind_shown, _) = self.fitted(gpu, &kind_words, tag_face, bottom_room);
                    self.put(&mut quads, &kind_shown, at_foot(kind_shown.w, bottom_room), foot_y, kind_ink, alpha);
                    // A line of its own: the longest of the link's words that fits.
                    let tag_look = self.px(tag_face);
                    let longest = words.iter().map(|w| format!("{stance}{w}")).find(|l| self.text.measure(l, tag_look) <= bottom_room * s).unwrap_or_else(|| link_words.clone());
                    let (label, _) = self.fitted(gpu, &longest, tag_face, bottom_room);
                    self.put(&mut quads, &label, at_foot(label.w, bottom_room), foot_y + foot_h, colour, alpha);
                } else {
                    let (kind_shown, _) = self.fitted(gpu, &format!("{kind_words} · "), tag_face, bottom_room * 0.6);
                    // The list mark after the link's words, when the whole line fits.
                    let with_mark = format!("{link_words}{list_mark}");
                    let link_words = if !list_mark.is_empty() && fits_foot(self, &format!("{kind_words} · {with_mark}")) { with_mark } else { link_words.clone() };
                    let (label, _) = self.fitted(gpu, &link_words, tag_face, (bottom_room - kind_shown.w).max(20.0));
                    let x = at_foot(kind_shown.w + label.w, bottom_room);
                    self.put(&mut quads, &kind_shown, x, foot_y, kind_ink, alpha);
                    self.put(&mut quads, &label, x + kind_shown.w, foot_y, colour, alpha);
                }
            }
            if cut {
                self.cut_tip(p, &page.title, hovered, selected);
            }
        } else {
            if !list_mark.is_empty() && fits(self, &format!("{kind_words}{list_mark}")) {
                kind_words.push_str(&list_mark);
            }
            // (Centred and bold where the look sets plates so: `at_x`,
            // `name_look`; Silicon's are left and plain.)
            let (tag, _) = self.fitted(gpu, &kind_words, tag_face, top_room);
            let ty = if matches!(outline, Outline::Topic) || is_home { p.y + 8.0 } else { p.y + 6.0 };
            self.put(&mut quads, &tag, at_x(tag.w, top_room), ty, kind_ink, alpha);
            // A taller child (one row with room under it): the whole title,
            // then the start of its text, between the kind and the label.
            let grown = group == Group::Children && p.h > plex::PLATE_H + 0.5;
            let mut y = ty + tag.h + 4.0;
            let text_bottom = p.bottom() - preview::FOOT;
            let name_look = name_look(LOOK_PLATE);
            // The name's line, taller where the 12 px floor lifted it (`sizes.rs`).
            let title_line = preview::TITLE_LINE * self.line_k(name_look);
            let lines = if grown { (((text_bottom - y) / title_line).floor().max(1.0) as usize).min(preview::TITLE_LINES) } else { ((p.h - 44.0 * self.line_k(tag_face)) / title_line).floor().max(1.0) as usize };
            let wrapped = self.text.wrap(&page.title, self.px(name_look), room * s, lines);
            let cut = wrapped.last().is_some_and(|l| l.ends_with('…'));
            for line in &wrapped {
                let shown = self.text(gpu, line, name_look);
                let x = at_x(shown.w, room);
                self.put(&mut quads, &shown, x, y, ink, alpha);
                y += title_line;
            }
            if grown {
                let excerpt = preview::cell_excerpt(&self.graph, &page.body);
                let look = preview::LOOK_EXCERPT;
                let excerpt_line = preview::EXCERPT_LINE * self.line_k(look);
                let fit = (((text_bottom - y - 4.0) / excerpt_line).floor().max(0.0) as usize).min(preview::EXCERPT_LINES);
                if fit > 0 && !excerpt.is_empty() {
                    let lines = self.text.wrap(&excerpt, self.px(look), room * s, fit);
                    let mut ey = y + 4.0;
                    for line in &lines {
                        let shown = self.text(gpu, line, look);
                        self.put(&mut quads, &shown, p.x + 8.0, ey, ink2, alpha);
                        ey += excerpt_line;
                    }
                }
            }
            if has_sub {
                let (label, _) = self.fitted(gpu, &link_words, tag_face, bottom_room);
                let colour = if neutral_sub {
                    ink2
                } else if selected {
                    ink
                } else if trace == Trace::Agent {
                    t.agent
                } else {
                    label_ink(&t, n.label)
                };
                self.put(&mut quads, &label, at_foot(label.w, bottom_room), p.bottom() - label.h - 6.0, colour, alpha);
            }
            if cut {
                self.cut_tip(p, &page.title, hovered, selected);
            }
        }
        if let Some(e) = drawing {
            dim(&mut quads[card_from..], 0.25 + 0.75 * e);
        }
        quads
    }
}
