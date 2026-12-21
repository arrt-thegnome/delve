//! What's on screen: the focused thought, its neighbours, the notes pane, and the zoom from one
//! focus to the next. Builds the quads for a frame (the drawing itself is in `draw`). The review
//! list's and the agents board's state are one field each, `review` (`review_state.rs`) and
//! `board` (`board_state.rs`); the rest of `Scene`'s fields are its own.

mod action_icons;
mod add_lookup;
pub use add_lookup::LookupRequest;
mod attention;
pub mod bar;
pub mod caps;
mod board_runs;
mod board_state;
mod boxes;
mod buttons;
mod card_sub;
mod centre;
mod chat;
mod commands;
mod cost;
#[cfg(feature = "explainer")]
pub use runlog::local_date;
pub use runlog::{local_day, today_start};
pub mod welcome;
mod connects;
pub mod cover;
mod debrief_pane;
#[cfg(test)]
pub(crate) use debrief_pane::tests as debrief_tests;
mod describe;
mod desktop;
pub use desktop::motion_wanted;
pub mod page_mode;
mod desk;
mod draw;
mod edit_find;
mod edit_pane;
#[cfg(test)]
mod edit_pane_tests;
#[cfg(test)]
mod write_at_tests;
mod file_chips;
mod file_pictures;
pub mod file_paste;
pub mod files_pane;
mod home_strip;
mod doc_panes;
pub mod rules_pane;
pub mod web_pane;
pub use web_pane::{WebKeep, WebRead};
mod pdf_cover;
pub use pdf_cover::RailTab;
#[cfg(test)]
pub(crate) use pdf_cover::rail_contrasts;
#[cfg(test)]
pub(crate) use pdf_pane::contrasts as pdf_contrasts;
#[cfg(test)]
pub(crate) use pdf_pane::{parse_cite_page, resolve_cites, PdfCite};
mod pdf_pane;
pub mod file_drop;
mod find;
mod find_cache;
mod find_go;
mod fold;
mod frames;
pub mod garden;
mod going;
mod guide;
mod health_draw;
mod health_pane;
pub mod held;
mod hold;
#[cfg(test)]
mod layer_guard;
mod layout;
pub mod legs;
mod lenses;
mod levels;
pub mod like_this;
pub mod lineage;
pub mod line;
mod menu;
mod modal;
mod motion_shot;
mod nav;
pub mod page_window;
mod pane_select;
pub mod panel;
mod pointer;
mod preview;
mod props;
mod props_draw;
mod reading;
mod review_list;
mod review_state;
mod runlog;
mod scrollbar;
mod settings_pane;
mod shot_cards;
mod settle_plate;
mod side_pane;
mod source_links;
mod status_popover;
mod studio;
mod text_select;
pub mod text_input;
#[cfg(test)] mod text_log;
#[cfg(test)] use text_log::TextLog;
#[cfg(feature = "explainer")]
pub mod player_pane;
#[cfg(not(feature = "explainer"))]
#[path = "scene/player_pane_stub.rs"]
pub mod player_pane;
pub mod signal;
pub mod sides;
mod sizes;
mod style;
pub mod timeline;
mod writing;
mod write_at;

pub use sizes::Which;

pub use board_state::AgentsBoard;
use review_state::ReviewState;

pub use chat::{Dry, Picking, POLL as CHAT_POLL};
#[cfg(test)]
use edit_pane::edit_conflict;
use find::{in_lens_of, TAKEN};
pub use find::{lens_file, lens_name, read_lens, write_lens, Find, Mode};
#[cfg(test)]
pub use find::{LENS_MODEL, LENS_USER};
pub use menu::opens_menu;
pub use modal::{ImeTo, Modal, Took};
pub use side_pane::{KeyAt, PanePress, PaneTook, SidePane};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[cfg(test)]
use crate::agents::Agents;
use crate::agents::{self, Record, State};
use crate::depth;
use crate::gpu::{Camera, Gpu, Picture, Quad, View};
use crate::graph::{self, Graph, Kind, Label, LinkKind, Neighbour, Neighbours, Question, Stance, Thought, What};
use crate::plex::{self, Counts, Dir, Group, Layout, Rect, Selection};
use crate::silicon::Mini;
use crate::text::{Face, Look, TextEngine};
use crate::theme::{Rgb, Theme};
use crate::editor::BodyEdit;
use crate::wiki;
use crate::write::{self, BodyError, Change, Role};

/// How long the zoom from one focus to the next takes (about a
/// quarter of a second, calmer than the mockup's 0.7 s).
pub const ZOOM: Duration = Duration::from_millis(250);
const HISTORY: usize = 60;
const NOTES_MAX_W: f32 = 700.0;

const LOOK_NAME: Look = Look::read(15.0);
// the small mono words were too small to read.
const LOOK_META: Look = Look::data(13.0);
const LOOK_TAG: Look = Look::data(11.5);
/// The review list's group headings and used notes (12 px: the user reads them).
const LOOK_GROUP: Look = Look::data(12.0);

#[derive(Hash, PartialEq, Eq, Clone)]
struct TextKey {
    text: String,
    face: Face,
    size: u32,
    bold: bool,
    italic: bool,
}

#[derive(Clone)]
struct Shown {
    picture: Picture,
    /// Logical size.
    w: f32,
    h: f32,
    #[cfg(test)] words: String, // Tests: what `put` records as drawn.
}

