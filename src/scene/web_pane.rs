//! `SidePane::Web` (step 10.10b-1b): Ctrl+Shift+W on a work reads its link,
//! and `↗ web` on a source line that link (`opened_for.rs`,
//! `source_links.rs`), in the notes' place (a box over the map in a window
//! with no side panel), as Truth rules shows `README.md`. Opening leaves a
//! request for the App (`take_web_read`), which runs `web::read` on its own
//! thread through the system `curl` (`app/web_read.rs`) and hands the
//! answer back to `web_read_answered`; an answer for an earlier opening
//! (its `gen`) is dropped. LOCAL is read before any request: the pane opens on its note
//! and nothing is fetched. The last page read is kept, in memory only,
//! until the window closes, so the same link again shows at once.
//! Ctrl+Shift+W pressed with the reader open opens the link in the
//! browser (`web_link`); the palette's `open link in browser` opens it
//! with no reader (`web_browser_link`). The keys (`keys.rs`): ↑ ↓ PgUp
//! PgDn Space Home End scroll; the article's links open in the browser by
//! a click or Tab and Enter (`links.rs`); R reads the link again
//! (`again.rs`); C keeps a copy of the page (`keep.rs`, `keep_strip.rs`),
//! which Enter then reads when no link is chosen;
//! a drag selects and Ctrl+C copies (`select.rs`); Esc clears the selection, then the chosen link, then closes; other Ctrl
//! and Alt keys pass through. A note's words and key chips: `notes.rs`.

use delve::web::WebPage;

use super::bar::{BarGroup, Btn, Item, Job};
use super::side_pane::PaneShows;
use super::text_select::PaneSelection;
use super::{NotePiece, Scene};
use crate::plex::Rect;

mod again;
mod draw;
mod keep;
mod keep_strip;
mod keys;
mod links;
mod notes;
mod opened_for;
mod select;
#[cfg(feature = "shot-harness")]
mod shots;
#[cfg(test)]
pub(super) use draw::contrast_pairs;
use keep::CopyCap;
pub use keep::WebKeep;
pub(super) use keep_strip::day_words;
use links::WebLink;
pub(super) use opened_for::OpenedFor;

/// The bar's words while the reader has the keys (`mode_hints`): the copy's
/// key where it acts (`Scene::web_copy_cap`), R where it tries again
/// (`Scene::web_again_shows`).
pub(super) fn hints(copy: &CopyCap, again: bool) -> String {
    let copy = if copy.why.is_none() { format!("{} {} · ", copy.key, copy.word) } else { String::new() };
    let again = if again { "R try again · " } else { "" };
    format!("↑↓ scroll · Tab link · {copy}Ctrl+Shift+W browser · {again}Esc back")
}

/// The bar's WEB bank: scroll, a link (Tab), the copy (C keeps one, or
/// Enter with one here, `Scene::web_copy_cap`), the browser, try again (R,
/// on a note or a failed fetch: `again` is Some, with why it's dimmed
/// under LOCAL), back.
pub(super) fn groups(copy: CopyCap, again: Option<Option<String>>) -> Vec<BarGroup> {
    let dimmed = |keys: &[&str], word: &str, why: Option<String>| Item::Btn(Btn { keys: keys.iter().map(|k| k.to_string()).collect(), word: word.into(), room: None, dim: why.is_some(), why, action: None });
    let cap = |keys: &[&str], word: &str| dimmed(keys, word, None);
    let mut items = vec![cap(&["↑", "↓", "PgUp"], "scroll"), cap(&["Tab"], "link"), dimmed(&[copy.key], copy.word, copy.why), cap(&["Ctrl+Shift+W"], "browser")];
    if let Some(why) = again {
        items.push(dimmed(&["R"], "try again", why));
    }
    items.push(cap(&["Esc"], "back"));
    vec![BarGroup { job: Job::Mode, tag: "WEB".into(), items }]
}

/// Shots (`--web read:link`, `read:select`): what the frame that lays the
/// article out does (`shots.rs`).
#[cfg(feature = "shot-harness")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ShotPick {
    Link,
    Select,
}

/// A read the App runs: the link, and the opening it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRead {
    pub gen: u64,
    pub url: String,
}

/// What the open reader shows.
pub(super) enum State {
    /// Fetching on the App's thread.
    Reading,
    /// The page as `web::read` sorted it (an article, text, or a note's kind).
    Read(WebPage),
    /// LOCAL is on: nothing fetched.
    Local,
    /// `web::read` said why not (curl couldn't reach the site, say).
    Failed(String),
}

/// The article's laid-out Markdown, for one width.
pub(super) struct BodyCache {
    pub(super) width_px: u32,
    pub(super) pieces: Vec<NotePiece>,
    pub(super) height: f32,
}

