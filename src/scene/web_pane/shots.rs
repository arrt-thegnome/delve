//! `shot --web STATE`: the reader open on a canned page, from the
//! `tests/fixtures/web/` pages (and a few made-up answers) sorted by
//! `web::classify` and pulled out by `web::extract`, as `web::read` does,
//! with no fetch and no thread. `read:end` scrolls to the end, `read:link`
//! chooses the first link as Tab does, `read:select` selects two lines of
//! the article (both once the next frame has laid it out, `ShotPick`).
//! `keep:not`, `keep:keeping`, `keep:kept` and `keep:failed` are the keep
//! strip's states over that article, with no browser; `keep:link` is kept
//! with the first link chosen, `keep:thin` and `keep:pdf` the notes that
//! offer `C`, `keep:archive` an archive.org item's full text.

use delve::ingest::Fetched;
use delve::web::{classify, extract, Kind, WebPage};

use super::super::text_select::{clamp_boundary, BlockSlice, TextPos, TextSelection};
use super::super::Scene;
use super::keep::Standing;
use super::{host, ShotPick};

const ARTICLE: &[u8] = include_bytes!("../../../tests/fixtures/web/article.html");
const THIN: &[u8] = include_bytes!("../../../tests/fixtures/web/thin.html");
const BLOCKED: &[u8] = include_bytes!("../../../tests/fixtures/web/cloudflare.html");
const TEXT: &[u8] = b"HARBOUR ACT 1897\n\n# Schedule 2 (as printed)\nLights to be shown from sunset to sunrise.\nKeepers to enter every correction of the clock in the station log.\n";

/// The page a STATE of `--web` shows (`read`, `text`, `thin`, `blocked`,
/// `429`, `401`, `402`, `dead`, `pdf`), as read from `url`.
pub(super) fn page(state: &str, url: &str) -> Result<WebPage, String> {
    let (status, content_type, body): (u16, &str, &[u8]) = match state {
        "read" => (200, "text/html; charset=utf-8", ARTICLE),
        "thin" => (200, "text/html; charset=utf-8", THIN),
        "blocked" => (403, "text/html; charset=utf-8", BLOCKED),
        "dead" => (404, "text/html", b"<html><body>Not found</body></html>"),
        // (10.10b-1d: too many requests, a sign-in, a paywall.)
        "429" => (429, "text/html", b"<html><body>Too many requests</body></html>"),
        "401" => (401, "text/html", b"<html><body>Sign in to read this</body></html>"),
        "402" => (402, "text/html", b"<html><body>Subscribe to read this</body></html>"),
        "pdf" => (200, "application/pdf", b"%PDF-1.4\n% a made-up PDF\n"),
        "text" | "archive" => (200, "text/plain; charset=utf-8", TEXT),
        other => return Err(format!("--web takes reading, read, read:end, read:link, read:select, text, thin, blocked, 429, 401, 402, dead, pdf, local, failed or keep:STATE, not {other}")),
    };
    let fetched = Fetched { status, content_type: content_type.into(), final_url: url.into(), body: body.to_vec() };
    let mut page = WebPage {
        url: url.into(),
        final_url: url.into(),
        status,
        kind: classify(&fetched),
        title: String::new(),
        byline: String::new(),
        site: String::new(),
        words: 0,
        bytes: body.len(),
        content_type: content_type.into(),
        markdown: String::new(),
        full_text: false,
    };
    let text = String::from_utf8_lossy(body);
    match page.kind {
        Kind::Article => extract(&mut page, &text),
        Kind::Text => {
            page.markdown = text.into_owned();
            page.words = page.markdown.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
        }
        _ => {}
    }
    if state == "archive" {
        // (As `web::archive` fills an item's full text in.)
        (page.title, page.site, page.full_text) = ("Harbour Act 1897".into(), "archive.org".into(), true);
    }
    Ok(page)
}

/// Two lines selected: the first piece of two lines or more, from its
/// start to its second line's twentieth byte.
fn two_lines(blocks: BlockSlice<'_>, sel: &mut TextSelection) -> bool {
    for bi in 0..blocks.len() {
        let Some((_, _, lines, _)) = blocks.get(bi) else { continue };
        if lines.len() >= 2 && lines[0].text.len() >= 20 {
            let end = clamp_boundary(&lines[1].text, lines[1].text.len().min(20));
            sel.select_range(TextPos { block: bi, line: 0, byte: 0 }, TextPos { block: bi, line: 1, byte: end });
            return true;
        }
    }
    false
}

