//! The page window (Ctrl+Shift+P): the side panel (THE PAGE, This link, What's running, and whatever takes
//! the notes' place: the chat, the settings, a debrief, HEALTH, the
//! guide) in a second window that follows the main one, for a portrait
//! page screen beside the map.
//!
//! One scene, one layout. With the page window open, the side panel's
//! parts are laid out at the page window's size from `plex::PAGE_X`
//! across (`plex::with_page`): past any window's width, so a point in
//! the main window never lands on them, nor one in the page window on the
//! map. Every decision (does a debrief stop float, is the guide in the
//! pane, which side shows HEALTH) reads that one layout, so both windows
//! agree. Each window draws only its own parts: the main window all but
//! the side panel (`frame`), the page window the side panel alone
//! (`page_frame`), shifted back by `PAGE_X` and at its own scale. The
//! click targets each frame records (buttons, caps, links, chips, tips)
//! are kept per window: a frame of one never drops the other's.
//!
//! Keys don't care which window has the keyboard: they act on the scene
//! as in the main window.

use super::*;
use crate::plex::PAGE_X;

/// The page window's size and scale, as its window reports them, and
/// its own text (drawn at its scale; the main window's may differ).
pub struct PageWindow {
    /// Physical pixels.
    pub size: (f32, f32),
    pub window_scale: f32,
    cache: HashMap<TextKey, Shown>,
}

/// The click targets a frame records, for the window not being drawn
/// (`take_hits`, `put_hits`).
#[derive(Default)]
struct Hits {
    buttons: Vec<(Rect, Button)>,
    caps: Vec<caps::Placed>,
    model_tips: Vec<Rect>,
    note_links: Vec<(Rect, super::text_select::LinkTarget)>,
    source_rows: Vec<(Rect, usize)>,
    pick_rows: Vec<(Rect, String)>,
    chat_chip: Option<Rect>,
    box_chip: Option<Rect>,
    tip: Option<(Rect, String)>,
    tip_sel: Option<(Rect, String)>,
}

/// True for a rect in the page window's part of the layout.
pub(super) fn in_page(r: Rect) -> bool {
    r.x >= PAGE_X
}

/// `quads` (drawn at `scale`) moved left by the page window's offset, so
/// they land in its own pixels.
fn shift(quads: &mut [Quad], scale: f32) {
    let dx = PAGE_X * scale;
    for q in quads {
        q.rect[0] -= dx;
        if let Some(clip) = q.clip.as_mut() {
            clip[0] -= dx;
        }
        if let Some(seg) = q.segment.as_mut() {
            seg.from[0] -= dx;
            seg.to[0] -= dx;
        }
    }
}

impl Scene {
    /// The page window opened at `width` × `height` physical pixels and
    /// `scale` (or resized, or moved to another screen): the side panel is
    /// laid out in it, and the map has the main window's full width.
    pub fn open_page_window(&mut self, width: f32, height: f32, scale: f32) {
        let window_scale = scale.max(0.5);
        let opening = self.page.is_none();
        match self.page.as_mut() {
            Some(page) => {
                if page.window_scale != window_scale {
                    page.cache.clear();
                }
                page.size = (width, height);
                page.window_scale = window_scale;
            }
            None => self.page = Some(PageWindow { size: (width, height), window_scale, cache: HashMap::new() }),
        }
        // Opening starts the notes at the top; a resize (Hyprland re-tiling
        // it, a move to another screen) keeps their place, as the main
        // window's does. (In page mode the text stays in the main window,
        // where it was.)
        if opening {
            if !self.page_mode_on() {
                self.notes_scroll = 0.0;
            }
            self.edit_mouse.reset();
            self.input_mouse_up();
            self.text_mouse_up();
        }
        // The notes and the chat are laid out again at its width, and text
        // being written with its cursor kept in view.
        self.apply_sizes();
    }