/// The open reader.
pub(super) struct Open {
    /// The centre page (its id) and its title, as when it opened.
    pub(super) page: String,
    pub(super) title: String,
    /// The work, or the source line, the link is from.
    pub(super) opened: OpenedFor,
    pub(super) link: String,
    pub(super) gen: u64,
    pub(super) state: State,
    /// Logical px scrolled down, and the most it can be.
    pub(super) scroll: f32,
    pub(super) scroll_max: f32,
    /// Jump to `scroll_max` at the next layout (`--web read:end`).
    pub(super) to_end: bool,
    pub(super) cache: Option<BodyCache>,
    /// As last drawn: the body's last line's bottom, and whether it showed.
    pub(super) last_line: Option<(f32, bool)>,
    /// As last drawn: the article's links in view (logical, in the window
    /// that draws the reader), and the one Tab chose, by its `key`.
    pub(super) links: Vec<WebLink>,
    pub(super) chosen: Option<(usize, usize)>,
    /// The last draw changed `chosen`, after the bar drew (`web_bar_due`).
    pub(super) bar_behind: bool,
    /// The drag selection over the cached pieces, and a press that began
    /// on a link (where, and whether it has moved past the threshold).
    pub(super) sel: PaneSelection,
    pub(super) link_press: Option<(f32, f32, bool)>,
    #[cfg(feature = "shot-harness")]
    pub(super) shot_pick: Option<ShotPick>,
}

impl Open {
    /// What was drawn, chosen or selected goes (a new answer).
    fn forget_drawn(&mut self) {
        self.cache = None;
        self.scroll = 0.0;
        self.links.clear();
        self.chosen = None;
        self.sel.select.clear();
        self.link_press = None;
    }
}

/// The web reader's state (`Scene::docs.web`).
#[derive(Default)]
pub struct Reader {
    pub(super) open: Option<Open>,
    /// The last page read (one), shown again without a fetch.
    pub(super) last: Option<WebPage>,
    /// The last opening's number.
    pub(super) gen: u64,
    /// A read waiting for the App to start it.
    pub(super) want: Option<WebRead>,
    /// The source outlined in the notes when a box took their keys.
    pub(super) left: Option<opened_for::Left>,
    /// The copies `C` keeps (`keep.rs`): no read, nor closing, clears them.
    pub(super) keeps: keep::Keeps,
}

