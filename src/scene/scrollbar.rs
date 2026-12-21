//! Subtle scrollbar for the Reading Pane (read and edit modes, main window and
//! detached Page Window). Its thumb drags and its track jumps; the press strip
//! (`GRAB`) hugs the pane's right edge, clear of the text column, so a
//! drag-selection in the prose is never taken.

use super::Scene;
use crate::gpu::Quad;
use crate::looks::Style;
use crate::plex::Rect;
use crate::theme::Theme;

/// Logical track/thumb width (px).
pub(super) const WIDTH: f32 = 4.0;
/// Logical inset from `glass.right()` (px).
pub(super) const RIGHT_INSET: f32 = 4.0;
/// Top and bottom vertical margin inside `glass` (px).
pub(super) const V_MARGIN: f32 = 6.0;
/// Minimum thumb height when `track_h >= 24.0` (logical px).
pub(super) const MIN_THUMB: f32 = 24.0;
/// Subtle track opacity over the notes ground.
pub(super) const TRACK_ALPHA: f32 = 0.30;
/// Crisp thumb opacity meeting >= 3.0:1 mark contrast on dark & light grounds.
pub(super) const THUMB_ALPHA: f32 = 0.80;
/// Logical px a press may land left of the 4 px track and still take the bar.
/// 6: in edit mode the strip then starts at the text's right edge
/// (`frame.right() - RIGHT_INSET - WIDTH - GRAB` = `body_right`), not inside it.
pub(super) const GRAB: f32 = 6.0;

/// Where the track and thumb sit inside the bar's glass (logical px).
#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    pub track_x: f32,
    pub track_y: f32,
    pub track_h: f32,
    pub thumb_y: f32,
    pub thumb_h: f32,
    pub max_scroll: f32,
}