impl Scene {
    /// Shot harness: the reader open on a canned page (no fetch, no thread).
    pub fn shot_web(&mut self, what: &str) -> Result<(), String> {
        let (state, then) = what.split_once(':').map_or((what, ""), |(s, e)| (s, e));
        if state == "keep" {
            return self.shot_web_keep(then);
        }
        if !matches!(then, "" | "end" | "link" | "select") {
            return Err(format!("--web {state}:{then}: after the colon, end, link or select"));
        }
        if state == "local" {
            self.settings.local = true;
        }
        if self.web_link().is_some() || !self.web_open() {
            return Err(format!("couldn't open the web reader on {}: {:?}", self.focus, self.said_text()));
        }
        if state != "local" {
            let read = self.take_web_read().ok_or("the reader asked for no read")?;
            match state {
                "reading" => {}
                "failed" => self.web_read_answered(read.clone(), Err(format!("couldn't read {}: curl: (6) Could not resolve host: {}", read.url, host(&read.url)))),
                _ => self.web_read_answered(read.clone(), Ok(page(state, &read.url)?)),
            }
        }
        if let Some(open) = self.docs.web.open.as_mut() {
            open.to_end = then == "end";
            open.shot_pick = match then {
                "link" => Some(ShotPick::Link),
                "select" => Some(ShotPick::Select),
                _ => None,
            };
        }
        Ok(())
    }

    /// `--web keep:STATE`: the article read, and where its copy stands.
    /// `not` and `kept` are what the library's record says of the link (the
    /// shot fails when it says the other); `keeping` and `failed` press `C`,
    /// its request dropped: nothing is printed or fetched. `link` is `kept`
    /// with a link chosen; `thin`, `pdf` and `archive` are those pages, not
    /// kept.
    fn shot_web_keep(&mut self, what: &str) -> Result<(), String> {
        let (page, stands) = match what {
            "not" | "keeping" | "kept" | "failed" => ("read", what),
            "link" => ("read:link", "kept"),
            "thin" | "pdf" | "archive" => (what, "not"),
            _ => return Err(format!("--web keep:{what}: after the colon, not, keeping, kept, failed, link, thin, pdf or archive")),
        };
        self.shot_web(page)?;
        if matches!(stands, "keeping" | "failed") {
            self.web_keep();
            let keep = self.take_web_keep().ok_or_else(|| format!("C keeps nothing on {}: {:?}", self.focus, self.said_text()))?;
            if stands == "failed" {
                let why = format!("chromium made no PDF of {} (exit status: 1)", keep.key.link);
                self.web_keep_answered(keep, Err(why));
            }
        }
        let now = match self.web_keep_standing() {
            Some(Standing::Not(_)) => "not",
            Some(Standing::Keeping(_)) => "keeping",
            Some(Standing::Kept(_)) => "kept",
            Some(Standing::Failed(..)) => "failed",
            None => "nothing to keep",
        };
        if now != stands {
            return Err(format!("--web keep:{what}: the link's copy stands at \"{now}\" on {}", self.focus));
        }
        Ok(())
    }

    /// The frame that laid the article out does what `shot_web` left for
    /// it: the selection before the body draws (`Select`), the first link
    /// chosen once its boxes are known (`Link`, `after_links`).
    pub(super) fn web_shot_pick(&mut self, after_links: bool) {
        let Some(pick) = self.docs.web.open.as_ref().and_then(|o| o.shot_pick) else { return };
        match (pick, after_links) {
            (ShotPick::Select, false) => {
                self.side_pane_shot_select_text(&two_lines);
            }
            (ShotPick::Link, true) => {
                let Some(open) = self.docs.web.open.as_mut() else { return };
                // None shows whole: scrolled so the first one is 28 px under
                // the body's top (`web_page` draws the body again there).
                let first = open.cache.as_ref().and_then(|c| c.pieces.iter().find_map(|p| p.urls.first().map(|(_, r, _)| p.y + r.y)));
                if !open.links.iter().any(|l| l.whole) {
                    if let Some(y) = first.filter(|y| (open.scroll - (y - 28.0)).abs() > 0.5) {
                        open.scroll = (y - 28.0).max(0.0);
                        return;
                    }
                }
                self.web_tab(true);
            }
            _ => return,
        }
        if let Some(open) = self.docs.web.open.as_mut() {
            open.shot_pick = None;
        }
    }
}
