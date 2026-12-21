//! Delve's settings: the ripple on the die's dots, its
//! strength, the idle pulse (the same switch as P), the window's style
//! (Nov 27 2026; Ctrl+Shift+S, `looks/`), the cost shown, the explainer
//! player's sound level and speed, and the two text sizes (Nov 29 2026;
//! UI and reading, `scene/sizes.rs`).
//!
//! They're kept in one plain text file, `$XDG_STATE_HOME/delve/settings`
//! (or `~/.local/state/delve/settings`), one `name: value` line each:
//!
//! ```text
//! animations: on
//! transitions: on
//! hover-motion: on
//! signals-traces: on
//! rolling-counters: on
//! blinks-pulses: on
//! ripple: ripple
//! strength: faint
//! idle-pulse: on
//! style: default
//! theme: obsidian-dark
//! connectors: theme
//! cost: on
//! explainer-volume: 20
//! explainer-speed: 1
//! ui-size: 100
//! reading-size: 100
//! agent-pages: folded
//! folded: none
//! line: line
//! page-window: off
//! ```
//!
//! `line: local` is LOCAL (Nov 30 2026, Ctrl+Shift+O, `scene/line.rs`):
//! nothing that calls a paid model starts from the window. `page-window:
//! on` opens the page window at the start (Dec 2 2026, Ctrl+Shift+P,
//! `scene/page_window.rs`); an older Delve skips the line. `theme:` is a
//! theme file's name (Nov 30 2026, `themes.rs`; an unknown one falls back to
//! `obsidian-dark`, or the active look's built-in theme). A change is saved
//! field by field (`save`): the file
//! is read again and only the lines that changed are written, so two
//! windows changing different settings keep both.
//!
//! This file is the one source of truth. A missing or unreadable file, a
//! missing line or a value it doesn't know falls back to that setting's
//! default (a retired style's word too: Silicon rig, Nov 30 2026). The idle pulse's default is what the old `pulse` file says
//! (kept beside it before this file existed), so the user's choice carries
//! over; that file is read, never written, from now on.

use std::path::{Path, PathBuf};

const EXPLAINER_SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
const EXPLAINER_FIRST_LEVEL: u8 = 20;
const EXPLAINER_LEVEL_STEP: u8 = 5;
const EXPLAINER_LEVEL_MIN: u8 = 5;
const EXPLAINER_LEVEL_MAX: u8 = 100;
const EXPLAINER_SPEED_ONE: usize = 2;

fn trim_speed(speed: f64) -> String {
    let s = format!("{speed:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The ripple's style on the die's dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Style {
    Off,
    /// A ring spreads out from the pointer as it moves.
    #[default]
    Ripple,
    /// Dots near the pointer lift, then settle.
    Wake,
    /// Both, each softer.
    Both,
}

impl Style {
    pub const ALL: [Style; 4] = [Style::Off, Style::Ripple, Style::Wake, Style::Both];

    pub fn word(self) -> &'static str {
        match self {
            Style::Off => "off",
            Style::Ripple => "ripple",
            Style::Wake => "wake",
            Style::Both => "both",
        }
    }

    /// Rings spread from the pointer.
    pub fn rings(self) -> bool {
        matches!(self, Style::Ripple | Style::Both)
    }

    /// Dots near the pointer lift.
    pub fn wake(self) -> bool {
        matches!(self, Style::Wake | Style::Both)
    }
}

/// How strong the ripple is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Strength {
    #[default]
    Faint,
    Medium,
    Strong,
}

impl Strength {
    pub const ALL: [Strength; 3] = [Strength::Faint, Strength::Medium, Strength::Strong];

    pub fn word(self) -> &'static str {
        match self {
            Strength::Faint => "faint",
            Strength::Medium => "medium",
            Strength::Strong => "strong",
        }
    }

    /// What every lift is multiplied by.
    pub fn k(self) -> f32 {
        match self {
            // Much fainter than the mock (twice: "not
            // even close to subtle enough").
            Strength::Faint => 0.2,
            Strength::Medium => 0.4,
            Strength::Strong => 0.7,
        }
    }
}

/// Optional override for connector routing (`connectors:` in settings).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ConnectorsSetting {
    /// Follow the active theme file's `[shape].connectors`.
    #[default]
    Theme,
    /// Force curved connectors.
    Curved,
    /// Force orthogonal connectors.
    Orthogonal,
}

impl ConnectorsSetting {
    pub const ALL: [ConnectorsSetting; 3] = [ConnectorsSetting::Theme, ConnectorsSetting::Curved, ConnectorsSetting::Orthogonal];

