//! The shots' motions (`delve shot --motion NAME --at MS`, refactor 3d
//! moved them here from `scene.rs`): one moment of a motion, drawn with
//! made-up changes. Nothing here is written, and the window never calls it.

use super::*;

impl Scene {
    /// Shots (`--motion`): draw the motion `what`, `at` milliseconds in,
    /// with made-up changes; nothing is written.
    pub fn pretend_motion(&mut self, what: &str, at: u64, now: Instant) -> Result<(), String> {
        let ago = now.checked_sub(Duration::from_millis(at)).unwrap_or(now);
        self.ambient = true;
        self.motion = true;
        self.clock = Some(at as f32 / 1000.0);
        match what {
            "pulse" => {}
            "step" => {
                // An arrow key moved the selection from the hub to the
                // selected cell (--select) `at` ms ago: the sweep between.
                if self.settings.ripple == crate::settings::Style::Off {
                    self.settings.ripple = crate::settings::Style::Ripple;
                }
                let hub = self.layout.hub.inset(-5.0);
                let to = self.selection_rect().filter(|_| self.selection != Selection::Center);
                let Some(to) = to else { return Err("--motion step needs --select (a cell, not the centre)".into()) };
                let mid = |r: Rect| [r.x + r.w / 2.0, r.y + r.h / 2.0];
                self.ripples.clear();
                self.ripples.travel(mid(hub), mid(to), ago, crate::motion::GLIDE, self.settings.ripple);
            }
            "ripple" | "wake" => {
                // The pointer (--pointer, or the die's lower left), having
                // swept in from the left at about 600 px a second: a ring
                // each dot step along the way, the newest `at` ms old
                // (Ripple), or the dots round it `at` ms after it stopped (Wake).
                let d = self.layout.die;
                let (x, y) = if self.layout.die.contains(self.pointer.0, self.pointer.1) { self.pointer } else { (d.x + d.w * 0.22, d.bottom() - 70.0) };
                use crate::settings::Style;
                if what == "ripple" && !self.settings.ripple.rings() {
                    self.settings.ripple = Style::Ripple;
                }
                if what == "wake" && !self.settings.ripple.wake() {
                    self.settings.ripple = Style::Wake;
                }
                // One dot step at 600 px a second, but never closer than the gap.
                let step = Duration::from_secs_f32(crate::ripple::SPACING / 600.0).max(crate::ripple::GAP);
                let rings: Vec<([f32; 2], Duration)> = if what == "ripple" {
                    (0..crate::gpu::RINGS as u32)
                        .map(|i| ([x - crate::ripple::SPACING * i as f32, y], Duration::from_millis(at) + step * i))
                        .filter(|(_, ago)| *ago < crate::ripple::LIFE)
                        .collect()
                } else {
                    Vec::new()
                };
                let wake = (what == "wake").then_some(([x, y], Duration::from_millis(at)));
                self.pointer = (x, y);
                self.ripples.pretend(&rings, wake, now);
            }
            "roll" => self.reels.pretend_from(ago),
            "slide" => {
                let above = self.path[..self.path.len().saturating_sub(1)].to_vec();
                let Some(last) = above.last().cloned() else { return Err("--motion slide needs a page with a trail (try --focus with a page two levels in)".into()) };
                self.trail.seen = Some(above[..above.len() - 1].to_vec());
                self.trail.slides.insert(last, ago);
            }
            "lights" => {
                let mut made: Vec<String> = Group::ALL.iter().flat_map(|g| self.list(*g).iter().filter(|n| self.graph.get(&n.id).is_some_and(|p| p.proposed)).map(|n| n.id.clone()).collect::<Vec<_>>()).collect();
                if made.is_empty() {
                    made.extend(self.list(Group::Children).first().map(|n| n.id.clone()));
                }
                self.shot_new.extend(made);
                self.board.sync.on = true;
                self.board.sync.sending = true;
                self.board.sync.sending_since = Some(self.started);
            }
            "fill" => {
                if self.find.as_ref().map(|f| f.mode) != Some(Mode::Review) {
                    self.start_review();
                }
                let Some(row) = self.review_label_rows().into_iter().next() else { return Err("--motion fill needs a label waiting in the review list (try --demo)".into()) };
                self.review_filled.insert((row.page.clone(), row.other.clone()), ago);
                self.review.review_done.push(row);
            }
            // The bar: the pointer's button (--pointer cap:LABEL) previewing,
            // or pressed `at` ms ago (its pulse).
            "peek" => self.shot_peek()?,
            "press" => self.shot_press(ago)?,
            "hover" => {
                let card = self.shot_card()?;
                self.hover = Some(card);
                self.hover_lit.pretend(card, ago);
            }
            // The pointer on the hub (its tooltip, when its title is cut).
            "hub" => self.hover_state.hub = true,
            "glide" => {
                // From the hub to the card chosen (--select), or the first.
                if self.selection == Selection::Center {
                    self.selection = self.shot_card()?;
                }
                let from = self.layout.hub.inset(-5.0);
                self.glide = Some((from, ago));
            }
            "sources" | "source-line" => {
                // A tick standing for one of the centre's sources, if any.
                let vias = self.vias();
                let Some(via) = vias.iter().find(|v| v.4 && v.3.is_some()).or(vias.first()) else { return Err("--motion sources needs a link with source ticks on the die (try --focus scripture-one-god-known-through-the-son)".into()) };
                if what == "sources" {
                    self.via_lit.pretend((via.0, via.1), ago);
                    self.reveal = via.3.filter(|_| via.4);
                } else {
                    let Some(number) = via.3.filter(|_| via.4) else { return Err("--motion source-line needs a link on the die citing the centre's own sources".into()) };
                    self.source_lit.pretend(number, ago);
                    self.reveal = Some(number);
                }
            }
            "arrive" => {
                // Arrived from the page above on the chain (as going in), or a parent.
                let came = self.path.len().checked_sub(2).map(|i| self.path[i].clone()).or_else(|| self.list(Group::Parents).first().map(|n| n.id.clone()));
                self.zoom = None;
                self.arrived = Some((ago, came));
            }
            "draw" => {
                // Every child's trace drawing in, as if an agent had just written them.
                let ids: Vec<String> = self.list(Group::Children).iter().map(|n| n.id.clone()).collect();
                if ids.is_empty() {
                    return Err("--motion draw needs a page with children".into());
                }
                for id in ids {
                    self.drawing_in.insert(id, ago);
                }
            }
            "label" => {
                // The children's traces from a made-up earlier build: no
                // label (dashed) to theirs, or documented to no label.
                use crate::silicon::Trace;
                let links: Vec<(String, Trace)> = self.list(Group::Children).iter().map(|n| (n.id.clone(), draw::trace_of(n).0)).collect();
                if links.is_empty() {
                    return Err("--motion label needs a page with children".into());
                }
                for (id, now_drawn) in links {
                    let old = if now_drawn == Trace::None { Trace::Documented(2) } else { Trace::None };
                    self.relabels.insert(pair(&self.focus, &id), (old, ago));
                }
            }
            "find" => {
                // Ctrl+K open (--find TEXT): the rest fading back.
                let Some(query) = self.find.as_ref().map(|f| f.query().to_string()).filter(|q| !q.trim().is_empty()) else { return Err("--motion find needs --find TEXT".into()) };
                self.find_lit.pretend(query, ago);
            }
            "line" => {
                // LINE / LOCAL just switched (to what --set line= says, LINE
                // by default): its knob sliding (`line.rs`). Nothing kept.
                self.line_slid = Some(ago);
            }
            "lens" => {
                // The lens (--lens WORD) just put on, from All.
                if self.lens.is_none() {
                    return Err("--motion lens needs --lens WORD".into());
                }
                self.lens_change = Some((None, ago));
            }
            "overflow" => {
                // Every side with more than fits nudging, as on arriving.
                let more: Vec<Group> = self.layout.groups.iter().filter(|g| has_more(g)).map(|g| g.group).collect();
                if more.is_empty() {
                    return Err("--motion overflow needs a side with more cards than fit (try a smaller --size)".into());
                }
                for g in more {
                    self.nudged.insert(g);
                    self.nudges.insert(g, ago);
                }
            }
            // The fold cell lit as an agent page lands in it.
            "fold" => self.shot_fold_light(ago)?,
            other => return Err(format!("--motion takes pulse, roll, slide, lights, fill, hover, hub, glide, sources, source-line, arrive, draw, label, find, lens, overflow or fold, not '{other}'")),
        }
        Ok(())
    }

    /// Shots: the card a motion is shown on: the one selected (--select),
    /// or the first child, or the first card on the die.
    pub(super) fn shot_card(&self) -> Result<Selection, String> {
        if let Selection::Cell(..) = self.selection {
            return Ok(self.selection);
        }
        let first = |group: Group| self.layout.group(group).and_then(|g| g.stations.first()).map(|st| Selection::Cell(group, st.index));
        first(Group::Children).or_else(|| Group::ALL.iter().find_map(|g| first(*g))).ok_or_else(|| "this motion needs a card on the die".to_string())
    }
}
