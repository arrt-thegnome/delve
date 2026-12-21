//! Drawing the centre: text to pictures (`text`, `fitted`, `put`,
//! `solid`), the centre's parts, and the notes pane's pieces and quads.

use super::*;

impl Scene {
    // ---- drawing ----

    pub(super) fn text(&mut self, gpu: &Gpu, text: &str, look: Look) -> Shown {
        #[cfg(test)]
        self.made.push(text.to_string());
        let s = self.scale;
        let physical = self.px(look);
        let key = TextKey { text: text.to_string(), face: look.face, size: (physical.size * 10.0) as u32, bold: look.bold, italic: look.italic };
        if let Some(shown) = self.cache.get(&key) {
            return shown.clone();
        }
        if self.cache.len() > 3000 {
            self.cache.clear();
        }
        let bitmap = self.text.line(text, physical);
        let shown = show(gpu, bitmap, s);
        #[cfg(test)] let shown = Shown { words: text.to_string(), ..shown };
        self.cache.insert(key, shown.clone());
        shown
    }

    /// Text that fits `max` logical pixels, cut with "…". Returns whether it was cut.
    pub(super) fn fitted(&mut self, gpu: &Gpu, text: &str, look: Look, max: f32) -> (Shown, bool) {
        let s = self.scale;
        let physical = self.px(look);
        let key = (TextKey { text: text.to_string(), face: look.face, size: (physical.size * 10.0) as u32, bold: look.bold, italic: look.italic }, (max * s) as u32);
        let (fit, cut) = match self.fits.get(&key) {
            Some(found) => found.clone(),
            None => {
                if self.fits.len() > 3000 {
                    self.fits.clear();
                }
                let found = self.text.fit(text, physical, max * s);
                self.fits.insert(key, found.clone());
                found
            }
        };
        (self.text(gpu, &fit, look), cut)
    }

    pub(super) fn put(&self, quads: &mut Vec<Quad>, shown: &Shown, x: f32, y: f32, colour: Rgb, alpha: f32) {
        #[cfg(test)] self.note_put(shown);
        let s = self.scale;
        #[cfg(test)] self.made.put_at.borrow_mut().push((shown.words.clone(), [(x * s).round(), (y * s).round(), shown.w * s, shown.h * s]));
        quads.push(Quad::picture((x * s).round(), (y * s).round(), shown.w * s, shown.h * s, &shown.picture, colour, alpha));
    }