    pub fn word(self) -> &'static str {
        match self {
            ConnectorsSetting::Theme => "theme",
            ConnectorsSetting::Curved => "curved",
            ConnectorsSetting::Orthogonal => "orthogonal",
        }
    }

    pub fn override_connectors(self) -> Option<crate::looks::Connectors> {
        match self {
            ConnectorsSetting::Theme => None,
            ConnectorsSetting::Curved => Some(crate::looks::Connectors::Curved),
            ConnectorsSetting::Orthogonal => Some(crate::looks::Connectors::Orthogonal),
        }
    }
}

/// Every setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Master switch for every animation in Delve (`animations: on|off`).
    /// Off turns off every animation at once (keeping individual category
    /// choices for when it's back on); on respects the desktop setting and
    /// each category below.
    pub animations: bool,
    /// Page zoom, view swaps (lineage/timeline and lineage layer fade),
    /// arrival ring, came-from glow, trail slide and overflow nudge
    /// (`transitions: on|off`).
    pub transitions: bool,
    /// Selection glide, card/source hover fades, bar preview fades, preview
    /// pane fade, Find/lens fades, cap lifts, tap sink and LINE/LOCAL knob
    /// slide (`hover-motion: on|off`).
    pub hover_motion: bool,
    /// Bar button signal pulses, trace draw-in, debrief connects draw-in,
    /// guide outline draw-in, relabel morph, review confirm fill, fold cell
    /// light and hot-bus warm-up (`signals-traces: on|off`).
    pub signals_traces: bool,
    /// Rolling digit drums and status/header lines rolling in on change
    /// (`rolling-counters: on|off`).
    pub rolling_counters: bool,
    /// Blinking lights (running register bit, NEW badge, sync lamp) and
    /// moving dashes along traces while an agent runs
    /// (`blinks-pulses: on|off`).
    pub blinks_pulses: bool,
    pub ripple: Style,
    pub strength: Strength,
    pub idle_pulse: bool,
    /// The whole window's look (the palette, dark or light, is kept beside
    /// it in its own file).
    pub style: crate::looks::Style,
    /// The estimated model cost shown (Nov 27 2026, `cost.rs`): the top
    /// bar, run cards, the run log, the debrief and the chat. Off hides
    /// every figure; the ledger is still written.
    pub cost: bool,
    /// The explainer player's sound level, in percent of the prototype's
    /// (Nov 28 2026): 20 until the user sets one. Sound itself is off every
    /// time Delve opens, so on/off is never kept.
    pub volume: u8,
    /// The explainer player's speed, as an index into `time::SPEEDS` (1×
    /// until the user picks one).
    pub speed: usize,
    /// The UI's text size, in percent (Nov 29 2026, `SIZES`): the bars,
    /// the cards, the hub, the side panel, the bottom panel, menus and
    /// boxes, with the boxes that hold them.
    pub ui_size: u16,
    /// Reading text's size, in percent: the notes, the preview's text,
    /// the chat, the debrief and the run log.
    pub reading_size: u16,
    /// Every agent page shown (Nov 29 2026, `scene/fold.rs`): false, the
    /// default, folds unaccepted agent pages on buses of more than 9 into
    /// one "+14 FROM AGENTS" cell. A, or the settings' Agent pages row.
    pub agent_pages: bool,
    /// The side column's sections folded to their title line (the user, Nov
    /// 29 2026; `folded: buses, board`): HEALTH's four and What's running.
    /// All open by default, so Delve draws as before.
    pub folded: Folded,
    /// LOCAL (`line: local`, Ctrl+Shift+O): nothing that
    /// calls a paid model starts from the window. LINE (false) by default.
    /// Kept, so a restart doesn't quietly go back on LINE.
    pub local: bool,
    /// The theme (Nov 30 2026, `themes.rs`): a theme file's name, picked in
    /// the settings' Theme row. Its light or dark pair is shown when the
    /// kept palette asks for it (Ctrl+Shift+T). `obsidian-dark` by
    /// default; a name no theme has falls back to it, with a warning.
    pub theme: &'static str,
    /// Optional override for connector routing (`connectors: theme | curved | orthogonal`).
    /// `Theme` (default) follows the active theme file's `[shape].connectors`.
    pub connectors: ConnectorsSetting,
    /// The page window (`page-window: on`, Ctrl+Shift+P):
    /// the side panel in a second window. Off by default (and in an older
    /// file), so Delve opens as before.
    pub page_window: bool,
}

/// A side-column section that folds to its title line by a click on its
/// title (or Tab to it, then Space).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// HEALTH's 5 biggest buses, likely duplicates, orphans and pages per topic.
    Buses,
    Dupes,
    Orphans,
    Topics,
    /// What's running, on the board.
    Board,
}

impl Fold {
    pub const ALL: [Fold; 5] = [Fold::Buses, Fold::Dupes, Fold::Orphans, Fold::Topics, Fold::Board];

