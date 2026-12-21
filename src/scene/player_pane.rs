//! The explainer player in the notes' place
//! (`docs/reference/explainers-and-phone.md`, "Explainer player").
//!
//! Enter on a video page (`kind: work`, `format: video`, a `sheet:`) opens
//! it: the side panel becomes the 9:16 frame in its style's bezel (the
//! hub's), with the step's count, words, source and page under it. The die
//! keeps the left and moves to each step's library page (a cut). The
//! controls are four banks in the machine panel: STEP, PLAY, SOUND and
//! SHARE (`player_groups`). The player's state is `explainer::player`;
//! this file opens and closes it, sends it keys and clicks (one handler,
//! `player_act`), draws it, and runs the export (`explainer::export`).
//!
//! - **Keys:** the player has them while it's open, as the notes do after
//!   Tab. Ctrl keys, Backspace and Home still work the map. Opening the
//!   chat, the settings, a debrief or the run log closes the player.
//! - **Frames** come from `explainer::worker`, at the frame's size in
//!   physical pixels (crisp, one texel a pixel), and only when the time
//!   shown changes.
//! - **The shot list** (S) is a box over the die's lower right; the
//!   **export dialog** (X) a box over its top left. Neither veils the map.
//! - **Sound** goes to `Scene::sound_out`, a `sound::Backend`: in the
//!   window `sound::Device` (`ns-audio`), in tests and shots
//!   `sound::Silent`. The sound line says when nothing can be heard.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::bar::{BarGroup, Btn, Item, Job};
use super::panel::{KeyCap, KeyKind, KeyState, ScreenLine};
use super::{Button, Scene};
use crate::explainer::export::{self, Made};
use crate::explainer::player::{Auto, Change, Control, Dialog, Done, ExportState, Player};
use crate::explainer::time::{self, Autoplay, SPEEDS};
use crate::explainer::worker::{Drawn, Want, Worker};
use crate::gpu::{Gpu, Picture, Quad};
use crate::plex::{self, PanelSize, Rect};
use crate::text::Look;

const LOOK_COUNT: Look = Look::data(20.0).bold();
const LOOK_OF: Look = Look::data(14.0);
const LOOK_SHOT: Look = Look::data(13.0);
const LOOK_SAID: Look = Look::read(14.0);
const LOOK_SMALL: Look = Look::data(12.0);
const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_ROW: Look = Look::read(14.0);
const LOOK_DD: Look = Look::read(14.0);
/// Above the frame, and round it inside the side panel.
const FRAME_TOP: f32 = 18.0;
/// The bezel: how far the hub's ring sits outside the picture.
const BEZEL: f32 = 5.0;

/// What a click on the player hits.
#[derive(Debug, Clone, PartialEq)]
pub enum Hit {
    /// The frame: its right half (next) or its left (back).
    Frame(bool),
    /// A shot in the list (its first step), or a step under the current shot.
    Shot(usize),
    Step(usize),
    /// A cap in the export dialog: its key.
    Key(String),
}

/// The player while it's open.
pub struct PlayerPane {
    pub player: Player,
    worker: Worker,
    /// The newest frame on the GPU: what was asked, its size (physical px).
    picture: Option<(Want, u32, u32, Picture)>,
    /// The video page it was opened on (the map goes back to it).
    pub page: String,
    /// The piece's name, for the video's file.
    pub piece: String,
    /// The worker couldn't draw (its words show in the frame).
    problem: Option<String>,
    /// Where the frame was drawn last (logical).
    pub frame: Rect,
    /// A frame waited for (shots), not yet on the GPU.
    waiting: Option<Drawn>,
}

/// An export: the scene's (it outlives the player), with what the dialog
/// shows. A shot's is made up (`job` None).
pub struct Exporting {
    job: Option<export::Job>,
    pub speed: f64,
    pub sound: bool,
    pub out: PathBuf,
    play: Autoplay,
    /// A shot's percent (no job).
    made_up: Option<u8>,
    pub made: Option<Made>,
}

impl Exporting {
    pub fn running(&self) -> bool {
        self.made.is_none() && (self.made_up.is_some() || self.job.as_ref().is_some_and(|j| j.running()))
    }

    pub fn percent(&self) -> u8 {
        if self.made.is_some() {
            return 100;
        }
        self.made_up.or(self.job.as_ref().map(|j| j.percent())).unwrap_or(0)
    }

    pub fn state(&self) -> ExportState {
        ExportState { running: self.running(), percent: self.percent(), done: self.made.is_some() }
    }

    /// "58% · step 15 of 26 · 0:38 of 1:05 made · about 18 s left".
    pub fn progress_words(&self, steps: usize) -> String {
        let p = self.percent();
        let all = self.play.length;
        let made = all * f64::from(p) / 100.0;
        let (step, _) = self.play.at(made);
        let left = match (&self.job, self.made_up) {
            (Some(job), _) => job.left(),
            // A shot's: the render's pace measured Nov 28 2026 (92 s in 230 s).
            (None, Some(_)) => Some((all - made) * 2.5),
            _ => None,
        };
        let left = left.map_or_else(|| "working out the time left".to_string(), |s| format!("about {} left", if s >= 90.0 { format!("{} min", (s / 60.0).round()) } else { format!("{} s", s.round().max(1.0)) }));
        format!("{p}% · step {} of {steps} · {} of {} made · {left}", (step + 1).min(steps), time::mmss(made), time::mmss(all))
    }
}

/// The control a key is (from the keyboard or a cap), and the key's face
/// as its cap names it.
fn control_of(key: &Key) -> Option<(Control, &'static str)> {
    Control::ALL.iter().find_map(|c| c.keys().iter().find(|k| super::caps::chord(k).is_some_and(|ch| ch.is(key, false, false, false))).map(|k| (*c, *k)))
}

/// Seconds since 1970 now.
fn secs_now() -> u64 {
    crate::clock::wall()
}

impl Scene {
    pub fn player_open(&self) -> bool {
        self.player.is_some()
    }

