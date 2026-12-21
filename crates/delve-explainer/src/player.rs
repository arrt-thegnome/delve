//! The step player's state (wave 3; direction A, decision log Nov 28 2026):
//! which step, arriving or held, autoplay and its speed, the sound, the
//! shot list and the export dialog's phase, and the words for every state.
//! No window and no GPU here: `scene/player_pane.rs` draws it, sends it keys
//! and clicks (one handler, `act`), and moves the map. Time comes in as
//! `Instant`s so tests can drive it.
//!
//! - **Stepping:** → (Space, Page Down) arrives at the next step: its moves
//!   play once, at the player's speed, then it holds. ← (Page Up) goes back
//!   and shows the step finished. R replays. 1–7 and End jump (a cut).
//!   Reduced motion cuts every time.
//! - **Autoplay** (A): `time::Autoplay` at the speed; each step's moves,
//!   then its reading hold. After the last step it plays the closing fade
//!   and stops on black ("auto · ended"). Any step key or click pauses it
//!   ("auto · paused"); speed, sound, shots and export don't.
//! - **Speed** (< >): 0.5× to 2×, moves and holds alike (holds never under
//!   1.2 s).
//! - **Sound** (M, ↓ ↑): `sound::Level`; a step's sounds play as it arrives.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::sheet::Sheet;
use super::sound::{Backend, Clip, Level};
use super::synth::Synth;
use super::time::{self, Autoplay, Plan, SPEEDS};

/// Every control, in the banks' order (STEP, PLAY, SOUND, SHARE).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Back,
    Next,
    Replay,
    Shots,
    Last,
    Auto,
    Slower,
    Faster,
    Sound,
    Quieter,
    Louder,
    Export,
    Close,
}

impl Control {
    pub const ALL: [Control; 13] = [
        Control::Back,
        Control::Next,
        Control::Replay,
        Control::Shots,
        Control::Last,
        Control::Auto,
        Control::Slower,
        Control::Faster,
        Control::Sound,
        Control::Quieter,
        Control::Louder,
        Control::Export,
        Control::Close,
    ];

    /// Its word on the cap when nothing changes it.
    pub fn word(self) -> &'static str {
        match self {
            Control::Back => "back",
            Control::Next => "next",
            Control::Replay => "replay",
            Control::Shots => "shots",
            Control::Last => "last",
            Control::Auto => "auto",
            Control::Slower => "slower",
            Control::Faster => "faster",
            Control::Sound => "sound",
            Control::Quieter => "quieter",
            Control::Louder => "louder",
            Control::Export => "export",
            Control::Close => "close",
        }
    }

    /// Its keys, as the caps show and send them (the first is the cap's).
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Control::Back => &["←", "Page Up"],
            Control::Next => &["→", "Space", "Page Down"],
            Control::Replay => &["R"],
            Control::Shots => &["S"],
            Control::Last => &["End"],
            Control::Auto => &["A"],
            Control::Slower => &["<"],
            Control::Faster => &[">"],
            Control::Sound => &["M"],
            Control::Quieter => &["↓"],
            Control::Louder => &["↑"],
            Control::Export => &["X"],
            Control::Close => &["Esc"],
        }
    }

    /// A step key: it takes over from autoplay (pauses it).
    pub fn steps(self) -> bool {
        matches!(self, Control::Back | Control::Next | Control::Replay | Control::Last)
    }
}

/// Autoplay's state.
#[derive(Debug, Clone, PartialEq)]
pub enum Auto {
    Off,
    /// Playing: `wall` seconds into `Autoplay` at `since`.
    On { since: Instant, wall: f64 },
    /// A step key took over: which key (its face), in words.
    Paused(String),
    /// It played to the end (the closing fade); black until a step key.
    Ended,
}

/// The frame showing, apart from autoplay.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    /// The step's held (finished) frame.
    Held,
    /// Arriving since then: its moves play once at `speed`.
    Arriving(Instant, f64),
    /// After autoplay's closing fade: its last frame (black).
    Black,
}

/// The export dialog's phase, as the player shows it (the job itself is
/// the scene's, so it outlives the player).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    /// Before the start: Enter starts, < > M change it, Esc cancels.
    Setup { speed: usize, sound: bool },
    /// Running or done, shown: Esc hides it.
    Shown,
}

