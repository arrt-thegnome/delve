//! Delve's styles: whole-app looks. Five were built; **Silicon rig** is
//! kept beside Default, and Silicon (as a choice), Machine, Oscilloscope
//! and Bakelite were retired (their code is at the git tag
//! `delve-styles-last`). The seam stays so a rebuilt Bakelite can plug
//! back in.
//!
//! The seam: the scene works out where everything goes (`plex.rs` and
//! `plex/`, `scene/*.rs`) and what it means; a `Look` draws it. Every visual part of
//! the window is a method here, given the rect it fills and what it needs
//! to know (its state, its colour, its ends), and it returns quads. Text is
//! still put down by the scene, in the look's fonts (`fonts`) and its
//! palette's colours (`palette`).
//!
//! Every part has a default: Silicon's drawing (`silicon.rs`, the base
//! Silicon rig builds on). A new look overrides the parts it changes and
//! inherits the rest, so it can be built and shot a part at a time.
//!
//! A trait, not one enum with a match per part: each style is one file
//! that an agent writes alone (no shared match to edit, so two can build
//! at once without touching each other's code), and the defaults let a
//! half-built look run.
//!
//! To add a look (say Bakelite, rebuilt):
//! 1. `looks/bakelite.rs`: `pub struct Bakelite;` and `impl Look for
//!    Bakelite { fn style(&self) -> Style { Style::Bakelite } ... }`, with
//!    its palettes, fonts and the parts it draws. The old one is at the
//!    tag `delve-styles-last`, with the parts it used that went with it.
//! 2. `Style::Bakelite` in `Style`, `ALL`, `word` and `name` (`style.rs`);
//!    `mod bakelite;` below, and its line in `built` (`style.rs`):
//!    `Style::Bakelite => Some(&bakelite::Bakelite),`. With two styles,
//!    Ctrl+Shift+S goes round again (`next`).
//! 3. Fonts it ships in `share/fonts/` (with each font's licence file),
//!    named in `bundled_fonts` with `include_bytes!` and by family in
//!    `fonts`. Textures in `share/textures/` (PNG), named in `textures`,
//!    drawn with `tiled`.

pub mod default;
mod default_action_icons;
mod default_icons;
mod default_routes;
pub mod silicon;
mod silicon_rig;
mod style;

use std::collections::HashMap;
use std::rc::Rc;

pub use default::DefaultLook;
pub use default_action_icons::{ActionIcon, MENU_ICON_SIDE};
pub use silicon::{px, Mini, Outline, Trace};
pub use silicon_rig::{Effects, Mat, Rig};
pub use style::{built, chosen_words, shown, Style, ONE_STYLE};

use crate::gpu::{Picture, Quad};
use crate::plex::Rect;
use crate::text::Bitmap;
use crate::theme::{Palette, Rgb, Theme};

/// How connectors (buses, traces, sibling wires) are routed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Connectors {
    Curved,
    #[default]
    Orthogonal,
}

impl Connectors {
    pub fn word(self) -> &'static str {
        match self {
            Connectors::Curved => "curved",
            Connectors::Orthogonal => "orthogonal",
        }
    }

    pub fn parse(word: &str) -> Option<Connectors> {
        match word.trim().to_ascii_lowercase().as_str() {
            "curved" => Some(Connectors::Curved),
            "orthogonal" => Some(Connectors::Orthogonal),
            _ => None,
        }
    }
}

/// Optional geometric shape settings from a theme file's `[shape]` table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub connectors: Connectors,
    pub connector_width: f32,
    pub corner_radius: f32,
    pub dot_grid: bool,
}

impl Default for Shape {
    /// Silicon rig's defaults: orthogonal, 1.25 px, sharp corners, dot grid on.
    fn default() -> Self {
        Shape { connectors: Connectors::Orthogonal, connector_width: 1.25, corner_radius: 0.0, dot_grid: true }
    }
}

impl Shape {
    /// Default look's defaults: curved, 1.25 px, 8 px rounded corners, no dot grid.
    pub const DEFAULT_LOOK: Shape = Shape { connectors: Connectors::Curved, connector_width: 1.25, corner_radius: 8.0, dot_grid: false };
}

/// The theme a look draws with in `palette`: that palette, or its dark
/// one when it has no such palette (a dark-only style).
pub fn theme_of(look: &dyn Look, palette: Palette) -> Theme {
    look.palette(palette).or_else(|| look.palette(Palette::Dark)).unwrap_or_else(Theme::dark)
}

/// The faces a look wants for each text role, best first; the first one
/// installed (or bundled) is used, else the generic face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fonts {
    /// Names, notes, sentences (`Face::Read`). Generic: sans-serif.
    pub read: &'static [&'static str],
    /// Labels, counts, keys, dates (`Face::Data`). Generic: monospace.
    pub data: &'static [&'static str],
    /// Titles: the hub's and the side panel's heading (`Face::Display`).
    /// Generic: sans-serif.
    pub display: &'static [&'static str],
    /// The name in the top bar, DELVE (`Face::Brand`). Generic: monospace.
    pub brand: &'static [&'static str],
}

/// A tiling picture a look ships, from `share/textures/`.
#[derive(Debug, Clone, Copy)]
pub struct TextureFile {
    /// What the look's parts ask for it by.
    pub name: &'static str,
    /// The PNG's bytes (`include_bytes!`).
    pub png: &'static [u8],
}

/// A PNG into RGBA pixels.
pub fn decode(png: &[u8]) -> Result<Bitmap, String> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| format!("not a PNG: {e}"))?.to_rgba8();
    let (w, h) = image.dimensions();
    Ok(Bitmap { w, h, data: image.into_raw() })
}

/// What every part draws with: the palette, the window's scale and the
/// look's textures (loaded on the GPU).
pub struct Ctx {
    pub t: Theme,
    pub s: f32,
    #[allow(dead_code)] // Read by the first look with a texture.
    pub textures: Rc<HashMap<&'static str, Picture>>,
}

