//! `delve shot`: a view drawn to a PNG on the GPU, with no window, and
//! `--batch`, many shots in one process (refactor 3a, Dec 3 2026: out of
//! `main.rs`). A shot's flags are read here (`ShotOptions::flag`), apart
//! from the headless commands' (`cli/mod.rs`): a new shot flag touches
//! only this file.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::cli::{agent_may, parse, read_only_may, Options};
use crate::gpu::{self, Gpu};
use crate::plex::{Group, Selection};
use crate::scene::{self, Find, Mode, Scene};
use crate::write::Role;
use crate::{clock, graph, settings, text, theme, themes};

mod batch;
mod edit;
mod health_scans;
mod theme_flag;
#[cfg(feature = "shot-harness")]
mod welcome;
use edit::shot_edit;
use theme_flag::shot_theme;
#[cfg(feature = "shot-harness")]
use welcome::shot_welcome;

/// What `delve shot` draws: its own flags, apart from the CLI's. The
/// library (`--dir`), the centre (`--focus`) and `--select` are the
/// command line's, shared with other commands (`cli::Options`).
pub struct ShotOptions {
    /// The PNG to write (`delve shot FILE.png`).
    pub out: Option<PathBuf>,
    pub from: Option<String>,
    pub at: u64,
    /// `delve shot --unfold SIDE`: that bus's fold of agent pages opened.
    pub unfold: Option<String>,
    pub find: Option<String>,
    /// `shot --pin ID` (repeatable): pin pages in memory for empty `Ctrl+K` shots.
    pub pins: Vec<String>,
    /// `shot --commands QUERY`: open Command Palette with `QUERY` (suffix `:end` scrolls to bottom row).
    pub commands: Option<String>,
    pub size: (u32, u32),
    pub scale: f32,
    /// `shot --add child:TEXT` or `shot --rename TEXT`: draw that box.
    pub add: Option<String>,
    pub rename: Option<String>,
    /// `shot --ask TEXT`: the `?` box; `--agent TEXT`: the `/` box.
    pub ask: Option<String>,
    pub agent: Option<String>,
    /// `shot --card expand-running|expand-done|ask-running|ask-done|agent-running`
    /// (more than once for more): a made-up card on the board, nothing run.
    pub cards: Vec<String>,
    /// `shot --from A --focus B --out --at MS`: zooming back out of B to A.
    pub zoom_out: bool,
    /// `shot --climb STEPS`: the scale bar's moves before drawing, by
    /// comma: `up` (−), `down` (+), or a tick's number (Library 0).
    pub climb: Option<String>,
    /// `shot --bar up|down|N`: the scale bar's part under the pointer.
    pub bar: Option<String>,
    /// `shot --hold ID`: draw with ID held (its chip); `--drop` opens the
    /// drop's add box too.
    pub hold: Option<String>,
    pub drop: bool,
    /// `shot --edit LINE:COL` (or `end`): the centre's text being written,
    /// the cursor there; `--type TEXT` types at it; `--edit-find QUERY` opens
    /// the in-note find bar with `QUERY`; `--input-select A:B` selects char range `A..B` in the active single-line input.
    pub edit: Option<String>,
    pub edit_find: Option<String>,
    pub typing: Option<String>,
    pub input_select: Option<(usize, usize)>,
    /// `shot --select-note`: highlight a sample text selection in Reading, Debrief, or Chat.
    #[cfg(feature = "shot-harness")]
    pub select_note: bool,
    /// `shot --demo [--kind WHAT] [--long]`, `--lens WORD`, `--lenses`,
    /// `--review`: the window side's new marks, boxes and lens.
    pub demo: bool,
    pub kind: Option<String>,
    pub long: bool,
    pub lens: Option<String>,
    pub lenses: bool,
    pub review: bool,
    /// `shot --changed`: made-up changes on the panel's screen (nothing written).
    pub changed: bool,
    /// `shot --question`: Ctrl+/ refused on a hunch, position or work.
    pub question: bool,
    /// `shot --palette dark|light`: a shot is dark unless asked, whatever
    /// the window keeps.
    pub palette: theme::Palette,
    /// `--palette` was given at all (even `dark`), so other commands refuse it.
    pub palette_given: bool,
    /// `shot --swatches`: every colour and contrast check, not a view.
    pub swatches: bool,
    /// `shot --shapes`: the renderer's test card.
    pub shapes: bool,
    /// `shot --fills`: the gradient fills' test card.
    pub fills: bool,
    /// `shot --motion NAME --at MS`: one moment of a motion (`Scene::pretend_motion`).
    pub motion: Option<String>,
    /// `shot --chat STATE`: the Navigator chat in a made-up state.
    pub chat: Option<String>,
    /// `shot --expand`: the Expand box (Ctrl+Shift+E).
    pub expand_box: bool,
    /// `shot --pick`: the open box's model list.
    pub pick: bool,
    /// `shot --notes-keys WHAT`: the notes with the keys (Tab), a link,
    /// a source, a lit source, a source's `↗ web` or `↗ copy`, or a file (a
    /// chip or a picture) outlined; `end`: scrolled to the last line.
    pub notes_keys: Option<String>,
    /// `shot --deck`: the full key deck open (the Keys button), not the slim bar.
    pub deck: bool,
    /// `shot --pictures-held`: pictures in the text undecoded, boxes drawn.
    #[cfg(feature = "shot-harness")]
    pub pictures_held: bool,
    /// `shot --garden-copper`: Living Garden's Copper Herbarium trial in
    /// place of Early Growth, for this shot only (`scene/garden.rs`).
    #[cfg(feature = "shot-harness")]
    pub garden_copper: bool,
    /// `shot --menu WHAT`: the right-click menu open on a card, the hub, a
    /// card with its label list, or a sibling.
    pub menu: Option<String>,
    /// `shot --answer WHAT`: a made-up finished card with its answer open
    /// in the side panel (agent, expand or failed).
    pub answer: Option<String>,
    /// `shot --runs open|board`: made-up runs, the run log open or only the
    /// board's DONE row.
    pub runs: Option<String>,
    /// `shot --debrief STOP`: a made-up debrief, open at STOP.
    pub debrief: Option<String>,
    /// `shot --debrief STOP --reply`: R pressed there, a made-up exchange
    /// in the chat with the debrief loaded.
    pub reply: bool,
    /// `shot --guide CHAPTER[:rules|:list|:STEP]`: the guide open at a
    /// chapter (debrief, labels, map-key), in Rules, its chapter list, or
    /// at step STEP (from 1) of its walkthrough.
    pub guide: Option<String>,
    /// `shot --pointer X,Y`: where the pointer is (the ripple's motions).
    pub pointer: Option<(f32, f32)>,
    /// `shot --pointer cap:LABEL` (or `cap:top:LABEL`): the pointer on that
    /// key cap on the bottom (or top) bar, lifted.
    pub pointer_cap: Option<String>,
    /// `shot --press`: the mouse held down where the pointer is (a cap sinks).
    pub press: bool,
    /// `shot --settings`: the settings pane open.
    pub settings: bool,
    /// `shot --studio theme|layout|toml|controls|sheet|export[:conflict|:controls|:toml|:end]`: Studio open.
    pub studio: Option<String>,
    /// `shot --props open|end|source|long`: inline Properties metadata & source editor open.
    #[cfg(feature = "shot-harness")]
    pub props: Option<String>,
    /// `shot --page-mode none|N|last|props|text|write|find:WORDS`: page mode
    /// open on the centre (polish 5d), with a link selected or a part holding
    /// the keys, or moved by Find to the first page WORDS finds (polish 5f).
    #[cfg(feature = "shot-harness")]
    pub page_mode: Option<String>,
    /// `shot --health WHAT`: HEALTH open on a screen and row.
    pub health: Option<String>,
    /// `shot --health strays:N --health-marks 1,2,3`: those stray rows
    /// marked (Space).
    pub health_marks: Option<String>,
    /// `shot --files WHAT`: the Files pane open on a row, or its end.
    pub files: Option<String>,
    /// `shot --pdf open|page:N|end|held`: the focused page's PDF in the reader.
    pub pdf: Option<String>,
    /// `shot --lineage WHAT`: the lineage view open on the centre.
    pub lineage: Option<String>,
    /// `shot --timeline WHAT`: the timeline open on the centre.
    pub timeline: Option<String>,
    /// `shot --sides WHAT`: the Sides view open on the centre.
    pub sides: Option<String>,
    /// `shot --like WHAT`: LIKE THIS on the centre (`like_this/shot.rs`).
    pub like: Option<String>,
    /// `shot --review-merge`: the review list open on its first merge row.
    pub review_merge: bool,
    /// `shot --review-page`: the review list open on its first page row.
    pub review_page: bool,
    /// `shot --review-group run`: the review list grouped by run (made-up
    /// runs over its rows, nothing read or written).
    pub review_group_run: bool,
    /// `shot --review-older`: grouped by run with OLDER RUNS open, the
    /// list's last row chosen (scrolled to).
    pub review_older: bool,
    /// `shot --set NAME=VALUE`: settings changed in memory, in order.
    pub set: Vec<String>,
    /// `shot --player STATE`: the explainer player open on the video page.
    pub player: Option<String>,
    /// `shot --ui-size PCT` and `--reading-size PCT`: the text sizes drawn.
    pub ui_size: Option<u16>,
    pub reading_size: Option<u16>,
    /// `shot --saved`: the window's kept settings and palette, read only.
    pub saved: bool,
    /// `shot --theme FILE|NAME`: drawn in that theme (a file is read as
    /// one of the user).
    pub theme: Option<String>,
    /// `shot --busy`: three finished runs and an agent running on the board.
    pub busy: bool,
    /// `shot --page-window`: the page window alone, at `--size`.
    pub page_window: bool,
    /// `shot --page-open`: the main window, with the page window open.
    pub page_open: bool,
    /// `shot --state-dir DIR`: the state read from DIR, as `XDG_STATE_HOME`.
    pub state_dir: Option<PathBuf>,
    /// `shot --batch`: the shots on stdin, in one process.
    pub batch: bool,
    /// `shot --welcome [--welcome-pick create|open|sample|import]
    /// [--welcome-why default|dir|gone] [--type PATH] [--welcome-enter]
    /// [--welcome-home DIR]`:
    /// the welcome screen (9.6b), a choice's box open, a path typed in it
    /// and Enter pressed: Open's refusal, Create's ask on a folder that
    /// isn't empty (never a new library), or Import's report (9.6c: Enter
    /// in both boxes, the import a dry run, so nothing is written).
    #[cfg(feature = "shot-harness")]
    pub welcome: Option<String>,
    #[cfg(feature = "shot-harness")]
    pub welcome_why: Option<String>,
    #[cfg(feature = "shot-harness")]
    pub welcome_enter: bool,
    /// `--welcome-home DIR`: the welcome screen's home folder (`~`).
    #[cfg(feature = "shot-harness")]
    pub welcome_home: Option<PathBuf>,
    /// `--edit-word WORD[:N]` (plan 9.3d): writing opened by a double-click
    /// on the `N`th (from 0) drawn `WORD` in the notes, the word selected.
    #[cfg(feature = "shot-harness")]
    pub edit_word: Option<(String, usize)>,
    /// `--status-popover problems|scroll|status|empty`: opens the upward
    /// status popover above the bottom panel status screen (in memory only).
    #[cfg(feature = "shot-harness")]
    pub status_popover: Option<String>,
    #[cfg(feature = "shot-harness")] pub rules: Option<String>,
    /// `--web STATE`: the web reader on the centre's link, a canned page (10.10b-1b).
    #[cfg(feature = "shot-harness")] pub web: Option<String>,
}

