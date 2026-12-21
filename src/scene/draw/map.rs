//! The map: the die's buses, traces, marks, plates and the hub, and the
//! pulses where an agent works (what zooms).

use super::*;

impl Scene {
    /// The die's drawing: buses, traces, marks, plates and the hub, plus
    /// pulses where an agent works. This is what zooms.
    pub(super) fn map_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let compact = self.layout.compact;
        let width = if compact { 3.0 } else { 4.0 };
        let groups = self.layout.groups.clone();
        let working: Vec<String> = self.board.agents.cards.iter().filter(|c| c.state == State::Running).map(|c| c.focus.clone()).collect();
        let centre_working = working.contains(&self.focus);
        // Buses first, under everything. When the idle pulse is on they
        // breathe: each slowly brightens a little toward the glow and
        // settles back (no agent working on the centre or on that group:
        // its pulses show instead).
        // A soft glow round them swells and fades with it, drawn first so
        // it sits under every bus.
        let breath = (self.idle_on() && !centre_working).then(|| crate::motion::breath(self.clock_at(self.frame_now)));
        let mut lines: Vec<(&Vec<[f32; 2]>, Rgb, f32)> = Vec::new();
        // A hot bus's trunk (more than 9 children): warm, not copper
        // (`health_draw.rs`); its drops keep their builds.
        let trunk = self.children_trunk(self.frame_now);
        for g in &groups {
            let list = self.list(g.group);
            let agent_here = g.stations.iter().any(|st| list.get(st.index).is_some_and(|n| working.contains(&n.id)));
            for b in &g.branches {
                let m = if g.group == Group::Children { trunk } else { metal(&t, b.bus) };
                let (colour, k) = match breath {
                    Some(k) if !agent_here => (crate::motion::breathe(m, t.signal, k * crate::motion::breath_top(m, t.signal)), k),
                    _ => (m, 0.0),
                };
                for path in &b.paths {
                    lines.push((path, colour, k));
                }
            }
        }
        let look = self.look();
        let c = self.ctx();
        for &(path, colour, k) in &lines {
            quads.extend(look.halo(&c, path, width, colour, k));
        }
        for &(path, colour, _) in &lines {
            quads.extend(look.bus(&c, path, width, colour));
        }
        // A bar button's signal, on its way up into the die: under the
        // cards, clipped to the die (`signal.rs`).
        if self.zoom.is_none() {
            quads.extend(self.pulse_quads(self.map_room()));
        }
        // Pointing at a card: its way home lights up, heavier and toward
        // the glow (as the breath does, further), with a soft glow round
        // it; the other cards and traces dim a little. Fades in and out.
        let now = self.frame_now;
        let hovered = self.hover_lit.now(now).map(|(selection, level)| (*selection, crate::motion::smooth(level))).filter(|_| self.zoom.is_none());
        // Toward the brightest ink: white on the dark die, black on the
        // light one (white there would read as faded, not lit).
        let lift = |m: Rgb, k: f32| crate::motion::breathe(m, t.ink_bright, k * crate::motion::lift_top(m, t.ink_bright, crate::motion::HOVER_RATIO));
        if let Some((Selection::Cell(group, index), k)) = hovered {
            if let Some(st) = self.layout.group(group).and_then(|g| g.station(index)).copied() {
                let way = self.layout.way_home(group, st.port);
                if way.len() >= 2 {
                    let colour = lift(group_metal(&t, group), k);
                    let w = width + crate::motion::HOVER_WIDEN * k;
                    quads.extend(look.halo(&c, &way, w, colour, k));
                    quads.extend(look.bus(&c, &way, w, colour));
                }
            }
        }
        // A debrief page stop (`connects.rs`): the run's links lit as the
        // way home is, drawing out from the hub once; the rest veiled.
        let run = self.run_lit(now).filter(|_| self.zoom.is_none());
        let (veil_alpha, veil_steps) = if run.is_some() { (crate::scene::connects::veil_alpha(look, &t), self.veil_steps()) } else { (1.0, Vec::new()) };
        if let Some((ids, k)) = run.as_ref().filter(|(ids, _)| !ids.is_empty()) {
            let w = width + crate::motion::HOVER_WIDEN;
            for g in &groups {
                let list = self.list(g.group);
                for st in &g.stations {
                    if !list.get(st.index).is_some_and(|n| ids.contains(&n.id)) {
                        continue;
                    }
                    let way = from_hub(&self.layout.way_home(g.group, st.port), *k);
                    if way.len() >= 2 {
                        let colour = lift(group_metal(&t, g.group), 1.0);
                        quads.extend(look.halo(&c, &way, w, colour, *k));
                        quads.extend(look.bus(&c, &way, w, colour));
                    }
                }
            }
        }
        // Ctrl+K: cards that don't match the query fade back (the centre never does).
        let finding = self.find_lit.now(now).map(|(query, level)| (self.find_go_match_ids(query), crate::motion::smooth(level)));
        for g in &groups {
            let list: Vec<Neighbour> = self.list(g.group).to_vec();
            // More than fits ("SCROLL FOR MORE"): the last row fades toward
            // the die at the cut edge (above the hub for parents, else
            // below), and the first time on this page the side nudges once.
            let more = has_more(g);
            let last_row = (g.first_row + g.rows_shown).saturating_sub(1);
            for st in &g.stations {
                let Some(n) = list.get(st.index).cloned() else { continue };
                // Cut at the top above the hub (parents, and compact jumps),
                // else at the bottom.
                let cut_top = st.facing == plex::Facing::Above;
                let shift = self.nudge_shift(g.group, st.facing, now);
                let me = Selection::Cell(g.group, st.index);
                let mut lit = hovered.filter(|(selection, _)| *selection == me).map_or(0.0, |(_, k)| k);
                let run_here = run.as_ref().map(|(ids, k)| (ids.contains(&n.id), *k));
                if let Some((true, k)) = run_here {
                    lit = lit.max(k);
                }
                let mut at = *st;
                if shift != 0.0 {
                    at.plate.y += shift;
                    at.mark.y += shift;
                    at.pin[1] += shift;
                    // Along a side column's upright bus, the port slides with it.
                    if matches!(st.facing, plex::Facing::Left | plex::Facing::Right) {
                        at.port[1] += shift;
                    }
                }
                // Not on the selected card: the fade would cover its ring.
                let cut = (more && st.index / g.cols.max(1) == last_row && self.selection != me).then_some(cut_top);
                let mut one = self.station_quads(gpu, g.group, &at, &n, lit, cut);
                if let Some((_, k)) = hovered.filter(|(selection, _)| *selection != me) {
                    dim(&mut one, 1.0 - (1.0 - crate::motion::HOVER_DIM) * k);
                }
                // Not the run's link: one ink down, faded to the look's floor
                // (the selected card keeps its ring).
                if let Some((false, k)) = run_here.filter(|_| self.selection != me && run.as_ref().is_some_and(|(ids, _)| !ids.is_empty())) {
                    crate::scene::connects::veil(&mut one, &veil_steps, veil_alpha, k);
                }
                if let Some((_, k)) = finding.as_ref().filter(|(matches, _)| !matches.contains(&n.id)) {
                    dim(&mut one, 1.0 - (1.0 - crate::motion::FIND_DIM) * k);
                }
                quads.extend(one);
            }
        }
        // Source ticks lit: the one pointed at, or every tick citing the
        // source line pointed at in the notes.
        let lit_tick = self.via_lit.now(now).map(|(key, level)| (*key, level));
        // (Or lit from the notes' keys: Enter on a source.)
        let lit_line = self.source_lit.now(now).or_else(|| self.source_keyed.now(now)).map(|(number, level)| (*number, level));
        for (selection, tick, p, number, here) in self.vias() {
            let by_tick = lit_tick.filter(|(key, _)| *key == (selection, tick)).map_or(0.0, |(_, l)| l);
            let by_line = lit_line.filter(|(n, _)| here && number == Some(*n)).map_or(0.0, |(_, l)| l);
            let level = crate::motion::smooth(by_tick.max(by_line));
            if level > 0.0 {
                quads.extend(look.via_lit(&c, p, level));
            }
            // A tick that stands for the other page's source: its words
            // show over it (the notes list the centre's sources only).
            if by_tick > 0.0 && !here {
                let other = self.selected_id(selection).and_then(|id| self.graph.get(&id)).cloned();
                if let (Some(page), Some(number)) = (other, number) {
                    if let Some(text) = page.sources.get(number - 1) {
                        // The tick sits on that card's trace, so its name isn't repeated.
                        self.tip = Some((Rect::new(p[0] - 6.0, p[1] - 6.0, 12.0, 12.0), format!("Its source {number}: {text}")));
                    }
                }
            }
        }
        for g in &groups {
            for b in &g.branches {
                quads.extend(self.badge_quads(gpu, g, b));
            }
        }
        quads.extend(self.hub_quads(gpu));
        // The page's own edge, lit with the way that leads to it (the
        // pointer's, or the run's links).
        let hub_k = hovered.map_or(0.0, |(_, k)| k).max(run.as_ref().filter(|(ids, _)| !ids.is_empty()).map_or(0.0, |(_, k)| *k));
        if hub_k > 0.0 {
            quads.extend(look.hub_lit(&c, self.layout.hub, lift(t.hub_edge, hub_k), hub_k));
        }
        // The selection's frame gliding from the old card to the new one.
        if let Some(r) = self.glide_rect(now) {
            quads.extend(look.selection_frame(&c, r));
        }
        // The look's own mark on the selection (Silicon rig's probes), where
        // its frame is; mid-glide, lifted (most at half way); kept on the
        // die. Not on the map a zoom brings in.
        if self.zoom.is_none() {
            let lift = self.glide.filter(|_| self.hover_motion_on()).and_then(|(_, start)| crate::motion::playing(start, now, crate::motion::GLIDE)).map_or(0.0, |k| (k * std::f32::consts::PI).sin());
            if let Some(r) = self.glide_rect(now).or_else(|| self.selection_rect()) {
                let (dx, dy, dw, dh) = c.round(self.layout.die);
                quads.extend(look.probes(&c, r, lift).into_iter().map(|q| q.clipped(dx, dy, dw, dh)));
            }
        }
        quads.extend(self.arrival_quads(now));
        // An agent's pulses: working on the centre, along every bus; on a
        // neighbour, along its trace and its bus. They flow the way the
        // tree does: down from the parents into the page, and out of it
        // to the children, the jumps and the siblings, one unbroken train
        // through every branch.
        if self.agent_pulses_on() {
            let works_in = |g: &GroupLayout| {
                let list = self.list(g.group);
                g.stations.iter().filter(|st| list.get(st.index).is_some_and(|n| working.contains(&n.id))).cloned().collect::<Vec<_>>()
            };
            let parents_pulsing = centre_working || groups.iter().any(|g| g.group == crate::plex::Group::Parents && !works_in(g).is_empty());
            for g in &groups {
                let here = works_in(g);
                if !centre_working && here.is_empty() {
                    continue;
                }
                let ports: Vec<[f32; 2]> = here.iter().map(|st| st.port).collect();
                let flow = self.layout.flow(g.group, &ports, parents_pulsing);
                for (line, phase) in flow.iter().flat_map(|f| &f.lines) {
                    quads.extend(look.pulse(&c, line, *phase, t.signal_agent));
                }
                let inward = g.group == crate::plex::Group::Parents;
                for (i, st) in here.iter().enumerate() {
                    let d = flow.as_ref().and_then(|f| f.ports[i]).unwrap_or(0.0);
                    let quad = if inward {
                        let len = ((st.pin[0] - st.port[0]).powi(2) + (st.pin[1] - st.port[1]).powi(2)).sqrt();
                        look.pulse(&c, &[st.pin, st.port], -(d + len), t.signal_agent)
                    } else {
                        look.pulse(&c, &[st.port, st.pin], d, t.signal_agent)
                    };
                    quads.extend(quad);
                }
            }
        }
        quads.extend(self.file_drop_map_quads());
        quads
    }
}