    /// Its word in the settings file.
    pub fn word(self) -> &'static str {
        match self {
            Fold::Buses => "buses",
            Fold::Dupes => "dupes",
            Fold::Orphans => "orphans",
            Fold::Topics => "topics",
            Fold::Board => "board",
        }
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// Which sections are folded. Empty (all open) by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Folded(u8);

impl Folded {
    pub fn is(self, fold: Fold) -> bool {
        self.0 & fold.bit() != 0
    }

    pub fn set(&mut self, fold: Fold, folded: bool) {
        if folded {
            self.0 |= fold.bit();
        } else {
            self.0 &= !fold.bit();
        }
    }

    /// `none`, or the folded sections' words, in order, comma-separated.
    pub fn words(self) -> String {
        let words: Vec<&str> = Fold::ALL.into_iter().filter(|f| self.is(*f)).map(Fold::word).collect();
        if words.is_empty() { "none".into() } else { words.join(", ") }
    }

    /// `none`, or words from `Fold::word` split by commas or spaces. None
    /// when a word isn't one of them (the line falls back whole).
    pub fn parse(value: &str) -> Option<Folded> {
        let mut out = Folded::default();
        for word in value.split([',', ' ']).map(str::trim).filter(|w| !w.is_empty()) {
            if word.eq_ignore_ascii_case("none") {
                continue;
            }
            let fold = Fold::ALL.into_iter().find(|f| f.word().eq_ignore_ascii_case(word))?;
            out.set(fold, true);
        }
        Some(out)
    }
}

/// The text sizes there are, in percent: 80 to 160 in steps of 10.
pub const SIZES: [u16; 9] = [80, 90, 100, 110, 120, 130, 140, 150, 160];
/// Each size's default: as Delve drew before there were sizes.
pub const SIZE_DEFAULT: u16 = 100;

/// "120", "120%" or " 120 % " → 120, when it's one of `SIZES`.
pub fn parse_size(value: &str) -> Option<u16> {
    let value = value.trim();
    let n = value.strip_suffix('%').unwrap_or(value).trim().parse::<u16>().ok()?;
    SIZES.contains(&n).then_some(n)
}

impl Default for Settings {
    /// Ripple, faint (the user is sensitive to motion that keeps going), the
    /// idle pulse on, Default (Deep Obsidian), and the cost shown; the player at 20%, 1×;
    /// both text sizes 100%; agent pages folded on long buses.
    fn default() -> Self {
        Settings {
            animations: true,
            transitions: true,
            hover_motion: true,
            signals_traces: true,
            rolling_counters: true,
            blinks_pulses: true,
            ripple: Style::Ripple,
            strength: Strength::Faint,
            idle_pulse: true,
            style: crate::looks::Style::Default,
            cost: true,
            volume: EXPLAINER_FIRST_LEVEL,
            speed: EXPLAINER_SPEED_ONE,
            ui_size: SIZE_DEFAULT,
            reading_size: SIZE_DEFAULT,
            agent_pages: false,
            folded: Folded::default(),
            local: false,
            theme: crate::themes::DEFAULT,
            connectors: ConnectorsSetting::Theme,
            page_window: false,
        }
    }
}

fn find<T: Copy>(all: &[T], word: &str, of: impl Fn(T) -> &'static str) -> Option<T> {
    all.iter().copied().find(|v| of(*v) == word)
}

fn parse_on_off(value: &str, fallback: bool) -> bool {
    match value {
        "on" => true,
        "off" => false,
        _ => fallback,
    }
}

impl Settings {
    /// Reads `text`; anything missing or unknown is `fallback`'s.
    pub fn parse(text: &str, fallback: Settings) -> Settings {
        let mut out = fallback;
        for line in text.lines() {
            let Some((name, value)) = line.split_once(':') else { continue };
            let value = value.trim().to_ascii_lowercase();
            match name.trim() {
                "animations" => out.animations = parse_on_off(&value, fallback.animations),
                "transitions" => out.transitions = parse_on_off(&value, fallback.transitions),
                "hover-motion" => out.hover_motion = parse_on_off(&value, fallback.hover_motion),
                "signals-traces" => out.signals_traces = parse_on_off(&value, fallback.signals_traces),
                "rolling-counters" => out.rolling_counters = parse_on_off(&value, fallback.rolling_counters),
                "blinks-pulses" => out.blinks_pulses = parse_on_off(&value, fallback.blinks_pulses),
                "ripple" => out.ripple = find(&Style::ALL, &value, Style::word).unwrap_or(fallback.ripple),
                "strength" => out.strength = find(&Strength::ALL, &value, Strength::word).unwrap_or(fallback.strength),
                "idle-pulse" => {
                    out.idle_pulse = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => fallback.idle_pulse,
                    }
                }
                "style" => out.style = crate::looks::Style::parse(&value).unwrap_or(fallback.style),
                "cost" => {
                    out.cost = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => fallback.cost,
                    }
                }
                "explainer-volume" => {
                    out.volume = value.trim_end_matches('%').parse::<u8>().ok().filter(|v| (EXPLAINER_LEVEL_MIN..=EXPLAINER_LEVEL_MAX).contains(v) && v % EXPLAINER_LEVEL_STEP == 0).unwrap_or(fallback.volume)
                }
                "explainer-speed" => {
                    let speeds = EXPLAINER_SPEEDS;
                    out.speed = value.trim_end_matches(['x', '×']).parse::<f64>().ok().and_then(|v| speeds.iter().position(|s| *s == v)).unwrap_or(fallback.speed)
                }
                "ui-size" => out.ui_size = parse_size(&value).unwrap_or(fallback.ui_size),
                "reading-size" => out.reading_size = parse_size(&value).unwrap_or(fallback.reading_size),
                "agent-pages" => {
                    out.agent_pages = match value.as_str() {
                        "shown" => true,
                        "folded" => false,
                        _ => fallback.agent_pages,
                    }
                }
                "folded" => out.folded = Folded::parse(&value).unwrap_or(fallback.folded),
                "line" => {
                    out.local = match value.as_str() {
                        "local" => true,
                        "line" => false,
                        _ => fallback.local,
                    }
                }
                // Any name: whether a theme has it is known only once the
                // themes are read (the scene falls back, with a warning).
                "theme" if !value.is_empty() => out.theme = crate::themes::intern(&value),
                "connectors" => out.connectors = find(&ConnectorsSetting::ALL, &value, ConnectorsSetting::word).unwrap_or(fallback.connectors),
                "page-window" => {
                    out.page_window = match value.as_str() {
                        "on" => true,
                        "off" => false,
                        _ => fallback.page_window,
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Each setting's line in the file, in order: its name and its value.
    pub fn lines(&self) -> Vec<(&'static str, String)> {
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        let speed = EXPLAINER_SPEEDS[self.speed.min(EXPLAINER_SPEEDS.len() - 1)];
        vec![
            ("animations", on(self.animations)),
            ("transitions", on(self.transitions)),
            ("hover-motion", on(self.hover_motion)),
            ("signals-traces", on(self.signals_traces)),
            ("rolling-counters", on(self.rolling_counters)),
            ("blinks-pulses", on(self.blinks_pulses)),
            ("ripple", self.ripple.word().into()),
            ("strength", self.strength.word().into()),
            ("idle-pulse", on(self.idle_pulse)),
            ("style", self.style.word().into()),
            ("theme", self.theme.into()),
            ("connectors", self.connectors.word().into()),
            ("cost", on(self.cost)),
            ("explainer-volume", self.volume.to_string()),
            ("explainer-speed", trim_speed(speed)),
            ("ui-size", self.ui_size.to_string()),
            ("reading-size", self.reading_size.to_string()),
            ("agent-pages", if self.agent_pages { "shown" } else { "folded" }.into()),
            ("folded", self.folded.words()),
            ("line", if self.local { "local" } else { "line" }.into()),
            ("page-window", on(self.page_window)),
        ]
    }

    /// The file's text.
    pub fn text(&self) -> String {
        self.lines().into_iter().map(|(name, value)| format!("{name}: {value}\n")).collect()
    }
}

/// Where the settings are kept: beside the palette and the old pulse file.
pub fn settings_file() -> PathBuf {
    crate::theme::state_file().with_file_name("settings")
}

/// The settings in `path`. Missing or unreadable: the defaults, with the
/// idle pulse as the old `pulse` file (`old_pulse`) says.
pub fn read(path: &Path, old_pulse: &Path) -> Settings {
    let fallback = Settings { idle_pulse: crate::motion::read_pulse(old_pulse), ..Settings::default() };
    match std::fs::read_to_string(path) {
        Ok(text) => Settings::parse(&text, fallback),
        Err(_) => fallback,
    }
}

/// Keeps the settings for next time.
pub fn write(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    replace(path, &settings.text())
}

/// Writes `text` beside `path` and renames it over, so another window
/// reading at that moment sees the old file or the new, never half of one.
fn replace(path: &Path, text: &str) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let next = path.with_file_name(format!(".{name}.{}.new", std::process::id()));
    std::fs::write(&next, text).map_err(|e| {
        let _ = std::fs::remove_file(&next);
        format!("can't write {}: {e}", path.display())
    })?;
    std::fs::rename(&next, path).map_err(|e| {
        let _ = std::fs::remove_file(&next);
        format!("can't write {}: {e}", path.display())
    })
}

/// Keeps what changed from `before` (what this window last read or kept)
/// to `after`, field by field (Nov 30 2026): the file is read again and
/// only the changed fields' lines are replaced (or added), so every other
/// line stays as it is on disk, another window's changes and lines Delve
/// doesn't know included. With no file yet, the whole file is written.
pub fn save(path: &Path, before: &Settings, after: &Settings) -> Result<(), String> {
    // Only a file not there yet is written whole; one that can't be read
    // is left as it is.
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return write(path, after),
        Err(e) => return Err(format!("can't read {}: {e}", path.display())),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    for ((name, was), (_, now)) in before.lines().into_iter().zip(after.lines()) {
        if was == now {
            continue;
        }
        // (Every line of that name: the last one read wins.)
        let line = format!("{name}: {now}");
        let mut found = false;
        for l in lines.iter_mut().filter(|l| l.split_once(':').is_some_and(|(n, _)| n.trim() == name)) {
            *l = line.clone();
            found = true;
        }
        if !found {
            lines.push(line);
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    replace(path, &out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> delve::testdir::TestDir {
        delve::testdir::TestDir::unmade(&format!("settings-{name}"))
    }

    #[test]
    fn they_go_round_and_come_back_the_same() {
        let dir = folder("round");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        for ripple in Style::ALL {
            for strength in Strength::ALL {
                for idle_pulse in [true, false] {
                    let s = Settings { ripple, strength, idle_pulse, ..Settings::default() };
                    write(&path, &s).unwrap();
                    assert_eq!(read(&path, &pulse), s);
                }
            }
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "animations: on\ntransitions: on\nhover-motion: on\nsignals-traces: on\nrolling-counters: on\nblinks-pulses: on\nripple: both\nstrength: strong\nidle-pulse: off\nstyle: default\ntheme: obsidian-dark\nconnectors: theme\ncost: on\nexplainer-volume: 20\nexplainer-speed: 1\nui-size: 100\nreading-size: 100\nagent-pages: folded\nfolded: none\nline: line\npage-window: off\n");
        // Agent pages, shown and folded again; an older file (no line), or
        // a word it doesn't know: folded.
        for agent_pages in [true, false] {
            let s = Settings { agent_pages, ..Settings::default() };
            write(&path, &s).unwrap();
            assert_eq!(read(&path, &pulse), s);
        }
        assert!(Settings::parse("agent-pages: Shown\n", Settings::default()).agent_pages);
        assert!(!Settings::parse("agent-pages: some\n", Settings::default()).agent_pages);
        assert!(!Settings::parse("ripple: wake\n", Settings::default()).agent_pages);
        // The cost row, off and back.
        for cost in [false, true] {
            let s = Settings { cost, ..Settings::default() };
            write(&path, &s).unwrap();
            assert_eq!(read(&path, &pulse), s);
        }
        assert!(Settings::parse("cost: maybe\n", Settings::default()).cost, "unknown: on");
        assert!(!Settings::parse("cost: OFF\n", Settings::default()).cost);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_style_is_kept_and_read_back() {
        let dir = folder("style");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        for style in crate::looks::Style::ALL {
            let s = Settings { style, ripple: Style::Wake, ..Settings::default() };
            write(&path, &s).unwrap();
            assert_eq!(read(&path, &pulse), s, "{style:?}");
        }
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("style: living-garden\ntheme: obsidian-dark\nconnectors: theme\ncost: on\nexplainer-volume: 20\nexplainer-speed: 1\nui-size: 100\nreading-size: 100\nagent-pages: folded\nfolded: none\nline: line\npage-window: off\n"));
        // (An older file, a retired style or one it doesn't know: below.)
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The page window (Dec 2 2026): `page-window: on` reads as on; a file
    /// without the line reads as off; saving writes the line without
    /// dropping the others.
    #[test]
    fn the_page_window_is_kept_and_off_by_default() {
        assert!(Settings::parse("page-window: on\n", Settings::default()).page_window, "on reads as on");
        assert!(!Settings::parse("ripple: wake\nline: local\n", Settings::default()).page_window, "no line: off");
        assert!(!Settings::parse("page-window: off\n", Settings { page_window: true, ..Settings::default() }).page_window, "off reads as off");
        let dir = folder("page-window");
        let path = dir.join("delve/settings");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = "ripple: wake\nline: local\nsomething-newer: kept\n";
        std::fs::write(&path, old).unwrap();
        let before = Settings::parse(old, Settings::default());
        save(&path, &before, &Settings { page_window: true, ..before }).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{old}page-window: on\n"), "the line added, the others kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// LINE / LOCAL (Nov 30 2026): LOCAL is kept and read back, so a
    /// restart doesn't quietly go back on LINE; missing or unknown is LINE.
    #[test]
    fn local_is_kept_and_read_back_and_line_is_the_default() {
        let dir = folder("line");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        assert!(!Settings::default().local, "LINE by default");
        let s = Settings { local: true, ..Settings::default() };
        write(&path, &s).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("\nline: local\n"));
        assert_eq!(read(&path, &pulse), s, "LOCAL read back");
        write(&path, &Settings::default()).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("\nline: line\n"));
        assert!(!read(&path, &pulse).local, "LINE read back");
        assert!(Settings::parse("line: LOCAL\n", Settings::default()).local);
        assert!(!Settings::parse("ripple: wake\n", Settings::default()).local, "an older file: LINE");
        assert!(!Settings::parse("line: maybe\n", Settings::default()).local, "unknown: LINE");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The theme (Nov 30 2026): kept by name and read back; an older file
    /// (no line) is the default, obsidian-dark.
    #[test]
    fn the_theme_is_kept_by_name() {
        let dir = folder("theme");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        assert_eq!(Settings::default().theme, "obsidian-dark");
        let s = Settings { theme: "green-bench", ..Settings::default() };
        write(&path, &s).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("\ntheme: green-bench\n"));
        assert_eq!(read(&path, &pulse), s);
        assert_eq!(Settings::parse("theme: Green-Bench \n", Settings::default()).theme, "green-bench", "names in any case");
        assert_eq!(Settings::parse("ripple: wake\n", Settings::default()).theme, "obsidian-dark", "an older file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Settings saved field by field (Nov 30 2026): two windows each keep
    /// their own change, and neither puts back the other's old value (a
    /// second window on LINE wrote LINE over LOCAL, found by the chips
    /// build). Lines Delve doesn't know stay as they are.
    #[test]
    fn two_copies_saving_different_fields_keep_both() {
        let dir = folder("two");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        write(&path, &Settings::default()).unwrap();
        std::fs::write(&path, format!("{}future-setting: kept\n", std::fs::read_to_string(&path).unwrap())).unwrap();
        // Two windows read the same file.
        let (one, two) = (read(&path, &pulse), read(&path, &pulse));
        // One goes LOCAL; the other then picks a theme.
        save(&path, &one, &Settings { local: true, ..one }).unwrap();
        save(&path, &two, &Settings { theme: "green-bench", ..two }).unwrap();
        let kept = read(&path, &pulse);
        assert!(kept.local, "the first window's LOCAL stays");
        assert_eq!(kept.theme, "green-bench", "the second window's theme");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nfuture-setting: kept\n"), "an unknown line stays: {text}");
        assert_eq!(text.matches("line:").count(), 1, "one line each: {text}");
        // Nothing there yet: the whole file is written.
        let _ = std::fs::remove_file(&path);
        save(&path, &Settings::default(), &Settings { local: true, ..Settings::default() }).unwrap();
        assert_eq!(read(&path, &pulse), Settings { local: true, ..Settings::default() });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_means_ripple_faint_and_the_pulse_on() {
        let dir = folder("missing");
        let s = read(&dir.join("delve/settings"), &dir.join("delve/pulse"));
        assert_eq!(s, Settings { animations: true, transitions: true, hover_motion: true, signals_traces: true, rolling_counters: true, blinks_pulses: true, ripple: Style::Ripple, strength: Strength::Faint, idle_pulse: true, style: crate::looks::Style::Default, cost: true, volume: 20, speed: 2, ui_size: 100, reading_size: 100, agent_pages: false, folded: Folded::default(), local: false, theme: "obsidian-dark", connectors: ConnectorsSetting::Theme, page_window: false });
        // A folder where the file should be can't be read: the defaults too.
        std::fs::create_dir_all(dir.join("delve/settings")).unwrap();
        assert_eq!(read(&dir.join("delve/settings"), &dir.join("delve/pulse")), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_value_falls_back_to_its_default_alone() {
        let d = Settings::default();
        let s = Settings::parse("ripple: swirl\nstrength: strong\nidle-pulse: maybe\n", d);
        assert_eq!(s, Settings { ripple: Style::Ripple, strength: Strength::Strong, ..d });
        let s = Settings::parse("ripple: Wake\nstrength: loud\nnonsense\ncolour: red\n", d);
        assert_eq!(s, Settings { ripple: Style::Wake, strength: Strength::Faint, ..d });
        assert_eq!(Settings::parse("", d), d);
    }

    #[test]
    fn the_old_pulse_file_carries_over() {
        let dir = folder("old");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        crate::motion::write_pulse(&pulse, false).unwrap();
        assert!(!read(&path, &pulse).idle_pulse, "no settings yet: the old file's off");
        // A settings file without the line still takes it from the old file.
        std::fs::write(&path, "ripple: wake\n").unwrap();
        let s = read(&path, &pulse);
        assert_eq!((s.ripple, s.idle_pulse), (Style::Wake, false));
        // Once the settings say, they win.
        write(&path, &Settings { idle_pulse: true, ..s }).unwrap();
        assert!(read(&path, &pulse).idle_pulse);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_strengths_match_defaults() {
        assert_eq!(Strength::ALL.map(Strength::k), [0.2, 0.4, 0.7]);
        assert!(Style::Both.rings() && Style::Both.wake() && !Style::Off.rings() && !Style::Off.wake());
        assert!(Style::Ripple.rings() && !Style::Ripple.wake() && Style::Wake.wake() && !Style::Wake.rings());
    }

    /// Retired or unknown styles fall back to the default style (Default).
    #[test]
    fn retired_and_unknown_styles_open_in_default() {
        for word in ["silicon", "machine", "oscilloscope", "bakelite", "plaid", "Bakelite"] {
            let s = Settings::parse(&format!("style: {word}\n"), Settings::default());
            assert_eq!(s.style, crate::looks::Style::Default, "style: {word}");
        }
        assert_eq!(Settings::parse("style: silicon-rig\n", Settings::default()).style, crate::looks::Style::SiliconRig);
    }

    #[test]
    fn the_default_style_is_default_look() {
        assert_eq!(Settings::default().style, crate::looks::Style::Default);
        assert_eq!(Settings::parse("ripple: wake\n", Settings::default()).style, crate::looks::Style::Default, "an older file with no style line");
    }

    #[test]
    fn the_text_sizes_are_kept_and_read_back() {
        let dir = folder("sizes");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        for ui_size in SIZES {
            for reading_size in [80, 100, 160] {
                let s = Settings { ui_size, reading_size, ..Settings::default() };
                write(&path, &s).unwrap();
                assert_eq!(read(&path, &pulse), s, "{ui_size} {reading_size}");
            }
        }
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("explainer-speed: 1\nui-size: 160\nreading-size: 160\nagent-pages: folded\nfolded: none\nline: line\npage-window: off\n"));
        // An older file (no size lines): both 100%.
        let s = Settings::parse("ripple: wake\nstyle: bakelite\n", Settings::default());
        assert_eq!((s.ui_size, s.reading_size), (100, 100));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// each section's fold is kept in settings and
    /// survives a restart; all open by default (so Delve draws as before).
    #[test]
    fn folded_sections_are_kept_and_all_open_by_default() {
        let dir = folder("folded");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        // All open by default, and in an older file with no line.
        assert!(Fold::ALL.iter().all(|f| !Settings::default().folded.is(*f)), "all open by default");
        assert_eq!(Settings::parse("ripple: wake\n", Settings::default()).folded, Folded::default());
        // Each section alone, and all of them, written and read back.
        for fold in Fold::ALL {
            let mut folded = Folded::default();
            folded.set(fold, true);
            let s = Settings { folded, ..Settings::default() };
            write(&path, &s).unwrap();
            assert_eq!(read(&path, &pulse), s, "{fold:?}");
            assert!(std::fs::read_to_string(&path).unwrap().ends_with(&format!("folded: {}\nline: line\npage-window: off\n", fold.word())));
        }
        let mut all = Folded::default();
        for fold in Fold::ALL {
            all.set(fold, true);
        }
        let s = Settings { folded: all, ..Settings::default() };
        write(&path, &s).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("folded: buses, dupes, orphans, topics, board\nline: line\npage-window: off\n"));
        assert_eq!(read(&path, &pulse), s);
        // Opened again: off the line.
        all.set(Fold::Dupes, false);
        assert_eq!(all.words(), "buses, orphans, topics, board");
        // A word it doesn't know: the line falls back (all open).
        assert_eq!(Settings::parse("folded: buses, stuff\n", Settings::default()).folded, Folded::default());
        assert!(Settings::parse("folded: Board\n", Settings::default()).folded.is(Fold::Board));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_size_takes_a_step_of_ten_from_80_to_160() {
        assert_eq!(SIZES.first(), Some(&80));
        assert_eq!(SIZES.last(), Some(&160));
        assert!(SIZES.windows(2).all(|w| w[1] - w[0] == 10));
        assert_eq!(parse_size("120"), Some(120));
        assert_eq!(parse_size(" 90% "), Some(90));
        assert_eq!(parse_size("150 %"), Some(150));
        // Off the steps, out of range, or not a number: none (the default).
        for bad in ["115", "70", "170", "0", "", "big", "-100", "1e2", "100.0"] {
            assert_eq!(parse_size(bad), None, "{bad:?}");
        }
        let d = Settings::default();
        let s = Settings::parse("ui-size: 125\nreading-size: huge\n", d);
        assert_eq!((s.ui_size, s.reading_size), (100, 100), "a bad value: 100%");
        let s = Settings::parse("ui-size: 80%\nreading-size: 140\n", d);
        assert_eq!((s.ui_size, s.reading_size), (80, 140));
        assert_eq!(Settings { ui_size: 110, ..d }, Settings::parse("ui-size: 110\n", d), "the rest untouched");
    }

    #[test]
    fn default_look_and_theme_are_deep_obsidian() {
        assert_eq!(crate::looks::Style::default(), crate::looks::Style::Default);
        assert_eq!(crate::themes::DEFAULT, "obsidian-dark");
        let fresh = Settings::default();
        assert_eq!(fresh.style, crate::looks::Style::Default);
        assert_eq!(fresh.theme, "obsidian-dark");
    }

    #[test]
    fn existing_silicon_rig_settings_stay_intact() {
        let text = "ripple: ripple\nstrength: faint\nidle-pulse: on\nstyle: silicon-rig\ntheme: silicon-rig-dark\ncost: on\nui-size: 120\nreading-size: 100\n";
        let loaded = Settings::parse(text, Settings::default());
        assert_eq!(loaded.style, crate::looks::Style::SiliconRig);
        assert_eq!(loaded.theme, "silicon-rig-dark");
        assert_eq!(loaded.ui_size, 120);
        assert_eq!(loaded.connectors, ConnectorsSetting::Theme, "missing connectors: falls back to Theme");
        assert_eq!(Settings::parse("connectors: zigzag\n", Settings::default()).connectors, ConnectorsSetting::Theme, "unknown connectors: falls back to Theme");
    }

    #[test]
    fn connectors_setting_round_trips_and_saves_field_by_field() {
        let dir = folder("connectors");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        for connectors in ConnectorsSetting::ALL {
            let s = Settings { connectors, ..Settings::default() };
            write(&path, &s).unwrap();
            assert_eq!(read(&path, &pulse), s, "{connectors:?}");
            assert!(std::fs::read_to_string(&path).unwrap().contains(&format!("\nconnectors: {}\n", connectors.word())));
        }
        assert_eq!(Settings::parse("connectors: CURVED\n", Settings::default()).connectors, ConnectorsSetting::Curved);
        assert_eq!(Settings::parse("connectors: Orthogonal\n", Settings::default()).connectors, ConnectorsSetting::Orthogonal);
        assert_eq!(Settings::parse("connectors: theme\n", Settings::default()).connectors, ConnectorsSetting::Theme);
        // Field-by-field save keeps unrelated lines untouched (including an existing Silicon rig file).
        let old = "ripple: wake\nstyle: silicon-rig\ntheme: silicon-rig-dark\n";
        std::fs::write(&path, old).unwrap();
        let before = Settings::parse(old, Settings::default());
        let after = Settings { connectors: ConnectorsSetting::Orthogonal, ..before };
        save(&path, &before, &after).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{old}connectors: orthogonal\n"));
        let back = Settings { connectors: ConnectorsSetting::Theme, ..after };
        save(&path, &after, &back).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{old}connectors: theme\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn animation_settings_default_on_round_trip_and_preserve_other_lines() {
        let dir = folder("animations");
        let (path, pulse) = (dir.join("delve/settings"), dir.join("delve/pulse"));
        let d = Settings::default();
        assert!(d.animations && d.transitions && d.hover_motion && d.signals_traces && d.rolling_counters && d.blinks_pulses, "all animation toggles default on");
        // An older settings file without animation lines keeps them all on.
        let older = Settings::parse("ripple: wake\nstyle: default\n", d);
        assert!(older.animations && older.transitions && older.hover_motion && older.signals_traces && older.rolling_counters && older.blinks_pulses);
        // Each animation setting round-trips off and on through write/read.
        let all_off = Settings {
            animations: false,
            transitions: false,
            hover_motion: false,
            signals_traces: false,
            rolling_counters: false,
            blinks_pulses: false,
            ..d
        };
        write(&path, &all_off).unwrap();
        assert_eq!(read(&path, &pulse), all_off);
        let text = std::fs::read_to_string(&path).unwrap();
        for line in [
            "animations: off\n",
            "transitions: off\n",
            "hover-motion: off\n",
            "signals-traces: off\n",
            "rolling-counters: off\n",
            "blinks-pulses: off\n",
        ] {
            assert!(text.contains(line), "missing {line:?} in:\n{text}");
        }
        // Unknown values fall back per field without affecting valid neighbours.
        let bad = Settings::parse(
            "animations: maybe\ntransitions: OFF\nhover-motion: nope\nsignals-traces: Off\nrolling-counters: off\nblinks-pulses: 2\n",
            d,
        );
        assert!(bad.animations && !bad.transitions && bad.hover_motion && !bad.signals_traces && !bad.rolling_counters && bad.blinks_pulses);
        // Field-by-field save writes only changed lines and leaves existing/unknown lines alone.
        let old = "ripple: wake\nfuture-setting: kept\n";
        std::fs::write(&path, old).unwrap();
        let before = Settings::parse(old, d);
        let after = Settings { transitions: false, blinks_pulses: false, ..before };
        save(&path, &before, &after).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{old}transitions: off\nblinks-pulses: off\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