    /// The page window closed: the side panel back in the main window,
    /// exactly as before it opened.
    pub fn close_page_window(&mut self) {
        if self.page.take().is_none() {
            return;
        }
        self.forget_drawn();
        // (In page mode the text was the main window's all along.)
        if !self.page_mode_on() {
            self.notes_scroll = 0.0;
        }
        // Its targets, its pointer and its tips go with it.
        self.take_hits(true);
        self.edit_mouse.reset();
        self.input_mouse_up();
        self.text_mouse_up();
        self.drag_leave();
        if in_page(Rect::new(self.pointer.0, self.pointer.1, 0.0, 0.0)) {
            self.pointer = (0.0, 0.0);
            self.caps_away();
        }
        // Laid out again in the main window, text being written with its
        // cursor kept in view.
        self.apply_sizes();
    }

    /// Keeps the page window on or off for the next start (`page-window:`
    /// in the settings file), and says so. Nothing when it's kept so.
    pub fn keep_page_window(&mut self, on: bool) {
        if self.settings.page_window == on {
            return;
        }
        self.settings.page_window = on;
        let word = if on { "Page window open · Ctrl+Shift+P closes it" } else { "Page window closed · the side panel is back here · Ctrl+Shift+P opens it" };
        self.keep_settings_still(word, true);
    }

    /// `forget_drawn`, for the page window: its text, and (by the era)
    /// whatever `on_page` or `off_page` holds aside, so neither window
    /// draws words measured at an old size.
    pub(super) fn forget_page_text(&mut self) {
        self.drawn_era = self.drawn_era.wrapping_add(1);
        if let Some(page) = self.page.as_mut() {
            page.cache.clear();
        }
    }