/// A focus change, zooming: in, the picked cell grows into the new die
/// (the rest of the old view is cut away); out, the old die shrinks into
/// its cell on the new one. `cell` is that cell's place, `map` the old
/// die's drawing (zooming out).
struct Zoom {
    start: Instant,
    out: bool,
    cell: Rect,
    map: Vec<Quad>,
}

/// What a click on the board, the desk or the top bar does.
#[derive(Debug, Clone, PartialEq)]
enum Button {
    /// Go to an agent's next page (its card).
    Card(String),
    /// Stop a running agent, or put its card away.
    Close(String),
    Keep(String),
    PutBack(String),
    Label(Label),
    Stance(Stance),
    Lens,
    LetGo,
    Review,
    /// The board's DONE row: the run log.
    Runs,
    /// The top bar's cost readout: what's in it, on the panel's screen.
    Cost,
    /// Back through history (the top bar's line, like Backspace).
    Out,
    /// A page on the chain up to Library (a trail name or a scale bar
    /// tick): up to it, by its place on the chain (Library 0).
    Ancestor(usize),
    /// The scale bar's −: up one level.
    Up,
    /// The scale bar's +: back down the way up went.
    Down,
    /// The chat's model chip: its picker.
    ChatModel,
    /// The Expand or `?` box's model chip: its picker.
    BoxModel,
    /// A role pill (`Child` / `Parent` / `Jump`) inside the `Ctrl+N` Add box.
    AddRole(Role),
    /// A row in the open picker.
    Pick(usize),
    /// × STOP on the chat's waiting line.
    ChatStop,
    /// A value in the settings pane: its row and which value.
    Setting(usize, usize),
    /// The explainer player: its frame, a shot list row, a dialog cap.
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Player(player_pane::Hit),
    /// A row in HEALTH (by its place on the screen showing): chosen, the
    /// map with it, as ↑ ↓ choose it. On a section's title it folds or
    /// opens the section too.
    HealthRow(usize),
    /// The board's WHAT'S RUNNING title: folds the board to that line, or
    /// opens it, as Space does once Tab has reached it.
    BoardFold,
    /// The top bar's LINE / LOCAL switch: as Ctrl+Shift+O (`line.rs`).
    Line,
    /// From a preview back to the page the debrief's stop is about.
    DebriefReturn,
    /// The debrief's decision bar: a step, K, D, Q or undo, and at its end
    /// the next page waiting, close for now or dismiss the run.
    DebriefDecide(debrief_pane::choices::Choice),
    /// The debrief's left side: a stop of the run, or a page outside it
    /// that one of its pages hangs from (a preview).
    DebriefStop(usize),
    DebriefPage(String),
    /// The debrief's header: Map (false) or Page, the answer, × close; a
    /// narrow window's button for the list.
    DebriefView(bool),
    DebriefSummary,
    DebriefClose,
    DebriefList,
    /// Switch between Map, Timeline, and Lineage from the map header.
    MapView(MapView),
    /// Toggle between the slim single-row bottom bar and the full key deck.
    ToggleDeck,
    /// Bottom panel status screen: toggles the upward status popover.
    StatusScreen,
    /// Top-bar library chip: opens the Library Hub.
    Library,
    /// Quiet Home utility strip pill inside the reading pane (`10.8b-2`).
    HomeUtil(home_strip::HomeUtil),
}

/// The map-area view selected in the map header switcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapView {
    Map,
    Timeline,
    Lineage,
    Pdf,
}

/// Sync, as the window last heard: for the sync pad and the board.
#[derive(Debug, Clone, Default)]
pub struct SyncPad {
    pub on: bool,
    pub waiting: usize,
    pub sending: bool,
    pub problem: Option<String>,
    /// The last thing it said, and when.
    pub said: Option<(String, Instant)>,
    /// When sending last started (the lamp blinks a few times from then).
    pub sending_since: Option<Instant>,
}

/// One row of the review list; the rows' rules live in the library
/// (`review::rows`, shared with the phone since brief W).
pub use crate::review::ReviewRow;
#[cfg(test)]
use crate::review::Group as ReviewGroup;

/// "A hunch", "A position" or "A work": kinds Ctrl+/ won't turn into a
/// question, since it would write over their kind. None for the rest.
fn question_refused(what: What) -> Option<&'static str> {
    match what {
        What::Hunch => Some("A hunch"),
        What::Position => Some("A position"),
        What::Work => Some("A work"),
        What::Thing | What::Group | What::Person | What::Claim | What::Question => None,
    }
}

/// Children with a stance come first (for), then plain, then against.
fn stance_rank(stance: Stance) -> u8 {
    match stance {
        Stance::For => 0,
        Stance::None => 1,
        Stance::Against => 2,
    }
}

/// None, for, against, then none again (Ctrl+;).
fn next_stance(stance: Stance) -> Stance {
    match stance {
        Stance::None => Stance::For,
        Stance::For => Stance::Against,
        Stance::Against => Stance::None,
    }
}

/// A line in the footer for a few seconds after a change, or why it failed.
struct Said {
    text: String,
    error: bool,
    until: Instant,
}

/// How long a footer message stays.
const SAID_FOR: Duration = Duration::from_secs(6);