impl Default for ShotOptions {
    fn default() -> Self {
        ShotOptions {
            out: None,
            from: None,
            at: 0,
            unfold: None,
            find: None,
            pins: Vec::new(),
            commands: None,
            size: (1440, 900),
            scale: 1.0,
            add: None,
            rename: None,
            ask: None,
            agent: None,
            cards: Vec::new(),
            zoom_out: false,
            climb: None,
            bar: None,
            hold: None,
            drop: false,
            edit: None,
            edit_find: None,
            typing: None,
            input_select: None,
            #[cfg(feature = "shot-harness")]
            select_note: false,
            demo: false,
            kind: None,
            long: false,
            lens: None,
            lenses: false,
            review: false,
            changed: false,
            question: false,
            palette: theme::Palette::Dark,
            palette_given: false,
            swatches: false,
            shapes: false,
            fills: false,
            motion: None,
            chat: None,
            expand_box: false,
            pick: false,
            notes_keys: None,
            deck: false,
            #[cfg(feature = "shot-harness")]
            pictures_held: false,
            #[cfg(feature = "shot-harness")]
            garden_copper: false,
            menu: None,
            answer: None,
            runs: None,
            debrief: None,
            reply: false,
            guide: None,
            pointer: None,
            pointer_cap: None,
            press: false,
            settings: false,
            studio: None,
            #[cfg(feature = "shot-harness")]
            props: None,
            #[cfg(feature = "shot-harness")]
            page_mode: None,
            health: None,
            health_marks: None,
            files: None,
            pdf: None,
            lineage: None,
            timeline: None,
            sides: None,
            like: None,
            review_merge: false,
            review_page: false,
            review_group_run: false,
            review_older: false,
            player: None,
            set: Vec::new(),
            ui_size: None,
            reading_size: None,
            saved: false,
            theme: None,
            busy: false,
            page_window: false,
            page_open: false,
            state_dir: None,
            batch: false,
            #[cfg(feature = "shot-harness")]
            welcome: None,
            #[cfg(feature = "shot-harness")]
            welcome_why: None,
            #[cfg(feature = "shot-harness")]
            welcome_enter: false,
            #[cfg(feature = "shot-harness")]
            welcome_home: None,
            #[cfg(feature = "shot-harness")]
            edit_word: None,
            #[cfg(feature = "shot-harness")]
            status_popover: None,
            #[cfg(feature = "shot-harness")] rules: None,
            #[cfg(feature = "shot-harness")] web: None,
        }
    }
}

