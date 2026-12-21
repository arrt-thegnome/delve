//! The review by keyboard: Tab and Shift+Tab go round what its screen shows,
//! in the order it's drawn (the header, the list, the reader's links, the
//! decision bar), and Enter presses what has the ring. The list is one step
//! of that round, with ↑ ↓ to choose a row in it, so a long run isn't a
//! long walk. What has the ring is only where Enter goes: the letters still
//! act on the stop shown, and Space still scrolls.

use super::choices::Choice;
use super::nav::Place;
use super::*;
use crate::scene::reading::{self, Target};
use crate::scene::side_pane::SidePane;
use crate::scene::Button;

/// What has the ring.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Focus {
    Button(Button),
    /// The list, at `Nav::chosen`.
    Rows,
    /// A link in the reader's words: which one, and where it goes (the words
    /// may have changed since).
    Link(usize, LinkTarget),
}

impl LinkTarget {
    /// Only links drawn in a progress fix row go to that exact stop.
    pub(super) fn for_fix(&mut self, fix: Option<usize>) {
        if let (Self::Page(id), Some(at)) = (&mut *self, fix) {
            *self = Self::DebriefFix { at, id: std::mem::take(id) };
        }
    }
}

struct ReaderLink {
    what: LinkTarget,
    rects: Vec<Rect>,
}

/// How far the ring stands off what it's round.
const OFF: f32 = 3.0;
/// How much of a link's ring shows, down from its top and up from its foot.
const LINK_CAP: f32 = 5.0;
/// The room a link scrolled into sight keeps round it.
const LINK_ROOM: f32 = 12.0;

impl Scene {
    /// The links in the reader's words, as last laid out.
    fn reader_links(&self) -> Vec<ReaderLink> {
        let Some((_, pieces, _)) = self.debrief.as_ref().and_then(|p| p.drawn.as_ref()) else { return Vec::new() };
        let mut links = Vec::new();
        for piece in pieces {
            for link in reading::targets(std::slice::from_ref(piece), None, 0.0) {
                let mut what = match link.what {
                    Target::Link(id) => LinkTarget::Page(id),
                    Target::Url(url) => LinkTarget::Url(url),
                    Target::File(name) => LinkTarget::File(name),
                    Target::PdfCite(cite) => LinkTarget::PdfCite(cite),
                    Target::SourceLink(link) => LinkTarget::SourceLink(link),
                    Target::Source(_) => continue,
                };
                what.for_fix(piece.fix_stop);
                links.push(ReaderLink { what, rects: link.rects });
            }
        }
        links
    }

    /// The list is on screen: the left side (unless the guide is there), or
    /// a narrow window's over the reader.
    pub(super) fn rows_show(&self) -> bool {
        let side = self.debrief.as_ref().is_some_and(|p| p.nav.side.w > 0.0);
        self.debrief_list_shows() || (side && !(self.side_pane_is_open(SidePane::Guide) && self.debrief_guide_place().is_some_and(|(_, over)| !over)))
    }

    /// Everything Tab goes to, in order.
    fn focus_round(&self) -> Vec<Focus> {
        let Some(pane) = self.debrief.as_ref() else { return Vec::new() };
        let mut round: Vec<Focus> = [Button::DebriefView(false), Button::DebriefView(true), Button::DebriefSummary, Button::DebriefClose].map(Focus::Button).into();
        if pane.nav.chooser.is_some() {
            round.push(Focus::Button(Button::DebriefList));
        }
        if self.rows_show() {
            round.push(Focus::Rows);
        }
        if !self.debrief_list_shows() && self.over_reader().is_none() {
            if self.previewing().is_some() {
                round.push(Focus::Button(Button::DebriefReturn));
            }
            round.extend(self.reader_links().into_iter().enumerate().map(|(i, link)| Focus::Link(i, link.what)));
        }
        round.extend(Choice::row(pane.ended).iter().map(|c| Focus::Button(Button::DebriefDecide(*c))));
        round
    }

    /// What has the ring: something Tab goes to now, while the review has
    /// the keys. An open list with nothing else ringed has it.
    pub(super) fn debrief_focus(&self) -> Option<Focus> {
        if !self.debrief_screen_on() || self.chat_has_keys() || !self.modals().is_empty() || self.over_boxes() {
            return None;
        }
        let focus = self.debrief.as_ref()?.focus.clone();
        match focus.filter(|f| self.focus_round().contains(f)) {
            None if self.debrief_list_shows() => Some(Focus::Rows),
            focus => focus,
        }
    }

    /// A pane over the review that takes every key while it's open.
    fn over_boxes(&self) -> bool {
        use crate::scene::side_pane::PaneShows as P;
        self.edit.is_some() || matches!(self.pane_shows(), P::Studio | P::Settings | P::Health | P::Files | P::Merge | P::Pdf | P::Rules | P::Web)
    }

    /// The row with the ring, for the list to draw and keep in sight.
    pub(super) fn focused_row(&self) -> Option<Place> {
        let pane = self.debrief.as_ref()?;
        (self.debrief_focus() == Some(Focus::Rows)).then(|| pane.nav.chosen.clone())
    }