/// What the scene must do after a control.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Done {
    /// For the panel's screen (and an error flag).
    pub said: Option<(String, bool)>,
    /// The step changed: the map goes to its page.
    pub moved: bool,
    /// Esc with nothing open: back to the notes.
    pub close: bool,
    /// Enter in the dialog's set-up: the speed and sound to export with.
    pub export: Option<(f64, bool)>,
}

/// An export as the player needs to know it: (running, percent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportState {
    pub running: bool,
    pub percent: u8,
    pub done: bool,
}

pub struct Player {
    pub path: PathBuf,
    pub sheet: Sheet,
    pub plan: Plan,
    pub synth: Synth,
    pub step: usize,
    shown: Shown,
    pub auto: Auto,
    pub speed: usize,
    /// The autoplay timing at the current speed (motion on).
    pub play: Autoplay,
    pub sound: Level,
    /// The shot list (S): open, with its chosen row (a shot).
    pub list: Option<usize>,
    pub dialog: Option<Dialog>,
    /// Reduced motion (Delve's own setting): every step cuts.
    pub reduced: bool,
}

/// The default speed: 1×.
pub const SPEED_ONE: usize = 2;

impl Player {
    /// Loads the sheet; the player starts at step 1, held, autoplay off.
    pub fn open(path: &Path, speed: usize, level: u8, reduced: bool) -> Result<Player, String> {
        let sheet = Sheet::load(path)?;
        if sheet.steps.is_empty() {
            return Err(format!("{} has no steps to play", path.display()));
        }
        super::export::check_shape(&sheet)?;
        let plan = Plan::new(&sheet);
        let stepped = plan.step_sheet(&sheet);
        let synth = Synth::new(&stepped, &plan);
        let speed = speed.min(SPEEDS.len() - 1);
        let play = Autoplay::new(&plan, SPEEDS[speed], reduced);
        Ok(Player { path: path.to_path_buf(), sheet, plan, synth, step: 0, shown: Shown::Held, auto: Auto::Off, speed, play, sound: Level::at_open(level), list: None, dialog: None, reduced })
    }

    pub fn steps(&self) -> usize {
        self.plan.steps.len()
    }

    pub fn last(&self) -> usize {
        self.steps() - 1
    }

    pub fn speed_x(&self) -> f64 {
        SPEEDS[self.speed]
    }

    /// Autoplay's whole length at the current speed ("1:35").
    pub fn total(&self) -> f64 {
        self.play.length
    }

    /// Step `i`'s hold at the current speed.
    pub fn hold_of(&self, i: usize) -> f64 {
        (self.plan.steps[i].read / self.speed_x()).max(time::HOLD_FLOOR)
    }

    pub fn auto_on(&self) -> bool {
        matches!(self.auto, Auto::On { .. })
    }

    fn auto_wall(&self, now: Instant) -> Option<f64> {
        match self.auto {
            Auto::On { since, wall } => Some(wall + now.saturating_duration_since(since).as_secs_f64()),
            _ => None,
        }
    }

    // ---- the frame ----

    /// The step time to draw now.
    pub fn time_at(&self, now: Instant) -> f64 {
        if let Some(w) = self.auto_wall(now) {
            return self.play.at(w).1;
        }
        match self.shown {
            Shown::Held => self.plan.held(self.step),
            Shown::Black => self.plan.closing().1,
            Shown::Arriving(at, speed) => self.plan.arriving_at(self.step, now.saturating_duration_since(at).as_secs_f64(), speed, self.reduced),
        }
    }

    /// Frames are due until this time (a move or the closing fade
    /// playing), or at it (the next autoplay change); None: still.
    pub fn next_change(&self, now: Instant) -> Option<Change> {
        if let Some(w) = self.auto_wall(now) {
            let s = self.play.stretches.iter().rev().find(|s| w >= s.wall).copied();
            return match s {
                Some(s) if s.t1 > s.t0 && w < s.wall + s.len => Some(Change::Moving),
                Some(s) => {
                    // Holding: the words change once a second, and the next stretch starts.
                    let next = (s.wall + s.len - w).max(0.0);
                    Some(Change::At(next.min(1.0 - w.fract().min(0.999))))
                }
                None => Some(Change::Moving),
            };
        }
        match self.shown {
            Shown::Arriving(at, speed) if !self.reduced => {
                let left = self.plan.moves(self.step) / speed - now.saturating_duration_since(at).as_secs_f64();
                (left > -0.05).then_some(Change::Moving)
            }
            _ => None,
        }
    }