impl ShotOptions {
    /// Reads `argument` if it's a shot's flag (`value` takes the next
    /// argument as its value): true when it was. `shot` is whether the
    /// command is `delve shot`; the flags without that guard are read for
    /// any command, as they always were (most then refused by `check`).
    ///
    /// (`options`, not `self`: the arms read as they did in `parse`, and a
    /// field named for a view after `self.` would trip `cover`'s guard.)
    pub fn flag(options: &mut Self, argument: &str, shot: bool, mut value: impl FnMut(&str) -> Result<String, String>) -> Result<bool, String> {
        match argument {
            "--scale" => options.scale = value("--scale")?.parse::<f32>().ok().filter(|s| (0.5..=4.0).contains(s)).ok_or("--scale needs a number from 0.5 to 4")?,
            "--size" => {
                let size = value("--size")?;
                let parsed = size.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)));
                options.size = parsed.filter(|(w, h)| (200..=8192).contains(w) && (200..=8192).contains(h)).ok_or(format!("'{size}' is not a size like 1440x900"))?;
            }
            "--palette" => {
                let word = value("--palette")?;
                options.palette = theme::Palette::parse(&word).ok_or(format!("--palette needs dark or light, not '{word}'"))?;
                options.palette_given = true;
            }
            "--theme" if shot => options.theme = Some(value("--theme")?),
            #[cfg(feature = "shot-harness")]
            "--from" => options.from = Some(value("--from")?),
            #[cfg(feature = "shot-harness")]
            "--at" => options.at = value("--at")?.parse().map_err(|_| "--at needs milliseconds")?,
            #[cfg(feature = "shot-harness")]
            "--unfold" if shot => options.unfold = Some(value("--unfold")?),
            #[cfg(feature = "shot-harness")]
            "--find" => options.find = Some(value("--find")?),
            #[cfg(feature = "shot-harness")]
            "--pin" => options.pins.push(value("--pin")?),
            #[cfg(feature = "shot-harness")]
            "--commands" => options.commands = Some(value("--commands")?),
            #[cfg(feature = "shot-harness")]
            "--add" => options.add = Some(value("--add")?),
            #[cfg(feature = "shot-harness")]
            "--rename" => options.rename = Some(value("--rename")?),
            #[cfg(feature = "shot-harness")]
            "--ask" => options.ask = Some(value("--ask")?),
            #[cfg(feature = "shot-harness")]
            "--agent" => options.agent = Some(value("--agent")?),
            #[cfg(feature = "shot-harness")]
            "--card" => options.cards.push(value("--card")?),
            #[cfg(feature = "shot-harness")]
            "--out" => options.zoom_out = true,
            #[cfg(feature = "shot-harness")]
            "--climb" => options.climb = Some(value("--climb")?),
            #[cfg(feature = "shot-harness")]
            "--bar" => options.bar = Some(value("--bar")?),
            #[cfg(feature = "shot-harness")]
            "--hold" => options.hold = Some(value("--hold")?),
            #[cfg(feature = "shot-harness")]
            "--drop" => options.drop = true,
            #[cfg(feature = "shot-harness")]
            "--edit" => options.edit = Some(value("--edit")?),
            #[cfg(feature = "shot-harness")]
            "--edit-find" => options.edit_find = Some(value("--edit-find")?),
            #[cfg(feature = "shot-harness")]
            "--type" => options.typing = Some(value("--type")?),
            #[cfg(feature = "shot-harness")]
            "--welcome" if shot => options.welcome = Some(options.welcome.take().unwrap_or_default()),
            #[cfg(feature = "shot-harness")]
            "--welcome-pick" if shot => options.welcome = Some(value("--welcome-pick")?),
            #[cfg(feature = "shot-harness")]
            "--welcome-why" if shot => options.welcome_why = Some(value("--welcome-why")?),
            #[cfg(feature = "shot-harness")]
            "--welcome-enter" if shot => options.welcome_enter = true,
            #[cfg(feature = "shot-harness")]
            "--welcome-home" if shot => options.welcome_home = Some(PathBuf::from(value("--welcome-home")?)),
            #[cfg(feature = "shot-harness")]
            "--edit-word" if shot => {
                let raw = value("--edit-word")?;
                let (word, n) = match raw.rsplit_once(':') {
                    Some((word, n)) => (word.to_string(), n.parse().map_err(|_| format!("--edit-word needs WORD or WORD:N, not '{raw}'"))?),
                    None => (raw.clone(), 0),
                };
                options.edit_word = Some((word, n));
            }
            #[cfg(feature = "shot-harness")]
            "--input-select" => {
                let raw = value("--input-select")?;
                let parsed = raw.split_once(':').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                options.input_select = Some(parsed.ok_or(format!("--input-select needs START:END, not '{raw}'"))?);
            }
            #[cfg(feature = "shot-harness")]
            "--select-note" => options.select_note = true,
            #[cfg(feature = "shot-harness")]
            "--demo" => options.demo = true,
            #[cfg(feature = "shot-harness")]
            "--kind" => options.kind = Some(value("--kind")?),
            #[cfg(feature = "shot-harness")]
            "--long" => options.long = true,
            #[cfg(feature = "shot-harness")]
            "--lens" => options.lens = Some(value("--lens")?),
            #[cfg(feature = "shot-harness")]
            "--lenses" => options.lenses = true,
            #[cfg(feature = "shot-harness")]
            "--review" => options.review = true,
            #[cfg(feature = "shot-harness")]
            "--review-merge" if shot => {
                options.review = true;
                options.review_merge = true;
            }
            #[cfg(feature = "shot-harness")]
            "--review-page" if shot => {
                options.review = true;
                options.review_page = true;
            }
            #[cfg(feature = "shot-harness")]
            "--review-group" if shot => match value("--review-group")?.as_str() {
                "run" => {
                    options.review = true;
                    options.review_group_run = true;
                }
                "risk" => options.review = true,
                other => return Err(format!("--review-group takes run or risk, not '{other}'")),
            },
            #[cfg(feature = "shot-harness")]
            "--review-older" if shot => {
                options.review = true;
                options.review_group_run = true;
                options.review_older = true;
            }
            #[cfg(feature = "shot-harness")]
            "--changed" => options.changed = true,
            #[cfg(feature = "shot-harness")]
            "--question" => options.question = true,
            #[cfg(feature = "shot-harness")]
            "--swatches" => options.swatches = true,
            #[cfg(feature = "shot-harness")]
            "--shapes" => options.shapes = true,
            #[cfg(feature = "shot-harness")]
            "--fills" => options.fills = true,
            #[cfg(feature = "shot-harness")]
            "--motion" => options.motion = Some(value("--motion")?),
            #[cfg(feature = "shot-harness")]
            "--chat" if shot => options.chat = Some(value("--chat")?),
            #[cfg(feature = "shot-harness")]
            "--expand" if shot => options.expand_box = true,
            #[cfg(feature = "shot-harness")]
            "--pick" if shot => options.pick = true,
            #[cfg(feature = "shot-harness")]
            "--notes-keys" if shot => options.notes_keys = Some(value("--notes-keys")?),
            #[cfg(feature = "shot-harness")]
            "--deck" if shot => options.deck = true,
            #[cfg(feature = "shot-harness")]
            "--pictures-held" if shot => options.pictures_held = true,
            #[cfg(feature = "shot-harness")]
            "--garden-copper" if shot => options.garden_copper = true,
            #[cfg(feature = "shot-harness")]
            "--menu" if shot => options.menu = Some(value("--menu")?),
            #[cfg(feature = "shot-harness")]
            "--answer" if shot => options.answer = Some(value("--answer")?),
            #[cfg(feature = "shot-harness")]
            "--runs" if shot => options.runs = Some(value("--runs")?),
            #[cfg(feature = "shot-harness")]
            "--debrief" if shot => options.debrief = Some(value("--debrief")?),
            #[cfg(feature = "shot-harness")]
            "--reply" if shot => options.reply = true,
            #[cfg(feature = "shot-harness")]
            "--guide" if shot => options.guide = Some(value("--guide")?),
            #[cfg(feature = "shot-harness")]
            "--pointer" if shot => {
                let word = value("--pointer")?;
                if let Some(cap) = word.strip_prefix("cap:") {
                    options.pointer_cap = Some(cap.to_string());
                } else {
                    let at = word.split_once(',').and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)));
                    options.pointer = Some(at.ok_or(format!("--pointer needs X,Y in logical pixels or cap:LABEL, not '{word}'"))?);
                }
            }
            #[cfg(feature = "shot-harness")]
            "--press" if shot => options.press = true,
            #[cfg(feature = "shot-harness")]
            "--settings" if shot => options.settings = true,
            #[cfg(feature = "shot-harness")]
            "--studio" if shot => options.studio = Some(value("--studio")?),
            #[cfg(feature = "shot-harness")]
            "--props" if shot => options.props = Some(value("--props")?),
            #[cfg(feature = "shot-harness")]
            "--page-mode" if shot => options.page_mode = Some(value("--page-mode")?),
            #[cfg(feature = "shot-harness")]
            "--health" if shot => options.health = Some(value("--health")?),
            #[cfg(feature = "shot-harness")]
            "--health-marks" if shot => options.health_marks = Some(value("--health-marks")?),
            #[cfg(feature = "shot-harness")]
            "--files" if shot => options.files = Some(value("--files")?),
            #[cfg(feature = "shot-harness")]
            "--pdf" if shot => options.pdf = Some(value("--pdf")?),
            #[cfg(feature = "shot-harness")]
            "--timeline" if shot => options.timeline = Some(value("--timeline")?),
            #[cfg(feature = "shot-harness")]
            "--sides" if shot => options.sides = Some(value("--sides")?),
            #[cfg(feature = "shot-harness")]
            "--like" if shot => options.like = Some(value("--like")?),
            #[cfg(feature = "shot-harness")]
            "--lineage" if shot => options.lineage = Some(value("--lineage")?),
            #[cfg(feature = "shot-harness")]
            "--set" if shot => options.set.push(value("--set")?),
            #[cfg(feature = "shot-harness")]
            "--saved" if shot => options.saved = true,
            #[cfg(feature = "shot-harness")]
            "--busy" if shot => options.busy = true,
            #[cfg(feature = "shot-harness")]
            "--page-window" if shot => options.page_window = true,
            #[cfg(feature = "shot-harness")]
            "--page-open" if shot => options.page_open = true,
            #[cfg(feature = "shot-harness")]
            "--player" if shot => options.player = Some(value("--player")?),
            #[cfg(feature = "shot-harness")]
            "--state-dir" if shot => options.state_dir = Some(PathBuf::from(value("--state-dir")?)),
            #[cfg(feature = "shot-harness")]
            "--batch" if shot => options.batch = true,
            #[cfg(feature = "shot-harness")]
            "--status-popover" if shot => options.status_popover = Some(value("--status-popover")?),
            #[cfg(feature = "shot-harness")] "--rules" if shot => options.rules = Some(value("--rules")?),
            #[cfg(feature = "shot-harness")] "--web" if shot => options.web = Some(value("--web")?),
            #[cfg(feature = "shot-harness")]
            "--ui-size" if shot => options.ui_size = Some(settings::parse_size(&value("--ui-size")?).ok_or("--ui-size needs 80 to 160 in steps of 10")?),
            #[cfg(feature = "shot-harness")]
            "--reading-size" if shot => options.reading_size = Some(settings::parse_size(&value("--reading-size")?).ok_or("--reading-size needs 80 to 160 in steps of 10")?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `delve shot`'s own checks, before the command's words are: the
    /// file to write, and `--batch` alone. `arguments` counts them all.
    pub fn check_target(&self, shot: bool, arguments: usize) -> Result<(), String> {
        if self.batch && arguments != 2 {
            return Err("shot --batch reads its shots on stdin; give nothing else with it".into());
        }
        if shot && self.out.is_none() && !self.batch {
            return Err("shot needs a file to write, like plex.png".into());
        }
        Ok(())
    }

    /// The shot flags that go only with `delve shot`, and the ones that go
    /// only with another of its flags, after the command's own checks.
    pub fn check(&self, shot: bool) -> Result<(), String> {
        let shot_only = self.demo || self.kind.is_some() || self.long || self.lens.is_some() || self.lenses || self.review || self.changed || self.question || self.swatches || self.palette_given || self.shapes || self.fills || self.motion.is_some();
        if shot_only && !shot {
            return Err("--demo, --kind, --long, --lens, --lenses, --review, --changed, --question, --palette, --swatches, --shapes, --fills and --motion go with shot".into());
        }
        if self.motion.is_some() && (self.from.is_some() || self.climb.is_some()) {
            return Err("--motion draws one moment of its own; it doesn't go with --from or --climb".into());
        }
        if (self.kind.is_some() || self.long) && !self.demo {
            return Err("--kind and --long go with --demo".into());
        }
        if self.edit_find.is_some() && self.edit.is_none() {
            return Err("--edit-find goes with --edit".into());
        }
        Ok(())
    }
}

