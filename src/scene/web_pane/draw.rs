//! Drawing `SidePane::Web`: the header (`Work · web page` or `Source N ·
//! web page`, the title), the site strip (the site or host, the words and
//! minutes; a 2 px `focus` rule under it), the keep strip
//! (`keep_strip.rs`), then the article's Markdown (laid out as the notes are,
//! cached by width, scrolled and clipped) or one note box saying why there
//! is nothing to read (`notes.rs`). In the notes' place, or a box over the
//! map in a window with no side panel (`web_box_quads`).

use delve::web::Kind;

use super::super::health_draw::clip_to;
use super::super::scrollbar::scrollbar_quads;
use super::super::*;
use super::{host, BodyCache, State};

const LOOK_KIND: Look = Look::data(13.0);
const LOOK_TITLE: Look = Look::read(21.0).bold();
const LOOK_TITLE_SMALL: Look = Look::read(16.0).bold();
const LOOK_SITE: Look = Look::read(15.0).bold();
const LOOK_WORDS: Look = Look::data(14.0);
const LOOK_NOTE: Look = Look::read(15.0);

/// Words a minute the strip's reading time counts.
const WORDS_A_MINUTE: usize = 230;

/// `n` with thousands commas (1,808).
pub(super) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Text shown as it came: each line its own paragraph, Markdown's marks
/// escaped (a `#` line is no heading).
fn as_it_came(text: &str) -> String {
    let escape = |line: &str| line.trim_start().chars().flat_map(|c| if c.is_ascii_punctuation() { vec!['\\', c] } else { vec![c] }).collect::<String>();
    text.lines().filter(|l| !l.trim().is_empty()).map(escape).collect::<Vec<_>>().join("\n\n")
}

/// (what, ink, fill) for each text the case 16 contrast test measures:
/// the strip's and a note box's, on the fills drawn under them, and a
/// key chip's (10.10b-1d), and the keep strip's (10.10b-2d-1).
#[cfg(test)]
pub(in crate::scene) fn contrast_pairs(t: &Theme) -> Vec<(&'static str, Rgb, Rgb)> {
    vec![("strip site", t.ink_bright, t.bench2), ("strip words", t.ink2, t.bench2), ("note heading", t.ink_bright, t.bench), ("note body", t.ink2, t.bench), ("note browser line", t.ink, t.bench), ("note key", t.ink, t.kbd), ("keep lead and letter", t.ink_bright, t.bench), ("keep words", t.ink2, t.bench), ("kept letter", t.documented, t.bench)]
}

