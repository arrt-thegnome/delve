//! The stop as one scrolling column: its title in a serif face and what the
//! agent proposes, Delve's grade beside a mark in its colour, then the page
//! and what's said about it. Their order is `words.rs`'s; the head over the
//! column and the scroll are `body.rs`'s.

use super::words::Part;
use super::*;
use crate::scene::draw::label_ink;
use crate::scene::Shown;

/// The grade's mark at the left, and the room its words stand off it.
const MARK_W: f32 = 3.0;
const MARK_ROOM: f32 = 16.0;

/// The column's sizes, by how wide the reading frame is.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizes {
    title: f32,
    /// The page's own text, in the serif face.
    text: f32,
    /// All else: the evidence, the sources, the agent's note.
    aside: f32,
}

impl Sizes {
    pub fn of(w: f32) -> Sizes {
        if w >= READER_WIDE {
            Sizes { title: 34.0, text: 19.0, aside: 15.0 }
        } else if w >= 600.0 {
            Sizes { title: 27.0, text: 17.0, aside: 15.0 }
        } else {
            Sizes { title: 22.0, text: 16.0, aside: 14.0 }
        }
    }
}

/// The title and the status under it, laid out from the column's top left.
#[derive(Default)]
pub(super) struct Masthead {
    words: Vec<(Shown, f32, f32, Rgb)>,
    /// The label's box.
    badge: Option<(Rect, Rgb)>,
    pub h: f32,
}

impl Scene {
    /// The line over the column: what the stop is, where in the tour and
    /// how it was dealt with; at the right the run's mode, model and cost.
    /// Returns its height.
    pub(super) fn eyebrow(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, (x, y): (f32, f32), w: f32) -> f32 {
        let t = self.theme.clone();
        let Some(pane) = self.debrief.as_ref() else { return 0.0 };
        let (card, at, count) = (pane.card.clone(), pane.at, pane.stops().len());
        let (kind, here) = match pane.stop() {
            Stop::Answer => ("ANSWER", None),
            Stop::Page(i) => (self.stop_page_of(pane).map_or("PAGE", |(_, p)| crate::wording::kind_word(p)), self.handled().get(i).copied().flatten()),
            Stop::Fix(_) => ("FIX", None),
            Stop::Open(_) => ("LEFT OPEN", None),
        };
        let mut place = if at == 0 { format!("{kind} · {} STOP{}", count - 1, if count == 2 { "" } else { "S" }) } else { format!("{kind} · STOP {at} OF {}", count - 1) };
        let here = here.filter(|_| !pane.ended);
        if pane.ended {
            place = "REVIEW PROGRESS".into();
        }
        if let Some(how) = here {
            place.push_str(&format!(" · {}", how.word()));
        }
        let (place, _) = self.fitted(gpu, &place, self.label_face(LOOK_TAG), w);
        self.put(quads, &place, x, y, if here.is_some() { t.ink_bright } else { t.agent }, 1.0);
        let mut run = format!("DEBRIEF · {}", mode_words(&card.mode));
        if let Some(model) = &card.model {
            run.push_str(&format!(" · {}", crate::scene::chat::short_model(model).to_uppercase()));
        }
        let failed = matches!(card.state, State::Failed(_));
        if failed {
            run = format!("FAILED · {run}");
        }
        let room = w - place.w - 20.0;
        // The run's cost (Settings' Cost on), said as an estimate.
        let cost = self.cost_shown().then(|| crate::cost::call_detail(card.cost.as_ref()));
        if cost.is_some() {
            // The longest that fits: in full words, "EST.", the figure alone
            // (the tooltip always has it whole).
            let figure = crate::cost::call_words(card.cost.as_ref()).to_uppercase();
            let priced = card.cost.and_then(|u| u.cost).is_some();
            let tails: Vec<String> = if priced { vec![format!(" · {figure} EST. AT LIST PRICE"), format!(" · {figure} EST."), format!(" · {figure}")] } else { vec![format!(" · {figure}")] };
            let look = self.px(self.label_face(LOOK_TAG));
            let fits = tails.iter().position(|tail| self.text.measure(&format!("{run}{tail}"), look) <= room * self.scale).unwrap_or(tails.len() - 1);
            run.push_str(&tails[fits]);
        }
        if room >= 60.0 {
            let (run, _) = self.fitted(gpu, &run, self.label_face(LOOK_TAG), room);
            let left = x + w - run.w;
            self.put(quads, &run, left, y, if failed { t.alarm } else { t.ink2 }, 1.0);
            let tip = [card.model.as_ref().map(|m| format!("Run by {m}")), cost].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            if !tip.is_empty() {
                self.model_tip(Rect::new(left - 2.0, y - 4.0, run.w + 4.0, run.h + 8.0), &tip);
            }
        }
        place.h
    }

    /// What's under a page stop's title: the words, and the label they're
    /// about. None at other stops, or when its page is gone.
    pub(super) fn status_words(&self) -> Option<(&'static str, Option<Label>)> {
        let pane = self.debrief.as_ref()?;
        let (_, page) = self.stop_page_of(pane)?;
        Some(match (page.label, page.label_by_agent) {
            (Label::None, _) if page.question == Some(crate::graph::Question::Answered) => ("Answered question · no label to judge", None),
            (Label::None, _) if page.what == crate::graph::What::Question => ("Open question · no label to judge", None),
            (Label::None, _) if !page.what.takes_label() => ("Takes no label", None),
            (Label::None, _) if page.proposed => ("No label proposed", None),
            (Label::None, _) => ("No label", None),
            (label, true) => ("Agent proposes", Some(label)),
            (label, false) => ("Your label", Some(label)),
        })
    }