/// The bar's geometry, or `None` when the content fits without scrolling
/// (`content_h <= glass.h + 0.5`) or the pane is too short (`glass.h <= 24.0`).
pub(super) fn bar_geometry(glass: Rect, content_h: f32, scroll: f32) -> Option<Bar> {
    if content_h <= glass.h + 0.5 || glass.h <= 24.0 || glass.w <= RIGHT_INSET + WIDTH {
        return None;
    }
    let track_h = (glass.h - V_MARGIN * 2.0).max(0.0);
    if track_h <= 0.0 {
        return None;
    }
    let track_x = glass.right() - RIGHT_INSET - WIDTH;
    let track_y = glass.y + V_MARGIN;
    let min_thumb = MIN_THUMB.min(track_h);
    let thumb_h = (track_h * (glass.h / content_h)).clamp(min_thumb, track_h);
    let max_scroll = (content_h - glass.h).max(1.0);
    let frac = (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_y = track_y + (track_h - thumb_h) * frac;
    Some(Bar { track_x, track_y, track_h, thumb_y, thumb_h, max_scroll })
}

impl Bar {
    /// The press strip: the track, widened `GRAB` px to the left and out to
    /// the glass's right edge.
    pub(super) fn grabs(&self, glass: Rect, lx: f32, ly: f32) -> bool {
        lx >= self.track_x - GRAB && lx <= glass.right() && ly >= self.track_y && ly <= self.track_y + self.track_h
    }

    /// The scroll that puts the thumb's top at `thumb_top`.
    pub(super) fn scroll_for(&self, thumb_top: f32) -> f32 {
        let travel = (self.track_h - self.thumb_h).max(1.0);
        ((thumb_top - self.track_y) / travel).clamp(0.0, 1.0) * self.max_scroll
    }
}

/// Computes rounded track and proportional thumb quads inside `glass`.
/// Returns empty when the content fits without scrolling (`content_h <= glass.h + 0.5`)
/// or when the pane is too short (`glass.h <= 24.0`).
pub(super) fn scrollbar_quads(
    glass: Rect,
    content_h: f32,
    scroll: f32,
    scale: f32,
    theme: &Theme,
    focused: bool,
) -> Vec<Quad> {
    let Some(Bar { track_x, track_y, track_h, thumb_y, thumb_h, .. }) = bar_geometry(glass, content_h, scroll) else {
        return Vec::new();
    };
    let rad = 2.0 * scale;
    let thumb_rgb = if focused { theme.focus } else { theme.ink2 };

    let x = (track_x * scale).round();
    let w = (WIDTH * scale).round().max(2.0);
    let ty = (track_y * scale).round();
    let th = (track_h * scale).round().max(2.0);
    let py = (thumb_y * scale).round();
    let ph = (thumb_h * scale).round().max(2.0);

    vec![
        Quad::rounded(x, ty, w, th, rad, theme.rule, TRACK_ALPHA),
        Quad::rounded(x, py, w, ph, rad, thumb_rgb, THUMB_ALPHA),
    ]
}

impl Scene {
    /// Where the notes' words show: the look's glass over the text area,
    /// below docked Properties. `notes_quads` draws the bar from it and the
    /// bar's presses read it, so the two can't disagree.
    pub(super) fn notes_glass_below_props(&self) -> Rect {
        let glass = self.look().notes_glass(self.text_area());
        let off = self.props_offset() + self.home_strip_offset();
        Rect::new(glass.x, glass.y + off, glass.w, (glass.h - off).max(0.0))
    }

    /// The notes' bar: its glass (logical px) and geometry, using the exact
    /// overflow math of `Scene::scroll_notes` so the thumb bottom meets the
    /// track bottom at max scroll. `None` when the notes fit.
    pub(super) fn notes_bar(&self, glass: Rect) -> Option<(Rect, Bar)> {
        let s = self.scale;
        let height = match &self.edit {
            Some(edit) => edit.height() / s,
            None => self.notes.as_ref().map(|n| n.height).unwrap_or(0.0),
        };
        let room = (self.text_area().h - 40.0 - self.edit_find_offset() - self.props_offset() - self.home_strip_offset()).max(20.0);
        let max_scroll = (height - room).max(0.0);
        if max_scroll <= 0.5 {
            return None;
        }
        // In edit mode, sit cleanly inside the writing frame (`body_right + 6..+10`,
        // 4 px inside `frame.right()` and below the `WRITING` tag / find bar).
        // In read mode on Silicon rig, inset past the 10 px cabinet + terminal bezel.
        // (`notes_quads` already shifts `glass` below docked Properties.)
        let bar_glass = if self.edit.is_some() {
            let frame = self.edit_frame();
            let top = (frame.y + 8.0 + self.edit_find_offset()).max(glass.y);
            let bot = frame.bottom().min(glass.bottom());
            Rect::new(frame.x, top, frame.w, (bot - top).max(0.0))
        } else if self.theme.look == Style::SiliconRig {
            Rect::new(glass.x + 12.0, glass.y, (glass.w - 22.0).max(0.0), glass.h)
        } else {
            glass
        };
        let content_h = bar_glass.h + max_scroll;
        bar_geometry(bar_glass, content_h, self.notes_scroll).map(|bar| (bar_glass, bar))
    }

    /// Emits the clipped Reading Pane scrollbar for both read and edit modes.
    pub(super) fn notes_scrollbar_quads(&self, glass: Rect, clip: (f32, f32, f32, f32)) -> Vec<Quad> {
        let Some((bar_glass, bar)) = self.notes_bar(glass) else {
            return Vec::new();
        };
        let content_h = bar_glass.h + bar.max_scroll;
        let focused = self.notes_have_keys() || self.edit.is_some() || self.bar_dragging();
        let (cx, cy, cw, ch) = clip;
        scrollbar_quads(bar_glass, content_h, self.notes_scroll, self.scale, &self.theme, focused)
            .into_iter()
            .map(|q| q.clipped(cx, cy, cw, ch))
            .collect()
    }

    /// The notes' bar is on screen and free to take the mouse (no modal,
    /// cover, Studio sheet, floating Properties, or other pane in the way).
    fn notes_bar_live(&self) -> bool {
        self.modals().is_empty()
            && !self.cover_open()
            && !self.studio_is_expanded()
            && !self.props_is_floating()
            && !((self.side_pane_is_open(super::SidePane::Rules) || self.side_pane_is_open(super::SidePane::Web)) && self.layout.side.is_none())
            && self.pane_shows() == super::side_pane::PaneShows::Notes
            && !self.side_pane_is_open(super::SidePane::Player)
            && self.debrief_pane_rect().is_none()
    }

    /// Left button pressed at physical `(x, y)`: on the thumb, it's held
    /// where it was pressed; on the track, the thumb's middle jumps there.
    /// True: the bar took the press.
    pub fn bar_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if !self.notes_bar_live() {
            return false;
        }
        let (lx, ly) = (x / self.scale, y / self.scale);
        if self.scrim_covers(lx, ly) || self.props_contains(lx, ly) {
            return false;
        }
        let Some((glass, bar)) = self.notes_bar(self.notes_glass_below_props()) else {
            return false;
        };
        if !bar.grabs(glass, lx, ly) {
            return false;
        }
        let on_thumb = ly >= bar.thumb_y && ly <= bar.thumb_y + bar.thumb_h;
        let grab = if on_thumb { ly - bar.thumb_y } else { bar.thumb_h / 2.0 };
        self.note_links.bar_grab = Some(grab);
        if !on_thumb {
            self.notes_scroll = bar.scroll_for(ly - grab);
            self.scroll_notes(0.0);
        }
        true
    }

    /// Pointer moved (logical `ly`) while the thumb is held: the notes follow.
    pub(super) fn bar_mouse_drag(&mut self, ly: f32) -> bool {
        let Some(grab) = self.note_links.bar_grab else {
            return false;
        };
        let Some((_, bar)) = self.notes_bar(self.notes_glass_below_props()) else {
            return false;
        };
        let before = self.notes_scroll;
        self.notes_scroll = bar.scroll_for(ly - grab);
        self.scroll_notes(0.0);
        self.notes_scroll != before
    }

    /// Left button let go: true when it was holding the bar.
    pub(super) fn bar_mouse_up(&mut self) -> bool {
        self.note_links.bar_grab.take().is_some()
    }

    /// True while the thumb is held.
    pub fn bar_dragging(&self) -> bool {
        self.note_links.bar_grab.is_some()
    }
}

#[cfg(test)]
#[path = "scrollbar_tests.rs"]
mod tests;
