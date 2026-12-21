//! The frame clock: what moves now and when the next frame is due
//! (`next_frame`), with the idle pulse, settings saves, ripples, blinks
//! and the sync lamp.

use super::*;

impl Scene {
    /// True while something moves: the zoom, or pulses on the die (an
    /// agent working on a page that's on it). Never with motion off. (The
    /// window asks `next_frame`, which knows the newer motions too.)
    #[cfg(test)]
    pub fn animating(&self, now: Instant) -> bool {
        self.zooming(now) || (self.agent_pulses_on() && self.pulsing())
    }

    /// True while the zoom runs (not pulses).
    pub fn zooming(&self, now: Instant) -> bool {
        self.zoom_on() && self.zoom.as_ref().is_some_and(|z| now.duration_since(z.start) < ZOOM)
    }

    /// The settings pane's Idle pulse row (or Command Palette): the idle pulse
    /// on or off, kept for next time in the settings file. Says which, and says
    /// so when it can't be kept.
    pub fn toggle_idle_pulse(&mut self) {
        self.settings.idle_pulse = !self.settings.idle_pulse;
        let word = if self.settings.idle_pulse { "Idle pulse on" } else { "Idle pulse off" };
        self.keep_settings(word);
    }

    /// Keeps what changed in the settings since this window last read or
    /// kept them, field by field (`settings::save`): another window's
    /// change to another field stays.
    pub(super) fn save_settings(&mut self) -> Result<(), String> {
        crate::settings::save(&self.settings_file, &self.settings_kept, &self.settings)?;
        self.settings_kept = self.settings;
        Ok(())
    }

    /// Writes the settings, and says `word` (or that they couldn't be kept),
    /// with why nothing moves when motion is off.
    pub(super) fn keep_settings(&mut self, word: &str) {
        self.keep_settings_still(word, false);
    }

    /// As `keep_settings`; `still_too` says the setting has nothing to do
    /// with motion (the style), so motion off isn't mentioned.
    pub(super) fn keep_settings_still(&mut self, word: &str, still_too: bool) {
        match self.save_settings() {
            Ok(()) if still_too || self.motion_on() => self.say(word.into(), false),
            Ok(()) if !self.motion => self.say(format!("{word} · the desktop's animations are off, so nothing moves"), false),
            Ok(()) => self.say(format!("{word} · Animations is off, so nothing moves"), false),
            Err(problem) => self.say(format!("{word}, but {problem}"), true),
        }
    }

    /// The ripple on the die's dots may show now: motion on, in the window
    /// (or a shot that asks), a ripple style picked, the theme draws its dot
    /// grid, no zoom, and the map has the keys (not the notes, the chat, a
    /// debrief, the run log, the settings, writing, a box, a model list, the
    /// menu or a view in its place).
    pub(super) fn ripple_on(&self, now: Instant) -> bool {
        self.live()
            && self.settings.ripple != crate::settings::Style::Off
            && self.theme.shape.dot_grid
            && !self.zooming(now)
            && !self.notes_have_keys()
            && self.side_pane_ripples()
            && self.edit.is_none()
            && self.modal_ripples()
            && self.cover_ripples() && !self.page_mode_on()
    }

    /// The ripple still fading, where it may show: frames are due.
    pub(super) fn ripple_busy(&self, now: Instant) -> bool {
        self.ripple_on(now) && self.ripples.busy(now)
    }

    /// A shot: the pulses' and blinks' clock counts from `at`, the shot's
    /// own start, so no real time (how long the library took to load)
    /// moves a dash between two runs.
    pub fn shot_started(&mut self, at: Instant) {
        self.started = at;
    }

    /// The clock for pulses and blinks, in seconds (wrapped after
    /// `motion::CLOCK_WRAP`, a whole number of every period, so nothing jumps).
    pub(super) fn clock_at(&self, now: Instant) -> f32 {
        self.clock.unwrap_or_else(|| now.saturating_duration_since(self.started).as_secs_f32() % crate::motion::CLOCK_WRAP)
    }

    /// The idle pulse runs: motion on, the window's (not a shot's unless
    /// asked), switched on, and the window has the keyboard.
    pub(super) fn idle_on(&self) -> bool {
        self.motion_on() && self.ambient && self.settings.idle_pulse && self.focused
    }

    /// Lights blink (steps, no fades): motion on, in the window, while it
    /// has the keyboard (otherwise they hold lit). Wayland doesn't say when
    /// a window is hidden (winit sends no `Occluded` there), and a window
    /// on another workspace never has the keyboard, so this keeps it from
    /// drawing for no one.
    pub(super) fn blinking(&self) -> bool {
        self.motion_on() && self.ambient && self.focused && self.settings.blinks_pulses
    }

    /// Moving dashes along traces while an agent runs on the die.
    pub(super) fn agent_pulses_on(&self) -> bool {
        self.motion_on() && self.settings.blinks_pulses
    }