    /// Moves autoplay on: the step it's reached (the map follows), the
    /// sounds of a step it just arrived at, and its end.
    pub fn tick(&mut self, now: Instant, backend: &mut dyn Backend) -> Done {
        let mut done = Done::default();
        let Some(w) = self.auto_wall(now) else { return done };
        if w >= self.play.length {
            self.auto = Auto::Ended;
            // The map follows even when the end came in one jump (the
            // window hidden, autoplay running on).
            done.moved = self.step != self.last();
            self.step = self.last();
            self.shown = Shown::Black;
            done.said = Some(("Autoplay ended: the piece faded out. A plays from step 1.".into(), false));
            return done;
        }
        let (i, _) = self.play.at(w);
        if i != self.step {
            self.step = i;
            done.moved = true;
            self.sound_for(i, backend);
        }
        done
    }

    fn sound_for(&self, i: usize, backend: &mut dyn Backend) {
        if self.sound.on {
            let clip = self.synth.step_clip(i, self.speed_x());
            if !clip.is_empty() {
                backend.play(Clip { samples: Arc::new(clip), gain: self.sound.gain(), step: i });
            }
        }
    }

    fn arrive(&mut self, i: usize, now: Instant, backend: &mut dyn Backend) {
        self.step = i;
        self.shown = if self.reduced { Shown::Held } else { Shown::Arriving(now, self.speed_x()) };
        self.sound_for(i, backend);
    }

    fn cut(&mut self, i: usize) {
        self.step = i;
        self.shown = Shown::Held;
    }

    // ---- dim, not hidden ----

    /// Why a control can't act now (its words under the cap), or None.
    pub fn refused(&self, c: Control, export: ExportState) -> Option<String> {
        let at_end = self.step == self.last() && !matches!(self.shown, Shown::Black);
        let why = match c {
            Control::Back if self.step == 0 => "at the first step",
            Control::Next if self.step == self.last() => "at the last step",
            Control::Last if at_end => "already there",
            Control::Slower if self.speed == 0 => "slowest is 0.5×",
            Control::Faster if self.speed == SPEEDS.len() - 1 => "fastest is 2×",
            Control::Quieter => return self.sound.quieter_refused().map(str::to_string),
            Control::Louder => return self.sound.louder_refused().map(str::to_string),
            Control::Export if export.running => return Some(format!("one at a time · {}%", export.percent)),
            _ => return None,
        };
        Some(why.into())
    }

    // ---- the one handler ----