// The texture helpers wait for the first look with a texture (wave 2).
#[allow(dead_code)]
impl Ctx {
    pub fn new(t: Theme, s: f32) -> Ctx {
        Ctx { t, s, textures: Rc::default() }
    }

    /// The look's texture by name, once loaded.
    pub fn texture(&self, name: &str) -> Option<&Picture> {
        self.textures.get(name)
    }

    /// Logical rect to whole physical pixels: x, y, w, h.
    pub fn round(&self, r: Rect) -> (f32, f32, f32, f32) {
        let s = self.s;
        ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round())
    }

    /// Texture `name` repeated across `r` (logical px), each tile `tile`
    /// logical px wide, tinted `rgb` (white keeps its colours). Nothing
    /// until it's loaded.
    pub fn tiled(&self, name: &str, r: Rect, tile: f32, rgb: Rgb, alpha: f32) -> Option<Quad> {
        let (x, y, w, h) = self.round(r);
        self.texture(name).map(|p| Quad::tiled(x, y, w, h, p, tile * self.s, rgb, alpha))
    }
}

/// A plate's state, for its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlateState {
    pub selected: bool,
    /// The pointer is on it.
    pub hovered: bool,
    /// The selection's ring is on it (selected, and not gliding).
    pub ringed: bool,
    /// An agent made the page.
    pub proposed: bool,
}

/// A plate's colours: its ground, its name's ink, its words' ink, its edge
/// and the edge's width (logical px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateInks {
    pub fill: Rgb,
    pub ink: Rgb,
    pub ink2: Rgb,
    pub edge: Rgb,
    pub width: f32,
}

/// A cell's plate (or the key's sample of an outline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plate {
    pub rect: Rect,
    pub outline: Outline,
    pub fill: Rgb,
    pub edge: Rgb,
    pub width: f32,
    /// Outside the lens (a hunch is dashed by its outline anyway).
    pub dashed: bool,
}

/// A bottom-panel key's state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyState {
    /// Doesn't apply now: it stays in place, dimmed.
    Dim,
    Rest,
    /// The pointer on it, 0 to 1.
    Lifted(f32),
    Pressed,
}

/// A bottom-panel key cap: the word on top, the key under it (the scene
/// puts both, in `key_inks`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyCap {
    /// The whole key, its base included.
    pub rect: Rect,
    /// How far the top sits above its base (a press sinks it this far;
    /// the scene puts the words on the top).
    pub depth: f32,
    /// A Ctrl key (the other colour, after the CTRL divider).
    pub ctrl: bool,
    pub state: KeyState,
    /// A lamp on the cap (an agent running, labels to review).
    pub lamp: Option<Rgb>,
}

/// How much a cap's fill changes lifted and pressed, as contrast ratios
/// toward white and toward black (the same measure as the idle pulse's).
/// (Tuned from shots, Nov 26 2026: 1.25 and 1.2 barely showed on the dark die.)
const LIFT_RATIO: f32 = 1.3;
const PRESS_RATIO: f32 = 1.35;
/// How far a lifted dark cap's edge goes toward its highlight (the dark
/// bench hides the shadow, so the edge carries the lift there). A light cap
/// keeps its edge: paled, it would soften the outline instead.
const EDGE_LIFT: f32 = 0.4;

/// A cap's colours: at rest (the theme's), lifted, pressed, its top
/// highlight and the shadow under it. (Moved here from `scene/caps.rs` in
/// refactor 2c, Dec 3 2026, so the looks don't reach into the scene.)
#[derive(Debug, Clone, Copy)]
pub struct CapLook {
    pub rest: Rgb,
    pub lifted: Rgb,
    pub pressed: Rgb,
    pub highlight: Rgb,
    pub shadow: Rgb,
    /// How far the edge goes toward the highlight, lifted (`EDGE_LIFT` on
    /// a dark cap, none on a light one).
    pub edge_lift: f32,
}

impl CapLook {
    /// A plain key's (`kbd`).
    pub fn of(t: &Theme) -> CapLook {
        CapLook::of_fill(t, t.kbd)
    }

    /// A key of colour `fill` (the machine panel's Ctrl keys are `kbd_ctrl`).
    pub fn of_fill(t: &Theme, fill: Rgb) -> CapLook {
        use crate::motion::{breathe, lift_top};
        const WHITE: Rgb = [255, 255, 255];
        const BLACK: Rgb = [0, 0, 0];
        let lifted = breathe(fill, WHITE, lift_top(fill, WHITE, LIFT_RATIO));
        let pressed = breathe(fill, BLACK, lift_top(fill, BLACK, PRESS_RATIO));
        // The top edge catches the light; the shadow is the bench's, deeper.
        let highlight = breathe(t.kbd_edge, WHITE, 0.55);
        let shadow = breathe(t.bench, BLACK, 0.6);
        let dark = fill.iter().map(|&v| v as u32).sum::<u32>() < 384;
        CapLook { rest: fill, lifted, pressed, highlight, shadow, edge_lift: if dark { EDGE_LIFT } else { 0.0 } }
    }
}

/// Everything a style draws. Logical pixels in (as the scene lays them
/// out), physical quads out. Defaults are Silicon's.
pub trait Look: Sync {
    fn style(&self) -> Style;

    // ----- Palettes, fonts, files -----

    /// Its palette, or None when it has no such palette (a dark-only style
    /// answers None for Light, and Ctrl+Shift+T says so).
    fn palette(&self, palette: Palette) -> Option<Theme> {
        Some(palette.theme())
    }

