//! The side pane while the timeline is open: the selected page (or a
//! Meanwhile page, or the question), its facts and lines in and out.

use super::*;

impl Scene {
    /// The side pane while the view is open: the selected page as on the
    /// map (its kind, title, when, how the date was read, its link), and
    /// its notes as far as they fit; on the question, its counts.
    pub(in crate::scene) fn timeline_side_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        self.timeline_side_drawn(gpu).0
    }

    /// The side pane's quads, and what it showed of the selected page's
    /// lines in and out: none starts that can't end inside the pane, and
    /// the ones left over are counted on a last line ("+2 more lines").
    pub(in crate::scene) fn timeline_side_drawn(&mut self, gpu: &Gpu) -> (Vec<Quad>, SideDrawn) {
        let mut drawn = SideDrawn::default();
        let Some(side) = self.layout.side else { return (Vec::new(), drawn) };
        if self.timeline_view().is_none() {
            return (Vec::new(), drawn);
        }
        let t = self.theme.clone();
        let board_top = if self.layout.board.y > side.y { self.layout.board.y } else { side.bottom() };
        let area = Rect::new(side.x, side.y, side.w, (board_top - side.y).max(0.0));
        let mut quads = self.look().notes(&self.ctx(), area);
        let x = area.x + 16.0;
        let w = area.w - 32.0;
        let mut y = area.y + 14.0;
        drawn.bottom = area.bottom();
        let Some((eyebrow, hint, id, facts)) = self.tl_side_content() else { return (quads, drawn) };
        let Some(page) = self.graph.get(&id).cloned() else { return (quads, drawn) };
        let e = self.text(gpu, &self.label(&eyebrow), LOOK_HEAD);
        self.put(&mut quads, &e, x, y, t.ink2, 1.0);
        let hint = self.label(hint);
        let hw = self.tl_measure(&hint, LOOK_WORDS);
        if hw + e.w + 20.0 < w {
            let h = self.text(gpu, &hint, LOOK_WORDS);
            self.put(&mut quads, &h, x + w - h.w, y, t.dim, 1.0);
        }
        y += e.h + 8.0;
        let lh = self.tl_line_h(LOOK_SIDE_TITLE);
        for line in self.text.wrap(&page.title, self.px(LOOK_SIDE_TITLE), w * self.scale, 4) {
            let shown = self.text(gpu, &line, LOOK_SIDE_TITLE);
            self.put(&mut quads, &shown, x, y, t.ink, 1.0);
            y += lh;
        }
        y += 8.0;
        let col = 84.0;
        let fl = self.tl_line_h(LOOK_SIDE);
        let lines_total = facts.iter().filter(|(w, _)| *w == IN || *w == OUT).count();
        for (word, pieces) in facts {
            // A line in or out starts only where all of it fits, with room
            // under it to say how many are left; the rest are counted.
            // (Flowed first, drawn after: the room checked is the room drawn.)
            if word == IN || word == OUT {
                // A line in or out (6.8b) flows over up to four lines,
                // breaking between its pieces (a separator never starts a line).
                let right = x + w;
                let mut at = x + col;
                let mut lines_used = 1;
                let mut flowed = Vec::new();
                for p in &pieces {
                    let look = if p.ink == t.ink { LOOK_SIDE } else { LOOK_WORDS };
                    let pw = self.tl_measure(&p.text, look);
                    if at + pw > right && at > x + col && lines_used < 4 {
                        lines_used += 1;
                        at = x + col;
                        if p.text == " · " {
                            continue;
                        }
                    }
                    let (shown, _) = self.fitted(gpu, &p.text, look, (right - at).max(0.0));
                    let w = shown.w;
                    flowed.push((shown, at, lines_used - 1, p.ink));
                    at += w;
                }
                let left_after = lines_total - drawn.lines - 1;
                let h = lines_used as f32 * fl;
                let under = if left_after > 0 { fl + 4.0 } else { 0.0 };
                if y + h + under <= area.bottom() - 8.0 {
                    let k = self.text(gpu, word, LOOK_WORDS);
                    self.put(&mut quads, &k, x, y + (fl - k.h) / 2.0, t.ink2, 1.0);
                    for (shown, at, line, ink) in flowed {
                        let ly = y + line as f32 * fl;
                        self.put(&mut quads, &shown, at, ly + (fl - shown.h) / 2.0, ink, 1.0);
                    }
                    drawn.lines += 1;
                    drawn.words.push((word.to_string(), pieces.iter().map(|p| p.text.as_str()).collect()));
                    drawn.end = y + h;
                    y += h + 4.0;
                    continue;
                }
                drawn.more = lines_total - drawn.lines;
                let n = drawn.more;
                let more = format!("+{n} more {} · select the page at the other end", if n == 1 { "line" } else { "lines" });
                let (shown, _) = self.fitted(gpu, &more, LOOK_WORDS, w);
                self.put(&mut quads, &shown, x, y + (fl - shown.h) / 2.0, t.ink2, 1.0);
                drawn.words.push(("MORE".into(), more));
                drawn.end = y + fl;
                y += fl;
                break;
            }
            let k = self.text(gpu, word, LOOK_WORDS);
            self.put(&mut quads, &k, x, y + (fl - k.h) / 2.0, t.ink2, 1.0);
            let mut at = x + col;
            // The stop sentence (6.8a) wraps to more lines where it
            // doesn't fit one: a root's own reason (6.9) reads whole here,
            // up to STOPS_LINES; every other fact is cut with "…" as before.
            // It takes only the room left, keeping a line for "+N more"
            // where lines in or out come after it, and ends in "…" past
            // that (review of 6.9: a long reason ran past a short pane).
            if let (STOPS, [p]) = (word, pieces.as_slice()) {
                let look = if p.ink == t.ink { LOOK_SIDE } else { LOOK_WORDS };
                let reserve = if lines_total > drawn.lines { fl + 4.0 } else { 0.0 };
                let room = ((area.bottom() - 8.0 - reserve - y) / fl).floor().max(1.0) as usize;
                let lines = self.text.wrap(&p.text, self.px(look), (x + w - at).max(0.0) * self.scale, STOPS_LINES.min(room));
                drawn.words.push((STOPS.to_string(), lines.join(" ")));
                if lines.len() > 1 {
                    for line in lines {
                        let shown = self.text(gpu, &line, look);
                        self.put(&mut quads, &shown, at, y + (fl - shown.h) / 2.0, p.ink, 1.0);
                        y += fl;
                    }
                    y += 2.0;
                    continue;
                }
            }
            for p in pieces {
                let look = if p.ink == t.ink { LOOK_SIDE } else { LOOK_WORDS };
                let (shown, _) = self.fitted(gpu, &p.text, look, (x + w - at).max(0.0));
                self.put(&mut quads, &shown, at, y + (fl - shown.h) / 2.0, p.ink, 1.0);
                at += shown.w;
            }
            y += fl + 2.0;
        }
        y += 10.0;
        // The notes, as plain words, as far as they fit.
        let body = plain(&self.graph, &page.body);
        let bl = self.tl_line_h(LOOK_SIDE_BODY);
        let most = ((area.bottom() - 12.0 - y) / bl).floor().max(0.0) as usize;
        if most > 0 && !body.is_empty() {
            let lines = self.text.wrap(&body, self.px(LOOK_SIDE_BODY), w * self.scale, most);
            for line in lines {
                let shown = self.text(gpu, &line, LOOK_SIDE_BODY);
                self.put(&mut quads, &shown, x, y, t.notes, 1.0);
                y += bl;
            }
        }
        (quads, drawn)
    }

    /// What the side pane shows: its eyebrow, its hint, the page's id and
    /// its facts (a word and its values). A Meanwhile page while the strip
    /// is open; else the selected row; else the question.
    pub(super) fn tl_side_content(&self) -> Option<SideContent> {
        let view = self.timeline_view()?;
        let t = self.theme.clone();
        if let Some(p) = view.mw_page() {
            let kind = crate::scene::draw::kind_of(self.graph.get(&p.id)?).0;
            let facts = vec![
                ("WHEN", vec![Piece { text: p.when_text.trim().to_string(), ink: t.ink }]),
                ("READ AS", vec![Piece { text: data::read_words(&p.when), ink: t.ink }]),
                ("SUBJECT", vec![Piece { text: p.subject_words(), ink: t.ink2 }]),
                ("LINKS", vec![Piece { text: format!("{}, parents, children and jumps", p.links), ink: t.ink }]),
            ];
            return Some((format!("MEANWHILE · {kind}"), "ENTER MAKES IT THE CENTRE", p.id.clone(), facts));
        }
        let row = view.selected.as_ref().and_then(|id| view.data.rows.iter().find(|r| r.id == *id)).cloned();
        let id = row.as_ref().map_or(view.data.question.clone(), |r| r.id.clone());
        let kind = crate::scene::draw::kind_of(self.graph.get(&id)?).0;
        let (eyebrow, hint) = match &row {
            Some(_) => (format!("SELECTED · {kind}"), "ENTER MAKES IT THE CENTRE"),
            None => ("THE QUESTION".to_string(), "T OR ESC: THE MAP"),
        };
        // The facts: a word column and its values.
        let facts: Vec<(&str, Vec<Piece>)> = match &row {
            Some(r) => {
                let link: Vec<Piece> = {
                    let stance = match r.stance {
                        // (6.8a: no link to the question; its own label.)
                        _ if r.group == Group::Lineage => "LINEAGE",
                        crate::graph::Stance::For => "FOR",
                        crate::graph::Stance::Against => "AGAINST",
                        crate::graph::Stance::None => "NO STANCE",
                    };
                    let mut p = vec![Piece { text: stance.into(), ink: t.ink2 }, Piece { text: " · ".into(), ink: t.dim }];
                    let label_ink = if r.label_by_agent && r.label != Label::None { t.agent } else { crate::scene::draw::label_ink(&t, r.label) };
                    p.push(Piece { text: r.label_words(), ink: label_ink });
                    if r.agent_page {
                        p.push(Piece { text: " · ".into(), ink: t.dim });
                        p.push(Piece { text: "AGENT'S".into(), ink: t.agent });
                    }
                    p
                };
                let when = if r.when_text.trim().is_empty() { "no when:".to_string() } else { r.when_text.trim().to_string() };
                let mut facts = vec![("WHEN", vec![Piece { text: when, ink: t.ink }]), ("READ AS", vec![Piece { text: r.read_as(), ink: t.ink }]), ("LINK", link)];
                // The lineage layer on (6.8a): a root's stop sign in words.
                let root = view.lines && view.layer.as_ref().is_some_and(|l| l.roots.contains(&r.id));
                if root {
                    facts.push((STOPS, vec![Piece { text: delve::lineage::stop_words(&self.graph, &r.id).to_string(), ink: t.ink2 }]));
                }
                // The layer on (6.8b): its lines in and out, each with the
                // page at its other end and its four words.
                if let Some(layer) = view.layer.as_ref().filter(|_| view.lines) {
                    let start = |id: &str| delve::lineage::start_of(&self.graph, id);
                    let line = |other: &str, step: &delve::lineage::Step| {
                        let name = self.graph.get(other).map_or(other.to_string(), |p| format!("{} ({})", delve::lineage::short(&p.title), p.dates.trim()));
                        let mut p = vec![Piece { text: name, ink: t.ink }, Piece { text: ": ".into(), ink: t.dim }];
                        for (i, (text, ink)) in crate::scene::lineage::step_inked(&t, step).into_iter().enumerate() {
                            if i > 0 {
                                p.push(Piece { text: " · ".into(), ink: t.dim });
                            }
                            p.push(Piece { text, ink });
                        }
                        p
                    };
                    let mut ins: Vec<&(String, String, delve::lineage::Step)> = layer.links.iter().filter(|(_, b, _)| *b == r.id).collect();
                    ins.sort_by_key(|(a, _, _)| (start(a), a.clone()));
                    let mut outs: Vec<&(String, String, delve::lineage::Step)> = layer.links.iter().filter(|(a, _, _)| *a == r.id).collect();
                    outs.sort_by_key(|(_, b, _)| (start(b), b.clone()));
                    facts.extend(ins.into_iter().map(|(a, _, s)| (IN, line(a, s))));
                    facts.extend(outs.into_iter().map(|(_, b, s)| (OUT, line(b, s))));
                }
                facts
            }
            None => {
                let years = view.data.years().map_or("none dated".to_string(), |(a, b)| format!("{} to {}", data::year_words(a), data::year_words(b - 0.01)));
                let n = view.data.rows.len() - view.data.count(Group::Lineage);
                let count = |g: Group| Piece { text: view.data.count(g).to_string(), ink: t.ink };
                let mut facts = vec![
                    ("PAGES", vec![Piece { text: format!("{n}, {} undated", view.data.count(Group::NoDate)), ink: t.ink }]),
                    ("FOR", vec![count(Group::For)]),
                    ("AGAINST", vec![count(Group::Against)]),
                    ("NO STANCE", vec![count(Group::NoStance)]),
                    ("YEARS", vec![Piece { text: years, ink: t.ink }]),
                ];
                // The lineage layer on (6.8a): its lines and LINEAGE rows.
                if let Some(layer) = view.layer.as_ref().filter(|_| view.lines) {
                    facts.push(("LINEAGE", vec![Piece { text: format!("{} · {}", layer.count_words(&view.data, "link"), layer.rows_words()), ink: t.ink }]));
                }
                facts
            }
        };
        Some((eyebrow, hint, id, facts))
    }
}