    /// A control, from its key or its cap (the same path). `key` is the
    /// key's face, for the paused words ("you stepped (→)").
    pub fn act(&mut self, c: Control, key: &str, now: Instant, export: ExportState, backend: &mut dyn Backend) -> Done {
        let mut done = Done::default();
        // In the dialog's set-up, < > and M change it; Esc cancels.
        if let Some(Dialog::Setup { speed, sound }) = self.dialog {
            match c {
                Control::Slower | Control::Faster => {
                    let to = if c == Control::Slower { speed.saturating_sub(1) } else { (speed + 1).min(SPEEDS.len() - 1) };
                    if to == speed {
                        done.said = Some((format!("{} {}: {}", c.word(), key, if c == Control::Slower { "slowest is 0.5×" } else { "fastest is 2×" }), false));
                    } else {
                        self.dialog = Some(Dialog::Setup { speed: to, sound });
                        done.said = Some((format!("Export at {}", time::speed_words(SPEEDS[to])), false));
                    }
                    return done;
                }
                Control::Sound => {
                    self.dialog = Some(Dialog::Setup { speed, sound: !sound });
                    done.said = Some((if sound { "Export: video only, no sound track".into() } else { "Export: sound on, evened to −14 LUFS".into() }, false));
                    return done;
                }
                Control::Close => {
                    self.dialog = None;
                    done.said = Some(("Export called off; nothing was made.".into(), false));
                    return done;
                }
                _ => {}
            }
        }
        if let Some(why) = self.refused(c, export) {
            done.said = Some((format!("{} {}: {}", c.word(), key, why), false));
            return done;
        }
        // A step key takes over from autoplay.
        if c.steps() && self.auto_on() {
            self.auto = Auto::Paused(key.to_string());
            done.said = Some((format!("Autoplay paused: you stepped ({key}). A plays on."), false));
        }
        let before = self.step;
        match c {
            Control::Next => self.arrive(self.step + 1, now, backend),
            Control::Back => self.cut(self.step - 1),
            Control::Replay => {
                let i = if matches!(self.shown, Shown::Black) { self.last() } else { self.step };
                self.arrive(i, now, backend)
            }
            Control::Last => self.cut(self.last()),
            Control::Shots => self.list = if self.list.is_some() { None } else { Some(self.plan.steps[self.step].shot) },
            Control::Auto => {
                match self.auto {
                    Auto::On { .. } => {
                        self.auto = Auto::Off;
                        self.cut(self.step);
                        done.said = Some((format!("Autoplay off at step {}. A plays on.", self.step + 1), false));
                    }
                    _ => {
                        let from = if matches!(self.auto, Auto::Ended) || self.step == self.last() { 0 } else { self.step };
                        // From the start of this step (its moves play again).
                        self.auto = Auto::On { since: now, wall: self.play.start_of(from) };
                        self.step = from;
                        self.shown = Shown::Held;
                        self.sound_for(from, backend);
                        done.said = Some((format!("Autoplay on at {} from step {} · {} in all", time::speed_words(self.speed_x()), from + 1, time::mmss(self.total())), false));
                    }
                }
            }
            Control::Slower | Control::Faster => {
                let to = if c == Control::Slower { self.speed - 1 } else { self.speed + 1 };
                self.set_speed(to, now);
                done.said = Some((format!("Speed {} · {} in all", time::speed_words(self.speed_x()), time::mmss(self.total())), false));
            }
            Control::Sound => {
                self.sound.toggle();
                if !self.sound.on {
                    backend.stop();
                }
                done.said = Some((self.sound_words(backend), false));
            }
            Control::Quieter | Control::Louder => {
                if c == Control::Quieter {
                    self.sound.quieter();
                } else {
                    self.sound.louder();
                }
                done.said = Some((self.sound_words(backend), false));
            }
            Control::Export => {
                // While one runs, X shows it; otherwise a new one's set-up
                // (the last one's done line stays in Just changed).
                if export.running {
                    self.dialog = Some(Dialog::Shown);
                } else {
                    self.dialog = Some(Dialog::Setup { speed: self.speed, sound: self.sound.on });
                }
            }
            Control::Close => {
                // Esc: the list or the dialog first, then the player.
                if self.dialog.is_some() {
                    self.dialog = None;
                    if export.running {
                        done.said = Some((format!("Export hidden; it keeps going ({}%). X shows it.", export.percent), false));
                    }
                } else if self.list.is_some() {
                    self.list = None;
                } else {
                    done.close = true;
                }
            }
        }
        done.moved = self.step != before;
        done
    }

    /// A jump to step `i` (1–7, a row in the shot list, a click on a step):
    /// a cut, and it pauses autoplay like a step key.
    pub fn jump(&mut self, i: usize, key: &str) -> Done {
        let mut done = Done::default();
        let i = i.min(self.last());
        if self.auto_on() {
            self.auto = Auto::Paused(key.to_string());
            done.said = Some((format!("Autoplay paused: you stepped ({key}). A plays on."), false));
        }
        done.moved = i != self.step;
        self.cut(i);
        done
    }

    /// The first step of shot `k` (from 0).
    pub fn shot_start(&self, k: usize) -> Option<usize> {
        self.plan.steps.iter().position(|s| s.shot == k)
    }

    /// Enter in the set-up: the export's speed and sound; the dialog stays,
    /// showing its progress.
    pub fn start_export(&mut self) -> Option<(f64, bool)> {
        match self.dialog {
            Some(Dialog::Setup { speed, sound }) => {
                self.dialog = Some(Dialog::Shown);
                Some((SPEEDS[speed], sound))
            }
            _ => None,
        }
    }

    fn set_speed(&mut self, to: usize, now: Instant) {
        let old = self.speed_x();
        let into = self.auto_wall(now).map(|w| (w - self.play.start_of(self.step)).max(0.0));
        self.speed = to.min(SPEEDS.len() - 1);
        self.play = Autoplay::new(&self.plan, self.speed_x(), self.reduced);
        if let Some(into) = into {
            // Keep the place in this step, at the new pace.
            self.auto = Auto::On { since: now, wall: self.play.start_of(self.step) + into * old / self.speed_x() };
        }
    }

    pub fn set_reduced(&mut self, reduced: bool, now: Instant) {
        if reduced != self.reduced {
            self.reduced = reduced;
            let s = self.speed;
            self.set_speed(s, now);
            if reduced && matches!(self.shown, Shown::Arriving(..)) {
                self.shown = Shown::Held;
            }
        }
    }