    /// Tab (`by` 1) and Shift+Tab (-1): to the next thing, round the ends.
    pub(super) fn focus_step(&mut self, by: isize) {
        let round = self.focus_round();
        let here = self.debrief_focus().and_then(|f| round.iter().position(|r| *r == f));
        let last = round.len() as isize - 1;
        let to = match here {
            Some(at) => (at as isize + by).rem_euclid(last + 1),
            None if by > 0 => 0,
            None => last,
        };
        self.focus_on(round.get(to as usize).cloned());
    }

    /// Gives `focus` the ring. The row chosen, or the link, comes into sight.
    pub(super) fn focus_on(&mut self, focus: Option<Focus>) {
        let link = match &focus {
            Some(Focus::Link(i, _)) => self.reader_links().into_iter().nth(*i).map(|l| l.rects),
            _ => None,
        };
        let Some(pane) = self.debrief.as_mut() else { return };
        if focus == Some(Focus::Rows) {
            pane.nav.follow_again();
        }
        if let Some(rects) = link {
            let top = rects.iter().map(|r| r.y).fold(f32::MAX, f32::min) - LINK_ROOM;
            let foot = rects.iter().map(|r| r.bottom()).fold(0.0, f32::max) + LINK_ROOM;
            pane.scroll = pane.scroll.max(foot - pane.body_sel.clip.h).min(top).clamp(0.0, pane.scroll_max);
        }
        pane.focus = focus;
    }

    /// Any click: the mouse has it, so nothing wears the ring.
    pub(in crate::scene) fn debrief_unring(&mut self) {
        if let Some(pane) = self.debrief.as_mut() {
            pane.focus = None;
        }
    }

    /// Enter: what a click on the ringed thing does. False with no ring.
    pub(super) fn focus_press(&mut self, now: Instant) -> bool {
        match self.debrief_focus() {
            None => return false,
            Some(Focus::Button(button)) => self.press(button, now),
            Some(Focus::Rows) => match self.debrief.as_ref().map(|p| p.nav.chosen.clone()) {
                Some(Place::Stop(at)) => self.debrief_go_stop(at, now),
                Some(Place::Outside(id)) => {
                    self.debrief_go_page(&id, now);
                    self.focus_return();
                }
                Some(Place::Head(_)) | None => {}
            },
            Some(Focus::Link(_, target)) => {
                self.follow_link(target, now);
                self.focus_return();
            }
        }
        true
    }

    /// After a page opened in the stop's place: the way back has the ring.
    fn focus_return(&mut self) {
        if self.previewing().is_some() {
            self.focus_on(Some(Focus::Button(Button::DebriefReturn)));
        }
    }

    fn ring(&self, r: Rect) -> Quad {
        let (s, r) = (self.scale, r.inset(-OFF));
        Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 8.0 * s, silicon::px(2.0, s), 0.0, self.theme.focus, 1.0)
    }

    /// The ring round a button, over everything it's near. (A row's is drawn
    /// with the row, cut where the list is.)
    pub(super) fn focus_quads(&self, quads: &mut Vec<Quad>) {
        let Some(Focus::Button(button)) = self.debrief_focus() else { return };
        if let Some((r, _)) = self.buttons.iter().rev().find(|(_, b)| *b == button) {
            quads.push(self.ring(*r));
        }
    }

    /// The ring round a link, on each line it's on: its top and its foot, with
    /// the sides open between them. A full stop or a bracket is closer to the
    /// link than a side is wide, and would be lost in it.
    pub(super) fn focus_link_quads(&self, quads: &mut Vec<Quad>) {
        let (Some(Focus::Link(i, _)), Some(pane)) = (self.debrief_focus(), self.debrief.as_ref()) else { return };
        let (c, at, s) = (pane.body_sel.clip.inset(-OFF), pane.body_sel.origin, self.scale);
        for r in self.reader_links().into_iter().nth(i).map(|l| l.rects).unwrap_or_default() {
            let link = Rect::new(at.0 + r.x, at.1 + r.y, r.w, r.h);
            for y in [link.y - OFF, link.bottom() + OFF - LINK_CAP] {
                let (top, foot) = (y.max(c.y), (y + LINK_CAP).min(c.bottom()));
                if foot > top {
                    quads.push(self.ring(link).clipped((c.x * s).round(), (top * s).round(), (c.w * s).round(), ((foot - top) * s).round()));
                }
            }
        }
    }
}

impl Pane {
    /// The stop changed: a ring on one of its links goes, and at the
    /// review's end the one on Next goes to Next waiting, and back.
    pub(super) fn focus_follows(&mut self) {
        use Choice::{Next, Waiting};
        let (from, to) = if self.ended { (Next, Waiting) } else { (Waiting, Next) };
        if matches!(self.focus, Some(Focus::Link(..))) {
            self.focus = None;
        } else if self.focus == Some(Focus::Button(Button::DebriefDecide(from))) {
            self.focus = Some(Focus::Button(Button::DebriefDecide(to)));
        }
    }
}