/// One block of the notes pane, laid out. Logical pixels.
struct NotePiece {
    /// Only the progress screen's fix rows link to a proposal by stop.
    fix_stop: Option<usize>,
    shown: Shown,
    /// From the column's left, and from the first piece's top.
    x: f32,
    y: f32,
    marker: Option<(Shown, f32)>,
    /// `[[Name]]` links drawn in it: the id, where (from the piece's
    /// corner), and which link it is in the text (a link that wraps has a
    /// box on each line, with the same number).
    links: Vec<(String, Rect, usize)>,
    /// Validated `[text](http/https)` links: URL, logical rect per line, and
    /// link index (a wrapped link keeps the same index across lines).
    urls: Vec<(String, Rect, usize)>,
    /// The links at a source line's end (`↗ p. LABEL`, `↗ web`, `↗ copy`).
    cites: Vec<(source_links::EndLink, Rect, usize)>,
    /// Per-visual-line UTF-8 text and glyph geometry (logical pixels).
    lines: Vec<crate::text::TextLine>,
    /// A `file:` line or `![[name]]` drawn as a file chip in its place
    /// (`file_chips.rs`): its words aren't drawn, the chip is.
    chip: Option<file_chips::FileChip>,
}

struct NotesCache {
    key: (String, u32, u64),
    pieces: Vec<NotePiece>,
    height: f32,
    /// The pieces that are the numbered sources, from source 1 (the last
    /// pieces, one list item each), when they could be told apart.
    sources: Option<usize>,
    /// The links, sources, chips and pictures in reading order, for the
    /// notes' keys (Tab).
    targets: Vec<reading::NoteTarget>,
    select: text_select::TextSelection,
}

/// A source tick on the die (`Scene::vias`): its card, which tick on its
/// trace, where, the source number, and whether it's the centre's source.
type Via = (Selection, usize, [f32; 2], Option<usize>, bool);

/// A side with more cards than fit, past its last row ("SCROLL FOR MORE").
fn has_more(g: &plex::GroupLayout) -> bool {
    g.scrollable() && g.first_row + g.rows_shown < g.rows()
}

/// Two pages, in order, as one link's key (either end may name it).
fn pair(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) }
}

/// The review list's route beside each switch, logical pixels long.
const REVIEW_ROUTE: f32 = 36.0;

/// Text size in the notes pane, and in the editor.
const NOTES_SIZE: f32 = 15.5;