    /// The centre's cue sheet, when it's a video page that plays.
    pub fn playable_sheet(&self) -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let explainers = crate::config::load().resolve_explainers_dir(None, &self.dir);
        self.thought().work.as_ref().filter(|w| w.playable()).and_then(|w| w.sheet_path(&home, &explainers))
    }

    /// Enter on a video page: the player in the notes' place, at step 1,
    /// at the kept speed, with sound off. Like the settings, it doesn't
    /// open over a box or throw away a chat with something said in it.
    pub fn open_player(&mut self, now: Instant) -> bool {
        if self.player.is_some() {
            return false;
        }
        let Some(path) = self.playable_sheet() else { return false };
        if self.modal_refuses_panes() {
            return false;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then play the video".into(), true);
            return false;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then play the video".into(), true);
            return false;
        }
        if !self.end_edit() {
            return false;
        }
        let player = match Player::open(&path, self.settings.speed, self.settings.volume, !self.motion_on()) {
            Ok(p) => p,
            Err(e) => {
                self.say(format!("This video doesn't play: {e}"), true);
                return false;
            }
        };
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_debrief();
        self.settings_pane = None;
        self.close_studio();
        self.close_files();
        self.close_doc_panes();
        self.close_properties_under_pane();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.keys_to_map();
        let work = self.thought().work.clone().unwrap_or_default();
        let piece = if work.piece.trim().is_empty() { export::piece_name(&path) } else { work.piece.trim().to_string() };
        let words = format!("Playing {piece}: {} steps, {} on autoplay at {} · → next · A autoplay · Esc back to the notes", player.steps(), time::mmss(player.total()), time::speed_words(player.speed_x()));
        self.player = Some(Box::new(PlayerPane { worker: Worker::start(path), player, picture: None, page: self.focus.clone(), piece, problem: None, frame: Rect::default(), waiting: None }));
        self.ripples.clear();
        self.relayout();
        self.player_map(now);
        self.say(words, false);
        true
    }

    /// Esc with nothing open over it: the notes come back, and the map
    /// goes back to the video page.
    pub fn close_player(&mut self, now: Instant) {
        let Some(pane) = self.player.take() else { return };
        self.sound_out.stop();
        self.sound_out.release();
        self.relayout();
        self.map_cut(&pane.page, now);
        self.notes = None;
        self.say("Player closed: the notes are back. Enter plays it again.".into(), false);
    }

    /// Another pane takes the notes' place (the chat, the settings, a
    /// debrief, the run log): the player closes where it is.
    pub(super) fn player_gives_way(&mut self) {
        // (The PDF reader has the same place, and gives it up the same way.)
        self.pdf_gives_way();
        if self.player.take().is_some() {
            self.sound_out.stop();
            self.sound_out.release();
            self.relayout();
        }
    }

    /// The map to `id` at once (no zoom: only the piece moves).
    fn map_cut(&mut self, id: &str, now: Instant) {
        if id != self.focus && self.graph.get(id).is_some() {
            self.go(id, now, false);
            self.zoom = None;
            self.arrived = None;
        }
    }

    /// The map to the step's library page.
    fn player_map(&mut self, now: Instant) {
        let Some(page) = self.player.as_ref().map(|p| p.player.sheet.steps[p.player.step].page.clone()) else { return };
        if !page.is_empty() {
            self.map_cut(&page, now);
        }
    }

    pub fn export_state(&self) -> ExportState {
        self.exporting.as_ref().map(Exporting::state).unwrap_or_default()
    }

    /// A key while the player is open. False when it isn't the player's:
    /// Ctrl and Alt keys, Backspace and Home go on to the map. Every other
    /// key is the player's (an unknown one does nothing).
    pub fn player_key(&mut self, key: &Key, ctrl: bool, alt: bool, now: Instant) -> bool {
        let Some(pane) = self.player.as_ref() else { return false };
        if ctrl && !alt && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("e")) {
            self.say("The player has the notes' place: Esc closes it, then write".into(), false);
            return true;
        }
        if ctrl || alt {
            // As the notes hold them (`reading_key`): Delete with any
            // modifier, modified → Enter Esc Tab, Ctrl arrows and the Ctrl
            // keys that write to the map's selection never reach the map
            // under the player (a Ctrl+Delete would arm the step's page for
            // deleting). The rest (find, the boxes) go to the map.
            let held = match key {
                Key::Named(NamedKey::Delete | NamedKey::ArrowRight | NamedKey::Enter | NamedKey::Escape | NamedKey::Tab) => true,
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp | NamedKey::ArrowDown) => ctrl,
                Key::Character(c) => ctrl && ["l", ";", ":", "/", "?", "z", "v"].contains(&c.to_lowercase().as_str()),
                _ => false,
            };
            return held;
        }
        if matches!(key, Key::Named(NamedKey::Backspace | NamedKey::Home)) {
            return false;
        }
        let ex = self.export_state();
        let (dialog, list) = (pane.player.dialog, pane.player.list);
        let letter = |l: &str| matches!(key, Key::Character(c) if c.eq_ignore_ascii_case(l));
        // The dialog's own keys: Enter starts, C stops, O opens the folder.
        if matches!(dialog, Some(Dialog::Setup { .. })) && matches!(key, Key::Named(NamedKey::Enter)) {
            self.player_start_export();
            return true;
        }
        if dialog == Some(Dialog::Shown) && ex.running && letter("c") {
            self.export_stop();
            return true;
        }
        if letter("o") && (dialog.is_some() || ex.done) {
            self.export_open_folder();
            return true;
        }
        // The shot list's: ↑ ↓ choose a shot, Enter goes to it.
        if let Some(chosen) = list {
            let shots = pane.player.shots();
            match key {
                Key::Named(NamedKey::ArrowUp) | Key::Named(NamedKey::ArrowDown) => {
                    let to = if matches!(key, Key::Named(NamedKey::ArrowUp)) { chosen.saturating_sub(1) } else { (chosen + 1).min(shots - 1) };
                    if let Some(p) = self.player.as_mut() {
                        p.player.list = Some(to);
                    }
                    return true;
                }
                Key::Named(NamedKey::Enter) => {
                    self.player_shot(chosen, "Enter", now);
                    return true;
                }
                _ => {}
            }
        }
        // 1–7: a shot's first step (the list closes).
        if let Key::Character(c) = key {
            if let Some(d) = c.chars().next().filter(|_| c.chars().count() == 1).and_then(|ch| ch.to_digit(10)) {
                if d >= 1 && (d as usize) <= pane.player.shots() {
                    self.player_shot(d as usize - 1, c, now);
                }
                return true;
            }
        }
        if let Some((c, face)) = control_of(key) {
            self.player_act(c, face, now);
        }
        true
    }

    /// Shot `k`'s first step, a cut (from 1–7, a row, Enter in the list).
    fn player_shot(&mut self, k: usize, face: &str, now: Instant) {
        let Some(pane) = self.player.as_mut() else { return };
        let Some(i) = pane.player.shot_start(k) else { return };
        pane.player.list = None;
        let done = pane.player.jump(i, face);
        self.player_done(done, now);
    }

    /// The one handler: a control from its key or its cap.
    pub fn player_act(&mut self, c: Control, face: &str, now: Instant) {
        let ex = self.export_state();
        let Some(pane) = self.player.as_mut() else { return };
        let kept = (pane.player.speed, pane.player.sound.level);
        let done = pane.player.act(c, face, now, ex, &mut *self.sound_out);
        let after = (pane.player.speed, pane.player.sound.level);
        self.player_done(done, now);
        // The speed and the level are kept for next time (sound is not).
        if after != kept {
            self.settings.speed = after.0;
            self.settings.volume = after.1;
            if let Err(problem) = self.save_settings() {
                self.say(format!("The speed and volume weren't kept: {problem}"), true);
            }
        }
    }

    /// What a control asked the scene to do.
    fn player_done(&mut self, done: Done, now: Instant) {
        if let Some((text, error)) = done.said {
            self.say(text, error);
        }
        if done.close {
            self.close_player(now);
            return;
        }
        if done.moved {
            self.player_map(now);
        }
    }

    /// A click on the player: the frame, a list row, a dialog cap.
    pub(super) fn player_click(&mut self, hit: Hit, now: Instant) {
        match hit {
            Hit::Frame(next) => self.player_act(if next { Control::Next } else { Control::Back }, "click", now),
            Hit::Shot(k) => self.player_shot(k, "click", now),
            Hit::Step(i) => {
                if let Some(pane) = self.player.as_mut() {
                    let done = pane.player.jump(i, "click");
                    self.player_done(done, now);
                }
            }
            Hit::Key(k) => {
                if let Some(chord) = super::caps::chord(&k) {
                    self.player_key(&chord.key, false, false, now);
                }
            }
        }
    }

    /// Enter in the dialog's set-up: the export starts, off the window's
    /// thread, into `~/Videos/Delve`.
    fn player_start_export(&mut self) {
        let Some(pane) = self.player.as_mut() else { return };
        let Some((speed, sound)) = pane.player.start_export() else { return };
        let out = export::video_path(&self.videos_dir, &pane.piece, speed, &super::local_date(secs_now()));
        let play = Autoplay::new(&pane.player.plan, speed, false);
        let ask = export::Ask { sheet: pane.player.path.clone(), speed, sound, out: out.clone() };
        match export::Job::start(ask) {
            Ok(job) => {
                let words = format!("Exporting {} at {}, {}, to {}: made here, never uploaded", time::mmss(play.length), time::speed_words(speed), if sound { "sound at −14 LUFS" } else { "no sound track" }, export::tilde(&out));
                self.exporting = Some(Exporting { job: Some(job), speed, sound, out, play, made_up: None, made: None });
                self.say(words, false);
            }
            Err(e) => {
                pane.player.dialog = None;
                self.say(format!("The export didn't start: {e}"), true);
            }
        }
    }

    /// Delve is closing: a running export stops and waits until it has
    /// removed its half-made video and sound track (a frame or so).
    pub fn export_abandon(&mut self) {
        if let Some(job) = self.exporting.as_mut().and_then(|e| e.job.as_mut()) {
            if job.running() {
                job.cancel();
                let _ = job.wait();
            }
        }
    }

    /// C in the dialog: it stops, and the half-made file goes.
    fn export_stop(&mut self) {
        match self.exporting.as_ref() {
            Some(e) if e.job.is_some() => {
                if let Some(job) = &e.job {
                    job.cancel();
                }
                self.say("Stopping the export…".into(), false);
            }
            // A shot's made-up export.
            Some(_) => {
                self.exporting = None;
                self.say("Export stopped; nothing was saved.".into(), false);
            }
            None => {}
        }
    }

    /// O: the videos folder in the file manager, once it's done.
    fn export_open_folder(&mut self) {
        let Some(e) = self.exporting.as_ref().filter(|e| e.made.is_some()) else {
            self.say("open folder O: when it's done".into(), false);
            return;
        };
        let dir = e.out.parent().map(PathBuf::from).unwrap_or_else(|| self.videos_dir.clone());
        // Never from a test or a shot: no window opens on the desktop.
        let opened = if cfg!(test) || self.dry.is_some() { Ok(()) } else { export::open_folder(&dir) };
        match opened {
            Ok(()) => self.say(format!("Opened {} in the file manager", export::tilde(&dir)), false),
            Err(e) => self.say(e, true),
        }
    }

    /// The export's end, said once (and kept for the dialog and the
    /// lamp). True when it ended now.
    pub fn export_poll(&mut self) -> bool {
        let Some(e) = self.exporting.as_mut() else { return false };
        let Some(job) = e.job.as_mut() else { return false };
        if !job.poll() {
            return false;
        }
        match job.result.clone() {
            Some(Ok(made)) => {
                let silent = if e.sound && !made.sound { " This sheet makes no sound, so it has no sound track." } else { "" };
                let words = format!("Export done: {}, {}, saved to {}. O opens its folder.{silent}", time::mmss(made.seconds), export::size_words(made.bytes), export::tilde(&made.path));
                e.made = Some(made);
                self.say(words, false);
            }
            Some(Err(why)) => {
                self.exporting = None;
                if let Some(p) = self.player.as_mut() {
                    if p.player.dialog == Some(Dialog::Shown) {
                        p.player.dialog = None;
                    }
                }
                let stopped = why.starts_with("Export stopped");
                self.say(if stopped { why } else { format!("The export failed: {why}") }, !stopped);
            }
            None => {}
        }
        true
    }

    /// Each frame: Delve's reduced motion, autoplay moving on (the map
    /// follows, a step's sounds play), the export's end.
    pub(super) fn player_tick(&mut self, now: Instant) {
        self.export_poll();
        self.sound_out.maintain();
        let reduced = !self.motion_on();
        let Some(pane) = self.player.as_mut() else { return };
        pane.player.set_reduced(reduced, now);
        let done = pane.player.tick(now, &mut *self.sound_out);
        self.player_done(done, now);
    }

    /// When the player needs its next frame: every frame while something
    /// moves, at the next autoplay change, soon while a frame is being
    /// drawn, twice a second while an export runs (its words). None: still.
    pub fn player_wake(&self, now: Instant) -> Option<Instant> {
        let pane = self.player.as_ref()?;
        let mut at = match pane.player.next_change(now) {
            Some(Change::Moving) => Some(now + Duration::from_millis(16)),
            Some(Change::At(s)) => Some(now + Duration::from_secs_f64(s.max(0.0) + 0.002)),
            None => None,
        };
        let soon = |at: Option<Instant>, d: u64| Some(at.map_or(now + Duration::from_millis(d), |a: Instant| a.min(now + Duration::from_millis(d))));
        if pane.worker.pending() {
            at = soon(at, 8);
        }
        if self.export_state().running {
            at = soon(at, 500);
        }
        at
    }

    /// Shots and tests: waits for the frame asked last.
    pub fn player_wait(&mut self) {
        if let Some(pane) = self.player.as_mut() {
            if pane.worker.pending() {
                match pane.worker.wait(Duration::from_secs(20)) {
                    Some(Ok(d)) => pane.worker_put(d),
                    Some(Err(e)) => pane.problem = Some(e),
                    None => {}
                }
            }
        }
    }

    // ---- the banks ----

    /// The player's four banks (STEP, PLAY, SOUND, SHARE): every control a
    /// cap with its state in words, dim with its reason where it can't act.
    pub(super) fn player_groups(&self) -> Option<Vec<BarGroup>> {
        let pane = self.player.as_ref()?;
        let p = &pane.player;
        let ex = self.export_state();
        // In the strip a cap is as wide as its word now (no room kept).
        let strip = PanelSize::of(self.layout.size.1) == PanelSize::Strip;
        let btn = |c: Control| {
            let room = if strip { None } else { match c {
                Control::Auto => Some("auto · paused"),
                Control::Sound => Some("sound 100%"),
                Control::Export => Some("export 100%"),
                Control::Shots => Some("shots ▾"),
                _ => None,
            } };
            Item::Btn(Btn { keys: vec![c.keys()[0].to_string()], word: p.cap_word(c, ex), room, dim: p.refused(c, ex).is_some(), why: None, action: None })
        };
        let step = Item::Readout { big: format!("{}/{}", p.step + 1, p.steps()), small: "step".into(), id: "step" };
        let speed = Item::Readout { big: time::speed_words(p.speed_x()), small: time::mmss(p.total()), id: "speed" };
        let group = |job, tag: &str, items| BarGroup { job, tag: tag.to_string(), items };
        Some(vec![
            group(Job::Step, "STEP", vec![step, btn(Control::Back), btn(Control::Next), btn(Control::Replay), btn(Control::Shots), btn(Control::Last)]),
            group(Job::Play, "PLAY", vec![btn(Control::Auto), speed, btn(Control::Slower), btn(Control::Faster)]),
            group(Job::Sound, "SOUND", vec![btn(Control::Sound), btn(Control::Quieter), btn(Control::Louder)]),
            group(Job::Share, "SHARE", vec![btn(Control::Export), btn(Control::Close)]),
        ])
    }

    /// A player cap's lamp: autoplay (lit on, unlit paused), sound on, the
    /// shot list open, an export running or done.
    pub(super) fn player_lamp(&self, key: &str) -> Option<super::panel::Lamp> {
        use super::panel::Lamp;
        let p = &self.player.as_ref()?.player;
        let ex = self.export_state();
        match key {
            "A" => match p.auto {
                Auto::On { .. } => Some(Lamp::On),
                Auto::Paused(_) => Some(Lamp::Held),
                _ => None,
            },
            "M" => p.sound.on.then_some(Lamp::On),
            "S" => p.list.is_some().then_some(Lamp::On),
            "X" if ex.running => Some(Lamp::On),
            "X" if ex.done => Some(Lamp::Done),
            _ => None,
        }
    }

    /// Just changed while the player is open: the newest message, then
    /// autoplay, the export, the sound and where the map is.
    pub(super) fn player_screen_lines(&self) -> Option<Vec<ScreenLine>> {
        let pane = self.player.as_ref()?;
        let p = &pane.player;
        let t = &self.theme;
        let mut out = Vec::new();
        if let Some(said) = &self.said {
            out.push(ScreenLine { text: said.text.clone(), colour: if said.error { t.alarm } else { t.new_ink } });
        }
        let now = self.frame_now;
        let auto = p.auto_line(now);
        if out.first().is_none_or(|l| l.text != auto) {
            out.push(ScreenLine { text: auto, colour: if p.auto_on() { t.lamp_running } else { t.ink2 } });
        }
        if let Some(e) = &self.exporting {
            if let Some(made) = &e.made {
                out.push(ScreenLine { text: format!("Export done: {}, {}. O opens its folder.", time::mmss(made.seconds), export::size_words(made.bytes)), colour: t.ink2 });
            } else if e.running() {
                out.push(ScreenLine { text: format!("Exporting in the background: {}%. X waits: one export at a time.", e.percent()), colour: t.ink2 });
            }
        }
        out.push(ScreenLine { text: p.sound_words(&*self.sound_out), colour: t.ink2 });
        out.push(ScreenLine { text: format!("Map: on the step's page, \u{201c}{}\u{201d}", self.thought().title), colour: t.dim });
        Some(out)
    }

    // ---- drawing ----

    /// The player in the notes' place, and its boxes over the die.
    pub(super) fn player_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        let Some(mut pane) = self.player.take() else { return Vec::new() };
        let quads = self.player_draw(gpu, &mut pane, now);
        self.player = Some(pane);
        quads
    }

    fn player_draw(&mut self, gpu: &Gpu, pane: &mut PlayerPane, now: Instant) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let r = self.layout.notes;
        let size = PanelSize::of(self.layout.size.1);
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.pane(&c, r);
        self.note_links.clear();
        self.source_rows.clear();
        // The frame: 9:16, centred, whole physical pixels.
        let fh = plex::player_frame_h(r.h, size).min(r.h - FRAME_TOP - 8.0).max(40.0);
        let fw = (fh * 9.0 / 16.0).floor().min(r.w - 16.0);
        let fh = (fw * 16.0 / 9.0).floor();
        let fx = ((r.x + (r.w - fw) / 2.0) * s).round() / s;
        let fy = ((r.y + FRAME_TOP) * s).round() / s;
        let frame = Rect::new(fx, fy, fw, fh);
        pane.frame = frame;
        // The bezel: the hub's, in the look's own language.
        quads.extend(look.hub(&c, frame.inset(-BEZEL), crate::looks::Outline::Work, false));
        let (pw, ph) = ((fw * s).round() as u32, (fh * s).round() as u32);
        let want = Want { t: pane.player.time_at(now), w: pw.max(16) };
        pane.worker.ask(want);
        if let Some(d) = pane.waiting.take() {
            pane.worker_put_on(gpu, d);
        }
        match pane.worker.take() {
            Some(Ok(d)) => pane.worker_put_on(gpu, d),
            Some(Err(e)) => pane.problem = Some(e),
            None => {}
        }
        let bg = pane.player.sheet.background;
        quads.push(Quad::solid((fx * s).round(), (fy * s).round(), pw as f32, ph as f32, [bg.0, bg.1, bg.2], 1.0));
        match (&pane.picture, &pane.problem) {
            (_, Some(problem)) => {
                let (shown, _) = self.fitted(gpu, &format!("Can't draw: {problem}"), LOOK_SMALL, fw - 16.0);
                self.put(&mut quads, &shown, fx + 8.0, fy + 8.0, t.alarm, 1.0);
            }
            (Some((_, w, h, picture)), None) => {
                // Its own pixels, one to one (a size change shows the old
                // one until the new one comes).
                let (w, h) = ((*w as f32).min(pw as f32), (*h as f32).min(ph as f32));
                quads.push(Quad::picture((fx * s).round(), (fy * s).round(), w, h, picture, crate::theme::NO_TINT, 1.0));
            }
            (None, None) => {
                let shown = self.text(gpu, "drawing the frame…", LOOK_SMALL);
                self.put(&mut quads, &shown, fx + (fw - shown.w) / 2.0, fy + fh / 2.0, t.ink2, 1.0);
            }
        }
        self.button(Rect::new(fx, fy, fw / 2.0, fh), Button::Player(Hit::Frame(false)));
        self.button(Rect::new(fx + fw / 2.0, fy, fw - fw / 2.0, fh), Button::Player(Hit::Frame(true)));
        // The step's count, shot, words, source and page under it.
        let x = r.x + 20.0;
        let w = (r.w - 40.0).max(40.0);
        let mut y = frame.bottom() + BEZEL + 10.0;
        let p = &pane.player;
        let step = p.step;
        let shot = p.plan.steps[step].shot;
        let count = self.text(gpu, &format!("{}", step + 1), LOOK_COUNT);
        let of = self.text(gpu, &format!(" / {}", p.steps()), LOOK_OF);
        self.put(&mut quads, &count, x, y, t.ink_bright, 1.0);
        let base = y + count.h - of.h - 1.0;
        self.put(&mut quads, &of, x + count.w, base, t.ink2, 1.0);
        let shot_x = x + count.w + of.w + 14.0;
        if shot_x + 40.0 < x + w {
            let (name, _) = self.fitted(gpu, &format!("S{} · {}", shot + 1, p.shot_title(shot)), LOOK_SHOT, x + w - shot_x);
            self.put(&mut quads, &name, shot_x, base, t.ink2, 1.0);
        }
        y += count.h + 6.0;
        if size != PanelSize::Strip {
            let bottom = r.bottom() - 6.0;
            let (text, new) = p.step_words(step);
            let (look_said, ink) = if new { (LOOK_SAID, t.ink) } else { (Look { italic: true, ..LOOK_SAID }, t.ink2) };
            for line in self.text.wrap(&text, self.px(look_said), w * s, 3) {
                let shown = self.text(gpu, &line, look_said);
                if y + shown.h > bottom {
                    break;
                }
                self.put(&mut quads, &shown, x, y, ink, 1.0);
                y += shown.h + 1.0;
            }
            y += 5.0;
            let source = {
                let own = p.sheet.steps[step].source.trim().to_string();
                if own.is_empty() { p.sheet.shots[shot].source.as_ref().map(|n| n.text.clone()).unwrap_or_default() } else { own }
            };
            let page_id = p.sheet.steps[step].page.clone();
            let page = self.graph.get(&page_id).map(|th| {
                let kind = match th.kind {
                    crate::graph::Kind::Topic => "topic".to_string(),
                    crate::graph::Kind::Note => "note".to_string(),
                    _ => format!("{:?}", th.what).to_lowercase(),
                };
                let label = if th.label == crate::graph::Label::None { String::new() } else { format!(" · {}", th.label.word().to_lowercase()) };
                (th.title.clone(), format!("{kind}{label}"))
            });
            let rows: [(&str, String, Option<String>); 2] = [("SOURCE", if source.is_empty() { "none given".into() } else { source }, None), ("PAGE", page.as_ref().map_or_else(|| if page_id.is_empty() { "none given".into() } else { format!("{page_id} (not in this library)") }, |(title, _)| title.clone()), page.map(|(_, kind)| kind))];
            for (label, text, kind) in rows {
                let tag = self.text(gpu, label, self.label_face(LOOK_SMALL));
                let room = w - tag.w - 6.0;
                let mut text = text;
                if let Some(kind) = &kind {
                    text = format!("{text} · {kind}");
                }
                let lines = self.text.wrap(&text, self.px(LOOK_SMALL), room * s, 2);
                for (i, line) in lines.iter().enumerate() {
                    let shown = self.text(gpu, line, LOOK_SMALL);
                    if y + shown.h > bottom {
                        break;
                    }
                    if i == 0 {
                        self.put(&mut quads, &tag, x, y, t.dim, 1.0);
                    }
                    // The kind and label in the agent's colour, on the last line.
                    let kind_at = kind.as_ref().and_then(|k| line.rfind(&format!("· {k}")).filter(|_| i == lines.len() - 1));
                    match kind_at {
                        Some(at) => {
                            let head = self.text(gpu, &line[..at], LOOK_SMALL);
                            self.put(&mut quads, &head, x + tag.w + 6.0, y, t.ink2, 1.0);
                            let tail = self.text(gpu, &line[at..], LOOK_SMALL);
                            self.put(&mut quads, &tail, x + tag.w + 6.0 + head.w, y, t.agent, 1.0);
                        }
                        None => self.put(&mut quads, &shown, x + tag.w + 6.0, y, t.ink2, 1.0),
                    }
                    y += shown.h + 1.0;
                }
                y += 4.0;
            }
        }
        // The boxes over the die.
        if pane.player.list.is_some() {
            quads.extend(self.shot_list_quads(gpu, pane, size));
        }
        if pane.player.dialog.is_some() && !(size == PanelSize::Strip && pane.player.list.is_some()) {
            quads.extend(self.dialog_quads(gpu, pane, size));
        }
        quads
    }

    /// S: the shots, keys 1–7, their steps, seen, here or ahead; the
    /// current shot opens to its steps.
    fn shot_list_quads(&mut self, gpu: &Gpu, pane: &PlayerPane, size: PanelSize) -> Vec<Quad> {
        let t = self.theme.clone();
        let p = &pane.player;
        let die = self.layout.die;
        let Some(chosen) = p.list else { return Vec::new() };
        let here = p.plan.steps[p.step].shot;
        let (row_h, step_h) = (28.0, 22.0);
        let (first, last) = p.shot_range(here).unwrap_or((p.step, p.step));
        let want = 40.0 + p.shots() as f32 * row_h + (last - first + 1) as f32 * step_h + 12.0;
        let area = if size == PanelSize::Strip {
            die.inset(8.0)
        } else {
            let w: f32 = if size == PanelSize::Full { 560.0 } else { 480.0 };
            let w = w.min(die.w - 32.0);
            let h = want.min(die.h - 32.0);
            Rect::new((die.right() - 16.0 - w).max(die.x + 8.0), die.bottom() - 16.0 - h, w, h)
        };
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.modal(&c, area, (0.0, 0.0));
        let x = area.x + 12.0;
        let w = area.w - 24.0;
        let head = self.text(gpu, &self.heading_label("SHOTS"), self.label_face(LOOK_HEAD));
        self.put(&mut quads, &head, x, area.y + 10.0, t.ink_bright, 1.0);
        let (hint, _) = self.fitted(gpu, "1–7 jump · ↑ ↓ Enter · S or Esc closes", LOOK_SMALL, w - head.w - 12.0);
        self.put(&mut quads, &hint, x + head.w + 12.0, area.y + 10.0 + (head.h - hint.h) / 2.0, t.ink2, 1.0);
        let mut y = area.y + 36.0;
        let bottom = area.bottom() - 6.0;
        for k in 0..p.shots() {
            if y + row_h > bottom {
                break;
            }
            let Some((a, b)) = p.shot_range(k) else { continue };
            let row = Rect::new(area.x + 6.0, y, area.w - 12.0, row_h);
            if k == chosen {
                quads.extend(look.row_lit(&c, row));
            }
            let chip = Rect::new(x, y + 4.0, 24.0, row_h - 8.0);
            quads.extend(look.setting_chip(&c, chip, false));
            let key = self.text(gpu, &format!("{}", k + 1), LOOK_SMALL);
            self.put(&mut quads, &key, chip.x + (chip.w - key.w) / 2.0, chip.y + (chip.h - key.h) / 2.0, t.ink, 1.0);
            let state = if b < p.step { "seen" } else if k == here { "here" } else { "ahead" };
            let range = if a == b { format!("{}", a + 1) } else { format!("{}–{}", a + 1, b + 1) };
            let st = self.text(gpu, state, LOOK_SMALL);
            let rg = self.text(gpu, &range, LOOK_SMALL);
            let right = x + w;
            self.put(&mut quads, &st, right - 52.0, y + (row_h - st.h) / 2.0, if state == "seen" { t.label_documented } else { t.ink2 }, 1.0);
            self.put(&mut quads, &rg, right - 60.0 - rg.w, y + (row_h - rg.h) / 2.0, t.ink2, 1.0);
            let (title, _) = self.fitted(gpu, &p.shot_title(k), LOOK_ROW, right - 72.0 - rg.w - (chip.right() + 8.0));
            let ink = if k == chosen { t.ink_bright } else if state == "ahead" { t.ink2 } else { t.ink };
            self.put(&mut quads, &title, chip.right() + 8.0, y + (row_h - title.h) / 2.0, ink, 1.0);
            self.button(row, Button::Player(Hit::Shot(k)));
            y += row_h;
            if k == here {
                for i in a..=b {
                    if y + step_h > bottom {
                        break;
                    }
                    let line = Rect::new(x + 30.0, y, w - 30.0, step_h);
                    let now_here = i == p.step;
                    if now_here {
                        quads.extend(look.row_picked(&c, line));
                    }
                    let ink = if now_here { t.selected_ink } else { t.ink2 };
                    let n = self.text(gpu, &format!("{}", i + 1), LOOK_SMALL);
                    self.put(&mut quads, &n, line.x + 6.0, y + (step_h - n.h) / 2.0, ink, 1.0);
                    let mark = if now_here { "◂ here" } else if i < p.step { "seen" } else { "" };
                    let mk = self.text(gpu, mark, LOOK_SMALL);
                    if !mark.is_empty() {
                        self.put(&mut quads, &mk, line.right() - mk.w - 6.0, y + (step_h - mk.h) / 2.0, ink, 1.0);
                    }
                    let (words, _) = p.step_words(i);
                    let (shown, _) = self.fitted(gpu, &words, LOOK_SMALL, line.w - 40.0 - mk.w - 12.0);
                    self.put(&mut quads, &shown, line.x + 34.0, y + (step_h - shown.h) / 2.0, ink, 1.0);
                    self.button(line, Button::Player(Hit::Step(i)));
                    y += step_h;
                }
            }
        }
        quads
    }

    /// X: the export dialog (set-up, running, done), over the die's top
    /// left; in the strip, a one-line card.
    fn dialog_quads(&mut self, gpu: &Gpu, pane: &PlayerPane, size: PanelSize) -> Vec<Quad> {
        let ex = self.exporting.take();
        let quads = self.dialog_draw(gpu, pane, size, ex.as_ref());
        self.exporting = ex;
        quads
    }

    fn dialog_draw(&mut self, gpu: &Gpu, pane: &PlayerPane, size: PanelSize, ex: Option<&Exporting>) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let p = &pane.player;
        let die = self.layout.die;
        let (look, c) = (self.look(), self.ctx());
        let setup = match p.dialog {
            Some(Dialog::Setup { speed, sound }) => Some((SPEEDS[speed], sound)),
            _ => None,
        };
        // Done: what the file holds (a sheet with no sounds gets no track).
        let (speed, sound) = setup.or(ex.map(|e| (e.speed, e.made.as_ref().map_or(e.sound, |m| m.sound)))).unwrap_or((p.speed_x(), p.sound.on));
        let length = Autoplay::new(&p.plan, speed, false).length;
        let running = setup.is_none() && ex.is_some_and(|e| e.running());
        let done = ex.filter(|_| setup.is_none()).and_then(|e| e.made.clone());
        let path = ex.filter(|_| setup.is_none()).map(|e| e.out.clone()).unwrap_or_else(|| export::video_path(&self.videos_dir, &pane.piece, speed, &super::local_date(secs_now())));
        if size == PanelSize::Strip {
            let area = Rect::new(die.x + 8.0, die.y + 8.0, die.w - 16.0, 46.0);
            let mut quads = look.modal(&c, area, (0.0, 0.0));
            let one = match (setup, running, &done) {
                (Some(_), _, _) => format!("EXPORT 1080×1920 · {} · {} · Enter starts", time::speed_words(speed), if sound { "sound" } else { "no sound" }),
                (_, true, _) => format!("EXPORTING {}% · {} · Esc hides · C stops", ex.map_or(0, |e| e.percent()), time::speed_words(speed)),
                (_, _, Some(_)) => "EXPORT DONE · O opens the folder".into(),
                _ => "EXPORT · Esc closes".into(),
            };
            let lines = self.text.wrap(&one, self.px(LOOK_SMALL), (area.w - 20.0) * s, 2);
            let mut y = area.y + 6.0;
            for line in lines {
                let shown = self.text(gpu, &line, LOOK_SMALL);
                self.put(&mut quads, &shown, area.x + 10.0, y, t.ink, 1.0);
                y += shown.h + 2.0;
            }
            return quads;
        }
        let w: f32 = if size == PanelSize::Full { 620.0 } else { 520.0 };
        let w = w.min(die.w - 40.0);
        let x = die.x + 32.0;
        let inner = w - 32.0;
        // Laid out first, then drawn on its ground.
        let mut rows: Vec<(&str, String)> = vec![
            ("SIZE", "1080 × 1920, vertical (Shorts, Reels, TikTok, X)".into()),
            ("SPEED", format!("{}{} · {} long{}", time::speed_words(speed), if setup.is_some() && speed == p.speed_x() { ", the player's" } else { "" }, time::mmss(length), if setup.is_some() { " · < > change it" } else { "" })),
            ("SOUND", format!("{}{}", if sound { "on · evened to −14 LUFS, peaks under −1 dB (a social level, not your playback volume)" } else { "off · video only, no sound track" }, if setup.is_some() { " · M switches" } else { "" })),
            ("IN IT", format!("all {} steps with their moves and holds, then the end card and its fade. No map, keys or counter.", p.steps())),
        ];
        rows.push(("FILE", export::tilde(&path)));
        let dt_w = 64.0;
        let mut laid: Vec<(&str, Vec<String>)> = Vec::new();
        let dd_look = self.px(LOOK_DD);
        for (dt, dd) in &rows {
            laid.push((dt, self.text.wrap(dd, dd_look, (inner - dt_w - 12.0) * s, 3)));
        }
        let line_h = self.text(gpu, "Ag", LOOK_DD).h + 2.0;
        let rows_h: f32 = laid.iter().map(|(_, l)| l.len().max(1) as f32 * line_h + 4.0).sum();
        let prog_h = if setup.is_some() { 0.0 } else { 40.0 };
        let note_h = if running { 20.0 } else { 0.0 };
        let h = 14.0 + 22.0 + 10.0 + rows_h + prog_h + 10.0 + 44.0 + note_h + 12.0;
        let y0 = if die.h - h >= 72.0 { die.y + 56.0 } else { die.y + 8.0 };
        let area = Rect::new(x, y0, w, h.min(die.bottom() - y0 - 8.0));
        let mut quads = look.modal(&c, area, (0.0, 0.0));
        let x = area.x + 16.0;
        let mut y = area.y + 14.0;
        let head = self.text(gpu, &self.heading_label("EXPORT VIDEO"), self.label_face(LOOK_HEAD));
        self.put(&mut quads, &head, x, y, t.ink_bright, 1.0);
        let (sub, _) = self.fitted(gpu, "made here, free · never uploads", LOOK_SMALL, inner - head.w - 12.0);
        self.put(&mut quads, &sub, x + head.w + 12.0, y + (head.h - sub.h) / 2.0, t.ink2, 1.0);
        y += 22.0 + 10.0;
        for (dt, lines) in &laid {
            let tag = self.text(gpu, dt, self.label_face(LOOK_SMALL));
            self.put(&mut quads, &tag, x, y + 2.0, t.dim, 1.0);
            for line in lines {
                let shown = self.text(gpu, line, LOOK_DD);
                self.put(&mut quads, &shown, x + dt_w + 12.0, y, t.ink, 1.0);
                y += line_h;
            }
            y += 4.0;
        }
        if setup.is_none() {
            // The progress: the register's lights, a twentieth each.
            let pct = ex.map_or(0, |e| e.percent());
            let total = 20usize;
            let lit = (usize::from(pct) * total / 100).min(total);
            let light = 10.0;
            let gap = ((inner - total as f32 * light) / (total - 1) as f32).clamp(2.0, 14.0);
            quads.extend(look.register(&c, x, y + 2.0, light, gap, lit, total, t.lamp_running));
            y += 18.0;
            let words = match (&done, ex) {
                (Some(made), _) => format!("Done · {} · {} · saved", time::mmss(made.seconds), export::size_words(made.bytes)),
                (None, Some(e)) => e.progress_words(p.steps()),
                _ => String::new(),
            };
            let (shown, _) = self.fitted(gpu, &words, LOOK_SMALL, inner);
            self.put(&mut quads, &shown, x, y, t.ink2, 1.0);
            y += 22.0;
        }
        y += 10.0;
        // Its caps: each a key, clicked or pressed alike.
        let caps: Vec<(&str, &str, bool)> = match (setup, running) {
            (Some(_), _) => vec![("start", "Enter", false), ("cancel", "Esc", false)],
            (None, true) => vec![("hide", "Esc", false), ("stop export", "C", false), ("open folder", "O", true)],
            (None, false) => vec![("open folder", "O", done.is_none()), ("close", "Esc", false)],
        };
        let mut cx = x;
        for (word, key, dim) in caps {
            let ww = self.text(gpu, word, LOOK_SMALL).w.max(self.text(gpu, key, LOOK_SMALL).w) + 24.0;
            let r = Rect::new(cx, y, ww.max(60.0), 38.0);
            let cap = KeyCap { word: word.into(), faces: vec![key.into()], kind: KeyKind::Plain, state: if dim { KeyState::Dim } else { KeyState::Up { lift: 0.0 } }, lamp: None };
            quads.extend(self.key_cap(gpu, r, &cap, PanelSize::Strip));
            self.button(r, Button::Player(Hit::Key(key.to_string())));
            cx += r.w + 8.0;
            if dim {
                let (why, _) = self.fitted(gpu, "when it's done", LOOK_SMALL, (area.right() - 16.0 - cx).max(0.0));
                self.put(&mut quads, &why, cx, y + (38.0 - why.h) / 2.0, t.ink2, 1.0);
                cx += why.w + 8.0;
            }
        }
        y += 44.0;
        if running {
            let (note, _) = self.fitted(gpu, "Hide keeps it running; the export key shows how far it is.", LOOK_SMALL, inner);
            self.put(&mut quads, &note, x, y, t.ink2, 1.0);
        }
        quads
    }

    // ---- shots ----

    /// `delve shot --player STATE` on a video page: idle, auto (1.5×,
    /// sound on, step 12), paused (step 13, after →), list, setup, running
    /// (an export at 58%, made up) or done (step 26, the export made up).
    /// Returns the time to draw at.
    pub fn shot_player(&mut self, state: &str, now: Instant) -> Result<Instant, String> {
        if !self.open_player(now) {
            return Err(format!("--player: \"{}\" isn't a video page that plays (kind: work, format: video, a sheet:)", self.thought().title));
        }
        // Sound on (no speakers in a shot either).
        let to = |scene: &mut Scene, i: usize| {
            if let Some(p) = scene.player.as_mut() {
                let d = p.player.jump(i, "shot");
                scene.player_done(d, now);
            }
        };
        let mut at = now;
        match state {
            "idle" => {}
            "auto" | "paused" => {
                to(self, 11);
                if let Some(p) = self.player.as_mut() {
                    p.player.speed = 4;
                    p.player.play = Autoplay::new(&p.player.plan, SPEEDS[4], p.player.reduced);
                    p.player.sound.on = true;
                }
                self.player_act(Control::Auto, "A", now);
                // Into step 12's hold.
                let moves = self.player.as_ref().map_or(0.0, |p| p.player.plan.moves(11) / 1.5);
                at = now + Duration::from_secs_f64(moves + 0.4);
                self.player_tick(at);
                if state == "paused" {
                    // → takes over; the shot shows step 13 settled.
                    self.player_act(Control::Next, "→", at);
                    if let Some(p) = self.player.as_mut() {
                        let d = p.player.jump(12, "→");
                        self.player_done(d, at);
                    }
                }
            }
            "list" => {
                to(self, 11);
                self.player_act(Control::Shots, "S", now);
            }
            "setup" => {
                to(self, 11);
                self.player_act(Control::Export, "X", now);
            }
            "running" | "done" => {
                let last = self.player.as_ref().map_or(0, |p| p.player.last());
                to(self, if state == "done" { last } else { 11 });
                let Some(p) = self.player.as_mut() else { return Err("--player: the player didn't open".into()) };
                let speed = p.player.speed_x();
                let play = Autoplay::new(&p.player.plan, speed, false);
                let out = export::video_path(&self.videos_dir, &p.piece, speed, &super::local_date(secs_now()));
                p.player.dialog = Some(Dialog::Shown);
                let made = (state == "done").then(|| Made { path: out.clone(), bytes: 5_200_000, seconds: play.length, frames: export::frames_for(&play), sound: false });
                if state == "done" {
                    p.player.auto = Auto::Ended;
                }
                self.exporting = Some(Exporting { job: None, speed, sound: false, out, play, made_up: Some(58), made });
                if state == "done" {
                    self.say("Export done: saved. O opens its folder.".into(), false);
                }
            }
            other => return Err(format!("--player takes idle, auto, paused, list, setup, running or done, not '{other}'")),
        }
        Ok(at)
    }
}