    pub(super) fn solid(&self, quads: &mut Vec<Quad>, r: Rect, colour: Rgb, alpha: f32) {
        let s = self.scale;
        quads.push(Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, colour, alpha));
    }

    /// The line under the centre's title, most important first (a narrow
    /// box drops from the end): when and where, what kind it is, the label,
    /// the agent's mark, for and against, influence, sources.
    pub(super) fn center_parts(&self) -> Vec<(String, Rgb)> {
        let t = &self.theme;
        let thought = self.thought();
        if self.graph.is_home(&thought.id) {
            let pages = self.graph.thoughts.values().filter(|x| x.kind != Kind::Root).count();
            let review = self.review_rows_all().len();
            let mut parts = Vec::new();
            if self.neighbours.parents.is_empty() {
                let notes = self.graph.thoughts.values().filter(|x| x.kind == Kind::Note || x.long).count();
                let topics = self.fold.children.len();
                parts.push((format!("{pages} PAGES"), t.fg_dim));
                parts.push((format!("· {notes} NOTES"), t.fg_dim));
                parts.push((format!("· {topics} TOPICS"), t.fg_dim));
            } else {
                let here = self.fold.children.len();
                parts.push((format!("{pages} PAGES"), t.fg_dim));
                parts.push((format!("· {here} HERE"), t.fg_dim));
            }
            if review > 0 {
                parts.push((format!("{review} TO REVIEW"), t.agent));
            }
            return parts;
        }
        let mut parts: Vec<(String, Rgb)> = Vec::new();
        if !thought.dates.is_empty() {
            parts.push((thought.dates.clone(), t.fg_dim));
        }
        if !thought.place.is_empty() {
            parts.push((thought.place.clone(), t.fg_dim));
        }
        match thought.kind {
            Kind::Root => {
                let notes = self.graph.thoughts.values().filter(|x| x.kind == Kind::Note || x.long).count();
                let thoughts = self.graph.thoughts.values().filter(|x| x.kind == Kind::Thought && !x.long).count();
                parts.push((format!("{notes} NOTES · {thoughts} THOUGHTS"), t.fg_dim));
            }
            Kind::Topic => parts.push(("TOPIC".into(), t.fg_dim)),
            Kind::Note => parts.push(("NOTE".into(), t.fg_dim)),
            Kind::Thought if thought.long => parts.push(("NOTE".into(), t.fg_dim)),
            Kind::Thought => {}
        }
        match thought.what {
            What::Hunch => parts.push(("HUNCH".into(), t.fg_dim)),
            What::Group | What::Person => parts.push((thought.what.word().to_uppercase(), t.fg_dim)),
            What::Position => parts.push(("◇ POSITION".into(), t.accent_bright)),
            What::Work => {
                let work = thought.work.clone().unwrap_or_default();
                let format = work.format.trim().to_uppercase();
                parts.push((if format.is_empty() { "WORK".into() } else { format }, t.accent_bright));
                if !work.by.trim().is_empty() {
                    parts.push((format!("by {}", work.by.trim()), t.fg));
                }
            }
            _ => {}
        }
        match thought.question {
            Some(Question::Open) => parts.push(("? OPEN QUESTION".into(), t.accent_bright)),
            Some(Question::Answered) => parts.push(("? ANSWERED".into(), t.fg)),
            None => {}
        }
        let label_colour = match thought.label {
            Label::Documented => t.documented,
            Label::Disputed => t.disputed,
            Label::False => t.false_,
            Label::None => t.fg_dim,
        };
        if thought.label != Label::None {
            let word = if thought.label_by_agent { crate::wording::agent_says(thought.label).to_uppercase() } else { thought.label.word().into() };
            parts.push((word, label_colour));
        }
        if thought.proposed {
            parts.push((crate::wording::FROM_AN_AGENT.to_uppercase(), t.accent_bright));
        }
        // Every child, folded on the die or not (`fold.rs`).
        let children = &self.fold.children;
        if children.iter().any(|n| n.stance != Stance::None) {
            let count = |stance: Stance| children.iter().filter(|n| n.stance == stance).count();
            parts.push((format!("{} for · {} against", count(Stance::For), count(Stance::Against)), t.fg));
        }
        let came = self.neighbours.parents.iter().filter(|n| n.influence).count();
        let led = children.iter().filter(|n| n.influence).count();
        let influence = match (came, led) {
            (0, 0) => None,
            (came, 0) => Some(format!("came from {came}")),
            (0, led) => Some(format!("led to {led}")),
            (came, led) => Some(format!("came from {came} · led to {led}")),
        };
        if let Some(influence) = influence {
            parts.push((influence, t.fg_dim));
        }
        // A list page names it (To read): it still has reading to do.
        for list in &thought.on_lists {
            let title = self.graph.get(list).map_or(list.as_str(), |l| l.title.as_str());
            parts.push((format!("ON {}", title.to_uppercase()), t.fg));
        }
        if !thought.sources.is_empty() {
            let n = thought.sources.len();
            parts.push((format!("{n} source{}", if n == 1 { "" } else { "s" }), t.fg_dim));
        }
        parts
    }

    /// Draws markdown as stacked blocks, `width` in logical pixels; `size`
    /// is reading text's at 100% (it's drawn at the reading size).
    pub(super) fn note_pieces(&mut self, gpu: &Gpu, markdown: &str, width: f32, size: f32, theme: &Theme, targets: &[String]) -> Vec<NotePiece> {
        self.note_pieces_in(gpu, markdown, width, Look::read(size), theme, targets)
    }

    /// `note_pieces` in a look's face and size.
    pub(super) fn note_pieces_in(&mut self, gpu: &Gpu, markdown: &str, width: f32, look: Look, theme: &Theme, targets: &[String]) -> Vec<NotePiece> {
        let s = self.scale;
        let mut out = Vec::new();
        let mut y = 0.0;
        let look = look.for_reading();
        let physical = self.px(look).size;
        for piece in self.text.markdown_in(look.face, markdown, width * s, physical, theme) {
            y += piece.gap / s;
            let links = piece.links.iter().filter_map(|(n, [x, ly, w, h])| Some((targets.get(*n)?.clone(), Rect::new(x / s, ly / s, w / s, h / s), *n))).collect();
            let urls = piece.urls.iter().map(|u| (u.url.clone(), Rect::new(u.rect[0] / s, u.rect[1] / s, u.rect[2] / s, u.rect[3] / s), u.index)).collect();
            let lines = text_select::scale_lines(&piece.lines, s);
            let shown = show(gpu, piece.bitmap, s);
            let marker = piece.marker.map(|(text, x)| (self.text(gpu, &text, look), x / s));
            let h = shown.h;
            out.push(NotePiece { fix_stop: None, shown, x: piece.indent / s, y, marker, links, urls, cites: Vec::new(), lines, chip: None });
            y += h;
        }
        out
    }

    /// What the notes draw above the page's own text: its title in full
    /// when it's `cut` short where it's shown (the side panel's heading,
    /// or the hub), then the review note of what an agent proposed.
    pub(super) fn notes_head(&self, cut: bool) -> String {
        let mut head = String::new();
        if cut {
            // Escaped, so the heading is the title exactly as saved.
            let title: String = self.thought().title.chars().flat_map(|c| if c.is_ascii_punctuation() { vec!['\\', c] } else { vec![c] }).collect();
            head = format!("## {title}\n\n");
        }
        if let Some(review) = self.review_note() {
            head.push_str(&review);
        }
        head.push_str(&self.settle_plate());
        // The work's file, as a chip at the top of the text (`file_chips.rs`).
        head.push_str(&file_chips::file_line_markdown(&self.thought().file));
        head
    }

    pub(super) fn notes_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let area = self.text_area();
        let s = self.scale;
        let (body_x, body_w) = self.body_column();
        let thought = self.thought().clone();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        // An agent's write lands before its copies and log line, so the
        // agents' writes are in the key too (the review follows them).
        // A name cut short where it's shown (the side panel's heading, or
        // the hub) is shown in full above the notes, where it can wrap.
        let cut = self.page_title_cut().unwrap_or_else(|| self.title_cut());
        // Each `![[name]]` on a block of its own, to be drawn as a chip; the
        // chips follow `files/` (a file arriving or going redraws them).
        let (with_chips, embeds) = file_chips::embeds_as_blocks(&thought.body);
        let chips = file_chips::held(&self.dir, std::iter::once(thought.file.clone()).filter(|f| !f.is_empty()).chain(embeds.iter().cloned()));
        let ends = self.source_ends(&thought);
        (&thought.body, &thought.title, &thought.file, &chips, cut, &thought.sources, &ends, thought.proposed, self.board.agents.writes, format!("{:?}", t)).hash(&mut hash);
        // The SETTLE IT plate follows the page (`settle_plate.rs`).
        (&thought.settles, thought.what as u8, &thought.model).hash(&mut hash);
        // Pictures follow their files and the notes' height too (`file_pictures.rs`).
        let max_h = (area.h * file_pictures::MOST_OF_NOTES).floor();
        let stamps = file_pictures::stamps(&self.dir, &embeds);
        if !stamps.is_empty() {
            (stamps, self.pictures.failures, max_h as u32).hash(&mut hash);
        }
        let key = (thought.id.clone(), (body_w * s) as u32, hash.finish());
        if self.notes.as_ref().is_none_or(|n| n.key != key) {
            // `[[Name]]` and `[text](id.md)` page links, drawn as links
            // (matched) or dim (not).
            let (mut body, mut targets) = wiki::marked(&self.graph, &with_chips);
            if body.trim().is_empty() {
                body = match thought.kind {
                    Kind::Topic | Kind::Root => String::new(),
                    Kind::Thought => "_No notes yet. Ctrl+E writes them._\n".into(),
                    Kind::Note => "_No notes yet._\n".into(),
                };
            }
            body = self.notes_head(cut) + &body;
            let mut numbered = String::new();
            for (i, src) in thought.sources.iter().enumerate() {
                let links = source_links::end_marks(i, &ends[i], &mut targets);
                numbered.push_str(&format!("{}. {src}{links}\n", i + 1));
            }
            if !numbered.is_empty() {
                body.push_str(&format!("\n## Sources\n\n{numbered}"));
            }
            let mut pieces = self.note_pieces(gpu, &body, body_w, NOTES_SIZE, &Theme { fg: t.notes, ..t.clone() }, &targets);
            source_links::extract(&mut pieces, &ends);
            self.chip_up(gpu, &mut pieces, &thought.file, &embeds, body_w, max_h);
            let height = pieces.last().map(|p| p.y + p.shown.h).unwrap_or(0.0);
            let n = thought.sources.len();
            let sources = (n > 0 && pieces.len() >= n && pieces[pieces.len() - n..].iter().all(|p| p.marker.is_some())).then(|| pieces.len() - n);
            let targets = reading::targets(&pieces, sources, body_w);
            // The same page redrawn (a reload, a new width) keeps its outlined
            // link if there's still one there; another page starts again.
            if self.notes.as_ref().is_none_or(|n| n.key.0 != key.0) {
                self.notes_at = None;
            }
            self.notes_at = self.notes_at.filter(|at| *at < targets.len());
            self.notes = Some(NotesCache { key, pieces, height, sources, targets, select: Default::default() });
            self.scroll_notes(0.0);
        }
        if let Some(number) = self.reveal.take() {
            self.show_source(number);
        }
        // A source lit from the map (its tick pointed at) or pointed at here.
        let now = self.frame_now;
        let lit_source = self.lit_source(now);
        // (In page mode the ground is the whole column, under its head too.)
        let mut quads = self.look().notes(&self.ctx(), self.text_ground());
        // The ground is cut at the area; the words show only where the look
        // draws their ground (Silicon rig's glass ends above the area's
        // foot), so they're cut there.
        let ground = quads.len();
        let full = self.text_ground();
        let (props_quads, _) = self.props_docked_quads(gpu, self.look().notes_glass(area));
        let strip_quads = self.home_strip_quads(gpu, self.look().notes_glass(area));
        self.scroll_notes(0.0);
        // (After Properties and Home strip are laid out, so their offsets are this frame's.)
        let area = self.notes_glass_below_props();
        let top = self.text_top();
        let notes = self.notes.as_ref().expect("just made");
        let mut links = Vec::new();
        let mut source_rows = Vec::new();
        // While writing, the editor takes the text's place.
        if self.edit.is_none() {
            quads.extend(notes.select.selection_quads(text_select::BlockSlice::Pieces(&notes.pieces), (body_x, top), area, s, t.text_selected));
        }
        let pieces_len = notes.pieces.len();
        let sources_first = notes.sources;
        let no_edit = self.edit.is_none();
        for at in (0..pieces_len).filter(|_| no_edit) {
            let (py, ph) = {
                let p = &self.notes.as_ref().expect("just made").pieces[at];
                (top + p.y, p.shown.h)
            };
            if let Some(number) = sources_first.and_then(|first| at.checked_sub(first)).map(|k| k + 1) {
                let row = Rect::new(body_x - 10.0, py - 3.0, body_w + 16.0, ph + 6.0);
                let whole = row.y >= area.y && row.bottom() <= area.bottom();
                if whole {
                    source_rows.push((row, number));
                }
                // Lit: an edge round the line and a bar before it, in the
                // focus colour (no fill, so the words keep their contrast).
                if let Some((_, level)) = lit_source.filter(|(n, _)| *n == number && whole) {
                    let a = crate::motion::smooth(level);
                    quads.extend(self.look().source_lit(&self.ctx(), row, a));
                }
            }
            if py + ph > area.y && py < area.bottom() {
                let parts = Self::piece_parts(&self.notes.as_ref().expect("just made").pieces[at]);
                self.draw_piece_parts(&mut quads, parts, body_x, py, area, &mut links);
            }
        }
        // A piece partly scrolled out is cut at the pane's edges, never
        // drawn over the die or the heading (a narrow window's notes sit
        // under the die).
        // The look's ground is cut at the whole area (past its backing quad).
        let cut = |r: Rect| ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
        let (cx, cy, cw, ch) = cut(area);
        let (gx, gy, gw, gh) = cut(full);
        for q in quads.iter_mut().take(ground).skip(1) { *q = q.clone().clipped(gx, gy, gw, gh); }
        for q in quads.iter_mut().skip(ground) { *q = q.clone().clipped(cx, cy, cw, ch); }
        self.note_links.hits = links;
        self.source_rows = source_rows;
        if self.edit.is_some() {
            quads.extend(self.edit_quads(gpu));
        }
        quads.extend(props_quads);
        quads.extend(strip_quads);
        quads.extend(self.notes_scrollbar_quads(area, (cx, cy, cw, ch)));
        // The notes with the keys (Tab): their edge, and the link or source outlined.
        quads.extend(self.reading_quads());
        if self.edit.is_none() {
            quads.extend(self.file_drop_reading_quads((cx, cy, cw, ch)));
        }
        quads
    }
}