pub(crate) fn parse_select(text: &str) -> Result<Selection, String> {
    let (side, n) = text.split_once(':').ok_or(format!("'{text}' is not like children:3"))?;
    let group = match side {
        "parents" => Group::Parents,
        "jumps" => Group::Jumps,
        "children" => Group::Children,
        "siblings" => Group::Siblings,
        _ => return Err(format!("'{side}' is not parents, jumps, children or siblings")),
    };
    Ok(Selection::Cell(group, n.parse().map_err(|_| format!("'{n}' is not a number"))?))
}

/// A shot's picture, drawn and not yet written.
struct ShotPicture {
    out: PathBuf,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl ShotPicture {
    fn save(&self) -> Result<(), String> {
        image::save_buffer(&self.out, &self.pixels, self.width, self.height, image::ExtendedColorType::Rgba8).map_err(|e| format!("{} can't be written: {e}", self.out.display()))
    }
}

/// What the shots of one process share: the GPU, opened at the first shot
/// that draws, and each library's pages, read once (a shot changes only
/// its own copy), and its HEALTH scan, run once.
#[derive(Default)]
struct Shooter {
    gpu: Option<Gpu>,
    libraries: health_scans::Libraries,
}

impl Shooter {
    fn gpu(&mut self) -> Result<&mut Gpu, String> {
        if self.gpu.is_none() {
            let (device, queue) = delve_render::shared_gpu::open()?;
            self.gpu = Some(Gpu::new(device, queue, gpu::OFFSCREEN_FORMAT));
        }
        Ok(self.gpu.as_mut().expect("opened above"))
    }
}

/// Draws a view to a PNG on the GPU, with no window.
pub fn run(options: &Options) -> Result<bool, String> {
    if options.shot.batch {
        return batch::shot_batch();
    }
    let picture = shot_picture(options, &mut Shooter::default())?;
    picture.save()?;
    println!("{}", picture.out.display());
    Ok(true)
}

/// One shot of a batch: its arguments read and checked as `delve shot`'s.
fn batch_shot(args: &[String], shooter: &mut Shooter) -> Result<ShotPicture, String> {
    let arguments: Vec<String> = std::iter::once("shot".to_string()).chain(args.iter().cloned()).collect();
    let options = parse(&arguments)?;
    if options.shot.batch {
        return Err("--batch inside a batch".into());
    }
    agent_may(&arguments, &options)?;
    read_only_may(std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty()), &options)?;
    shot_picture(&options, shooter)
}