impl Scene {
    /// The reader in the notes' place.
    pub(in crate::scene) fn web_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.clear();
        self.source_rows.clear();
        quads.extend(self.web_page(gpu, r));
        quads
    }

    /// The reader as a box over the map (no side panel).
    pub(in crate::scene) fn web_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if !self.web_boxed() {
            return Vec::new();
        }
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.web_page(gpu, r));
        quads
    }

    /// The strip's left and right words.
    fn web_strip_words(&self) -> (String, String) {
        let Some(open) = self.docs.web.open.as_ref() else { return Default::default() };
        let page = match &open.state {
            State::Read(page) => page,
            State::Reading => return (host(&open.link).to_string(), "reading…".into()),
            State::Local => return (host(&open.link).to_string(), String::new()),
            State::Failed(_) => return (host(&open.link).to_string(), "not read".into()),
        };
        let mut site = if page.site.is_empty() { host(&page.final_url).to_string() } else { page.site.clone() };
        if page.full_text {
            site.push_str(" · full text");
        }
        let words = format!("{} words", grouped(page.words));
        let right = match page.kind {
            Kind::Article | Kind::Text => format!("{words} · {} min", page.words.div_ceil(WORDS_A_MINUTE).max(1)),
            Kind::Thin => words,
            Kind::Blocked => "blocked".into(),
            Kind::Dead => format!("HTTP {}", page.status),
            Kind::Pdf => "PDF".into(),
            Kind::Other => "not a page".into(),
        };
        (site, right)
    }

    /// The header, the strip and the body inside `r`.
    fn web_page(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        let Some(open) = self.docs.web.open.as_ref() else { return quads };
        let title = match &open.state {
            State::Read(page) if !page.title.is_empty() => page.title.clone(),
            _ => open.title.clone(),
        };
        let kind = open.opened.kind_line();
        let t = self.theme.clone();
        let s = self.scale;
        let small = r.w < 380.0 || r.h < 420.0;
        let pad = if small { 14.0 } else { 20.0 };
        let x = r.x + pad;
        let w = (r.w - pad * 2.0).max(60.0);

        // The header: the kind line, the title (two lines, then "…").
        let mut y = r.y + if small { 10.0 } else { 16.0 };
        let (kind, _) = self.fitted(gpu, &kind, LOOK_KIND, w);
        self.put(&mut quads, &kind, x, y, t.ink2, 1.0);
        y += kind.h + 4.0;
        let look = if small { LOOK_TITLE_SMALL } else { LOOK_TITLE };
        for line in self.text.wrap(&title, self.px(look), w * s, 2) {
            let shown = self.text(gpu, &line, look);
            self.put(&mut quads, &shown, x, y, t.ink_bright, 1.0);
            y += shown.h + 2.0;
        }
        y += if small { 6.0 } else { 10.0 };

        // The strip: the site at the left, the words at the right.
        let (site, right) = self.web_strip_words();
        let strip_h = if small { 40.0 } else { 44.0 };
        let strip = Rect::new(r.x, y, r.w, strip_h);
        self.solid(&mut quads, strip, t.bench2, 1.0);
        let (right_txt, _) = self.fitted(gpu, &right, LOOK_WORDS, w * 0.5);
        let right_w = if right.is_empty() { 0.0 } else { right_txt.w + 12.0 };
        let (site_txt, _) = self.fitted(gpu, &site, LOOK_SITE, (w - right_w).max(40.0));
        self.put(&mut quads, &site_txt, x, y + (strip_h - site_txt.h) * 0.5, t.ink_bright, 1.0);
        if !right.is_empty() {
            self.put(&mut quads, &right_txt, r.right() - pad - right_txt.w, y + (strip_h - right_txt.h) * 0.5, t.ink2, 1.0);
        }
        self.solid(&mut quads, Rect::new(r.x, strip.bottom(), r.w, 2.0), t.focus, 1.0);
        y = self.web_keep_strip(gpu, &mut quads, r, strip.bottom() + 2.0, small);

        // The body, scrolled and clipped.
        let body = Rect::new(r.x, y, r.w, (r.bottom() - y - 4.0).max(0.0));
        let laid_at = self.docs.web.open.as_ref().map_or(0.0, |o| o.scroll);
        let (content, height) = self.web_body(gpu, x, w, body, laid_at);
        let (scroll, scroll_max) = {
            let open = self.docs.web.open.as_mut().expect("open");
            open.scroll_max = (height + 16.0 - body.h).max(0.0);
            if open.to_end {
                open.scroll = open.scroll_max;
                open.to_end = false;
            }
            open.scroll = open.scroll.clamp(0.0, open.scroll_max);
            (open.scroll, open.scroll_max)
        };
        // Drawn at the scroll it was laid out for: the body again when the
        // clamp moved it (a first frame after End).
        let content = if (scroll - laid_at).abs() > 0.01 { self.web_body(gpu, x, w, body, scroll).0 } else { content };
        quads.extend(content.into_iter().map(|q| clip_to(q, body, s)));
        if scroll_max > 0.5 {
            let glass = Rect::new(body.x, body.y, body.w - 2.0, body.h);
            quads.extend(scrollbar_quads(glass, height + 16.0, scroll, s, &t, true).into_iter().map(|q| clip_to(q, body, s)));
        }
        quads
    }

    /// The body's quads at `scroll` (not yet clipped), and its height:
    /// "Reading <host>…", the article or text, or one note box.
    fn web_body(&mut self, gpu: &Gpu, x: f32, w: f32, body: Rect, scroll: f32) -> (Vec<Quad>, f32) {
        let mut quads = Vec::new();
        let top = body.y + 12.0 - scroll;
        let t = self.theme.clone();
        if let Some(note) = self.web_note() {
            let h = self.web_note_box(gpu, &mut quads, &note, x, top + 8.0, w);
            return (quads, h + 8.0);
        }
        let Some(open) = self.docs.web.open.as_ref() else { return (quads, 0.0) };
        if matches!(open.state, State::Reading) {
            let words = format!("Reading {}…", host(&open.link));
            let (shown, _) = self.fitted(gpu, &words, LOOK_NOTE, w);
            self.put(&mut quads, &shown, x, top, t.ink2, 1.0);
            return (quads, shown.h);
        }
        let body_w = w.clamp(60.0, NOTES_MAX_W);
        self.ensure_web_cache(gpu, body_w);
        #[cfg(feature = "shot-harness")]
        self.web_shot_pick(false);
        // The selection under the words (`select.rs`), from where they hang.
        if let Some(open) = self.docs.web.open.as_mut() {
            if let Some(cache) = open.cache.as_ref() {
                quads.extend(open.sel.prep_pieces(&cache.pieces, (x, top), body, self.scale, t.text_selected));
            }
        }
        let count = self.web_cache().map_or(0, |c| c.pieces.len());
        let mut links = Vec::new();
        let (mut found, mut underlines) = (Vec::new(), Vec::new());
        let mut last = None;
        for at in 0..count {
            let (py, parts) = {
                let p = &self.web_cache().expect("cached").pieces[at];
                (top + p.y, Self::piece_parts(p))
            };
            let bottom = py + parts.0.h;
            if bottom > body.y && py < body.bottom() {
                let (urls, px) = (parts.4.clone(), parts.1);
                underlines.extend(urls.iter().map(|(_, r, _)| Rect::new(x + px + r.x, py + r.y, r.w, r.h)));
                super::links::gather(&mut found, at, &urls, (x + px, py), body);
                self.draw_piece_parts(&mut quads, parts, x, py, body, &mut links);
                // (Tests: the lines that show whole, as `drew` reads them.)
                #[cfg(test)]
                for line in &self.web_cache().expect("cached").pieces[at].lines {
                    if py + line.top >= body.y - 0.5 && py + line.top + line.height <= body.bottom() + 0.5 {
                        self.made.put.borrow_mut().push(line.text.clone());
                    }
                }
            }
            last = Some((bottom, py >= body.y - 0.5 && bottom <= body.bottom() + 0.5));
        }
        let height = self.web_cache().map_or(0.0, |c| c.height);
        if let Some(open) = self.docs.web.open.as_mut() {
            open.last_line = last;
            open.links = found.into_iter().map(|(l, ..)| l).filter(|l| !l.boxes.is_empty()).collect();
            // A chosen link no longer whole in view (a resize, the page
            // window) lets go, so Enter never opens one you can't see.
            if open.chosen.is_some_and(|k| !open.links.iter().any(|l| l.key == k && l.whole)) {
                open.chosen = None;
                open.bar_behind = true;
            }
        }
        #[cfg(feature = "shot-harness")]
        self.web_shot_pick(true);
        self.web_link_quads(&mut quads, &underlines);
        (quads, height)
    }

    fn web_cache(&self) -> Option<&BodyCache> {
        self.docs.web.open.as_ref()?.cache.as_ref()
    }

    /// The article (or text) laid out at `body_w`, kept until the width,
    /// the style or the page changes.
    fn ensure_web_cache(&mut self, gpu: &Gpu, body_w: f32) {
        let width_px = (body_w * self.scale) as u32;
        if self.web_cache().is_some_and(|c| c.width_px == width_px) {
            return;
        }
        let Some(State::Read(page)) = self.docs.web.open.as_ref().map(|o| &o.state) else { return };
        let markdown = match page.kind {
            Kind::Text => as_it_came(&page.markdown),
            // The byline in italics at the top, unless the article's own
            // first lines already say it (it then showed twice).
            _ if page.byline.is_empty() || page.markdown.lines().take(6).any(|l| l.contains(page.byline.as_str())) => page.markdown.clone(),
            // dom_smoothie may take the byline from the page's own "By …"
            // line: no second "By" then.
            _ if page.byline.get(..3).is_some_and(|b| b.eq_ignore_ascii_case("by ")) => format!("*{}*\n\n{}", as_it_came(&page.byline), page.markdown),
            _ => format!("*{}*\n\n{}", as_it_came(&format!("By {}", page.byline)), page.markdown),
        };
        let t = self.theme.clone();
        let pieces = self.note_pieces(gpu, &markdown, body_w, NOTES_SIZE, &Theme { fg: t.notes, ..t }, &[]);
        let height = pieces.last().map_or(0.0, |p| p.y + p.shown.h);
        if let Some(open) = self.docs.web.open.as_mut() {
            open.cache = Some(BodyCache { width_px, pieces, height });
        }
    }
}