    /// Runs `f` in the window the notes are drawn in: the page window's
    /// scale while it has them, else as is. For pixels of the notes or
    /// the text being written, from a key that came to either window.
    pub(super) fn on_notes_window<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        // (Page mode: the text is the main window's, in its middle column.)
        if self.layout.pane_out && !self.page_mode_on() { self.on_page(f) } else { f(self) }
    }

    /// The scale the notes (and the text being written) are drawn at.
    pub fn notes_scale(&mut self) -> f32 {
        self.on_notes_window(|scene| scene.scale)
    }

    /// True while the page window is open.
    pub fn page_open(&self) -> bool {
        self.page.is_some()
    }

    /// The page window's size in logical pixels, at the UI size (None:
    /// closed).
    pub(super) fn page_logical(&self) -> Option<(f32, f32)> {
        let page = self.page.as_ref()?;
        let s = page.window_scale * self.ui_k;
        Some((page.size.0 / s, page.size.1 / s))
    }

    /// The side panel's width: the page window's, or `layout_cfg.side_pane_width`.
    pub(super) fn side_w(&self) -> f32 {
        match self.page_logical() {
            Some((w, _)) if !self.side_pane_room().in_main() => w.max(plex::PAGE_MIN.0),
            _ => (self.layout_cfg.side_pane_width as f32).clamp(plex::SIDE_W_MIN, plex::SIDE_W_MAX),
        }
    }

    /// True while the page window is being drawn (or its pointer read).
    pub(super) fn drawing_page(&self) -> bool {
        self.on_page.is_some()
    }

    /// Is `r` in the window being drawn now?
    pub(super) fn here(&self, r: Rect) -> bool {
        in_page(r) == self.drawing_page()
    }

    /// The window `r` is in, in layout coordinates: the page window's
    /// whole side panel, or the main window.
    pub(super) fn window_of(&self, r: Rect) -> Rect {
        match self.layout.side.filter(|_| in_page(r)) {
            Some(side) => side,
            None => Rect::new(0.0, 0.0, self.layout.size.0, self.layout.size.1),
        }
    }

    /// Runs `f` as the page window: at its scale, with its text, and
    /// pointer positions in its pixels moved by `PAGE_X` (`page_point`).
    /// Outside the page window (closed), just `f`.
    pub fn on_page<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.on_page.is_some() {
            return f(self);
        }
        let Some(page) = self.page.as_mut() else { return f(self) };
        let (window_scale, cache) = (page.window_scale, std::mem::take(&mut page.cache));
        self.on_page = Some((self.window_scale, self.scale));
        let main_cache = std::mem::replace(&mut self.cache, cache);
        self.window_scale = window_scale;
        self.scale = window_scale * self.ui_k;
        let era = self.drawn_era;
        let out = f(self);
        self.leave_page(main_cache, era);
        out
    }

    /// Back to the main window's scale and text from `on_page` (its text
    /// dropped if `forget_drawn` ran since `era`).
    fn leave_page(&mut self, mut main_cache: HashMap<TextKey, Shown>, era: u32) {
        let Some((window_scale, scale)) = self.on_page.take() else { return };
        if self.drawn_era != era {
            main_cache.clear();
        }
        let page_cache = std::mem::replace(&mut self.cache, main_cache);
        if let Some(page) = self.page.as_mut() {
            page.cache = page_cache;
        }
        self.window_scale = window_scale;
        self.scale = scale;
    }

    /// Runs `f` at the main window's scale, from inside `on_page` (a
    /// relayout asked while drawing the page window), then goes back.
    pub(super) fn off_page(&mut self, f: impl FnOnce(&mut Self)) {
        let Some((window_scale, scale)) = self.on_page.take() else { return f(self) };
        let page_scale = self.window_scale;
        let mut page_cache = std::mem::take(&mut self.cache);
        let (main_window_scale, main_scale) = (window_scale, scale);
        self.window_scale = main_window_scale;
        self.scale = main_scale;
        // (The main window's text isn't to hand here: `relayout` measures,
        // it doesn't draw, so an empty cache only costs a measure.)
        let era = self.drawn_era;
        f(self);
        if self.drawn_era != era {
            page_cache.clear();
        }
        // The main window's scale and UI size as `f` left them.
        self.on_page = Some((self.window_scale, self.scale));
        self.cache = page_cache;
        self.window_scale = page_scale;
        self.scale = page_scale * self.ui_k;
    }

    /// A point in the page window (its physical pixels) where the scene
    /// has it: moved by `PAGE_X`. Call inside `on_page`.
    pub fn page_point(&self, x: f32, y: f32) -> (f32, f32) {
        (x + PAGE_X * self.scale, y)
    }

    /// Takes out the targets recorded in one window (`page`: the page
    /// window's), so a frame of the other can't drop them.
    fn take_hits(&mut self, page: bool) -> Hits {
        fn split<T>(list: &mut Vec<T>, rect: impl Fn(&T) -> Rect, page: bool) -> Vec<T> {
            let (theirs, ours) = std::mem::take(list).into_iter().partition(|t| in_page(rect(t)) == page);
            *list = ours;
            theirs
        }
        let chip = |c: &mut Option<Rect>| if c.is_some_and(|r| in_page(r) == page) { c.take() } else { None };
        let tip = |t: &mut Option<(Rect, String)>| if t.as_ref().is_some_and(|(r, _)| in_page(*r) == page) { t.take() } else { None };
        Hits {
            buttons: split(&mut self.buttons, |(r, _)| *r, page),
            caps: split(&mut self.caps, |c| c.rect, page),
            model_tips: split(&mut self.model_tips, |r| *r, page),
            note_links: split(&mut self.note_links.hits, |(r, _)| *r, page),
            source_rows: split(&mut self.source_rows, |(r, _)| *r, page),
            pick_rows: split(&mut self.pick_rows, |(r, _)| *r, page),
            chat_chip: chip(&mut self.chat_chip),
            box_chip: chip(&mut self.box_chip),
            tip: tip(&mut self.tip),
            tip_sel: tip(&mut self.tip_sel),
        }
    }

    /// Puts back what `take_hits(page)` took, in place of anything the
    /// frame just drawn left there (its parts in that window aren't shown).
    fn put_hits(&mut self, hits: Hits, page: bool) {
        drop(self.take_hits(page));
        self.buttons.extend(hits.buttons);
        self.caps.extend(hits.caps);
        self.model_tips.extend(hits.model_tips);
        self.note_links.hits.extend(hits.note_links);
        self.source_rows.extend(hits.source_rows);
        self.pick_rows.extend(hits.pick_rows);
        self.chat_chip = hits.chat_chip.or(self.chat_chip);
        self.box_chip = hits.box_chip.or(self.box_chip);
        self.tip = hits.tip.or(self.tip.take());
        self.tip_sel = hits.tip_sel.or(self.tip_sel.take());
    }

    /// Everything in the main window, for one frame. With the page window
    /// open, the side panel's parts are left to it (`page_frame`), and its
    /// click targets kept.
    pub fn frame(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        if !self.layout.pane_out {
            return self.draw_main(gpu, now);
        }
        let page = self.take_hits(true);
        let quads = self.draw_main(gpu, now);
        self.put_hits(page, true);
        quads
    }

    /// The page window's frame, in its own pixels: the side panel at the
    /// window's size (THE PAGE, the notes or what has their place, This
    /// link, What's running), or the timeline's side pane while it's open.
    /// Closed: nothing.
    pub fn page_frame(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        if self.page.is_none() {
            return Vec::new();
        }
        self.on_page(|scene| {
            let main = scene.take_hits(false);
            let quads = scene.draw_page(gpu, now);
            scene.put_hits(main, false);
            let mut quads = quads;
            shift(&mut quads, scene.scale);
            quads
        })
    }

    fn draw_page(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        #[cfg(test)]
        {
            self.made.clear();
            self.tip_shown = None;
        }
        self.load_textures(gpu);
        self.pictures.poll(gpu);
        // The reader's pages too: with the main window hidden, its draw
        // may not come, and `pictures_due` counts the reader's (10.2c-2).
        self.pdf_poll(gpu);
        self.buttons.clear();
        self.caps.clear();
        self.model_tips.clear();
        self.chat_chip = None;
        self.frame_now = now;
        let mut quads = Vec::new();
        // The explainer player keeps the side panel in the main window for
        // its frame: this window says so (`side_pane.rs`).
        if let Some(waits) = self.side_pane_page_waits(gpu) {
            return waits;
        }
        // (On the window's ground, as the side panel is on the main one's.)
        if let Some(side) = self.cover_side_quads(gpu) {
            quads.extend(side);
            quads.extend(self.board_quads(gpu));
        } else {
            quads.extend(self.side_pane_quads(gpu, now, super::side_pane::Window::Page));
            quads.extend(self.side_quads(gpu));
        }
        // A pulse's glow, or a bar button's preview, landing on the notes.
        quads.extend(self.signal_quads());
        // What points into the side panel: the guide's outline, a tip, the
        // chat's model list, the writing box's pick list.
        if self.zoom.is_none() {
            quads.extend(self.guide_outline_quads(gpu, now));
        }
        quads.extend(self.pick_quads(gpu));
        quads.extend(self.tooltip_quads(gpu));
        quads.extend(self.modal_quads(gpu, super::modal::Depth::PageWindow));
        self.caps_drawn(now);
        quads
    }

    /// The page window while the explainer player has the side panel in
    /// the main window: one line saying so, `words`.
    pub(super) fn page_waits(&mut self, gpu: &Gpu, words: &str) -> Vec<Quad> {
        let (w, h) = self.page_logical().unwrap_or((plex::SIDE_W, plex::MIN_H));
        let r = Rect::new(PAGE_X, 0.0, w, h);
        let mut quads = self.look().pane(&self.ctx(), r);
        let t = self.theme.clone();
        // (14 px reading text, as the side panel's sayings.)
        let look = draw::LOOK_PLATE;
        let lines = self.text.wrap(words, self.px(look), (w - 40.0) * self.scale, 4);
        let mut y = 24.0;
        for line in lines {
            let shown = self.text(gpu, &line, look);
            self.put(&mut quads, &shown, PAGE_X + 20.0, y, t.ink2, 1.0);
            y += shown.h + 4.0;
        }
        quads
    }

    /// Tests: the last frame drew (`put`) a piece of text containing
    /// `words`, in any case (a look may sentence-case a heading, retro
    /// 7.6b-2). Text only measured or made and never put doesn't count
    /// (retro of 7.5b: a key hint pushed out of its box still "drew").
    #[cfg(test)]
    pub fn drew(&self, words: &str) -> bool {
        let words = words.to_lowercase();
        self.made.put.borrow().iter().any(|m| m.to_lowercase().contains(&words))
    }

    /// Tests: the last frame drew a piece of text that `test` passes.
    #[cfg(test)]
    pub fn drew_where(&self, test: impl Fn(&str) -> bool) -> bool {
        self.made.put.borrow().iter().any(|m| test(m))
    }

    /// Tests: how many pieces of text the last frame drew that are `words`,
    /// in any case.
    #[cfg(test)]
    pub fn drew_times(&self, words: &str) -> usize {
        let words = words.to_lowercase();
        self.made.put.borrow().iter().filter(|m| m.to_lowercase() == words).count()
    }

    /// Tests: every piece of text the last frame drew, in order, joined by
    /// spaces, so words a line break split read whole again.
    #[cfg(test)]
    pub fn drawn_text(&self) -> String {
        self.made.put.borrow().join(" ")
    }
}