    /// Fonts it ships (`include_bytes!("../../../../share/fonts/…")`), loaded
    /// into the font system when Delve starts.
    fn bundled_fonts(&self) -> &'static [&'static [u8]] {
        &[]
    }

    /// Tiling textures it ships, loaded on the GPU when it's shown.
    fn textures(&self) -> &'static [TextureFile] {
        &[]
    }

    /// Words and marks on the look's own materials, checked as a theme
    /// loads (`themes.rs`) beside `Theme::checks`. Silicon: none.
    fn material_checks(&self, _t: &Theme) -> Vec<crate::theme::Check> {
        Vec::new()
    }

    // ----- The top bar -----

    /// The bar's ground (`r` from the window's top left).
    fn top_bar(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::top_bar(c, r)
    }
    /// The rule under it, drawn last of all.
    fn top_rule(&self, c: &Ctx, top: Rect) -> Vec<Quad> {
        silicon::top_rule(c, top)
    }
    /// The brand's icon before DELVE, `size` square from (x, y).
    fn brand(&self, c: &Ctx, x: f32, y: f32, size: f32) -> Vec<Quad> {
        silicon::chip(x, y, size, &c.t, c.s)
    }
    /// The lens control, turned to `turn` (0 is All).
    fn lens_knob(&self, c: &Ctx, cx: f32, cy: f32, size: f32, turn: usize) -> Vec<Quad> {
        silicon::turret(cx, cy, size, turn, &c.t, c.s)
    }
    /// How far in: `levels` deep, `size` square from (x, y). Also before
    /// each name on the trail.
    fn depth(&self, c: &Ctx, x: f32, y: f32, size: f32, levels: usize) -> Vec<Quad> {
        silicon::nested(x, y, size, levels, &c.t, c.s)
    }
    /// A word button (REVIEW 3, the label and stance switches, KEEP ALL):
    /// `ink` marks it when lit.
    fn word_button(&self, c: &Ctx, r: Rect, lit: bool, ink: Rgb) -> Vec<Quad> {
        silicon::word_button(c, r, lit, ink)
    }
    /// The held page's chip (HOLDING … ×).
    fn held(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::held(c, r)
    }
    /// A small key cap (the top bar's Ctrl+K): `lift` 0 to 1 under the
    /// pointer, `down` while pressed (`r` already sunk). Its word is put in
    /// `t.ink`.
    fn key_cap(&self, c: &Ctx, r: Rect, lift: f32, down: bool) -> Vec<Quad> {
        silicon::key_cap(c, r, lift, down)
    }

    // ----- The die -----

    /// The pattern over the die's ground, white on nothing, `w` × `h`
    /// physical px (the ripple lifts its dots; None: no pattern).
    fn die_fill(&self, w: u32, h: u32, s: f32) -> Option<Bitmap> {
        Some(silicon::fill_mask(w, h, s))
    }
    /// The die's ground, with `fill` (its pattern on the GPU) over it.
    fn die_ground(&self, c: &Ctx, die: Rect, fill: Option<&Picture>) -> Vec<Quad> {
        silicon::die_ground(c, die, fill)
    }
    /// One of the trail's frames round the die (the innermost is this level).
    fn trail_frame(&self, c: &Ctx, r: Rect, innermost: bool) -> Vec<Quad> {
        silicon::trail_frame(c, r, innermost)
    }
    /// A bus through `points`, `width` wide, in its group's `colour`.
    fn bus(&self, c: &Ctx, points: &[[f32; 2]], width: f32, colour: Rgb) -> Vec<Quad> {
        silicon::bus(points, width, colour, c.s)
    }
    /// The breath's (or the hover's) glow round a bus, `strength` 0 to 1.
    fn halo(&self, c: &Ctx, points: &[[f32; 2]], width: f32, colour: Rgb, strength: f32) -> Vec<Quad> {
        silicon::halo(points, width, colour, strength, c.s)
    }
    /// An agent's pulse moving along a bus from its first point to its
    /// last (on the GPU's clock), its dashes `phase` logical pixels in.
    fn pulse(&self, c: &Ctx, points: &[[f32; 2]], phase: f32, colour: Rgb) -> Vec<Quad> {
        silicon::pulse(points, phase, colour, c.s)
    }
    /// The trace from the bus (`from`) to a cell's mark (`to`), built to say
    /// how sure the link is; `metal` is the bus's colour.
    fn trace(&self, c: &Ctx, from: [f32; 2], to: [f32; 2], kind: Trace, metal: Rgb) -> Vec<Quad> {
        silicon::trace(from, to, kind, metal, &c.t, c.s)
    }
    /// A sibling's line to its bus (it isn't a link).
    fn sibling_wire(&self, c: &Ctx, from: [f32; 2], to: [f32; 2], colour: Rgb) -> Vec<Quad> {
        silicon::bus(&[from, to], 1.0, colour, c.s)
    }
    /// The glow round a trace whose label just changed (the scene fades it).
    fn trace_glow(&self, c: &Ctx, from: [f32; 2], to: [f32; 2]) -> Vec<Quad> {
        silicon::bus(&[from, to], 10.0, c.t.focus, c.s)
    }
    /// A cell's mark (where its trace lands): its neighbourhood in `mini`.
    fn mark(&self, c: &Ctx, r: Rect, mini: Mini, selected: bool) -> Vec<Quad> {
        silicon::mark(r, mini, &c.t, if selected { c.t.focus } else { c.t.cell_edge }, c.s)
    }
    /// A plate's colours for its state.
    fn plate_inks(&self, t: &Theme, state: PlateState) -> PlateInks {
        silicon::plate_inks(t, state)
    }
    /// A plate: its ground and its outline, built for its kind.
    fn plate(&self, c: &Ctx, p: Plate) -> Vec<Quad> {
        silicon::cell(p.rect, p.outline, p.fill, p.edge, p.width, p.dashed, c.s)
    }
    /// A plate in a cut row fading toward the die at its `top` (or bottom).
    fn plate_cut(&self, c: &Ctx, r: Rect, top: bool) -> Vec<Quad> {
        silicon::plate_cut(c, r, top)
    }
    /// The NEW light's ground `r`, its lamp at `lamp` when lit (the scene
    /// puts NEW in `t.new_ink`).
    fn new_light(&self, c: &Ctx, r: Rect, lamp: Option<[f32; 2]>, size: f32) -> Vec<Quad> {
        silicon::new_light(c, r, lamp, size)
    }
    /// A bus's name tag: its ground and the bus's swatch before the words.
    fn badge(&self, c: &Ctx, ground: Rect, swatch: Rect, metal: Rgb) -> Vec<Quad> {
        silicon::badge(c, ground, swatch, metal)
    }
    /// The hub (the page you're on): its ring and plate.
    fn hub(&self, c: &Ctx, r: Rect, outline: Outline, selected: bool) -> Vec<Quad> {
        silicon::hub(c, r, outline, selected)
    }
    /// The hub's edge lit (`k` 0 to 1) while a card's way home is pointed at.
    fn hub_lit(&self, c: &Ctx, r: Rect, colour: Rgb, k: f32) -> Vec<Quad> {
        silicon::edge(c, r, 0.01, 3.0, colour, k)
    }
    /// The selection's frame while it glides between cards.
    fn selection_frame(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::edge(c, r, 0.01, 2.0, c.t.focus, 1.0)
    }
    /// A lit edge round `r` (arrivals, previews, the signal landing, the
    /// notes with the keys): `width` logical px, `radius` physical.
    fn edge(&self, c: &Ctx, r: Rect, radius: f32, width: f32, colour: Rgb, alpha: f32) -> Vec<Quad> {
        silicon::edge(c, r, radius, width, colour, alpha)
    }
    /// A source tick lit, at `p` (logical), `level` 0 to 1.
    fn via_lit(&self, c: &Ctx, p: [f32; 2], level: f32) -> Vec<Quad> {
        vec![Quad::square_outline(p[0] * c.s, p[1] * c.s, (11.0 * c.s).round(), px(2.0, c.s), c.t.focus, level)]
    }

    // ----- The key, the scale bar, the preview, tooltips -----

    /// The key's (legend's) ground; its samples are `trace` and `plate`.
    fn legend(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::legend(c, r)
    }
    /// The scale bar's − or + (`plus`), `size` square from `x`, centred on
    /// `cy`: `on` when there's somewhere to go, `lit` under the pointer.
    #[allow(clippy::too_many_arguments)] // Reads like the other parts.
    fn scale_knob(&self, c: &Ctx, x: f32, cy: f32, size: f32, on: bool, lit: bool, plus: bool) -> Vec<Quad> {
        silicon::scale_knob(c, x, cy, size, on, lit, plus)
    }
    /// The scale bar's rail, `w` long from `x`, on `cy`.
    fn scale_rail(&self, c: &Ctx, x: f32, cy: f32, w: f32) -> Vec<Quad> {
        silicon::scale_rail(c, x, cy, w)
    }
    /// A tick for a page on the chain: `here` is this one, `lit` pointed at.
    fn scale_tick(&self, c: &Ctx, x: f32, cy: f32, here: bool, lit: bool) -> Vec<Quad> {
        silicon::scale_tick(c, x, cy, here, lit)
    }
    /// The selected cell's preview box, on the empty die.
    fn preview(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::preview(c, r)
    }
    /// A tooltip's box.
    fn tooltip(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::tooltip(c, r)
    }

    // ----- The side panel -----

    /// The heading (THE PAGE, its title): its ground, and the panel's left
    /// rule down to `bottom` (the machine panel's top).
    fn heading(&self, c: &Ctx, r: Rect, bottom: f32) -> Vec<Quad> {
        silicon::heading(c, r, bottom)
    }
    /// The rule under the heading, drawn after its words.
    fn heading_rule(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::heading_rule(c, r)
    }
    /// The notes' ground.
    fn notes(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        vec![Quad::solid(r.x * c.s, r.y * c.s, r.w * c.s, r.h * c.s, c.t.bench, 1.0)]
    }
    /// Where the notes' words may show inside their area `r`: they're cut
    /// at its top and foot. The whole area, unless the look draws them on
    /// something shorter (Silicon rig's glass).
    fn notes_glass(&self, r: Rect) -> Rect {
        r
    }
    /// The ground of a pane in the notes' place (the chat, the debrief, the
    /// settings).
    fn pane(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        vec![Quad::solid(x, y, w, h, c.t.bench, 1.0)]
    }
    /// A source line in the notes lit (`alpha`): an edge and a bar.
    fn source_lit(&self, c: &Ctx, row: Rect, alpha: f32) -> Vec<Quad> {
        silicon::source_lit(c, row, alpha)
    }
    /// The frame round the text being written (`alarm`: it couldn't save).
    fn writing(&self, c: &Ctx, r: Rect, alarm: bool) -> Vec<Quad> {
        let s = c.s;
        vec![Quad::outline(r.x * s, r.y * s, r.w * s, r.h * s, 8.0 * s, 1.0 * s, 0.0, if alarm { c.t.alarm } else { c.t.accent }, 1.0)]
    }
    /// "This link": its ground.
    fn desk(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::ruled(c, r, c.t.board)
    }
    /// The board (WHAT'S RUNNING): its ground.
    fn board(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::ruled(c, r, c.t.board)
    }
    /// An agent's card on the board.
    fn card(&self, c: &Ctx, r: Rect, running: bool) -> Vec<Quad> {
        silicon::card(c, r, running)
    }
    /// A lamp, `size` across at (cx, cy): lit, or dark.
    fn lamp(&self, c: &Ctx, cx: f32, cy: f32, size: f32, colour: Rgb, lit: bool) -> Vec<Quad> {
        silicon::lamp(cx, cy, size, colour, lit, &c.t, c.s)
    }
    /// The register: `total` lights from `x`, the first `lit` on.
    #[allow(clippy::too_many_arguments)] // Reads like the other parts.
    fn register(&self, c: &Ctx, x: f32, y: f32, light: f32, gap: f32, lit: usize, total: usize, on: Rgb) -> Vec<Quad> {
        silicon::register(x, y, light, gap, lit, total, on, &c.t, c.s)
    }
    /// One register light dark, over a lit one (its blink).
    fn register_off(&self, c: &Ctx, cx: f32, y: f32, light: f32) -> Vec<Quad> {
        silicon::register_off(c, cx, y, light)
    }

    // ----- Boxes, menus, lists -----

    /// A box over the map (Find, Expand, `?`, `/`, the review list, the run
    /// log): `veil` dimmed (the area from the top-left down to the machine
    /// panel, in physical px; never over the panel, whose keys are the
    /// box's), its ground, its edge.
    fn modal(&self, c: &Ctx, r: Rect, veil: (f32, f32)) -> Vec<Quad> {
        silicon::modal(c, r, veil)
    }
    /// A menu or a model list: its ground and edge.
    fn menu(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::framed(c, r, c.t.board, c.t.focus)
    }
    /// The `[[` pick list while writing.
    fn pick_list(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let s = c.s;
        vec![Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, c.t.board, 1.0), Quad::outline(r.x * s, r.y * s, r.w * s, r.h * s, 0.01, 1.0 * s, 0.0, c.t.focus, 1.0)]
    }
    /// The chosen row in a box, a menu or a list.
    fn row_lit(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::row_lit(c, r)
    }
    /// The chosen row in the pick list.
    fn row_picked(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        vec![Quad::solid(r.x * c.s, r.y * c.s, r.w * c.s, r.h * c.s, c.t.selected, 1.0)]
    }
    /// The chat's one-line box.
    fn input(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::framed(c, r, c.t.board, c.t.focus)
    }
    /// A model's chip (click for the list); a paid model's ringed in the
    /// guard's colour.
    fn model_chip(&self, c: &Ctx, r: Rect, paid: bool) -> Vec<Quad> {
        let mut q = silicon::framed(c, r, c.t.raised, c.t.agent);
        if paid {
            q.extend(silicon::edge(c, r, 3.0, 1.0, c.t.guard, 1.0));
        }
        q
    }
    /// A review row's switch, 30 wide from `x` on `cy`: `on` when confirmed.
    fn review_switch(&self, c: &Ctx, x: f32, cy: f32, on: bool) -> Vec<Quad> {
        silicon::review_switch(x, cy, on, &c.t, c.s)
    }
    /// A review row's route: the agent's (`filled` None), or confirmed and
    /// filling (0 to 1).
    fn review_route(&self, c: &Ctx, x: f32, cy: f32, w: f32, filled: Option<f32>) -> Vec<Quad> {
        silicon::route(x, cy, w, filled, &c.t, c.s)
    }
    /// A value chip in the settings: `on` is the value set.
    fn setting_chip(&self, c: &Ctx, r: Rect, on: bool) -> Vec<Quad> {
        silicon::setting_chip(c, r, on)
    }
    /// The edge down the chosen settings row's left.
    fn setting_row(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        vec![Quad::solid(r.x * c.s, r.y * c.s, r.w * c.s, r.h * c.s, c.t.focus, 1.0)]
    }

    // ----- The bottom panel (the machine panel, `scene/panel.rs`) -----
    // The scene lays out the panel and puts every word; these draw the
    // shapes and pick the words' inks.

    /// The panel's ground.
    fn panel(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        silicon::panel(c, r)
    }
    /// The Just changed screen's glass, showing `lines` lines (1 to 4).
    fn panel_screen(&self, c: &Ctx, r: Rect, lines: usize) -> Vec<Quad> {
        silicon::panel_screen(c, r, lines)
    }
    /// The ink for the screen's line `n` (0 the newest), given the colour
    /// the scene chose from the theme for what it says (a fresh change,
    /// an error, how to undo it). Silicon keeps it; an LED screen might
    /// keep only an error's.
    fn screen_ink(&self, _t: &Theme, _n: usize, colour: Rgb) -> Rgb {
        colour
    }
    /// A key bank: its well, and its tab in its bus `colour` (a square over
    /// the keys, or in the strip a bar down the well's left edge). The scene
    /// puts the name in `bank_ink`.
    fn bank(&self, c: &Ctx, well: Rect, tab: Rect, colour: Rgb, strip: bool) -> Vec<Quad> {
        silicon::bank(c, well, tab, colour, strip)
    }
    /// The bank name's ink.
    fn bank_ink(&self, t: &Theme) -> Rgb {
        t.ink2
    }
    /// A key cap on the panel.
    fn panel_key(&self, c: &Ctx, key: KeyCap) -> Vec<Quad> {
        silicon::panel_key(c, key)
    }
    /// A panel key's inks: its word and its key.
    fn key_inks(&self, t: &Theme, ctrl: bool, state: KeyState) -> (Rgb, Rgb) {
        silicon::key_inks(t, ctrl, state)
    }
    /// The CTRL divider between plain and Ctrl keys in `r`, round the
    /// word's place `word` (stacked letters, or one word in the strip).
    fn ctrl_divider(&self, c: &Ctx, r: Rect, word: Rect, strip: bool) -> Vec<Quad> {
        silicon::ctrl_divider(c, r, word, strip)
    }
    /// The CTRL word's ink.
    fn ctrl_ink(&self, t: &Theme) -> Rgb {
        t.dim
    }

    // ----- Parts added in wave 2 (Oscilloscope) -----

    /// A cell's mark, knowing the page: its `kind` word (CLAIM, THING,
    /// NOTE…, as the plate says it), its `outline`, and whether an agent
    /// made it. Silicon draws `mark` (the neighbourhood in miniature).
    #[allow(clippy::too_many_arguments)] // Reads like the other parts.
    fn kind_mark(&self, c: &Ctx, r: Rect, mini: Mini, _kind: &str, _outline: Outline, _proposed: bool, selected: bool) -> Vec<Quad> {
        self.mark(c, r, mini, selected)
    }
    /// The key's words for each trace build, in its order.
    fn key_traces(&self) -> [(Trace, &'static str); 5] {
        silicon::KEY_TRACES
    }
    /// The key's words for each kind, in its order.
    fn key_kinds(&self) -> [(Outline, &'static str); 6] {
        silicon::KEY_KINDS
    }
    /// The key's sample for a kind, in `r` (28 × 12): Silicon's plate.
    fn key_sample(&self, c: &Ctx, r: Rect, outline: Outline) -> Vec<Quad> {
        self.plate(c, Plate { rect: r, outline, fill: c.t.cell, edge: c.t.cell_edge, width: 1.0, dashed: false })
    }

    // ----- Added for Machine -----
    // (Machine's other parts went with it when it was retired; they're at
    // the git tag `delve-styles-last`.)

    /// The key's words for a build of trace, when the look draws it
    /// differently. Silicon: `None`, its own words.
    fn trace_word(&self, _trace: Trace) -> Option<&'static str> {
        None
    }

    // ----- Added in wave 2 (Silicon rig) -----

    /// Something the look draws on the selection, over the die's cells:
    /// `r` is where the selection's frame is (the selected plate, or the
    /// hub's ring; mid-glide, the gliding frame), `lift` 0 to 1 over the
    /// glide (0 once it lands). Silicon rig's probe needles. Silicon draws
    /// nothing.
    fn probes(&self, _c: &Ctx, _r: Rect, _lift: f32) -> Vec<Quad> {
        Vec::new()
    }

    // ----- Added in the polish pass (Machine, Nov 27 2026) -----

    /// How a panel key's words are set. Silicon: its word at the top left
    /// and its key at the bottom left, plain.
    fn key_words(&self) -> KeyWords {
        KeyWords::default()
    }

    // ----- Added in the polish pass (Bakelite, Nov 27 2026) -----
    // (`key_words` above serves Bakelite too.)

    /// How the scene's small label words are set (headings, eyebrows, the
    /// plates' kind lines, the bus tags). Silicon: capitals, upright.
    fn label_words(&self) -> LabelWords {
        LabelWords::default()
    }
    /// How a plate's words are set. Silicon: left, regular, the kind on
    /// its own line over the name.
    fn plate_words(&self) -> PlateWords {
        PlateWords::default()
    }

    // ----- Added in the polish pass (Oscilloscope, Nov 27 2026) -----
    // (Its sentence-case labels and screen mark use `label_words`.)

    /// Room kept at the full-size hub's left for `hub_mark` (its words
    /// start after it). Silicon: none.
    fn hub_mark_room(&self) -> f32 {
        0.0
    }
    /// A mark in the hub's kept room `r` (a square at its top left), for
    /// the page you're on: Oscilloscope's round screen with the kind's
    /// figure. Silicon: nothing.
    #[allow(clippy::too_many_arguments)] // Reads like `kind_mark`.
    fn hub_mark(&self, _c: &Ctx, _r: Rect, _mini: Mini, _kind: &str, _outline: Outline, _proposed: bool) -> Vec<Quad> {
        Vec::new()
    }

    // ----- Added in the polish pass (Silicon rig, Nov 27 2026) -----

    /// Where labels are in sentence case (`label_words`), the panels'
    /// engraved headings (the page's heading, This link, What's running,
    /// Just changed, the key's placard) stay in capitals. Silicon: off
    /// (its labels are all capitals anyway).
    fn engraved_headings(&self) -> bool {
        false
    }
    /// A name before the side panel's heading ("TERMINAL · THE PAGE ·
    /// OPEN QUESTION"). Silicon: none.
    fn heading_name(&self) -> Option<&'static str> {
        None
    }
    /// LED words in the top bar: the ink for the lens's subject and the
    /// held page's name, each in a window this look draws (`led_window`).
    /// Silicon: none (the bar's own inks, no window).
    fn led_ink(&self, _t: &Theme) -> Option<Rgb> {
        None
    }
    /// The window behind LED words in the top bar (`r` round the words),
    /// where `led_ink` is set. Silicon draws nothing.
    fn led_window(&self, _c: &Ctx, _r: Rect) -> Vec<Quad> {
        Vec::new()
    }
    /// A panel key's word in the reading face (the key under it stays in
    /// the data face). Silicon: off, the data face.
    fn key_words_read(&self) -> bool {
        false
    }
    /// A debrief stop floating on the map (Nov 27 2026): the look's own box
    /// (its menus' ground and edge, `menu`) over a soft shadow, so it reads
    /// as lifted off the die. Silicon: a shadow under its framed box.
    fn debrief_card(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        // A shadow is black in every theme.
        const SHADOW: Rgb = [0, 0, 0];
        let mut out = vec![
            Quad::rounded(x + 2.0 * s, y + 8.0 * s, w, h, 6.0 * s, SHADOW, 0.32),
            Quad::outline(x - 8.0 * s, y - 2.0 * s, w + 16.0 * s, h + 18.0 * s, 12.0 * s, 10.0 * s, 0.0, SHADOW, 0.35).feather(),
        ];
        out.extend(self.menu(c, r));
        out
    }
    /// The card's pointer to its page: a trace through `points` in the
    /// look's own trace language (`bus`), ending in a via at the page (the
    /// last point). Silicon: a 2 px bus and a ringed via on the die's ground.
    fn debrief_pointer(&self, c: &Ctx, points: &[[f32; 2]], colour: Rgb) -> Vec<Quad> {
        let s = c.s;
        let mut out = self.bus(c, points, 2.0, colour);
        if let Some(p) = points.last() {
            out.push(Quad::circle(p[0] * s, p[1] * s, (12.0 * s).round(), c.t.die, 1.0));
            out.push(Quad::ring(p[0] * s, p[1] * s, (12.0 * s).round(), px(2.0, s), colour, 1.0));
        }
        out
    }
    /// A trail frame on the run's way from its centre, at a debrief page
    /// stop, `k` lit (0: `trail_frame` as
    /// drawn). By default the look's own frame, its colours moved toward
    /// the brightest ink as the hover's way home is.
    fn trail_frame_lit(&self, c: &Ctx, r: Rect, innermost: bool, k: f32) -> Vec<Quad> {
        let mut out = self.trail_frame(c, r, innermost);
        if k > 0.0 {
            for q in &mut out {
                let rgb = [q.tint[0], q.tint[1], q.tint[2]].map(|v| (v * 255.0).round() as u8);
                let lit = crate::motion::breathe(rgb, c.t.ink_bright, k * crate::motion::lift_top(rgb, c.t.ink_bright, crate::motion::HOVER_RATIO));
                for i in 0..3 {
                    q.tint[i] = lit[i] as f32 / 255.0;
                }
            }
        }
        out
    }

    // ----- Added for chip packages, legs and LINE / LOCAL (Silicon rig,
    // Nov 30 2026). Each default draws as before. -----

    /// The plates grow chip legs for their links (children along the
    /// bottom, jumps on the outer edge, each with its count in a box) and
    /// say the counts in words (`scene/legs.rs`). Silicon: no.
    fn legs(&self) -> bool {
        false
    }
    /// The key's kinds as parts, in its order: (the kind's word as the
    /// plate says it, its outline, the key's words), drawn by `kind_mark`
    /// in two columns. Empty (Silicon): the key draws `key_kinds` and
    /// `key_sample`, as before.
    fn key_parts(&self) -> &'static [(&'static str, Outline, &'static str)] {
        &[]
    }
    /// The LINE / LOCAL slide switch's body in `r` (46 × 22): its knob at
    /// `k` (0 LINE, at the left; 1 LOCAL, at the right). Silicon: a plain
    /// slot and knob in the bar's inks.
    fn line_switch(&self, c: &Ctx, r: Rect, k: f32) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, h) = c.round(r);
        let knob = Rect::new(r.x + 2.0 + k * (r.w - 24.0), r.y + 2.0, 20.0, r.h - 4.0);
        let (kx, ky, kw, kh) = c.round(knob);
        vec![Quad::outline(x, y, w, h, 3.0 * s, px(1.0, s), 0.0, c.t.ink2, 1.0), Quad::rounded(kx, ky, kw, kh, 2.0 * s, c.t.ink2, 1.0)]
    }
    /// The ink of LOCAL in the switch's word window (LINE takes `led_ink`,
    /// or the bar's `ink2`). Silicon: the bar's brightest ink.
    fn local_ink(&self, t: &Theme) -> Rgb {
        t.ink_bright
    }

    /// Sets the scene's small UI labels (eyebrows, kind tags, bus tags,
    /// headings, button/chip labels) in the reading face (`Face::Read`)
    /// instead of the data face (`Face::Data`). Silicon: false.
    fn label_words_read(&self) -> bool {
        false
    }

    // ----- Added for Editable Home K1 Keystone crest (step 10.8b-1) -----

    /// The hub plate when focused on the library's Home page (K1 Keystone
    /// crest: stepped outer halo + 3 px top crest bar). Defaults to `hub`.
    fn home_hub(&self, c: &Ctx, r: Rect, outline: Outline, selected: bool) -> Vec<Quad> {
        self.hub(c, r, outline, selected)
    }

    /// Subtle 2 px top crest line across a parent/neighbor card whose page is
    /// Home (`graph.is_home`). Defaults to nothing.
    fn home_plate_crest(&self, _c: &Ctx, _r: Rect) -> Vec<Quad> {
        Vec::new()
    }

    /// Crisp vector house glyph inside `r` in `colour` for the Home port
    /// badge, `HOME` eyebrow chip, mini Home card badge, and Home trail crumb.
    fn home_icon(&self, c: &Ctx, r: Rect, colour: Rgb) -> Vec<Quad> {
        default_icons::home_icon(c, r, colour)
    }

    // ----- Added for the menu icons -----

    /// An action's icon in a right-click menu or palette row, `r` its
    /// square (18 px), in the row's ink. Default: none (Silicon rig draws
    /// the menus as words only).
    fn menu_icon(&self, _c: &Ctx, _r: Rect, _icon: ActionIcon, _ink: Rgb) -> Vec<Quad> {
        Vec::new()
    }

    /// How far a menu or palette row's words move right for the icon
    /// column (the icon and its gap). Default 0: the words don't move.
    fn menu_icon_room(&self) -> f32 {
        0.0
    }
}