impl Reader {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// The host of `link` (`https://a.example/x` → `a.example`).
pub(super) fn host(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

impl Scene {
    /// The web reader is open.
    pub fn web_open(&self) -> bool {
        self.docs.web.is_open()
    }

    /// `core.open_link` (Ctrl+Shift+W): with the reader open, its link for
    /// the browser (Some); else the outlined source's link, or the centre's
    /// work link, read in the reader (None), or why not said (None).
    pub fn web_link(&mut self) -> Option<String> {
        if let Some(open) = self.docs.web.open.as_ref() {
            let link = open.link.clone();
            self.say(format!("Opened {} in your browser", host(&link)), false);
            return Some(link);
        }
        let (link, opened) = self.web_link_here()?;
        self.open_web(link, opened);
        None
    }

    /// Opens the reader on a `link` of the centre's (its work's, or a
    /// source's), closing what has the notes' place, as `open_rules` does.
    pub(super) fn open_web(&mut self, link: String, opened: OpenedFor) {
        if self.modal_refuses_panes() {
            return;
        }
        if self.chat_waiting() {
            return self.say("The chat is still answering: Esc stops it, or wait, then Ctrl+Shift+W".into(), true);
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            return self.say("The chat is open: close it first (Ctrl+J), then Ctrl+Shift+W".into(), true);
        }
        if !self.end_edit() {
            return;
        }
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_properties_under_pane();
        self.close_debrief();
        self.close_settings();
        self.close_studio();
        self.close_health();
        self.close_files();
        self.close_guide();
        self.close_rules();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        // (The PDF reader gives way with the player, `pdf_gives_way`; its
        // desk goes first, when `↗ web` was clicked in the notes beside it.)
        self.take_pdf_cover();
        self.player_gives_way();
        self.clear_text_selection();
        self.keys_to_map();
        let title = self.thought().title.clone();
        let local = self.lookup_local();
        let reader = &mut self.docs.web;
        reader.gen += 1;
        let gen = reader.gen;
        let (state, said) = match reader.last.as_ref().filter(|p| p.url == link) {
            Some(page) => (State::Read(page.clone()), Self::read_words(page, &title)),
            None if local => (State::Local, "LOCAL: nothing fetched · Ctrl+Shift+W opens it in your browser".to_string()),
            None => (State::Reading, format!("Reading {}… · Esc closes", host(&link))),
        };
        let reader = &mut self.docs.web;
        if matches!(state, State::Reading) {
            reader.want = Some(WebRead { gen, url: link.clone() });
        }
        reader.open = Some(Open {
            page: self.focus.clone(),
            title,
            opened,
            link,
            gen,
            state,
            scroll: 0.0,
            scroll_max: 0.0,
            to_end: false,
            cache: None,
            last_line: None,
            links: Vec::new(),
            chosen: None,
            bar_behind: false,
            sel: PaneSelection::default(),
            link_press: None,
            #[cfg(feature = "shot-harness")]
            shot_pick: None,
        });
        self.ripples.clear();
        self.relayout();
        self.say(said, false);
    }

    /// What Just changed says when a page is shown.
    fn read_words(page: &WebPage, title: &str) -> String {
        match page.says() {
            None if page.full_text => format!("Reading {} ({} full text)", if page.title.is_empty() { title } else { &page.title }, page.site),
            None => format!("Reading {}", if page.title.is_empty() { title } else { &page.title }),
            // (429 and 503 say their own heading, 10.10b-1d.)
            Some(_) if page.kind == delve::web::Kind::Blocked && !matches!(page.status, 429 | 503) => "Blocked by the site: Ctrl+Shift+W for the browser".into(),
            Some(_) => format!("{} Ctrl+Shift+W opens it in your browser", notes::heading(page)),
        }
    }

    /// A read the App should start. `App::take_web_read` takes it after
    /// `core.open_link`, wherever `take_lookup` runs (a click, a modal key,
    /// a page-window click), after the notes' Enter and a side pane's key
    /// (`App::pane_took`: R); a new opener calls it too.
    pub fn take_web_read(&mut self) -> Option<WebRead> {
        self.docs.web.want.take()
    }

    /// A read's answer: shown when it is for the open reader's opening and
    /// the reader is still waiting; any other is dropped.
    pub fn web_read_answered(&mut self, read: WebRead, answer: Result<WebPage, String>) {
        let reader = &mut self.docs.web;
        let Some(open) = reader.open.as_mut().filter(|o| o.gen == read.gen && matches!(o.state, State::Reading)) else { return };
        let said = match answer {
            Ok(page) => {
                let said = Self::read_words(&page, &open.title);
                // Only a page that was read is kept: a "try again later",
                // a robot check or a dead link is asked for afresh.
                if page.says().is_none() {
                    reader.last = Some(page.clone());
                }
                open.state = State::Read(page);
                (said, false)
            }
            Err(why) => {
                open.state = State::Failed(why);
                ("Couldn't read the page: Ctrl+Shift+W opens it in your browser".to_string(), true)
            }
        };
        open.forget_drawn();
        // (Where `C` keeps a page the reader can't show, that comes first.)
        let (words, error) = self.web_note_offer().map_or(said, |offer| (offer.said, false));
        self.say(words, error);
    }

    /// Closes the reader; the notes come back.
    pub fn close_web(&mut self) {
        self.docs.web.want = None;
        if self.docs.web.open.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// Where the reader draws: the notes' place in a wide window, a box
    /// over the map in one with no side panel.
    pub(super) fn web_rect(&self) -> Option<Rect> {
        self.docs.web.open.as_ref()?;
        if self.layout.side.is_some() {
            return (self.pane_shows() == PaneShows::Web).then_some(self.layout.notes);
        }
        Some(self.health_box_rect())
    }

    /// The reader is a box over the map (no side panel).
    pub(super) fn web_boxed(&self) -> bool {
        self.docs.web.is_open() && self.layout.side.is_none()
    }

    /// Its laid-out text goes (a new style, theme or size).
    pub(super) fn web_drop_cache(&mut self) {
        if let Some(open) = self.docs.web.open.as_mut() {
            open.cache = None;
        }
    }

    /// The box's veil covers `(x, y)` (no side panel; above the bar).
    pub(in crate::scene) fn web_scrim_covers(&self, _x: f32, y: f32) -> bool {
        self.web_boxed() && !self.drawing_page() && y < self.layout.panel.y
    }

    /// A click while the reader is open: on a link, opens it in the
    /// browser; elsewhere in its box, taken; on the veil around it,
    /// closes it (true: taken).
    pub(super) fn web_click(&mut self, x: f32, y: f32) -> bool {
        let Some(rect) = self.web_rect() else { return false };
        if rect.contains(x, y) {
            if let Some(url) = self.web_link_at(x, y) {
                return self.queue_open_url(&url);
            }
            return self.web_boxed();
        }
        if self.web_scrim_covers(x, y) {
            self.close_web();
            return true;
        }
        false
    }

    /// The pointer in the reader: a hand over a link, none elsewhere in it;
    /// none over the box's veil (the map under it is dead).
    pub(super) fn web_pointing(&self, x: f32, y: f32) -> Option<bool> {
        if self.web_rect().is_some_and(|r| r.contains(x, y)) {
            return Some(self.web_link_at(x, y).is_some());
        }
        self.web_scrim_covers(x, y).then_some(false)
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod again_tests;
#[cfg(test)]
pub(crate) mod keep_tests;
#[cfg(test)]
mod copy_tests;