    // ---- words ----

    /// The cap's word, with its state ("auto · paused", "sound 20%").
    pub fn cap_word(&self, c: Control, export: ExportState) -> String {
        match c {
            Control::Auto => match &self.auto {
                Auto::On { .. } => "auto on".into(),
                Auto::Paused(_) => "auto · paused".into(),
                Auto::Ended => "auto · ended".into(),
                Auto::Off => "auto off".into(),
            },
            Control::Sound => {
                if self.sound.on {
                    format!("sound {}%", self.sound.level)
                } else {
                    "sound off".into()
                }
            }
            Control::Shots => if self.list.is_some() { "shots ▾".into() } else { "shots".into() },
            Control::Export if export.running => format!("export {}%", export.percent),
            _ => c.word().into(),
        }
    }

    /// The autoplay line on the screen.
    pub fn auto_line(&self, now: Instant) -> String {
        match &self.auto {
            Auto::On { .. } => {
                let w = self.auto_wall(now).unwrap_or(0.0);
                if self.play.in_closing(w) {
                    return format!("AUTO {} · the closing fade", time::speed_words(self.speed_x()));
                }
                let next = self.play.stretches.iter().find(|s| s.step > self.step).map_or(self.play.closing.unwrap_or(self.play.length), |s| s.wall);
                let left = (next - w).max(0.0).ceil() as u64;
                format!("AUTO {} · step {} holds {:.1} s · next in {left} s", time::speed_words(self.speed_x()), self.step + 1, self.hold_of(self.step))
            }
            Auto::Paused(key) => format!("Autoplay paused: you stepped ({key}). A plays on."),
            Auto::Ended => "Autoplay ended: the piece faded out. A plays from step 1.".into(),
            Auto::Off => format!("Autoplay off · A plays at {} ({} in all)", time::speed_words(self.speed_x()), time::mmss(self.total())),
        }
    }

    pub fn sound_words(&self, backend: &dyn Backend) -> String {
        let speakers = backend.silent_why().map_or(String::new(), |why| format!(" ({why})"));
        if self.sound.on {
            format!("Sound on at {}% · ↓ ↑ change it, M mutes{speakers}", self.sound.level)
        } else {
            format!("Sound off (as every time Delve opens) · M turns it on at {}%", self.sound.level)
        }
    }

    // ---- what a step says ----

    /// The words step `i` brings on screen, joined.
    pub fn said(&self, i: usize) -> String {
        let step = &self.sheet.steps[i];
        let mut out = Vec::new();
        for (si, cue) in &step.cues {
            for item in self.sheet.shots[*si].text.iter().filter(|t| t.at.cue == *cue) {
                out.push(item.text.clone());
            }
        }
        out.join(" ")
    }

    /// What to write for step `i`: its own new words, or, for a step that
    /// only moves, "a move" with the words its shot still shows from an
    /// earlier step (so the line under the frame matches the frame).
    pub fn step_words(&self, i: usize) -> (String, bool) {
        let own = self.said(i);
        if !own.trim().is_empty() {
            return (format!("\u{201c}{}\u{201d}", own.trim()), true);
        }
        let shot = self.plan.steps[i].shot;
        let earlier = (0..i).rev().take_while(|j| self.plan.steps[*j].shot == shot).map(|j| self.said(j)).find(|s| !s.trim().is_empty());
        match earlier {
            Some(s) => (format!("a move · on screen: \u{201c}{}\u{201d}", s.trim()), false),
            None => ("a move, no words".to_string(), false),
        }
    }

    /// A shot's name: its first words (its caption), else its id.
    pub fn shot_title(&self, k: usize) -> String {
        let shot = &self.sheet.shots[k];
        shot.text.first().map_or_else(|| shot.id.clone(), |t| t.text.clone())
    }

    /// Shot `k`'s steps (from 0), first and last.
    pub fn shot_range(&self, k: usize) -> Option<(usize, usize)> {
        let a = self.plan.steps.iter().position(|s| s.shot == k)?;
        let b = self.plan.steps.iter().rposition(|s| s.shot == k)?;
        Some((a, b))
    }

    pub fn shots(&self) -> usize {
        self.sheet.shots.len()
    }
}

/// How soon a frame is due.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Something moves: every frame.
    Moving,
    /// Still, until this many seconds from now.
    At(f64),
}