impl PlayerPane {
    /// A drawn frame waited for (shots), kept until the next frame puts it
    /// on the GPU.
    fn worker_put(&mut self, d: Drawn) {
        self.waiting = Some(d);
    }

    /// A drawn frame onto the GPU.
    fn worker_put_on(&mut self, gpu: &Gpu, d: Drawn) {
        let picture = gpu.picture(&[crate::text::Bitmap { w: d.w, h: d.h, data: d.rgba }]);
        self.picture = Some((d.want, d.w, d.h, picture));
        self.problem = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::explainer::sound::{FIRST_LEVEL, LEVEL_STEP};
    use crate::plex::Selection;
    use crate::scene::caps::{chord, test_scene};
    use winit::keyboard::SmolStr;

    /// The consilience fixture's sheet.
    fn sheet() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/explainers/consilience/consilience.json")
    }

    /// A library with a video page (the fixture's sheet) and the page
    /// steps 9 to 13 rest on, on the video page.
    pub(crate) fn scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
        let (mut scene, dir) = test_scene(&format!("player-{name}"), w, h);
        let video = format!("---\ntitle: \"Video: explain-consilience\"\nkind: work\nformat: video\npiece: explain-consilience\nsheet: {}\nparents:\n  - topic\n---\nThe explainer.\n", sheet().display());
        std::fs::write(dir.join("pages/video.md"), video).unwrap();
        std::fs::write(dir.join("pages/the-same-fossils-and-rock-belts-on-both-sides-of-the-south.md"), "---\ntitle: Fossils\nkind: claim\nlabel: DOCUMENTED\nparents:\n  - topic\n---\nThe fossils.\n").unwrap();
        scene.reload();
        scene.videos_dir = dir.join("videos");
        scene.go("video", Instant::now(), true);
        (scene, dir)
    }

    fn opened(name: &str) -> (Scene, delve::testdir::TestDir, Instant) {
        let (mut scene, dir) = scene(name, 2560.0, 1400.0);
        let now = Instant::now();
        assert!(scene.open_player(now), "{:?}", scene.said_text());
        (scene, dir, now)
    }

    fn key(name: &str) -> Key {
        chord(name).unwrap_or_else(|| panic!("{name} is a key")).key
    }

    fn press(scene: &mut Scene, name: &str, now: Instant) -> bool {
        scene.player_key(&key(name), false, false, now)
    }

    fn step(scene: &Scene) -> usize {
        scene.player.as_ref().unwrap().player.step
    }

    /// The scene's backend: the silent one (no audio library yet).
    fn silent(scene: &Scene) -> &crate::explainer::sound::Silent {
        let any: &dyn std::any::Any = &*scene.sound_out;
        any.downcast_ref().expect("the silent backend")
    }

    #[test]
    fn enter_on_a_video_page_plays_it_in_the_notes_place() {
        let (mut scene, dir) = scene("open", 2560.0, 1400.0);
        assert!(scene.playable_sheet().is_some());
        let moves = scene.bar_groups();
        assert!(moves.iter().flat_map(|g| g.buttons()).any(|b| b.keys == ["Enter"] && b.word == "play" && !b.dim), "Enter says play on a video page");
        let now = Instant::now();
        assert!(scene.open_player(now));
        let side = scene.layout.side.unwrap();
        assert_eq!(scene.layout.notes, side, "the frame has the whole side");
        assert!(scene.layout.head.is_none() && scene.layout.desk.is_none());
        // Its width follows the frame: 9:16 and 22 a side.
        let fh = plex::player_frame_h(side.h, PanelSize::of(1400.0));
        assert_eq!(side.w, (fh * 9.0 / 16.0).floor() + 44.0);
        let tags: Vec<String> = scene.bar_groups().iter().map(|g| g.tag.clone()).collect();
        assert_eq!(tags, ["STEP", "PLAY", "SOUND", "SHARE"]);
        // Every cap is a key the player takes.
        for b in scene.bar_groups().iter().flat_map(|g| g.buttons()) {
            assert!(chord(&b.keys[0]).is_some(), "{:?}", b.keys);
        }
        // Not a video page: nothing to play.
        scene.close_player(now);
        assert_eq!(scene.focus, "video", "back on the video page");
        scene.go("topic", now, true);
        assert!(scene.playable_sheet().is_none() && !scene.open_player(now));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_and_clicks_go_through_one_handler() {
        let (mut scene, dir, now) = opened("keys");
        assert_eq!(step(&scene), 0);
        assert!(press(&mut scene, "→", now));
        assert_eq!(step(&scene), 1);
        // A click on the frame's right half is the same as →; its left, ←.
        scene.player_click(Hit::Frame(true), now);
        assert_eq!(step(&scene), 2);
        scene.player_click(Hit::Frame(false), now);
        assert_eq!(step(&scene), 1);
        // A cap's chord is the key (Space, Page Down too).
        press(&mut scene, "Space", now);
        press(&mut scene, "Page Down", now);
        assert_eq!(step(&scene), 3);
        press(&mut scene, "End", now);
        assert_eq!(step(&scene), 25);
        // 1–7 jump to a shot's first step; 3 is step 9.
        scene.player_key(&Key::Character(SmolStr::new("3")), false, false, now);
        assert_eq!(step(&scene), 8);
        // The map follows the step's page.
        assert_eq!(scene.focus, "the-same-fossils-and-rock-belts-on-both-sides-of-the-south");
        assert!(scene.zoom.is_none(), "a cut, not a zoom");
        // < and > come as characters.
        press(&mut scene, ">", now);
        assert_eq!(scene.player.as_ref().unwrap().player.speed, 3);
        // Ctrl keys, Backspace and Home are the map's.
        assert!(!scene.player_key(&key("Home"), false, false, now));
        assert!(!scene.player_key(&key("Backspace"), false, false, now));
        assert!(!scene.player_key(&Key::Character(SmolStr::new("k")), true, false, now));
        // Anything else is the player's, and does nothing.
        assert!(press(&mut scene, "F2", now));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn autoplay_keeps_time_at_every_speed() {
        for (i, speed) in SPEEDS.iter().enumerate() {
            let (mut scene, dir, now) = opened(&format!("auto{i}"));
            scene.motion = true;
            scene.player.as_mut().unwrap().player.set_reduced(false, now);
            while scene.player.as_ref().unwrap().player.speed != i {
                let c = if scene.player.as_ref().unwrap().player.speed > i { "<" } else { ">" };
                press(&mut scene, c, now);
            }
            press(&mut scene, "A", now);
            let play = scene.player.as_ref().unwrap().player.play.clone();
            let one = Autoplay::new(&scene.player.as_ref().unwrap().player.plan, 1.0, false);
            // Moves and holds alike scale with the speed (holds never under 1.2 s).
            assert!(play.length <= one.length / speed + 1.2 * 26.0, "{speed}: {} vs {}", play.length, one.length);
            for k in [1usize, 5, 12, 25] {
                let at = now + Duration::from_secs_f64(play.start_of(k) + 0.01);
                scene.player_tick(at);
                assert_eq!(step(&scene), k, "{speed}× at step {}", k + 1);
                // Its hold, at this speed.
                let hold = scene.player.as_ref().unwrap().player.hold_of(k);
                assert!(hold >= time::HOLD_FLOOR - 1e-9);
            }
            assert_eq!(scene.export_state(), ExportState::default());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_step_key_pauses_autoplay_and_says_so() {
        let (mut scene, dir, now) = opened("pause");
        press(&mut scene, "A", now);
        assert!(scene.player.as_ref().unwrap().player.auto_on());
        assert_eq!(scene.player_lamp("A"), Some(super::super::panel::Lamp::On));
        // Speed and sound don't pause it.
        press(&mut scene, ">", now);
        press(&mut scene, "M", now);
        assert!(scene.player.as_ref().unwrap().player.auto_on());
        press(&mut scene, "→", now);
        let p = &scene.player.as_ref().unwrap().player;
        assert_eq!(p.auto, Auto::Paused("→".into()));
        assert_eq!(scene.said_text(), Some("Autoplay paused: you stepped (→). A plays on."));
        assert_eq!(scene.player_lamp("A"), Some(super::super::panel::Lamp::Held), "unlit, not gone");
        let words: Vec<String> = scene.bar_groups().iter().flat_map(|g| g.buttons()).map(|b| b.word.clone()).collect();
        assert!(words.contains(&"auto · paused".to_string()), "{words:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sound_is_off_at_open_and_its_level_is_kept() {
        let (mut scene, dir, now) = opened("sound");
        let p = &scene.player.as_ref().unwrap().player;
        assert!(!p.sound.on && p.sound.level == FIRST_LEVEL, "off, 20% ready");
        press(&mut scene, "↑", now);
        assert!(scene.said_text().is_some_and(|s| s.contains("sound is off: M")), "{:?}", scene.said_text());
        press(&mut scene, "M", now);
        press(&mut scene, "↑", now);
        press(&mut scene, "↑", now);
        assert_eq!(scene.player.as_ref().unwrap().player.sound.level, FIRST_LEVEL + 2 * LEVEL_STEP);
        assert!(scene.said_text().is_some_and(|s| s.contains("silent here")), "{:?}", scene.said_text());
        // The step sounds go to the backend at the level.
        press(&mut scene, "→", now);
        let played = silent(&scene).played.clone();
        assert!(played.iter().any(|(step, gain, _)| *step == 1 && (*gain - 0.3).abs() < 1e-6), "{played:?}");
        let kept = crate::settings::read(&scene.settings_file, &scene.pulse_file);
        assert_eq!(kept.volume, 30);
        // Closed and opened again: off, at 30%.
        scene.close_player(now);
        assert!(scene.open_player(now));
        let p = &scene.player.as_ref().unwrap().player;
        assert!(!p.sound.on && p.sound.level == 30);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_that_only_moves_names_the_words_still_on_screen() {
        let (scene, dir, _) = opened("words");
        let p = &scene.player.as_ref().unwrap().player;
        let moves: Vec<usize> = (0..p.steps()).filter(|i| p.said(*i).trim().is_empty()).collect();
        assert!(!moves.is_empty(), "the fixture has steps that only move");
        for i in moves {
            let (words, new) = p.step_words(i);
            assert!(!new && words.starts_with("a move"), "step {}: {words}", i + 1);
            let first_of_shot = i == 0 || p.plan.steps[i - 1].shot != p.plan.steps[i].shot;
            if !first_of_shot && !p.said(i - 1).trim().is_empty() {
                assert!(words.contains(p.said(i - 1).trim()), "step {}: {words}", i + 1);
            }
        }
        let (words, new) = p.step_words(0);
        assert!(new && words.starts_with('\u{201c}'), "{words}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_end_fades_then_stops_on_black() {
        let (mut scene, dir, now) = opened("fade");
        scene.motion = true;
        scene.player.as_mut().unwrap().player.set_reduced(false, now);
        press(&mut scene, "A", now);
        let p = &scene.player.as_ref().unwrap().player;
        let (play, closing) = (p.play.clone(), p.plan.closing());
        let fade_at = play.closing.expect("a closing stretch");
        assert!(play.in_closing(fade_at + 0.1) && !play.in_closing(fade_at - 0.1));
        // In the fade: the piece's own end, playing.
        let mid = now + Duration::from_secs_f64(fade_at + 0.3);
        scene.player_tick(mid);
        let t = scene.player.as_ref().unwrap().player.time_at(mid);
        assert!(t > closing.0 && t < closing.1, "{t} in {closing:?}");
        // After it: ended, still on its last frame, and said in words.
        let end = now + Duration::from_secs_f64(play.length + 0.1);
        scene.player_tick(end);
        let p = &scene.player.as_ref().unwrap().player;
        assert_eq!(p.auto, Auto::Ended);
        assert_eq!(p.time_at(end + Duration::from_secs(5)), closing.1);
        assert!(scene.said_text().is_some_and(|s| s.contains("faded out")));
        assert!(scene.player_wake(end + Duration::from_secs(5)).is_none(), "nothing moves after the end");
        // A plays from step 1.
        press(&mut scene, "A", end);
        assert_eq!(step(&scene), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_frames_and_length_follow_the_speed() {
        let (mut scene, dir, now) = opened("export");
        let plan = scene.player.as_ref().unwrap().player.plan.clone();
        for speed in SPEEDS {
            let play = Autoplay::new(&plan, speed, false);
            let n = export::frames_for(&play);
            assert_eq!(n, (play.length * export::FPS).round() as usize);
            // Every frame a 30th apart, but the last on the very end: the
            // closing fade's black, as the piece ends.
            assert_eq!(export::frame_wall(&play, 1, n), 1.0 / export::FPS);
            assert_eq!(export::frame_wall(&play, n - 1, n), play.length);
            assert_eq!(play.at(play.length).1, plan.closing().1, "{speed}×");
        }
        let a = Autoplay::new(&plan, 1.0, false).length;
        let b = Autoplay::new(&plan, 1.5, false).length;
        assert!(b < a && b > a / 1.5 - 1e-9, "1.5× is shorter, holds keep their floor: {a} {b}");
        // The file: piece, speed, date; numbered when taken.
        std::fs::create_dir_all(&scene.videos_dir).unwrap();
        let first = export::video_path(&scene.videos_dir, "explain-consilience", 1.5, "2026-11-29");
        assert_eq!(first.file_name().unwrap(), "explain-consilience-1.5x-2026-11-29.mp4");
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(export::video_path(&scene.videos_dir, "explain-consilience", 1.5, "2026-11-29").file_name().unwrap(), "explain-consilience-1.5x-2026-11-29-2.mp4");
        // The set-up takes the player's speed and sound; < > M change it.
        press(&mut scene, "X", now);
        assert!(matches!(scene.player.as_ref().unwrap().player.dialog, Some(Dialog::Setup { speed: 2, sound: false })));
        press(&mut scene, ">", now);
        press(&mut scene, "M", now);
        assert!(matches!(scene.player.as_ref().unwrap().player.dialog, Some(Dialog::Setup { speed: 3, sound: true })));
        assert_eq!(scene.player.as_ref().unwrap().player.speed, 2, "the player's own speed stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dim_caps_say_why() {
        let (mut scene, dir, now) = opened("dim");
        let dim = |scene: &Scene, k: &str| scene.bar_groups().iter().flat_map(|g| g.buttons()).find(|b| b.keys[0] == k).map(|b| b.dim).unwrap();
        assert!(dim(&scene, "←") && !dim(&scene, "→"));
        assert!(dim(&scene, "↓") && dim(&scene, "↑"), "sound off");
        press(&mut scene, "←", now);
        assert_eq!(scene.said_text(), Some("back ←: at the first step"));
        press(&mut scene, "End", now);
        assert!(dim(&scene, "→") && dim(&scene, "End"));
        press(&mut scene, "End", now);
        assert_eq!(scene.said_text(), Some("last End: already there"));
        for _ in 0..3 {
            press(&mut scene, "<", now);
        }
        assert!(dim(&scene, "<"));
        assert_eq!(scene.said_text(), Some("slower <: slowest is 0.5×"));
        // One export at a time (a made-up one running).
        let play = Autoplay::new(&scene.player.as_ref().unwrap().player.plan, 1.0, false);
        scene.exporting = Some(Exporting { job: None, speed: 1.0, sound: false, out: dir.join("v.mp4"), play, made_up: Some(58), made: None });
        assert!(dim(&scene, "X"));
        assert_eq!(scene.player.as_ref().unwrap().player.refused(Control::Export, scene.export_state()).as_deref(), Some("one at a time · 58%"));
        let words = scene.exporting.as_ref().unwrap().progress_words(26);
        assert!(words.starts_with("58% · step ") && words.contains(" of 26 · ") && words.ends_with(" left"), "{words}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn esc_closes_the_box_first_then_the_player() {
        let (mut scene, dir, now) = opened("esc");
        press(&mut scene, "→", now);
        press(&mut scene, "S", now);
        press(&mut scene, "X", now);
        let p = &scene.player.as_ref().unwrap().player;
        assert!(p.list.is_some() && p.dialog.is_some());
        press(&mut scene, "Esc", now);
        let p = &scene.player.as_ref().unwrap().player;
        assert!(p.dialog.is_none() && p.list.is_some(), "the dialog first");
        // ↓ in the list chooses a shot; Enter goes to it.
        press(&mut scene, "↓", now);
        press(&mut scene, "Enter", now);
        assert_eq!(step(&scene), 4, "shot 2 starts at step 5");
        assert!(scene.player.as_ref().unwrap().player.list.is_none());
        press(&mut scene, "S", now);
        press(&mut scene, "Esc", now);
        assert!(scene.player.as_ref().unwrap().player.list.is_none(), "then the list");
        press(&mut scene, "Esc", now);
        assert!(scene.player.is_none(), "then the player");
        assert_eq!(scene.focus, "video");
        assert_eq!(scene.selection, Selection::Center);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn other_panes_close_the_player() {
        let (mut scene, dir, _) = opened("panes");
        scene.toggle_chat();
        assert!(scene.player.is_none() && scene.chat.is_some());
        scene.toggle_chat();
        assert!(scene.open_player(Instant::now()));
        assert!(scene.toggle_settings());
        assert!(scene.player.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_strip_keeps_next_shots_auto_sound_and_export() {
        let mut groups = {
            let (scene, dir, _) = opened("drop");
            let g = scene.bar_groups();
            let _ = std::fs::remove_dir_all(&dir);
            g
        };
        while super::super::bar::drop_one(&mut groups) {}
        let left: Vec<String> = groups.iter().flat_map(|g| g.buttons()).map(|b| b.keys[0].clone()).collect();
        assert_eq!(left, ["→", "S", "A", "M", "X"]);
    }

    #[test]
    fn modified_keys_that_change_the_map_stay_with_the_player() {
        let (mut scene, dir, now) = opened("mods");
        let held = |scene: &mut Scene, name: &str, ctrl: bool, alt: bool| scene.player_key(&key(name), ctrl, alt, now);
        // Held: they'd arm a delete, accept, or open the add box.
        assert!(held(&mut scene, "Del", true, false) && held(&mut scene, "Del", false, true));
        assert!(held(&mut scene, "Enter", true, false) && held(&mut scene, "Enter", false, true));
        assert!(held(&mut scene, "↑", true, false) && held(&mut scene, "Z", true, false));
        // Passed on: find and the boxes.
        assert!(!held(&mut scene, "K", true, false));
        assert!(scene.player.is_some());
        // Opening again while it's open does nothing (no restart at step 1).
        press(&mut scene, "→", now);
        assert!(!scene.open_player(now));
        assert_eq!(step(&scene), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_piece_name_never_leaves_the_videos_folder() {
        let dir = std::path::Path::new("/v/Delve");
        for (piece, file) in [("explain-consilience", "explain-consilience-1x-d.mp4"), ("../../Desktop/x", "Desktop-x-1x-d.mp4"), ("ep/one", "ep-one-1x-d.mp4"), ("...", "explainer-1x-d.mp4"), (".hidden", "hidden-1x-d.mp4")] {
            let p = export::video_path(dir, piece, 1.0, "d");
            assert_eq!(p.parent(), Some(dir), "{piece}");
            assert_eq!(p.file_name().unwrap(), file, "{piece}");
        }
    }

    #[test]
    fn a_sheet_that_isnt_9_16_is_refused_in_words() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/explainers/consilience/consilience.json");
        let mut sheet = crate::explainer::sheet::Sheet::load(&path).unwrap();
        assert!(export::check_shape(&sheet).is_ok());
        sheet.height = sheet.width;
        let why = export::check_shape(&sheet).unwrap_err();
        assert!(why.contains("9:16"), "{why}");
    }
}