// (`gpu` is the shooter's `&mut Gpu` here; its many `scene.frame(&gpu, …)`
// are kept as they were when it was a local.)
#[allow(clippy::needless_borrow)]
fn shot_picture(cli: &Options, shooter: &mut Shooter) -> Result<ShotPicture, String> {
    // The library, centre and selection are the command line's; the rest
    // is the shot's own.
    let options = &cli.shot;
    let out = options.out.clone().expect("checked when parsing");
    // One wall clock for every picture (run cards, the run log, today,
    // growth this week, debrief times), whatever day it's taken.
    clock::pin_wall(clock::SHOT_NOW);
    // The state asked for (a made-up cost ledger), else the environment's.
    delve::state::set_home(options.state_dir.clone());
    if options.swatches {
        let (width, height, pixels) = theme::swatch_sheet(&mut text::TextEngine::new());
        return Ok(ShotPicture { out, width, height, pixels });
    }
    let (width, height) = options.size;
    if options.shapes || options.fills {
        let gpu = shooter.gpu()?;
        let (quads, view, background) = if options.fills { gpu::fills_card(options.scale) } else { gpu::shapes_card(options.scale, options.at as f32 / 1000.0) };
        let pixels = gpu.draw_to_pixels_view(width, height, background, &quads, &view)?;
        return Ok(ShotPicture { out, width, height, pixels });
    }

    let mut scene = shooter.libraries.scene(&cli.dir);
    shooter.gpu()?;
    let (gpu, libraries) = (shooter.gpu.as_mut().expect("opened above"), &mut shooter.libraries);
    // A shot never calls a model or starts a run, and its sign-ins are made up.
    scene.dry = Some(scene::Dry::default());
    // No cost figures unless asked (--set cost=on, from a made-up ledger):
    // every other shot stays as it was before them.
    scene.settings.cost = false;
    scene.shot_sign_ins();
    // The window's kept settings (the `saved` shots), read only; the
    // palette asked for, else the kept one, else dark.
    if options.saved {
        // the user's theme files too, read only (none watched).
        scene.themes = themes::Registry::with_dir(&themes::user_dir());
        let state = settings::settings_file();
        scene.shot_saved(state.parent().unwrap_or(Path::new(".")));
    } else {
        // Non-`--saved` shots ignore live `~/.config/delve/layout.toml` (same
        // as `settings`) so baselines stay deterministic without XDG_CONFIG_HOME.
        scene.apply_layout_cfg(delve::layout::LayoutConfig::default());
    }
    if options.palette_given || !options.saved {
        scene.set_palette(options.palette);
    }
    if let Some(word) = &options.theme {
        shot_theme(&mut scene, word, options.palette_given)?;
    }
    for problem in &scene.graph.problems {
        eprintln!("delve: {problem}");
    }
    scene.resize(width as f32, height as f32, options.scale);
    // The page window (Ctrl+Shift+P): drawn alone at --size, beside a main
    // window at the user's screen's size; or open (the user's portable screen
    // turned portrait) beside the main window drawn at --size.
    if options.page_window && options.page_open {
        return Err("--page-window draws the page window, --page-open the main window beside it: one or the other".into());
    }
    if options.page_window {
        scene.resize(2560.0 * options.scale, 1400.0 * options.scale, options.scale);
        scene.open_page_window(width as f32, height as f32, options.scale);
    } else if options.page_open {
        scene.open_page_window(720.0 * options.scale, 1280.0 * options.scale, options.scale);
    }
    // The text sizes asked for (100% each unless asked, or as kept with --saved).
    if options.ui_size.is_some() || options.reading_size.is_some() {
        let (ui, reading) = if options.saved { (scene.settings.ui_size, scene.settings.reading_size) } else { (settings::SIZE_DEFAULT, settings::SIZE_DEFAULT) };
        scene.settings.ui_size = options.ui_size.unwrap_or(ui);
        scene.settings.reading_size = options.reading_size.unwrap_or(reading);
        scene.apply_sizes();
    }
    let start = Instant::now();
    #[cfg(feature = "shot-harness")]
    if options.welcome.is_some() {
        let quads = shot_welcome(&mut scene, gpu, options)?;
        let pixels = gpu.draw_to_pixels_view(width, height, scene.background(), &quads, &scene.view(start))?;
        return Ok(ShotPicture { out, width, height, pixels });
    }
    scene.shot_started(start);
    #[cfg(feature = "shot-harness")]
    scene.hold_pictures(options.pictures_held);
    // Set for every shot, so one in a batch never carries to the next.
    #[cfg(feature = "shot-harness")]
    crate::scene::garden::copper_trial(options.garden_copper);
    let target = cli.id.clone().unwrap_or_else(|| scene.graph.home_id().to_string());
    if scene.graph.get(&target).is_none() {
        return Err(format!("there is no thought '{target}'"));
    }
    // A picture never depends on the lens kept for the window.
    scene.lens = options.lens.as_ref().map(|l| l.trim().to_lowercase());
    if options.demo {
        let what = match options.kind.as_deref() {
            None => None,
            Some("claim") => Some(graph::What::Claim),
            Some("hunch") => Some(graph::What::Hunch),
            Some("position") => Some(graph::What::Position),
            Some("work") => Some(graph::What::Work),
            Some("group") => Some(graph::What::Group),
            Some("person") => Some(graph::What::Person),
            Some("question") => Some(graph::What::Question),
            Some("thing") => Some(graph::What::Thing),
            Some(other) => return Err(format!("--kind needs claim, hunch, position, work, group, person, question or thing, not '{other}'")),
        };
        scene.demo(&target, what, options.long);
    }
    let now = match &options.from {
        Some(from) => {
            if scene.graph.get(from).is_none() {
                return Err(format!("there is no thought '{from}'"));
            }
            scene.go(from, start, true);
            // Draw the first view once, so the zoom has somewhere to start.
            let settled = start + Duration::from_secs(1);
            scene.frame(&gpu, settled);
            scene.go(&target, settled, true);
            if options.zoom_out {
                // Then back out to where it came from.
                let later = settled + Duration::from_secs(1);
                scene.frame(&gpu, later);
                scene.back(later);
                later + Duration::from_millis(options.at)
            } else {
                settled + Duration::from_millis(options.at)
            }
        }
        None => {
            scene.go(&target, start, true);
            start + Duration::from_secs(1)
        }
    };
    // The scale bar's moves, each once the last one's zoom has settled.
    let mut now = now;
    if let Some(steps) = &options.climb {
        for step in steps.split(',').map(str::trim) {
            // Past the last move's zoom (the bar waits for it).
            now = now.max(start + Duration::from_secs(2)) + Duration::from_secs(1);
            scene.frame(&gpu, now);
            let before = scene.focus.clone();
            match step {
                "up" => scene.level_up(now),
                "down" => scene.level_down(now),
                n => scene.up_to(n.parse().map_err(|_| format!("--climb takes up, down or a tick's number, not '{n}'"))?, now),
            }
            if scene.focus == before {
                return Err(format!("--climb: '{step}' goes nowhere from {}", scene.thought().title));
            }
            now += Duration::from_secs(1);
        }
    }
    if options.deck {
        scene.set_deck_expanded(true);
    }
    if let Some(bar) = &options.bar {
        if !scene.point_at_bar(bar) {
            return Err(format!("--bar takes up, down or a tick's number on the chain, not '{bar}'"));
        }
    }
    if let Some(select) = &cli.select {
        // A page by its id (kept out of the fold of agent pages), or by its place.
        match select.split_once(':') {
            Some((side, id)) if id.parse::<usize>().is_err() => {
                let Selection::Cell(group, _) = parse_select(&format!("{side}:0"))? else { unreachable!() };
                scene.shot_select_page(group, id)?;
            }
            _ => scene.selection = parse_select(select)?,
        }
    }
    if let Some(side) = &options.unfold {
        let Selection::Cell(group, _) = parse_select(&format!("{side}:0"))? else { unreachable!() };
        scene.shot_unfold(group)?;
    }
    for pin_id in &options.pins {
        if !scene.pin_in_memory(pin_id) {
            return Err(format!("--pin: there is no thought '{pin_id}'"));
        }
    }
    if let Some(raw) = &options.find {
        let (query, end) = match raw.strip_suffix(":end") {
            Some(q) => (q, true),
            None => (raw.as_str(), false),
        };
        scene.find = Some(Find::with_query(Mode::Go, query));
        if end {
            let total = scene.find_results().len();
            if let Some(find) = scene.find.as_mut() {
                find.chosen = total.saturating_sub(1);
                find.scroll = total;
            }
        }
    }
    if let Some(raw) = &options.commands {
        let (query, end) = match raw.strip_suffix(":end") {
            Some(q) => (q, true),
            None => (raw.as_str(), false),
        };
        let mut find = Find::with_query(Mode::Commands { from_find: false }, query);
        if end {
            let total = scene.command_rows(query).len();
            find.chosen = total.saturating_sub(1);
            find.scroll = total;
        }
        scene.find = Some(find);
    }
    if let Some(add) = &options.add {
        let (role, query) = add.split_once(':').unwrap_or((add, ""));
        let role = match role {
            "parent" => Role::Parent,
            "child" => Role::Child,
            "jump" => Role::Jump,
            _ => return Err(format!("--add needs parent:, child: or jump: before the text, not '{role}'")),
        };
        scene.find = Some(Find::with_query(Mode::Add(role), query));
    }
    if let Some(title) = &options.rename {
        scene.find = Some(Find::with_query(Mode::Rename, title.clone()));
    }
    if let Some(question) = &options.ask {
        scene.find = Some(Find::with_query(Mode::Ask, question.clone()));
    }
    if let Some(request) = &options.agent {
        scene.find = Some(Find::with_query(Mode::Agent, request.clone()));
    }
    for card in &options.cards {
        scene.fake_card(card)?;
    }
    if options.busy {
        scene.shot_busy()?;
    }
    if let Some(held) = &options.hold {
        if scene.graph.get(held).is_none() {
            return Err(format!("there is no thought '{held}'"));
        }
        scene.hold = Some(held.clone());
        if options.drop {
            scene.drop_held();
        }
    }
    if let Some(at) = &options.edit {
        shot_edit(&mut scene, at, options.typing.as_deref(), options.edit_find.as_deref())?;
    }
    if options.lenses {
        scene.start_lens();
    }
    if options.review {
        scene.start_review();
        if options.review_merge {
            let at = scene.review_rows().iter().position(|r| r.merge).ok_or("--review-merge: no merge waits in this library")?;
            if let Some(find) = scene.find.as_mut() {
                find.chosen = at;
            }
        }
        if options.review_page {
            let at = scene.review_rows().iter().position(|r| r.keep).ok_or("--review-page: no page waits for Keep in this library")?;
            if let Some(find) = scene.find.as_mut() {
                find.chosen = at;
            }
        }
        if options.review_group_run {
            scene.shot_review_runs(options.review_older);
        }
    }
    if options.changed {
        scene.shot_changed();
    }
    // Only the refusal: a shot never writes, so a page Ctrl+/ would change is an error.
    if options.question && !scene.refuse_question() {
        return Err(format!("--question draws Ctrl+/ being refused, and \"{}\" isn't a hunch, position or work", scene.thought().title));
    }
    // Agent cards, only when pointed at a folder of them on purpose.
    if std::env::var_os("DELVE_AGENTS").is_some() {
        scene.board.agents.poll();
    }
    if options.expand_box {
        scene.start_expand();
    }
    if options.pick {
        let picking = scene.box_picking().ok_or("--pick opens the model list of the Expand box (--expand) or the ? box (--ask)")?;
        scene.open_picker(picking);
    }
    // The chat in a made-up state; its map moves land before the picture.
    if let Some(state) = &options.chat {
        scene.shot_chat(state, now)?;
        now += Duration::from_secs(1);
        // --type without --edit: the text in the chat's box, as dictation
        // would put it there.
        if let (Some(text), None) = (&options.typing, &options.edit) {
            if let Some(pane) = scene.chat.as_mut() {
                pane.input.insert_single_line(text);
            }
        }
    }
    if let Some((start, end)) = options.input_select {
        if let Some(find) = scene.find.as_mut() {
            find.input.select_chars(start, end);
        } else if let Some(pane) = scene.chat.as_mut() {
            pane.input.select_chars(start, end);
        } else if scene.edit_find_open() {
            scene.edit_find_select_chars(start, end);
        }
    }
    // A debrief open in the notes' place at its answer (a made-up card).
    if let Some(what) = &options.answer {
        scene.shot_answer(what)?;
    }
    // Made-up runs: the run log open, or only the board's DONE row.
    if let Some(what) = &options.runs {
        scene.shot_runs(what)?;
    }
    // A made-up debrief at a stop; its map move has landed.
    if let Some(stop) = &options.debrief {
        scene.shot_debrief(stop, now)?;
        // Laid out by a first frame, then scrolled to its refused lines.
        if stop == "refused" {
            scene.frame(&gpu, now);
            scene.shot_debrief_to_refused()?;
        }
        if ["+end", "+changed", "+tab", "+back-tab"].iter().any(|step| stop.contains(step)) {
            scene.frame(&gpu, now);
            scene.shot_debrief_drawn(stop)?;
        }
        if options.reply {
            scene.shot_reply(now)?;
        }
    } else if options.reply {
        return Err("--reply goes with --debrief STOP".into());
    }
    // The guide open (F1), at a chapter and step; a first frame lays out
    // the debrief card it outlines, and its draw-in has landed.
    if let Some(what) = &options.guide {
        scene.frame(&gpu, now);
        scene.shot_guide(what, now)?;
        scene.frame(&gpu, now);
        now += Duration::from_secs(1);
    }
    // The notes with the keys: laid out by a first frame, then stepped to.
    if let Some(what) = &options.notes_keys {
        scene.frame(&gpu, now);
        // (The notes are laid out where they're drawn: in the page window, while it's open.)
        scene.page_frame(&gpu, now);
        scene.shot_notes_keys(what, now)?;
        now += Duration::from_secs(1);
    }
    #[cfg(feature = "shot-harness")]
    if options.select_note {
        scene.frame(&gpu, now);
        scene.page_frame(&gpu, now);
        scene.shot_select_text();
    }
    #[cfg(feature = "shot-harness")]
    if let Some((word, n)) = &options.edit_word {
        scene.shot_edit_word(gpu, word, *n, now)?;
    }
    #[cfg(feature = "shot-harness")]
    if let Some(what) = &options.status_popover {
        scene.shot_status_popover(what)?;
    }
    #[cfg(feature = "shot-harness")] if let Some(what) = &options.rules { scene.shot_rules(what)?; }
    #[cfg(feature = "shot-harness")]
    if let Some(what) = &options.web {
        scene.shot_web(what)?;
        // (The frame that lays the article out chooses its link, after the
        // bar, whose Enter says which it opens, is drawn.)
        if what == "keep:link" {
            scene.frame(&gpu, now);
        }
    }
    // The right-click menu, opened on the selection (or a card) as the Menu key would.
    if let Some(what) = &options.menu {
        scene.frame(&gpu, now);
        scene.shot_menu(what, now)?;
    }
    // The settings pane open, and settings changed in memory (never kept).
    if options.settings && !scene.toggle_settings() {
        return Err("--settings: the pane doesn't open over a box, a model list or the menu".into());
    }
    if let Some(what) = &options.studio {
        scene.shot_studio(what)?;
    }
    #[cfg(feature = "shot-harness")]
    if let Some(what) = &options.props {
        scene.shot_props(what)?;
    }
    for pair in &options.set {
        scene.shot_setting(pair)?;
    }
    // Page mode (Enter on the centre), in a state.
    #[cfg(feature = "shot-harness")]
    if let Some(what) = &options.page_mode {
        scene.shot_page_mode(&gpu, what, now)?;
    }
    // The lineage view (L) open on the centre, settled.
    if let Some(what) = &options.lineage {
        scene.frame(&gpu, now);
        scene.shot_lineage(what, now)?;
    }
    // The timeline (T) open on the centre (a cut: nothing to settle).
    if let Some(what) = &options.timeline {
        scene.frame(&gpu, now);
        scene.shot_timeline(what, now)?;
    }
    if let Some(what) = &options.sides {
        scene.frame(&gpu, now);
        scene.shot_sides(what, now)?;
    }
    // LIKE THIS on the centre: the saved index, else a made-up one.
    if let Some(what) = &options.like {
        scene.frame(&gpu, now);
        scene.shot_like(what)?;
    }
    // HEALTH open on a screen and row; the map's move has landed.
    if options.health_marks.is_some() && !options.health.as_deref().is_some_and(|h| h.starts_with("strays")) {
        return Err("--health-marks marks stray rows: give --health strays[:N] with it".into());
    }
    if let Some(what) = &options.health {
        scene.frame(&gpu, now);
        scene.shot_health(what, now, |scene| libraries.health(scene))?;
        if let Some(marks) = &options.health_marks {
            scene.shot_health_marks(marks)?;
        }
        now += Duration::from_secs(1);
    }
    // The Files pane open on a row; the map's move has landed.
    if let Some(what) = &options.files {
        scene.frame(&gpu, now);
        scene.shot_files(what, now)?;
        now += Duration::from_secs(1);
    }
    if let Some(what) = &options.pdf {
        scene.frame(&gpu, now);
        scene.shot_pdf(what, &gpu, now)?;
    }
    // The explainer player in a state, its frame drawn before the picture.
    if let Some(state) = &options.player {
        now = scene.shot_player(state, now)?;
        scene.frame(&gpu, now);
        scene.player_wait();
    }
    if let Some((x, y)) = options.pointer {
        scene.shot_pointer(x, y);
    }
    // The pointer on a key cap (laid out by a first frame), lifted; with
    // --press, the mouse held down on it.
    if let Some(cap) = &options.pointer_cap {
        scene.frame(&gpu, now);
        let (bar, label) = match cap.strip_prefix("top:") {
            Some(label) => (scene::caps::Bar::Top, label),
            None => (scene::caps::Bar::Bottom, cap.as_str()),
        };
        let (x, y) = scene.cap_centre(bar, label).ok_or(format!("--pointer cap:{cap}: no cap \"{label}\" on that bar in this view"))?;
        scene.point_at(x, y);
    }
    if options.press {
        let (x, y) = scene.pointer_physical();
        scene.cap_press(x, y);
    }
    // One moment of a motion; without it a shot holds still.
    if let Some(what) = &options.motion {
        scene.pretend_motion(what, options.at, now)?;
    }
    // (The main window's frame first, as in the window: what it lays out,
    // the page window's notes and pointer follow.)
    let draw = |scene: &mut Scene| {
        let main = scene.frame(&gpu, now);
        if options.page_window { scene.page_frame(&gpu, now) } else { main }
    };
    let mut quads = draw(&mut scene);
    // Pictures in the text decode off the thread: a shot that asked for any waits and draws again.
    // (Twice more for the PDF reader: pages asked for by the first frame.)
    for _ in 0..3 {
        if !scene.pictures_wait() {
            break;
        }
        quads = draw(&mut scene);
    }
    let view = scene.view(now);
    let pixels = gpu.draw_to_pixels_view(width, height, scene.background(), &quads, &view)?;
    Ok(ShotPicture { out, width, height, pixels })
}