/// What the page window says while a debrief has the main window
/// (`page_waits`).
pub(super) const DEBRIEF_WAITS: &str = "The debrief has the main window. Esc there closes it, and the page comes back here.";
/// What it says while the explainer player has the side panel there.
pub(super) const PLAYER_WAITS: &str = "The explainer player has the side panel in the main window. Esc there closes it, and the page comes back here.";

#[cfg(test)]
mod tests {
    use super::super::caps::test_scene;
    use super::*;
    use crate::plex::PAGE_X;
    use delve_render::shared_gpu::test_gpu as gpu;

    /// `drew` and `drew_times` ignore case: a look that sentence-cases its
    /// headings draws "Find" for "FIND", and a check that FIND isn't drawn
    /// must still see it (retro 7.6b-2: test 13 could never fail).
    #[test]
    fn drew_ignores_case() {
        let (scene, dir) = test_scene("drew-case", 1440.0, 900.0);
        scene.made.put.borrow_mut().clear();
        scene.made.put.borrow_mut().push("Find".into());
        assert!(scene.drew("FIND") && scene.drew("find") && scene.drew("Find"));
        assert_eq!(scene.drew_times("FIND"), 1);
        assert!(!scene.drew("LENS"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With the page window open, the main window has no side panel at
    /// any width: the map's rect reaches the window's right edge, and
    /// every side panel part is in the page window.
    #[test]
    fn the_main_window_has_no_side_panel_with_the_page_window_open() {
        for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1180.0, 900.0), (560.0, 480.0)] {
            let (mut scene, dir) = test_scene("page-main", w, h);
            scene.open_page_window(720.0, 1280.0, 1.0);
            let l = scene.layout.clone();
            assert_eq!(l.die.right(), w, "{w}x{h}: the map reaches the right edge");
            let parts = [("side", l.side), ("head", l.head), ("desk", l.desk), ("notes", Some(l.notes)), ("board", Some(l.board))];
            for (name, part) in parts {
                let r = part.unwrap_or_else(|| panic!("{w}x{h}: {name} is in the page window"));
                assert!(r.x >= PAGE_X, "{w}x{h}: {name} isn't in the main window: {r:?}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The page window holds THE PAGE, This link and What's running, in
    /// that order, top to bottom, at its own size (not the side panel's).
    #[test]
    fn the_page_window_holds_the_page_this_link_and_whats_running_in_order() {
        let (mut scene, dir) = test_scene("page-order", 1440.0, 900.0);
        for (pw, ph) in [(400.0, 1400.0), (720.0, 1280.0), (1080.0, 1920.0), (560.0, 480.0)] {
            scene.open_page_window(pw, ph, 1.0);
            let l = scene.layout.clone();
            let side = l.side.expect("the page window's side panel");
            assert_eq!(side, Rect::new(PAGE_X, 0.0, pw, ph), "{pw}x{ph}: the whole window");
            let (head, desk, notes, board) = (l.head.expect("THE PAGE"), l.desk.expect("This link"), l.notes, l.board);
            assert_eq!(head.y, side.y, "{pw}x{ph}: THE PAGE at the top");
            assert!(head.bottom() <= notes.y && notes.bottom() <= desk.y, "{pw}x{ph}: the notes under THE PAGE, over This link");
            assert!(desk.bottom() <= board.y && board.bottom() <= side.bottom(), "{pw}x{ph}: What's running under This link");
            for r in [head, desk, notes, board] {
                assert_eq!((r.x, r.w), (PAGE_X, pw), "{pw}x{ph}: the window's width");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The page window draws the side panel's parts, and the main window
    /// doesn't draw them while it's open (nothing is drawn twice).
    #[test]
    fn the_side_panel_draws_in_the_page_window_only() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("page-draw", 2560.0, 1400.0);
        scene.open_page_window(720.0, 1280.0, 1.0);
        scene.frame(&gpu, Instant::now());
        assert!(!scene.drew("THIS LINK") && !scene.drew("This link") && !scene.drew("WHAT'S RUNNING") && !scene.drew("What's running"), "the main window draws no side panel");
        scene.page_frame(&gpu, Instant::now());
        assert!(
            (scene.drew("THE PAGE") || scene.drew("Claim"))
                && (scene.drew("THIS LINK") || scene.drew("This link"))
                && (scene.drew("WHAT'S RUNNING") || scene.drew("What's running")),
            "the page window does"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With the page window closed, the main window lays out exactly as
    /// today: the side panel from 1180 px, and closing it again gives back
    /// the layout it had.
    #[test]
    fn closed_the_main_window_is_as_today() {
        for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
            let (mut scene, dir) = test_scene("page-closed", w, h);
            let today = scene.layout.clone();
            assert_eq!(today.side.is_some(), w >= plex::SIDE_FROM, "{w}x{h}: the side panel from 1180 px");
            assert!(!today.pane_out);
            scene.open_page_window(720.0, 1280.0, 1.0);
            assert!(scene.page_open() && scene.layout != today, "{w}x{h}: open, it changes");
            scene.close_page_window();
            assert!(!scene.page_open());
            assert_eq!(scene.layout, today, "{w}x{h}: closed, exactly as before");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A new UI size with the page window open: both windows' text is
    /// drawn afresh, also the one held aside while the other draws.
    #[test]
    fn a_new_size_forgets_both_windows_text() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("page-sizes", 1440.0, 900.0);
        scene.open_page_window(720.0, 1280.0, 1.0);
        scene.frame(&gpu, Instant::now());
        scene.page_frame(&gpu, Instant::now());
        assert!(!scene.cache.is_empty() && !scene.page.as_ref().unwrap().cache.is_empty(), "both windows drew text");
        scene.step_text_size(sizes::Which::Ui, 1);
        assert!(scene.cache.is_empty(), "the main window's text forgotten");
        assert!(scene.page.as_ref().unwrap().cache.is_empty(), "the page window's text forgotten");
        // Forgotten while the page window draws: the main window's, held
        // aside, goes too; and the other way round.
        scene.frame(&gpu, Instant::now());
        scene.on_page(|scene| scene.forget_drawn());
        assert!(scene.cache.is_empty(), "the main window's, held aside by on_page");
        scene.page_frame(&gpu, Instant::now());
        scene.on_page(|scene| scene.off_page(|scene| scene.forget_drawn()));
        assert!(scene.page.as_ref().unwrap().cache.is_empty(), "the page window's, held aside by off_page");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writing in the page window (at its own scale, 2 here, the main
    /// window's 1): the text is laid out and followed in its pixels.
    #[test]
    fn writing_in_the_page_window_uses_its_scale() {
        let (mut scene, dir) = test_scene("page-edit", 1440.0, 900.0);
        let body: String = (0..80).map(|i| format!("Line {i} of the notes, long enough to wrap in the window.\n\n")).collect();
        std::fs::write(dir.join("pages/claim.md"), format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\n{body}")).unwrap();
        scene.reload();
        scene.open_page_window(720.0, 1280.0, 2.0);
        assert_eq!(scene.scale, scene.ui_k, "the main window at 1");
        assert_eq!(scene.notes_scale(), 2.0 * scene.ui_k, "the notes at the page window's");
        scene.start_edit();
        assert!(scene.edit.is_some(), "writing Claim");
        scene.edit_with(|e, t| e.motion(t, cosmic_text::Motion::BufferEnd, false));
        let s = scene.notes_scale();
        let (_, y, line) = scene.edit.as_ref().unwrap().cursor_at().expect("the cursor");
        let room = scene.layout.notes.h - 40.0;
        let want = (y + line) / s - room;
        assert!(want > 0.0 && (scene.notes_scroll - want).abs() < 0.5, "the cursor's line in view: scrolled {} for {want}", scene.notes_scroll);
        // And no further than the text's end.
        let end = scene.notes_scroll;
        scene.scroll_notes(1.0e6);
        assert!((scene.notes_scroll - (scene.edit.as_ref().unwrap().height() / s - room)).abs() < 0.5 && scene.notes_scroll >= end - 0.5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A pulse aimed at the notes (Tab) while they're in the page window:
    /// no route across the map to the main window's edge; its glow lands
    /// in the page window. A bar button's preview of the notes, the same.
    #[test]
    fn the_glow_at_the_notes_lands_in_the_page_window() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("page-glow", 2560.0, 1400.0);
        scene.ambient = true;
        scene.motion = true;
        scene.focused = true;
        scene.settings.idle_pulse = false;
        scene.arrived = None;
        scene.open_page_window(720.0, 1280.0, 1.0);
        let now = Instant::now() + std::time::Duration::from_secs(5);
        scene.frame(&gpu, now);
        let rect = scene.caps.iter().find(|c| c.id.label == "Tab").map(|c| c.rect).expect("Tab's cap");
        scene.start_pulse("Tab", rect, true, now);
        let p = scene.pulse.clone().expect("a pulse");
        assert_eq!(p.aim, Some(signal::Aim::Panel));
        assert!(scene.pulse_route(&p).is_none(), "no route in the main window");
        // As it lands.
        scene.frame_now = now + signal::PULSE.mul_f32(0.6);
        assert!(scene.signal_quads().is_empty(), "no glow in the main window");
        assert!(!scene.on_page(|scene| scene.signal_quads()).is_empty(), "the glow in the page window");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A page window too short for What's running's card (480 tall): the
    /// board folds to its title and rows, so nothing draws over them.
    /// Tall enough, it's open; and the main window's side panel at the same
    /// height is as before (not folded by this).
    #[test]
    fn a_short_page_window_folds_whats_running() {
        use crate::agents::State;
        use crate::scene::debrief_pane::tests::card;
        let (mut scene, dir) = test_scene("page-short", 1440.0, 900.0);
        scene.board.agents.cards = vec![card("1", State::Done, Some("It rests on [[Evidence]]."))];
        scene.relayout();
        scene.open_page_window(560.0, 480.0, 1.0);
        assert!(scene.board_collapsed(), "folded at 480 tall");
        let l = scene.layout.clone();
        assert!(l.board.h <= plex::BOARD_COLLAPSED_H && l.board.bottom() <= l.side.unwrap().bottom(), "its rows in the window: {:?}", l.board);
        assert!(l.desk.unwrap().bottom() <= l.board.y && l.notes.bottom() <= l.desk.unwrap().y, "nothing over it");
        scene.open_page_window(720.0, 1280.0, 1.0);
        assert!(!scene.board_collapsed(), "open at 1280 tall");
        scene.close_page_window();
        assert!(!scene.board_collapsed(), "the main window's side panel isn't folded by it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// While a short page window keeps What's running folded, Space or a
    /// click on its title doesn't flip (and save) the fold the user can't see:
    /// it says why, and the bar's hint says the same.
    #[test]
    fn a_short_page_window_keeps_the_fold_setting() {
        use crate::agents::State;
        use crate::scene::debrief_pane::tests::card;
        let (mut scene, dir) = test_scene("page-short-fold", 1440.0, 900.0);
        scene.board.agents.cards = vec![card("1", State::Done, Some("It rests on [[Evidence]]."))];
        scene.relayout();
        scene.open_page_window(560.0, 480.0, 1.0);
        assert!(scene.board_collapsed(), "folded at 480 tall");
        let before = scene.settings.folded.is(crate::settings::Fold::Board);
        scene.toggle_board_fold();
        assert_eq!(scene.settings.folded.is(crate::settings::Fold::Board), before, "the setting not flipped");
        assert!(scene.said.as_ref().is_some_and(|s| s.text.contains("Too short")), "says why: {:?}", scene.said.as_ref().map(|s| &s.text));
        scene.board_keys = true;
        let hints = scene.mode_hints().map(|(_, h)| h).unwrap_or_default();
        assert!(hints.contains("Too short") && !hints.contains("Space folds") && !hints.contains("Space opens"), "the hint says why: {hints}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A page window resized (Hyprland re-tiling it, a move to another
    /// screen) keeps the notes where they were; only opening it starts
    /// them at the top.
    #[test]
    fn a_resized_page_window_keeps_the_notes_place() {
        let (mut scene, dir) = test_scene("page-resize", 1440.0, 900.0);
        scene.open_page_window(720.0, 1280.0, 1.0);
        scene.notes_scroll = 120.0;
        scene.open_page_window(800.0, 1200.0, 1.0);
        assert_eq!(scene.notes_scroll, 120.0, "kept on a resize");
        scene.open_page_window(800.0, 1200.0, 1.5);
        assert_eq!(scene.notes_scroll, 120.0, "kept on a new scale");
        scene.close_page_window();
        scene.open_page_window(720.0, 1280.0, 1.0);
        assert_eq!(scene.notes_scroll, 0.0, "opening starts at the top");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writing: a resize of the page window, or opening and closing it,
    /// keeps the cursor's line in view.
    #[test]
    fn writing_keeps_the_cursor_in_view_through_the_page_window() {
        let (mut scene, dir) = test_scene("page-edit-resize", 1440.0, 900.0);
        let body: String = (0..80).map(|i| format!("Line {i} of the notes, long enough to wrap in the window.\n\n")).collect();
        std::fs::write(dir.join("pages/claim.md"), format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\n{body}")).unwrap();
        scene.reload();
        scene.start_edit();
        assert!(scene.edit.is_some(), "writing Claim");
        scene.edit_with(|e, t| e.motion(t, cosmic_text::Motion::BufferEnd, false));
        let in_view = |scene: &mut Scene| {
            let s = scene.notes_scale();
            let (_, y, line) = scene.edit.as_ref().unwrap().cursor_at().expect("the cursor");
            let room = scene.layout.notes.h - 40.0;
            let (y, line) = (y / s, line / s);
            y >= scene.notes_scroll - 0.5 && y + line <= scene.notes_scroll + room + 0.5
        };
        scene.open_page_window(720.0, 1280.0, 1.0);
        assert!(in_view(&mut scene), "opened: scrolled {}", scene.notes_scroll);
        scene.open_page_window(600.0, 900.0, 1.0);
        assert!(in_view(&mut scene), "resized: scrolled {}", scene.notes_scroll);
        scene.close_page_window();
        assert!(in_view(&mut scene), "closed: scrolled {}", scene.notes_scroll);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The chat (Ctrl+J) takes the notes' place in the page window, as in
    /// the side panel; closing it brings the notes back.
    #[test]
    fn the_chat_takes_the_notes_place_in_the_page_window() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("page-chat", 1440.0, 900.0);
        scene.open_page_window(720.0, 1280.0, 1.0);
        scene.toggle_chat();
        assert!(scene.chat_open());
        scene.frame(&gpu, Instant::now());
        assert!(!scene.drew("NAVIGATOR"), "not in the main window");
        scene.page_frame(&gpu, Instant::now());
        assert!(scene.drew("NAVIGATOR"), "the chat in the page window");
        assert!(scene.notes.is_none(), "the notes aren't drawn under it");
        scene.toggle_chat();
        scene.page_frame(&gpu, Instant::now());
        // (The notes' words are laid out whole, not as drawn text: their
        // layout is made when they're drawn.)
        assert!(!scene.drew("NAVIGATOR") && scene.notes.as_ref().is_some_and(|n| n.height > 0.0), "the notes back");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