    /// True when `id`'s "new" light shows: a page an agent made in a run on
    /// the board, not visited since this window opened.
    pub(super) fn is_new(&self, id: &str) -> bool {
        self.new_lights.lit(id) && (self.shot_new.contains(id) || self.board.records.values().any(|r| r.pages.iter().any(|p| p == id)))
    }

    /// The sync lamp's blinks: from when sending started, `SYNC_BLINKS`
    /// times, in clock seconds (start, period, end).
    fn sync_blink(&self, now: Instant) -> Option<(f32, f32, Option<f32>)> {
        use crate::motion::{SYNC_BLINK, SYNC_BLINKS};
        let since = self.board.sync.sending_since.filter(|_| self.board.sync.sending)?;
        self.blinks_from(since, SYNC_BLINK, SYNC_BLINKS, now)
    }

    /// A NEW light's blinks: from when it first showed (with the keyboard),
    /// `NEW_BLINKS` times, as the sync lamp's. None before it has shown and
    /// once they're over.
    pub(super) fn new_blink(&self, id: &str, now: Instant) -> Option<(f32, f32, Option<f32>)> {
        use crate::motion::{NEW_BLINK, NEW_BLINKS};
        self.blinks_from(*self.new_seen.get(id)?, NEW_BLINK, NEW_BLINKS, now)
    }

    /// `count` blinks of `period` from `since`, in clock seconds (start,
    /// period, end); shots start them at 0 on their own clock. Over by
    /// real time, not by the clock, which wraps (after it, the clock reads
    /// below the end again): None once they're done, or when they'd
    /// straddle the wrap (then just lit).
    fn blinks_from(&self, since: Instant, period: f32, count: f32, now: Instant) -> Option<(f32, f32, Option<f32>)> {
        if self.clock.is_some() {
            return Some((0.0, period, Some(count * period)));
        }
        if now.saturating_duration_since(since).as_secs_f32() >= count * period {
            return None;
        }
        let start = since.saturating_duration_since(self.started).as_secs_f32() % crate::motion::CLOCK_WRAP;
        let end = start + count * period;
        (end < crate::motion::CLOCK_WRAP).then_some((start, period, Some(end)))
    }

    /// Whether the sync lamp is lit now (it blinks a few times when
    /// sending starts; the words say SENDING throughout).
    pub(super) fn sync_lamp_lit(&self, now: Instant) -> bool {
        let t = self.clock_at(now);
        match self.sync_blink(now) {
            Some((start, period, Some(end))) if self.blinking() && t < end => crate::motion::blink_on(t, start, period),
            _ => true,
        }
    }

    /// When the next frame is due for what moves now (None: nothing does,
    /// so wait for input). The zoom and the short rolls take every frame
    /// the screen offers; pulses and blinks only what they need.
    pub fn next_frame(&self, now: Instant) -> Option<Instant> {
        use crate::motion::{self, Moving};
        // Nothing to move for when motion's off or no one can see it (the
        // window asks for a frame when it's shown again). The explainer
        // player's autoplay holds go on with motion off (reading time).
        let player = if self.hidden { None } else { self.player_wake(now) };
        // A picture being decoded: a frame soon after, to put it in its box
        // (no motion: it appears when it's ready).
        let pictures = if self.hidden { None } else { self.pictures_due(now) };
        // The web reader let go of a link as it drew: the bar is due again.
        let bar = if self.hidden { None } else { self.web_bar_due(now) };
        let player = [player, pictures, bar].into_iter().flatten().min();
        if !self.motion_on() || self.hidden {
            return player;
        }
        let t = self.clock_at(now);
        let tween = self.zooming(now)
            || (self.rolling_counters_on() && self.reels.busy(now))
            || (self.transitions_on() && self.trail.slides.values().any(|start| now.saturating_duration_since(*start) < motion::SLIDE))
            || (self.signals_traces_on() && self.review_filled.values().any(|start| now.saturating_duration_since(*start) < motion::FILL))
            || self.attention_busy(now)
            || self.guide_drawing_in(now)
            || (self.tap_sink_on() && self.cap_tap_sinking(now));
        let breathing = self.idle_on() && self.has_buses();
        let mut blinks = Vec::new();
        if self.blinking() {
            if self.board.agents.cards.iter().take(crate::agents::AT_ONCE).any(|c| c.state == State::Running) {
                blinks.push((0.0, motion::REGISTER_BLINK, None));
            }
            // Each NEW light blinks a few times when it first shows, then holds.
            for g in Group::ALL {
                for n in self.list(g).iter().filter(|n| self.is_new(&n.id)) {
                    blinks.extend(self.new_blink(&n.id, now));
                }
            }
            blinks.extend(self.sync_blink(now));
        }
        let moving = Moving { tween, agent_pulse: self.agent_pulses_on() && self.pulsing(), away: !self.focused, breathing, blinks };
        // A little past an edge, so the frame lands on the far side of it.
        let at = motion::wait(t, &moving).map(|s| if s > 0.0 { now + Duration::from_secs_f32(s + 0.002) } else { now });
        match (at, player) {
            (Some(a), Some(p)) => Some(a.min(p)),
            (a, p) => a.or(p),
        }
    }
}