pub struct Scene {
    pub dir: PathBuf,
    pub graph: Graph,
    pub theme: Theme,
    pub focus: String,
    pub history: Vec<String>,
    /// The chain of parents from Library down to the focus (`depth::path`):
    /// what the trail and the scale bar show. Just the focus for an orphan.
    pub path: Vec<String>,
    /// Navigation state: scale-bar descent, depth wheel, forward history, recent pages, and pins.
    nav: nav::NavState,
    /// The scale bar's part under the pointer (its name shows).
    bar_hover: Option<Button>,
    pub selection: Selection,
    pub hover: Option<Selection>,
    pub scroll: [usize; 4],
    pub notes_scroll: f32,
    pub find: Option<Find>,
    /// Physical size and the window's scale.
    pub size: (f32, f32),
    pub scale: f32,
    pub layout: Layout,
    pub layout_cfg: delve::layout::LayoutConfig,
    neighbours: Neighbours,
    /// Agent pages folded on this page's long buses (`fold.rs`).
    fold: fold::Fold,
    stamp: (Option<SystemTime>, usize),
    text: TextEngine,
    cache: HashMap<TextKey, Shown>,
    /// Cut-to-fit text, by text, look and room, so the search runs once.
    fits: HashMap<(TextKey, u32), (String, bool)>,
    /// Wheel movement not yet a whole row.
    wheel_rows: f32,
    undo: delve::session::UndoStack,
    said: Option<Said>,
    /// The thought a first Delete asked to archive, until when; a second
    /// Delete before then does it.
    pub armed: Option<(String, Instant)>,
    /// Files each change (or undo) wrote, and what it did, for sync to
    /// commit. The window takes them.
    pub written: Vec<(Vec<PathBuf>, String)>,
    notes: Option<NotesCache>,
    /// The pictures in the text, decoded off the window's thread and kept
    /// (`file_pictures.rs`).
    pictures: file_pictures::FilePictures,
    zoom: Option<Zoom>,
    /// The die's drawing last frame (for zooming out of it).
    last_map: Vec<Quad>,
    /// False when the desktop says no animations: no zoom, no pulses.
    pub motion: bool,
    /// When the window opened, for the clock that moves pulses.
    started: Instant,
    /// Each page's neighbourhood, for its mark; dropped on reload.
    minis: HashMap<String, Mini>,
    /// The die's fill pattern, by size and scale.
    fill: Option<((u32, u32), Picture)>,
    /// The key on the die even when it doesn't fit beside the cells: the
    /// guide's map key chapter turns it on while it's open.
    pub key: bool,
    /// The in-app guide, while open (F1; `guide.rs`).
    pub guide: Option<guide::GuideState>,
    /// The last change, for "Just changed" (it stays after the message).
    last_change: Option<String>,
    /// The review list's bookkeeping (`review_state.rs`): what it has
    /// confirmed while open and what the project folders use.
    review: ReviewState,
    /// The agents board's bookkeeping (`board_state.rs`): the research
    /// agents, their runs and records, the cost and sync lamps.
    pub board: AgentsBoard,
    /// Buttons drawn last frame, for clicks.
    buttons: Vec<(Rect, Button)>,
    /// A cut-off name under the pointer, shown whole this frame.
    tip: Option<(Rect, String)>,
    /// The selection's cut-off name, shown whole this frame when nothing
    /// under the pointer has a tip (and the preview can't show it).
    tip_sel: Option<(Rect, String)>,
    /// Pointer over the hub (not while zooming) and active OS file drag target.
    hover_state: file_drop::HoverState,
    /// The tooltip drawn last frame: over what, and its words (for tests).
    #[cfg(test)]
    tip_shown: Option<(Rect, String)>,
    /// Tests: the last frame's text, made and put (`scene/text_log.rs`).
    #[cfg(test)]
    made: TextLog,
    found: Vec<(Rect, String)>,
    /// The centre's text being written (Ctrl+E).
    pub edit: Option<BodyEdit>,
    /// Mouse drag and multi-click selection state for `edit`.
    edit_mouse: edit_pane::EditMouse,
    /// Where text that can't be saved is kept.
    pub unsaved: PathBuf,
    /// `[[Name]]` links in the notes and the pick list's rows, drawn last
    /// frame, for clicks.
    note_links: pane_select::NoteLinks,
    pick_rows: Vec<(Rect, String)>,
    /// The thought picked up with Ctrl+C, to drop as a link with Ctrl+V.
    pub hold: Option<String>,
    /// The subject pages are seen through; None is "All". Kept in `lens_file`.
    pub lens: Option<String>,
    pub lens_file: PathBuf,
    /// The first row the box shows, when it has more rows than fit.
    found_first: usize,
    // ---- the mockup's small motions (`motion.rs`) ----
    /// Counters and lines that roll when they change.
    reels: crate::motion::Reels,
    /// Pages an agent made that haven't been visited this session.
    new_lights: crate::motion::NewLights,
    /// The settings (`settings.rs`): the ripple, its strength, and the idle
    /// pulse on the buses (P, or the pane), kept in `settings_file`. The
    /// old `pulse_file` is only read, for what P said before.
    pub settings: crate::settings::Settings,
    /// The settings as this window last read or kept them: a save writes
    /// only the fields that changed since (`settings::save`), so a second
    /// window's change isn't put back.
    pub settings_kept: crate::settings::Settings,
    pub settings_file: PathBuf,
    pub pulse_file: PathBuf,
    /// Every theme (`themes.rs`): the built-in ones, and the user's from his
    /// folder once the window (or a `--saved` shot) reads it.
    pub themes: crate::themes::Registry,
    /// the user's theme folder, checked about once a second for a saved file
    /// (live reload); None until the window watches it.
    pub(crate) theme_watch: Option<crate::themes::Watch>,
    /// When the LINE / LOCAL switch last slid (`line.rs`): its knob moves
    /// over `line::SLIDE`, once.
    line_slid: Option<Instant>,
    /// The settings pane, while it's open (Ctrl+,): it takes the notes' place.
    pub settings_pane: Option<settings_pane::Pane>,
    /// Direction A Side Pane Studio, while open (`Ctrl+Shift+D`).
    pub(super) studio: Option<studio::StudioPane>,
    /// Collapsible inline Properties metadata & source editor (`Ctrl+I`).
    props: Option<props::PropsPane>,
    /// The explainer player, while it's open (Enter on a video page): it
    /// takes the notes' place (`player_pane.rs`).
    pub player: Option<Box<player_pane::PlayerPane>>,
    /// An explainer's export, running or done (it outlives the player).
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    pub exporting: Option<player_pane::Exporting>,
    /// Where the player's sounds go: silent until an audio library is
    /// approved (`explainer::sound`).
    #[cfg(feature = "explainer")]
    pub sound_out: Box<dyn crate::explainer::sound::Backend>,
    /// Where exports go (`~/Videos/Delve`).
    #[cfg(feature = "explainer")]
    pub videos_dir: PathBuf,
    /// The ripple on the die's dots: rings and the wake round the pointer.
    ripples: crate::ripple::Ripples,
    /// Whether the window has the keyboard (the idle pulse rests without it).
    pub focused: bool,
    /// The window can't be seen: no frames for motion (X11 says so; Wayland
    /// doesn't, which is why blinks also rest without focus).
    pub hidden: bool,
    /// The idle pulse and blinking lights at all: the window's, not a
    /// shot's (unless `--motion` asks for one).
    pub ambient: bool,
    /// Shots: the clock for pulses and blinks, in seconds, instead of the
    /// time since opening.
    pub clock: Option<f32>,
    /// When this frame is drawn (for the reels, slides and fills).
    frame_now: Instant,
    /// The trail's chain last drawn, and its names sliding in (`nav::Trail`).
    trail: nav::Trail,
    /// When each review row was confirmed with the list open (its trace fills).
    review_filled: HashMap<(String, Option<String>), Instant>,
    /// Shots (`--motion lights`): pages drawn with a "new" light.
    shot_new: HashSet<String>,
    // ---- the key caps on the bars (`caps.rs`) ----
    /// Shared Action Registry (`keymap.toml` + enabled plugin actions).
    pub actions: delve::actions::ActionRegistry,
    /// The caps drawn this frame, where and which key.
    caps: Vec<caps::Placed>,
    /// The bar's groups as drawn last frame, after any dropped to fit (`bar.rs`).
    bar_shown: Vec<bar::BarGroup>,
    /// The bar button the pointer rests on, previewing its effect (`signal.rs`).
    peek: signal::Peek,
    /// A pressed button's signal to what it changed.
    pulse: Option<signal::Pulse>,
    /// The trail's names drawn this frame: their place on the chain and where.
    crumbs: Vec<(usize, Rect)>,
    /// The cap under the pointer, and the lifts easing.
    cap_pointer: Option<caps::CapId>,
    /// Cap pointer-inside, press/swallow, and held/tapped keyboard state (`caps.rs`).
    cap_input: caps::CapInput,
    cap_hover: caps::Hover,
    // ---- attention: one-shot motions that answer what the user did ----
    /// The card under the pointer, lit with its way back to the page.
    hover_lit: crate::motion::Lit<Selection>,
    /// A source tick (via) under the pointer: its card and which tick.
    via_lit: crate::motion::Lit<(Selection, usize)>,
    /// A source line in the notes under the pointer, by its number.
    source_lit: crate::motion::Lit<usize>,
    /// A source lit from the notes' keys (Enter on its line), by its number.
    source_keyed: crate::motion::Lit<usize>,
    /// Source lines drawn last frame, for pointing: where, and the number.
    source_rows: Vec<(Rect, usize)>,
    /// The notes have the keys (Tab from the map), not the map. Only while
    /// no box, chat or writing is open (`notes_have_keys`).
    notes_keys: bool,
    /// What's running's title has the keys (Tab from the notes), where
    /// Space folds or opens the board (`board_has_keys`).
    board_keys: bool,
    /// The link or source outlined in the notes: its place in the notes'
    /// targets (reading order).
    notes_at: Option<usize>,
    /// A source line to scroll into view on the next frame (its tick was
    /// just pointed at).
    reveal: Option<usize>,
    /// The selection as last drawn (the page, which, and its frame), and
    /// the glide from the old frame when it moved.
    drawn_selection: Option<(String, Selection, Rect)>,
    glide: Option<(Rect, Instant)>,
    /// Landing on a page: when the ring closes on it (after the zoom), and
    /// the page you came from (its card glows if it's on the new die).
    arrived: Option<(Instant, Option<String>)>,
    /// The page on the die and every page around it, as last laid out, to
    /// notice one that appears while you watch; and when each such new
    /// card's trace began to draw in.
    die_seen: Option<(String, HashSet<String>)>,
    drawing_in: HashMap<String, Instant>,
    /// When each NEW light first showed (it blinks a few times from then).
    new_seen: HashMap<String, Instant>,
    /// Links whose label just changed: how their trace was drawn, and when.
    relabels: HashMap<(String, String), (crate::silicon::Trace, Instant)>,
    /// Ctrl+K open with a query: cards that don't match it fade back. The
    /// key is the query (kept while it fades out after Find closes).
    find_lit: crate::motion::Lit<String>,
    /// The lens just changed from this one (None: All), and when.
    lens_change: Option<(Option<String>, Instant)>,
    /// Sides that have nudged ("scroll for more") on this page, and when
    /// each nudge began.
    nudged: HashSet<Group>,
    nudges: HashMap<Group, Instant>,
    // ---- the Navigator and the models (step 3) ----
    /// The chat, while it's open (Ctrl+J): it takes the notes' place.
    pub chat: Option<chat::Pane>,
    /// The short list of models under a chip, while it's open.
    pub picker: Option<chat::Picker>,
    /// What each backend's sign-in check said.
    pub sign_ins: chat::SignIns,
    /// Tests and shots: calls and runs are kept here instead of started.
    pub dry: Option<chat::Dry>,
    /// The models Expand and Ask run on (Opus unless the user picks another).
    pub expand_model: crate::models::ModelId,
    pub ask_model: crate::models::ModelId,
    /// Model names drawn last frame (their full name shows on hover), and
    /// where the pointer is (logical).
    model_tips: Vec<Rect>,
    pointer: (f32, f32),
    /// The model chips drawn last frame, for their pickers.
    chat_chip: Option<Rect>,
    box_chip: Option<Rect>,
    /// The right-click menu, while it's open (`menu.rs`).
    pub menu: Option<menu::Menu>,
    /// Text the menu's Copy title put out for the clipboard; the window
    /// takes it (`wl-copy`).
    pub copied: Option<String>,
    /// The open box's own area, drawn last frame (a right-click there
    /// opens nothing).
    find_box: Option<Rect>,
    /// A finished run's debrief, open in the notes' place (`debrief_pane.rs`).
    pub debrief: Option<debrief_pane::Pane>,
    /// The page stops of each run whose debrief was opened this session,
    /// by run: its board card says REVIEWED once each is handled.
    pub(super) walked: HashMap<String, Vec<crate::debrief::Stop>>,
    /// When the shown debrief stop's lit links start drawing in (its map
    /// move lands then; `connects.rs`). None: no stop arrived with motion.
    pub(super) connects_from: Option<Instant>,
    /// The run log, while it's open (Ctrl+H, `runlog.rs`).
    pub run_log: Option<runlog::RunLog>,
    /// The upward status popover, while it's open (`status_popover.rs`).
    status_popover: Option<status_popover::StatusPopover>,
    /// The preview under the map (`preview.rs`): how tall the centre's
    /// children would like to be (by page and scale), the selected page's
    /// text laid out, and when its content last changed (it fades in).
    preview: preview::PreviewState,
    /// The palette asked for (kept in its file; Ctrl+Shift+T). The theme is
    /// the shown look's in it, or its dark one when it has no light one.
    pub palette: crate::theme::Palette,
    /// The look the theme and the fonts are for now (None: Silicon's
    /// faces, as the text engine starts, until `apply_style`).
    look_shown: Option<crate::looks::Style>,
    /// The faces the text engine was last given (a theme's `[fonts]`).
    fonts_shown: Option<crate::looks::Fonts>,
    /// The shown look's textures on the GPU, and whose they are (the look,
    /// and the theme's own files in place of its ones).
    textures: std::rc::Rc<HashMap<&'static str, Picture>>,
    textures_of: Option<(crate::looks::Style, &'static [(&'static str, &'static str)])>,
    /// Tests draw with a look of their own (one not built, a dark-only one).
    #[cfg(test)]
    look_override: Option<&'static dyn crate::looks::Look>,
    /// The window's own scale (`scale` is it times the UI size drawn:
    /// `sizes.rs`).
    pub window_scale: f32,
    /// The UI size drawn, as a factor: the setting's, or less where the
    /// window can't hold it (`sizes.rs`).
    ui_k: f32,
    /// HEALTH, while it's open (Ctrl+G, `health_pane.rs`): it takes the
    /// notes' place, or draws as a box over the map in a small window.
    pub health: Option<health_pane::Pane>,
    /// HEALTH's HUNCHES: where its list is read from (the runs folder and
    /// the saved fixes, how often it was read), and the pane kept aside
    /// while Ctrl+I's Properties is open (`hunches_props.rs`).
    pub hunches: health_pane::hunches_props::Hunches,
    /// The Files pane, while it's open (Ctrl+Shift+F, `files_pane.rs`):
    /// as HEALTH, the notes' place or a box over the map.
    pub files_pane: Option<files_pane::Pane>,
    /// The panes that show a document in the notes' place: Truth rules
    /// (`README.md`, `rules_pane.rs`) and the web reader (`web_pane.rs`).
    pub(super) docs: doc_panes::DocPanes,
    /// The model a gardener run uses (⇧G in HEALTH): its own, Opus 5.5
    /// unless the user steps it (Ctrl+M in the question); never Expand's or
    /// Ask's. Kept until Delve closes, as theirs are.
    pub gardener_model: crate::models::ModelId,
    /// The merge screen's scroll (logical pixels down, and the most), and
    /// the DROP it's for: another merge row starts at the top.
    merge_scroll: (Option<String>, f32, f32),
    /// The view in the map's place, while one is open (`cover.rs`): the
    /// lineage view (L) or the timeline (T), one at a time. Private to
    /// `scene`: outside it, every spot asks through a `cover_` method.
    cover: Option<cover::Cover>,
    /// LIKE THIS (step 10.1c, `like_this.rs`): the pages closest in
    /// meaning, in the side pane.
    like: like_this::LikeThis,
    /// What outlives an open cover: L's swap fade and its refusal cache,
    /// and T's swap (step 6.7b).
    cover_marks: cover::Marks,
    /// Page mode (Enter on the centre, polish 5d, `page_mode.rs`): the
    /// page in the map's place, in three columns. Not a cover.
    page_mode: Option<page_mode::PageMode>,
    /// The page window, while it's open (Dec 2 2026, `page_window.rs`):
    /// the side panel's parts are laid out in it (`Layout::pane_out`).
    page: Option<page_window::PageWindow>,
    /// While drawing the page window or reading its pointer: the main
    /// window's scale and UI scale, put back after (`on_page`).
    on_page: Option<(f32, f32)>,
    /// Counts `forget_drawn`: text held aside by `on_page` or `off_page`
    /// is dropped when it changed while they ran.
    drawn_era: u32,
    /// The PDF reader in the notes' place (10.2c-2, `pdf_pane.rs`): the
    /// open PDF, and where each PDF was left this session.
    pdf_pane: pdf_pane::Reader,
}

/// Sends text to the GPU, cut to the largest picture it takes (a cut, not a
/// stretch: the size shown is the size sent).
fn show(gpu: &Gpu, bitmap: crate::text::Bitmap, scale: f32) -> Shown {
    let max = gpu.max_side();
    let bitmap = bitmap.cropped(max, max).unwrap_or(bitmap);
    Shown { w: bitmap.w as f32 / scale, h: bitmap.h as f32 / scale, picture: gpu.picture(&[bitmap]), #[cfg(test)] words: String::new() }
}

/// The settings pane's least height under the die in a narrow window: its
/// heading and three rows.
const SETTINGS_MIN: f32 = 200.0;

/// Fast at first, settling at the end: 0 to 1.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The camera that draws `from` (a rectangle of the map) at `to`.
fn fit_camera(from: Rect, to: Rect) -> Camera {
    let k = if from.w > 0.0 { to.w / from.w } else { 1.0 };
    Camera { scale: k, offset: [to.x - from.x * k, to.y - from.y * k] }
}

impl Scene {
    pub fn new(dir: PathBuf) -> Self {
        let graph = graph::load(&dir);
        let stamp = graph::stamp(&dir);
        Scene::with_graph(dir, graph, stamp)
    }

    /// A scene on `dir` with its pages already loaded (`graph::load`) and
    /// stamped (`graph::stamp`): a batch of shots loads a library once.
    pub fn with_graph(dir: PathBuf, graph: graph::Graph, stamp: (Option<std::time::SystemTime>, usize)) -> Self {
        let paths = board_state::ScenePaths::for_dir(&dir);
        let palette = crate::theme::read_palette(&paths.palette);
        // Silicon's until the window reads the settings (`apply_style`).
        let theme = palette.theme();
        let hunches = health_pane::hunches_props::Hunches::new(health_pane::hunches::Source::new(paths.agents.clone(), paths.hunches));
        let board = AgentsBoard::new(paths.agents, dir.clone());
        #[cfg(test)]
        let ((actions, actions_err), (layout_cfg, layout_err)) = ((delve::actions::ActionRegistry::default_only(), None), (delve::layout::LayoutConfig::default(), None));
        #[cfg(not(test))]
        let ((actions, actions_err), (layout_cfg, layout_err)) = (delve::actions::ActionRegistry::load_or_default(), delve::layout::LayoutConfig::load_or_default());
        let nav = nav::NavState::with_pins_path(&dir, &graph, paths.pins);
        let home = graph.home_id().to_string();
        let path = depth::path(&graph, &home, &[]);
        let mut scene = Scene {
            board,
            dir,
            graph,
            theme,
            focus: home,
            history: Vec::new(),
            path,
            nav,
            bar_hover: None,
            selection: Selection::Center,
            hover: None,
            scroll: [0; 4],
            notes_scroll: 0.0,
            find: None,
            size: (1400.0, 900.0),
            scale: 1.0,
            layout: plex::layout(1400.0, 900.0, Counts::default(), 200.0, [0; 4], 200.0, false),
            layout_cfg: delve::layout::LayoutConfig::default(),
            neighbours: Neighbours::default(),
            fold: fold::Fold::default(),
            stamp,
            text: TextEngine::new(),
            cache: HashMap::new(),
            fits: HashMap::new(),
            wheel_rows: 0.0,
            undo: delve::session::UndoStack::new(),
            said: None,
            armed: None,
            written: Vec::new(),
            notes: None,
            zoom: None,
            last_map: Vec::new(),
            motion: true,
            started: crate::clock::now(),
            minis: HashMap::new(),
            fill: None,
            key: false,
            guide: None,
            last_change: None,
            review: ReviewState::default(),
            buttons: Vec::new(),
            tip: None,
            tip_sel: None,
            hover_state: file_drop::HoverState::default(),
            #[cfg(test)]
            tip_shown: None,
            #[cfg(test)]
            made: TextLog::default(),
            found: Vec::new(),
            hold: None,
            edit: None,
            edit_mouse: edit_pane::EditMouse::default(),
            unsaved: paths.unsaved,
            note_links: pane_select::NoteLinks::default(),
            pick_rows: Vec::new(),
            lens: read_lens(&paths.lens),
            lens_file: paths.lens,
            found_first: 0,
            reels: crate::motion::Reels::default(),
            new_lights: crate::motion::NewLights::default(),
            settings: crate::settings::Settings::default(),
            settings_kept: crate::settings::Settings::default(),
            settings_file: paths.settings,
            pulse_file: paths.pulse,
            themes: crate::themes::Registry::built_in(),
            theme_watch: None,
            line_slid: None,
            settings_pane: None,
            studio: None,
            props: None,
            player: None,
            exporting: None,
            #[cfg(feature = "explainer")]
            sound_out: Box::new(crate::explainer::sound::Silent::default()),
            #[cfg(feature = "explainer")]
            videos_dir: crate::explainer::export::videos_folder(),
            ripples: crate::ripple::Ripples::default(),
            focused: true,
            hidden: false,
            ambient: false,
            clock: None,
            frame_now: crate::clock::now(),
            trail: Default::default(),
            review_filled: HashMap::new(),
            shot_new: HashSet::new(),
            actions,
            caps: Vec::new(),
            bar_shown: Vec::new(),
            peek: signal::Peek::default(),
            pulse: None,
            crumbs: Vec::new(),
            cap_pointer: None,
            cap_input: caps::CapInput::default(),
            cap_hover: caps::Hover::default(),
            hover_lit: crate::motion::Lit::new(crate::motion::HOVER),
            via_lit: crate::motion::Lit::new(crate::motion::HOVER),
            source_lit: crate::motion::Lit::new(crate::motion::HOVER),
            source_keyed: crate::motion::Lit::new(crate::motion::HOVER),
            source_rows: Vec::new(),
            notes_keys: false,
            board_keys: false,
            notes_at: None,
            pictures: Default::default(),
            reveal: None,
            drawn_selection: None,
            glide: None,
            arrived: None,
            die_seen: None,
            drawing_in: HashMap::new(),
            new_seen: HashMap::new(),
            relabels: HashMap::new(),
            find_lit: crate::motion::Lit::new(crate::motion::FIND_FADE),
            lens_change: None,
            nudged: HashSet::new(),
            nudges: HashMap::new(),
            chat: None,
            picker: None,
            sign_ins: chat::SignIns::default(),
            dry: None,
            expand_model: crate::models::ModelId::research(),
            ask_model: crate::models::ModelId::research(),
            model_tips: Vec::new(),
            pointer: (-1.0, -1.0),
            chat_chip: None,
            box_chip: None,
            menu: None,
            copied: None,
            find_box: None,
            debrief: None,
            walked: HashMap::new(),
            connects_from: None,
            run_log: None,
            status_popover: None,
            preview: preview::PreviewState::default(),
            palette,
            look_shown: None,
            fonts_shown: None,
            textures: Default::default(),
            textures_of: None,
            #[cfg(test)]
            look_override: None,
            window_scale: 1.0,
            ui_k: 1.0,
            health: None,
            hunches,
            files_pane: None,
            docs: Default::default(),
            gardener_model: crate::models::ModelId::research(),
            merge_scroll: (None, 0.0, 0.0),
            cover: None,
            like: Default::default(),
            cover_marks: Default::default(),
            page_mode: None,
            page: None,
            on_page: None,
            drawn_era: 0,
            pdf_pane: Default::default(),
        };
        scene.apply_layout_cfg(layout_cfg);
        if let Some(err) = layout_err {
            eprintln!("delve: {err}");
            scene.say(err, true);
        }
        if let Some(err) = actions_err {
            eprintln!("delve: {err}");
            scene.say(err, true);
        } else {
            for w in scene.actions.warnings() {
                eprintln!("delve: {w}");
            }
            if let Some(first) = scene.actions.conflicts().first() {
                for c in scene.actions.conflicts() {
                    eprintln!(
                        "delve: keymap.toml conflict in {} scope on '{}': kept '{}', ignored '{}'",
                        c.scope.as_str(),
                        c.key,
                        c.kept_action,
                        c.dropped_action
                    );
                }
                let msg = format!(
                    "keymap.toml: duplicate {} binding {} ({} kept, {} ignored)",
                    first.scope.as_str(),
                    first.key,
                    first.kept_action,
                    first.dropped_action
                );
                scene.say(msg, true);
            }
        }
        scene
    }

    /// Replaces this scene's Action Registry (tests and custom keymaps).
    #[cfg(test)]
    pub fn with_actions(mut self, actions: delve::actions::ActionRegistry) -> Self {
        self.actions = actions;
        self
    }

    #[cfg(test)]
    pub fn bar_shown(&self) -> &[bar::BarGroup] {
        &self.bar_shown
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.size = (width, height);
        // The UI size is a zoom on the window's scale (`sizes.rs`), set by
        // `relayout`.
        self.window_scale = scale.max(0.5);
        self.relayout();
    }

    fn logical(&self) -> (f32, f32) {
        (self.size.0 / self.scale, self.size.1 / self.scale)
    }

    pub fn thought(&self) -> &Thought {
        self.graph.get(&self.focus).or_else(|| self.graph.get(self.graph.home_id())).expect("the home page always exists")
    }

    pub fn list(&self, group: Group) -> &[Neighbour] {
        match group {
            Group::Parents => &self.neighbours.parents,
            Group::Jumps => &self.neighbours.jumps,
            Group::Children => &self.neighbours.children,
            Group::Siblings => &self.neighbours.siblings,
        }
    }

    /// Reads the folder again if anything in it changed. True when it did.
    pub fn reload_if_changed(&mut self) -> bool {
        let stamp = graph::stamp(&self.dir);
        if stamp == self.stamp {
            return false;
        }
        self.reload();
        true
    }

    /// Reads the folder again now, keeping the selected thought selected
    /// wherever it now sits.
    pub fn reload(&mut self) {
        self.stamp = graph::stamp(&self.dir);
        let before = self.selection;
        let selected = self.selected_id(before);
        let buses = self.buses();
        self.graph = graph::load(&self.dir);
        self.nav.invalidate_search();
        self.notes = None;
        self.preview.kid_need = None;
        self.preview.cache = None;
        // An open debrief's links are matched to the pages again.
        self.side_pane_reload();
        self.target_reloaded();
        self.minis.clear();
        self.history.retain(|id| self.graph.thoughts.contains_key(id));
        self.relayout();
        if let (Selection::Cell(group, _), Some(id)) = (before, selected) {
            self.selection = Selection::Center;
            self.select(group, &id);
        }
        // An agent page that landed in a fold lights its cell once.
        self.fold_arrivals(&buses, crate::clock::now());
        // HEALTH, while open, reads the library again.
        self.health_refresh();
        // So does a view in the map's place (lineage, the timeline).
        self.cover_reload();
        // An open review list whose last rows left (the phone kept a page)
        // keeps its chosen row on a real one.
        self.review_clamp();
        self.sync_props_from_graph();
    }

    /// Selects `id` on one side, scrolled into view. False if it isn't there.
    fn select(&mut self, group: Group, id: &str) -> bool {
        let Some(index) = self.list(group).iter().position(|n| n.id == id) else { return false };
        // A side this size hides (the hub-only die) can't hold the selection.
        if self.layout.hidden.iter().any(|(g, _)| *g == group) {
            return false;
        }
        self.selection = Selection::Cell(group, index);
        let at = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
        if let Some(g) = self.layout.group(group) {
            self.scroll[at] = plex::scroll_to(g, index);
        }
        self.relayout();
        true
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod learning_curve_2_tests;
#[cfg(test)]
mod editable_home_tests;
#[cfg(test)]
mod home_look_tests;
#[cfg(test)]
mod rules_pane_tests;
#[cfg(test)]
mod source_links_tests;
#[cfg(all(test, feature = "shot-harness"))]
mod selection_contrast_tests;