/// How a panel key's words sit on its cap (`Look::key_words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyWords {
    /// The word and the key centred across the cap (else at its left).
    pub centred: bool,
    /// The word and the key under it in bold.
    pub bold: bool,
}

/// How the scene's small label words are set (`label_words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LabelWords {
    /// Sentence case ("Open question", "What's running · 1 of 3 cores")
    /// instead of capitals. Page titles in a label keep their own case.
    pub sentence: bool,
    /// In italic.
    pub italic: bool,
    /// The ink for headings and eyebrows on the window's dark grounds
    /// (None: the theme's `ink2`, as Silicon's). Checked by the look.
    pub ink: Option<Rgb>,
    /// A maker's mark on the right over the Just changed screen ("Model 7
    /// · Delve"), where the look has one.
    pub screen_mark: Option<&'static str>,
}

/// How a plate's words are set (`plate_words`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlateWords {
    /// Names (and their lines under them) centred on the plate.
    pub centred: bool,
    /// Names in bold.
    pub bold: bool,
    /// The kind on the line under the name, with the link's words ("claim
    /// · for · documented"), instead of on its own line above it.
    pub kind_under: bool,
}

/// `words` in sentence case: capitalised words (DOCUMENTED, AGENT'S) to
/// lower case, the first letter up. Words with a digit or a sign in them
/// (F1, CTRL+H, 3D) stay as they are.
pub fn sentence_case(words: &str) -> String {
    let low = lower_case(words);
    // A line that starts with a number ("5 of 15 min") keeps its words low.
    match low.char_indices().find(|(_, c)| c.is_alphanumeric()) {
        Some((at, c)) if c.is_alphabetic() => format!("{}{}{}", &low[..at], c.to_uppercase(), &low[at + c.len_utf8()..]),
        _ => low,
    }
}

