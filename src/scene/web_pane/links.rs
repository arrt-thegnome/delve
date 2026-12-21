//! The web reader's links (10.10b-1c): kept as the body draws them, a
//! click or Tab and Enter on one opens it in the browser through
//! `queue_open_url` (the notes' path: only an `http(s)` link opens), the
//! hand over one, and the chosen one's edge. Links open in the browser
//! only: a link is never read in the reader. With none chosen Enter reads
//! the page's kept copy (`web_enter`).

use super::super::page_window::in_page;
use super::super::*;
use super::keep::Standing;

/// One link in view, as last drawn: its address and its boxes (logical,
/// one per line it wraps onto) that show whole in the body; `whole` when
/// every one of them does (Tab chooses only those).
pub(in crate::scene) struct WebLink {
    /// Which link it is: its piece, and its number in that piece's text.
    /// Tab's choice is kept by this, so a new layout can't make it name
    /// another link.
    pub(in crate::scene) key: (usize, usize),
    pub(in crate::scene) url: String,
    pub(in crate::scene) boxes: Vec<Rect>,
    pub(in crate::scene) whole: bool,
}

/// The links drawn in one piece: `urls` as `NotePiece` keeps them (from
/// the piece's corner at `at`), grouped by their number in the text, each
/// box kept only when it shows whole inside `clip`.
pub(super) fn gather(links: &mut Vec<(WebLink, usize, usize)>, piece: usize, urls: &[(String, Rect, usize)], at: (f32, f32), clip: Rect) {
    for (url, r, n) in urls {
        let b = Rect::new(at.0 + r.x, at.1 + r.y, r.w, r.h);
        let inside = b.y >= clip.y && b.bottom() <= clip.bottom();
        let i = match links.iter().position(|(_, p, k)| *p == piece && k == n) {
            Some(i) => i,
            None => {
                links.push((WebLink { key: (piece, *n), url: url.clone(), boxes: Vec::new(), whole: true }, piece, *n));
                links.len() - 1
            }
        };
        let link = &mut links[i].0;
        if inside {
            link.boxes.push(b);
        } else {
            link.whole = false;
        }
    }
}

impl Scene {
    /// The link drawn under `(x, y)` (logical), in the window the reader
    /// draws in.
    pub(in crate::scene) fn web_link_at(&self, x: f32, y: f32) -> Option<String> {
        let open = self.docs.web.open.as_ref()?;
        let here = in_page(Rect::new(x, y, 0.0, 0.0));
        open.links.iter().find(|l| l.boxes.iter().any(|b| in_page(*b) == here && b.contains(x, y))).map(|l| l.url.clone())
    }

    /// Tab (`forward`) or Shift+Tab: the next (or the one before) of the
    /// links that show whole, round past the ends; none says so.
    pub(in crate::scene) fn web_tab(&mut self, forward: bool) {
        let Some(open) = self.docs.web.open.as_mut() else { return };
        let whole: Vec<&WebLink> = open.links.iter().filter(|l| l.whole && !l.boxes.is_empty()).collect();
        if whole.is_empty() {
            open.chosen = None;
            return self.say("No link in view".into(), false);
        }
        let n = whole.len();
        let pick = match open.chosen.and_then(|c| whole.iter().position(|l| l.key == c)) {
            None if forward => whole[0],
            None => whole[n - 1],
            Some(at) if forward => whole[(at + 1) % n],
            Some(at) => whole[(at + n - 1) % n],
        };
        let (key, url) = (pick.key, pick.url.clone());
        open.chosen = Some(key);
        self.say(format!("{url} · Enter opens it in your browser"), false);
    }

    /// The chosen link, as last drawn (None: nothing chosen).
    pub(in crate::scene) fn web_chosen(&self) -> Option<&WebLink> {
        let open = self.docs.web.open.as_ref()?;
        let key = open.chosen?;
        open.links.iter().find(|l| l.key == key)
    }

    /// The last draw let go of the chosen link after the bar, which names
    /// it, was drawn: another frame is due now.
    pub fn web_bar_due(&self, now: Instant) -> Option<Instant> {
        self.docs.web.open.as_ref().is_some_and(|o| o.bar_behind).then_some(now)
    }

    /// `web_bar_due` for the page window, which asks the main window for a
    /// frame: true once for each link let go.
    pub fn web_bar_asked(&mut self) -> bool {
        self.docs.web.open.as_mut().is_some_and(|o| std::mem::take(&mut o.bar_behind))
    }

    /// The main window's frame begins: its bar says what's chosen now.
    pub(in crate::scene) fn web_bar_drawing(&mut self) {
        if let Some(open) = self.docs.web.open.as_mut() {
            open.bar_behind = false;
        }
    }

    /// Enter: the chosen link in the browser; with none chosen, the kept
    /// copy as `↗ copy` opens it (a PDF takes the reader's place, another
    /// file opens in its app and the reader stays), or that its file isn't
    /// here. With no copy, nothing.
    pub(in crate::scene) fn web_enter(&mut self) {
        let url = self.web_chosen().map(|l| l.url.clone());
        if let Some(url) = url {
            self.queue_open_url(&url);
            return;
        }
        let Some(Standing::Kept(copy)) = self.web_keep_standing() else { return };
        if copy.bytes.is_some() {
            self.open_chip(&copy.name);
        } else {
            self.say(copy.not_here(), true);
        }
    }

    /// Esc's second step: lets go of the chosen link (true: there was one).
    pub(in crate::scene) fn web_unchoose(&mut self) -> bool {
        self.docs.web.open.as_mut().is_some_and(|o| o.chosen.take().is_some())
    }

    /// The links' underlines (1 px in `link`, under each box drawn, as a
    /// browser marks them) and the chosen one's edge: `focus`, 2 px, no
    /// fill, a little room round its words, as the notes draw theirs.
    pub(super) fn web_link_quads(&self, quads: &mut Vec<Quad>, underlines: &[Rect]) {
        let t = &self.theme;
        for b in underlines {
            self.solid(quads, Rect::new(b.x, b.bottom() - 3.0, b.w, 1.0), t.link, 1.0);
        }
        let Some(link) = self.web_chosen() else { return };
        let (look, c) = (self.look(), self.ctx());
        for b in &link.boxes {
            let shown = Rect::new(b.x - 3.0, b.y - 1.0, b.w + 6.0, b.h + 2.0);
            quads.extend(look.edge(&c, shown, 3.0 * self.scale, 2.0, t.focus, 1.0));
        }
    }
}