    /// Only shorten an unchanged title to bring edited text into view.
    pub(super) fn masthead(&mut self, gpu: &Gpu, (title, shorten): (&str, bool), status: Option<(&'static str, Option<Label>)>, w: f32, sizes: Sizes) -> Masthead {
        let t = self.theme.clone();
        let mut head = Masthead::default();
        // Never smaller than the text under it, at any reading size.
        let look = Look::serif(sizes.title.max(sizes.text * self.reading_k() * 1.1));
        let lines = if shorten { self.text.wrap(title, self.px(look), w * self.scale, 2) } else { self.wrap_untruncated(title, look, w) };
        for line in lines {
            let shown = self.text(gpu, &line, look);
            let h = shown.h;
            head.words.push((shown, 0.0, head.h, t.ink_bright));
            head.h += h;
        }
        head.h += 10.0;
        let Some((words, label)) = status else { return head };
        let (shown, _) = self.fitted(gpu, words, Look::read(sizes.aside), w);
        let (word_w, word_h) = (shown.w, shown.h);
        let Some(label) = label else {
            head.words.push((shown, 0.0, head.h, t.ink2));
            head.h += word_h + 12.0;
            return head;
        };
        let name = self.text(gpu, label.word(), self.label_face(Look::data(13.0)).bold());
        let badge = Rect::new(word_w + 10.0, head.h, name.w + 16.0, name.h.max(word_h) + 6.0);
        let mid = badge.y + badge.h / 2.0;
        let ink = label_ink(&t, label);
        head.words.push((shown, 0.0, mid - word_h / 2.0, t.ink2));
        let name_y = mid - name.h / 2.0;
        head.words.push((name, badge.x + 8.0, name_y, ink));
        head.badge = Some((badge, ink));
        head.h += badge.h + 14.0;
        head
    }

    /// Draws the masthead with its top left at (x, y), in `area`.
    pub(super) fn masthead_quads(&self, quads: &mut Vec<Quad>, head: &Masthead, (x, y): (f32, f32), area: Rect) {
        let s = self.scale;
        for (shown, dx, dy, ink) in &head.words {
            if y + dy + shown.h > area.y && y + dy < area.bottom() {
                self.put(quads, shown, x + dx, y + dy, *ink, 1.0);
            }
        }
        if let Some((b, ink)) = head.badge {
            quads.push(Quad::outline(((x + b.x) * s).round(), ((y + b.y) * s).round(), (b.w * s).round(), (b.h * s).round(), 4.0 * s, silicon::px(1.0, s), 0.0, ink, 1.0));
        }
    }

    /// The column's pieces under a masthead `top` high: each part in its
    /// face and size. Also where the page's numbered sources are among
    /// them, and how far the grade's mark runs.
    pub(super) fn article_pieces(&mut self, gpu: &Gpu, parts: &[(Part, String)], top: f32, width: f32, sizes: Sizes, sources: usize) -> Article {
        let mut out = Article { pieces: Vec::new(), sources_at: None, mark: None, h: top };
        for (part, text) in parts {
            let (look, indent) = match part {
                Part::Page => (Look::serif(sizes.text), 0.0),
                Part::Judgment => (Look::read(sizes.aside), MARK_ROOM),
                Part::Sources | Part::Rest => (Look::read(sizes.aside), 0.0),
                Part::Stop | Part::Fix(_) => (Look::read(sizes.text - 2.0), 0.0),
            };
            let pieces = self.markdown_pieces(gpu, text, width - indent, look);
            let Some(h) = pieces.last().map(|p| p.y + p.shown.h) else { continue };
            // Separate fix targets are still rows of one list.
            let gap = match out.pieces.last() {
                None => 0.0,
                Some(p) if p.fix_stop.is_some() => 6.0,
                Some(_) => 20.0,
            };
            let y = out.h + gap;
            let first = out.pieces.len();
            out.pieces.extend(pieces.into_iter().map(|mut p| {
                if let Part::Fix(at) = part {
                    p.fix_stop = Some(*at);
                }
                (p.x, p.y) = (p.x + indent, p.y + y);
                p
            }));
            match part {
                Part::Judgment => out.mark = Some((y, h)),
                // (Its last pieces, one a source, when each was laid out.)
                Part::Sources if out.pieces.len() - first >= sources && out.pieces[out.pieces.len() - sources..].iter().all(|p| p.marker.is_some()) => out.sources_at = Some((out.pieces.len() - sources, sources)),
                _ => {}
            }
            out.h = y + h;
        }
        out
    }

    /// The grade's mark beside its words, as scrolled.
    pub(super) fn grade_mark(&self, quads: &mut Vec<Quad>, (x, y): (f32, f32), (top, h): (f32, f32), ink: Rgb) {
        self.solid(quads, Rect::new(x, y + top, MARK_W, h), ink, 1.0);
    }
}

/// The column laid out: what `article_pieces` returns.
pub(super) struct Article {
    pub pieces: Vec<NotePiece>,
    /// The page's numbered sources among them: (first, count).
    pub sources_at: Option<(usize, usize)>,
    /// The grade's words: (top, height).
    pub mark: Option<(f32, f32)>,
    pub h: f32,
}