/// `words` with capitalised words to lower case (a plate's kind line,
/// "claim · documented"), as `sentence_case` without the capital.
pub fn lower_case(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for (i, word) in words.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let plain = word.chars().all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | ':' | ',' | '.' | '…' | '(' | ')' | '?' | '-'));
        // Keys keep the case they're printed in: Ctrl+R, Esc, Enter.
        if let Some(rest) = word.strip_prefix("CTRL+") {
            out.push_str("Ctrl+");
            out.push_str(&rest.replace("SHIFT+", "Shift+"));
        } else if let Some(key) = ["ESC", "ENTER", "TAB", "SHIFT", "DEL"].iter().find(|k| word.trim_end_matches([',', '.', ')']) == **k) {
            let mut k = key.chars();
            let cased: String = k.next().into_iter().chain(k.flat_map(|c| c.to_lowercase())).collect();
            out.push_str(&word.replacen(key, &cased, 1));
        } else if plain && word.chars().any(|c| c.is_alphabetic()) && word.chars().all(|c| !c.is_lowercase()) {
            out.push_str(&word.to_lowercase());
        } else {
            out.push_str(word);
        }
    }
    out
}

/// Every built look's bundled fonts, for the font system.
pub fn bundled_fonts() -> Vec<&'static [u8]> {
    Style::ALL.iter().filter_map(|s| built(*s)).flat_map(|l| l.bundled_fonts().iter().copied()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every part at its default (Silicon's drawing), as a new look starts.
    struct Defaults;
    impl Look for Defaults {
        fn style(&self) -> Style {
            Style::SiliconRig
        }
    }

    /// A dark-only look, as a rebuilt one might be.
    struct DarkOnly;
    impl Look for DarkOnly {
        fn style(&self) -> Style {
            Style::SiliconRig
        }
        fn palette(&self, palette: Palette) -> Option<Theme> {
            (palette == Palette::Dark).then(|| Theme { bg_dark: [1, 2, 3], ..Theme::dark() })
        }
    }

    #[test]
    fn a_dark_only_look_draws_dark_when_light_is_kept() {
        let t = theme_of(&DarkOnly, Palette::Light);
        assert_eq!((t.palette, t.bg_dark), (Palette::Dark, [1, 2, 3]));
        assert_eq!(theme_of(&Defaults, Palette::Light), Theme::light());
        assert_eq!(theme_of(&Defaults, Palette::Dark), Theme::dark());
    }

    #[test]
    fn a_texture_decodes() {
        // A 2 × 1 PNG: red, then half-clear blue.
        let mut png = Vec::new();
        let pixels = [255u8, 0, 0, 255, 0, 0, 255, 128];
        image::write_buffer_with_format(&mut std::io::Cursor::new(&mut png), &pixels, 2, 1, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).unwrap();
        let b = decode(&png).unwrap();
        assert_eq!((b.w, b.h), (2, 1));
        assert_eq!(b.data, pixels.to_vec());
        assert!(decode(b"not a png").is_err());
    }

    #[test]
    fn every_built_looks_textures_decode() {
        for look in Style::ALL.into_iter().filter_map(built) {
            for file in look.textures() {
                let b = decode(file.png).unwrap_or_else(|why| panic!("{:?}'s {}: {why}", look.style(), file.name));
                assert!(b.w > 0 && b.h > 0, "{}", file.name);
            }
        }
    }

    #[test]
    fn labels_go_to_sentence_case_and_keys_keep_their_names() {
        assert_eq!(sentence_case("WHAT'S RUNNING · 1 OF 3 CORES"), "What's running · 1 of 3 cores");
        assert_eq!(sentence_case("? OPEN QUESTION"), "? Open question");
        assert_eq!(sentence_case("5 OF 15 MIN"), "5 of 15 min");
        assert_eq!(sentence_case("REVIEW · 3 LABELS AN AGENT SET · CTRL+R"), "Review · 3 labels an agent set · Ctrl+R");
        assert_eq!(sentence_case("NOTES NOT SAVED · ESC KEEPS A COPY"), "Notes not saved · Esc keeps a copy");
        assert_eq!(sentence_case("KEY · F1 HIDES"), "Key · F1 hides");
        assert_eq!(sentence_case("AGENTS · NONE · CTRL+SHIFT+E EXPANDS"), "Agents · none · Ctrl+Shift+E expands");
        // Mixed-case words (a title inside a label) stay as written.
        assert_eq!(lower_case("CLAIM · Vatican council"), "claim · Vatican council");
        assert_eq!(lower_case("LENS MODEL:CLAUDE/OPUS-5"), "lens MODEL:CLAUDE/OPUS-5");
        assert_eq!(sentence_case(""), "");
    }

    #[test]
    fn the_defaults_are_silicons_words() {
        // The polish pass's parts default to what Silicon always drew.
        let s = Defaults;
        assert_eq!(s.key_words(), KeyWords { centred: false, bold: false });
        assert_eq!(s.label_words(), LabelWords { sentence: false, italic: false, ink: None, screen_mark: None });
        assert_eq!(s.plate_words(), PlateWords { centred: false, bold: false, kind_under: false });
        // Silicon rig's parts: none of them by default.
        assert!(!s.engraved_headings() && s.heading_name().is_none() && s.led_ink(&Theme::dark()).is_none() && !s.key_words_read());
        assert!(s.led_window(&Ctx::new(Theme::dark(), 1.0), Rect::new(0.0, 0.0, 10.0, 10.0)).is_empty());
        assert!(s.bundled_fonts().is_empty() && s.textures().is_empty());
        assert_eq!(s.palette(Palette::Dark).map(|t| t.fonts), Some(silicon::FONTS));
    }
}
