//! Delve's own colours: Silicon's dark palette (the default) and its light
//! one, named by role. Every look's palettes fill these same roles
//! (`looks/`, `Look::palette`). Ctrl+Shift+T switches between dark and
//! light; the choice is kept in `~/.local/state/delve/palette`.
//!
//! For the window code:
//! - `read_palette(&state_file())` is the palette kept from last time
//!   (dark when the file is missing or unreadable).
//! - `toggle_in(&state_file(), palette)` gives the other palette and keeps
//!   it for next time; it returns the problem too if the file couldn't be
//!   written.
//! - `Palette::Dark.theme()` / `Palette::Light.theme()` for Silicon's.
//!
//! Every text colour is checked at 4.5:1 against what it sits on, and every
//! mark and line at 3:1 (`checks()`, tested below, drawn by `swatch_sheet`).

use std::path::{Path, PathBuf};

pub type Rgb = [u8; 3];

/// The tint that draws a picture (laid-out text, an image) in its own
/// colours: not a colour a theme sets.
pub const NO_TINT: Rgb = [255, 255, 255];

/// A colour with its role's name.
pub type Named = (&'static str, Rgb);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Dark,
    Light,
}

impl Palette {
    pub fn theme(self) -> Theme {
        match self {
            Palette::Dark => Theme::dark(),
            Palette::Light => Theme::light(),
        }
    }

    pub fn other(self) -> Palette {
        match self {
            Palette::Dark => Palette::Light,
            Palette::Light => Palette::Dark,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Palette::Dark => "dark",
            Palette::Light => "light",
        }
    }

    /// "dark" or "light", any case, spaces around it allowed.
    pub fn parse(word: &str) -> Option<Palette> {
        match word.trim().to_lowercase().as_str() {
            "dark" => Some(Palette::Dark),
            "light" => Some(Palette::Light),
            _ => None,
        }
    }
}

/// Every colour Delve draws with, by role. The first block is the older
/// names today's scene uses; each maps to a Silicon role (see `finish`).
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub palette: Palette,
    /// The theme file's name (`themes.rs`): "silicon-rig-dark", or
    /// "silicon" for Silicon's own palettes below (no file).
    pub name: &'static str,
    /// Which look draws this theme (`Style::SiliconRig` by default).
    pub look: crate::looks::Style,
    /// Optional geometric shape settings from `[shape]`.
    pub shape: crate::looks::Shape,
    /// Silicon rig's own materials and effect strengths (its cabinet, LED
    /// glass, keys, chuck; `looks::Rig`), from the theme file. Zero in
    /// Silicon's palettes, which have no rig round them.
    pub rig: crate::looks::Rig,
    /// The faces for each text role (`[fonts]`).
    pub fonts: crate::looks::Fonts,
    /// Textures the theme puts in place of the look's own, by name: (the
    /// texture's name, the PNG's path). Empty: the look's own.
    pub textures: &'static [(&'static str, &'static str)],

    // Today's names, mapped onto the roles below.
    /// = `die`.
    pub bg: Rgb,
    /// Panels and the focused thought's box. = `bench`.
    pub bg_dark: Rgb,
    /// Selection, hover and thin rules. = `raised`.
    pub bg_light: Rgb,
    /// = `ink`.
    pub fg: Rgb,
    /// = `ink2`.
    pub fg_dim: Rgb,
    /// Headings and bold words. = `ink_bright`.
    pub fg_bright: Rgb,
    /// = `dim`.
    pub muted: Rgb,
    /// Box outlines. = `cell_edge`.
    pub accent: Rgb,
    /// Links in notes and the picked box's outline. = `link`.
    pub accent_bright: Rgb,
    /// Label words in text: = `label_documented` and friends.
    pub documented: Rgb,
    pub disputed: Rgb,
    pub false_: Rgb,
    /// Something went wrong: footer errors, a refused save, a failed agent.
    /// Not a label colour (FALSE is grey; its shape carries it).
    pub alarm: Rgb,

    // The die (the map).
    /// The substrate behind the map.
    pub die: Rgb,
    /// The dummy metal fill squares on it (decoration).
    pub die_fill: Rgb,
    /// The trail frames at the die's edge, one per level.
    pub frame: Rgb,
    /// The seal ring just inside the frames, and its faint outer line.
    pub seal: Rgb,
    pub seal_outer: Rgb,

    // Cells (pages).
    pub cell: Rgb,
    /// A cell outside the lens (drawn dashed too).
    pub cell_out: Rgb,
    pub cell_edge: Rgb,
    /// The centre cell (the block you're inside): fill, wall, outer ring.
    pub hub: Rgb,
    pub hub_edge: Rgb,
    pub hub_ring: Rgb,
    /// A slightly raised fill: hover, a row picked in a list, thin rules
    /// in today's layout.
    pub raised: Rgb,
    /// The picked cell, lit, and the words on it.
    pub selected: Rgb,
    pub selected_ink: Rgb,
    pub selected_ink2: Rgb,
    pub selected_agent: Rgb,
    /// Keyboard focus ring, the caret, the picked option.
    pub focus: Rgb,

    // Words.
    pub ink: Rgb,
    pub ink2: Rgb,
    /// Least important words: the false grey, "outside the lens", hints.
    pub dim: Rgb,
    pub ink_bright: Rgb,
    /// Note text in the side panel.
    pub notes: Rgb,
    /// `[[Links]]` in notes.
    pub link: Rgb,
    /// Label words in text (DOCUMENTED, DISPUTED, FALSE).
    pub label_documented: Rgb,
    pub label_disputed: Rgb,
    pub label_false: Rgb,

    // Buses, each kind of link on its own metal layer.
    pub bus_parents: Rgb,
    pub bus_beside: Rgb,
    pub bus_jumps: Rgb,
    pub bus_children: Rgb,

    // Traces: how sure a link is. On a bus, documented and disputed take
    // the bus's colour (the build carries the label: solid metal with vias,
    // or a resistor); these are for where no bus applies (the key, the
    // "This link" selector).
    pub trace_documented: Rgb,
    pub trace_disputed: Rgb,
    /// A blown fuse.
    pub trace_false: Rgb,
    /// Not routed: a dashed ratsnest line.
    pub trace_none: Rgb,
    /// An agent's proposed label: a hollow violet route; also its words,
    /// tags and outlines.
    pub agent: Rgb,
    /// The fill behind an "agent" tag.
    pub agent_bg: Rgb,
    /// A via: a hole through the metal, so the die's colour.
    pub via: Rgb,
    /// An I/O pad: fill, rim (the mark) and inner ring.
    pub pad: Rgb,
    pub pad_edge: Rgb,
    pub pad_core: Rgb,
    /// What the buses breathe toward (by `motion::IDLE_RATIO` at the top of
    /// a breath) and an agent's pulse (bright, a fast train).
    pub signal: Rgb,
    pub signal_agent: Rgb,

    // Lamps on the side board and the machine panel.
    pub lamp_off: Rgb,
    pub lamp_running: Rgb,
    pub lamp_done: Rgb,
    pub lamp_unsaved: Rgb,
    /// Blinks while sending.
    pub lamp_sending: Rgb,
    /// Waiting for the user (review).
    pub lamp_waiting: Rgb,
    /// The review list's guard over the switch.
    pub guard: Rgb,
    /// A "new" tag: words and fill.
    pub new_ink: Rgb,
    pub new_bg: Rgb,

    // The bench around the die.
    /// Top bar, the machine panel's ground, side panel.
    pub bench: Rgb,
    /// The "This link" desk and controls in the top bar.
    pub bench2: Rgb,
    /// The side board ("What's running").
    pub board: Rgb,
    /// Dividers between panels (decoration).
    pub rule: Rgb,
    /// A key cap: fill and rim.
    pub kbd: Rgb,
    pub kbd_edge: Rgb,

    // The machine panel (Nov 27 2026).
    /// A Ctrl key's fill: a second key colour, after the CTRL divider.
    pub kbd_ctrl: Rgb,
    /// The Just changed screen's glass.
    pub screen: Rgb,

    // The gardener (Nov 29 2026).
    /// A hot bus's trunk (more than `graph::LONG_BUS` children): a mark,
    /// never text. Clears 3:1 on the die and stays apart from the copper
    /// children bus and the gold parents bus it meets (`apart`), where the
    /// mock-up's `guard` amber was 1.6:1 from copper.
    pub hot: Rgb,

    // LIKE THIS (step 10.1c).
    /// Pages close in meaning: the section's head and a row's "far on the
    /// map" words and dashed box. A theme file without it gets its
    /// palette's default (`like_default`).
    pub like: Rgb,

    // The PDF reader's highlights (step 10.2e-2b-2).
    /// A highlight's tint on the page (drawn at `HIGHLIGHT_ALPHA`) and the
    /// 2 px line under it. A theme file without them gets
    /// `highlight_default` for its own selection colour.
    pub highlight: Rgb,
    pub highlight_edge: Rgb,

    // Selected text (step 9.3e).
    /// The fill under text selected with the mouse (the notes, page mode,
    /// a debrief, the chat, the web reader) and in a typing box, drawn at
    /// `SELECTION_ALPHA`: dim enough that the words on it keep 4.5:1
    /// (`checks`). The map's selected card keeps `selected`, and so does
    /// the PDF reader's selection. A theme file without it gets its
    /// `selected` (`themes.rs`).
    pub text_selected: Rgb,
}

/// A highlight's tint's alpha over the page.
pub const HIGHLIGHT_ALPHA: f32 = 0.45;
/// A text selection's tint's alpha (the window's `text_select`, and the
/// PDF reader's selection), for the highlight's checks.
pub const SELECTION_ALPHA: f32 = 0.28;
/// The highlight pairs (tint, line under it): a marker yellow, and a
/// marker pink for a theme whose selection is yellow already.
pub const MARKER_YELLOW: (Rgb, Rgb) = ([0xf5, 0xd6, 0x4a], [0x9a, 0x73, 0x00]);
pub const MARKER_PINK: (Rgb, Rgb) = ([0xf2, 0x9b, 0xc7], [0xa3, 0x30, 0x6e]);
/// A PDF's page: white whatever the theme.
const WHITE_PAPER: Rgb = [0xff, 0xff, 0xff];

/// `under` with a marker `fg` at `alpha` multiplied into it, in linear
/// light as the GPU draws `Quad::multiply`: black stays black, and on
/// white it is `fg` laid over at `alpha` (the PDF reader's highlights and
/// its selection both draw so).
pub fn marked(fg: Rgb, alpha: f32, under: Rgb) -> Rgb {
    [0, 1, 2].map(|i| {
        let l = linear(under[i]) * (1.0 - alpha + alpha * linear(fg[i]));
        let c = if l <= 0.003_130_8 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
        (c * 255.0).round() as u8
    })
}

/// `fg` laid over `under` at `alpha`, in linear light as the GPU blends a
/// see-through fill (a text selection).
pub fn laid_over(fg: Rgb, alpha: f32, under: Rgb) -> Rgb {
    [0, 1, 2].map(|i| {
        let l = linear(fg[i]) * alpha + linear(under[i]) * (1.0 - alpha);
        let c = if l <= 0.003_130_8 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
        (c * 255.0).round() as u8
    })
}

/// The least distance between two colours under every `Vision`.
fn least_distance(a: Rgb, b: Rgb) -> f32 {
    Vision::ALL.iter().map(|v| distance(a, b, *v)).fold(f32::MAX, f32::min)
}

/// A placeholder for the older names; `finish` fills them in.
const UNSET: Rgb = [0, 0, 0];

impl Theme {
    /// Silicon's dark palette.
    pub fn dark() -> Theme {
        Theme {
            palette: Palette::Dark,
            name: "silicon",
            look: crate::looks::Style::SiliconRig,
            shape: crate::looks::Shape::default(),
            rig: crate::looks::Rig::default(),
            fonts: crate::looks::silicon::FONTS,
            textures: &[],
            bg: UNSET,
            bg_dark: UNSET,
            bg_light: UNSET,
            fg: UNSET,
            fg_dim: UNSET,
            fg_bright: UNSET,
            muted: UNSET,
            accent: UNSET,
            accent_bright: UNSET,
            documented: UNSET,
            disputed: UNSET,
            false_: UNSET,
            alarm: [0xff, 0x7a, 0x6b],

            die: [0x13, 0x18, 0x23],
            die_fill: [0x1a, 0x20, 0x30],
            frame: [0x6a, 0x76, 0x8f],
            seal: [0x6c, 0x7a, 0x96],
            seal_outer: [0x2b, 0x33, 0x45],

            cell: [0x21, 0x29, 0x38],
            cell_out: [0x1a, 0x21, 0x30],
            cell_edge: [0x6c, 0x7a, 0x96],
            hub: [0x25, 0x2f, 0x44],
            hub_edge: [0xa9, 0xb8, 0xd2],
            hub_ring: [0x56, 0x62, 0x7b],
            raised: [0x2c, 0x34, 0x44],
            selected: [0xf3, 0xe2, 0xa0],
            selected_ink: [0x16, 0x18, 0x1d],
            selected_ink2: [0x3d, 0x3a, 0x30],
            selected_agent: [0x4b, 0x2f, 0xa8],
            focus: [0xf3, 0xe2, 0xa0],

            ink: [0xee, 0xf1, 0xf6],
            ink2: [0xb6, 0xbf, 0xce],
            dim: [0x98, 0xa0, 0xb0],
            ink_bright: [0xff, 0xff, 0xff],
            notes: [0xe3, 0xe7, 0xee],
            link: [0x72, 0xd5, 0xcf],
            label_documented: [0x86, 0xc8, 0xf5],
            label_disputed: [0xf2, 0xb5, 0x4a],
            label_false: [0x98, 0xa0, 0xb0],

            bus_parents: [0xdc, 0xb6, 0x4c],
            bus_beside: [0x62, 0xac, 0xdf],
            bus_jumps: [0xd8, 0x67, 0xb6],
            bus_children: [0xd8, 0x86, 0x4c],

            trace_documented: [0xb6, 0xbf, 0xce],
            trace_disputed: [0xb6, 0xbf, 0xce],
            trace_false: [0x98, 0xa0, 0xb0],
            // A shade darker than the false grey, so it stays apart from
            // the jumps bus for a deutan.
            trace_none: [0x70, 0x78, 0x89],
            agent: [0xac, 0x93, 0xff],
            agent_bg: [0x2b, 0x24, 0x47],
            via: [0x13, 0x18, 0x23],
            pad: [0xc9, 0xa6, 0x4a],
            pad_edge: [0xf0, 0xd5, 0x8a],
            pad_core: [0x8a, 0x6d, 0x22],
            signal: [0xff, 0xff, 0xff],
            signal_agent: [0xe6, 0xdc, 0xff],

            lamp_off: [0x5d, 0x68, 0x80],
            lamp_running: [0xff, 0xb6, 0x27],
            lamp_done: [0x5f, 0xd3, 0x8a],
            lamp_unsaved: [0xff, 0xb6, 0x27],
            lamp_sending: [0x5f, 0xd3, 0x8a],
            lamp_waiting: [0xb9, 0x94, 0xff],
            guard: [0xff, 0xb6, 0x27],
            new_ink: [0xff, 0xe7, 0xb0],
            new_bg: [0x3a, 0x2c, 0x0c],

            bench: [0x0e, 0x12, 0x19],
            bench2: [0x16, 0x1b, 0x25],
            board: [0x09, 0x0c, 0x12],
            rule: [0x2c, 0x34, 0x44],
            kbd: [0x26, 0x2e, 0x3e],
            kbd_edge: [0x66, 0x72, 0x8a],
            kbd_ctrl: [0x1c, 0x33, 0x5c],
            screen: [0x05, 0x07, 0x0b],
            // White-hot: lighter than the copper and the gold.
            hot: [0xff, 0xd9, 0xa0],
            like: Theme::like_default(Palette::Dark),
            // Pink: the selection here is yellow.
            highlight: MARKER_PINK.0,
            highlight_edge: MARKER_PINK.1,
            // `selected`'s yellow, dimmed until the words on it read.
            text_selected: [0x9f, 0x82, 0x14],
        }
        .finish()
    }

    /// Silicon's light palette: the die as a brightfield die photo, pale
    /// silicon with darker metal on it, not the dark one turned over.
    pub fn light() -> Theme {
        Theme {
            palette: Palette::Light,
            name: "silicon",
            look: crate::looks::Style::SiliconRig,
            shape: crate::looks::Shape::default(),
            rig: crate::looks::Rig::default(),
            fonts: crate::looks::silicon::FONTS,
            textures: &[],
            bg: UNSET,
            bg_dark: UNSET,
            bg_light: UNSET,
            fg: UNSET,
            fg_dim: UNSET,
            fg_bright: UNSET,
            muted: UNSET,
            accent: UNSET,
            accent_bright: UNSET,
            documented: UNSET,
            disputed: UNSET,
            false_: UNSET,
            alarm: [0x9e, 0x1f, 0x18],

            die: [0xe4, 0xe2, 0xda],
            die_fill: [0xd6, 0xd3, 0xc8],
            frame: [0x6b, 0x71, 0x7d],
            seal: [0x58, 0x5f, 0x6c],
            seal_outer: [0xc2, 0xbe, 0xb2],

            cell: [0xf6, 0xf5, 0xf0],
            cell_out: [0xec, 0xea, 0xe3],
            cell_edge: [0x67, 0x70, 0x82],
            hub: [0xfc, 0xfb, 0xf7],
            hub_edge: [0x2f, 0x39, 0x4c],
            hub_ring: [0x93, 0x99, 0xa6],
            // Dark enough that a selection or hover shows on the bench.
            raised: [0xd9, 0xd4, 0xc8],
            selected: [0x26, 0x31, 0x4a],
            selected_ink: [0xff, 0xf8, 0xe2],
            selected_ink2: [0xd8, 0xd1, 0xb6],
            selected_agent: [0xcb, 0xb8, 0xff],
            focus: [0x93, 0x63, 0x00],

            ink: [0x12, 0x16, 0x1d],
            ink2: [0x3b, 0x44, 0x53],
            dim: [0x52, 0x5a, 0x68],
            ink_bright: [0x00, 0x00, 0x00],
            notes: [0x1b, 0x20, 0x29],
            link: [0x0b, 0x65, 0x6b],
            label_documented: [0x1f, 0x5a, 0x88],
            label_disputed: [0x7d, 0x4c, 0x00],
            label_false: [0x52, 0x5a, 0x68],

            // Gold and copper differ in lightness as well as hue, so they
            // stay apart for a deutan.
            bus_parents: [0x8c, 0x6c, 0x00],
            bus_beside: [0x26, 0x67, 0x98],
            bus_jumps: [0x96, 0x22, 0x6f],
            bus_children: [0x8e, 0x36, 0x06],

            trace_documented: [0x3b, 0x44, 0x53],
            trace_disputed: [0x3b, 0x44, 0x53],
            trace_false: [0x52, 0x5a, 0x68],
            // Lighter than the false grey, so it stays apart from the
            // jumps bus for a deutan.
            trace_none: [0x6e, 0x75, 0x82],
            agent: [0x58, 0x3b, 0xbd],
            agent_bg: [0xec, 0xe6, 0xff],
            via: [0xe4, 0xe2, 0xda],
            pad: [0xc0, 0x9a, 0x38],
            pad_edge: [0x6a, 0x4f, 0x0a],
            pad_core: [0xec, 0xd5, 0x90],
            // The idle pulse: a pale glint along the dark metal (darkening
            // it barely showed on the plum and copper buses).
            signal: [0xff, 0xff, 0xff],
            signal_agent: [0x3a, 0x27, 0x94],

            lamp_off: [0x7a, 0x80, 0x8b],
            lamp_running: [0xa8, 0x68, 0x00],
            lamp_done: [0x1d, 0x7f, 0x45],
            lamp_unsaved: [0xa8, 0x68, 0x00],
            lamp_sending: [0x1d, 0x7f, 0x45],
            lamp_waiting: [0x58, 0x3b, 0xbd],
            guard: [0xa8, 0x68, 0x00],
            new_ink: [0x5c, 0x40, 0x00],
            new_bg: [0xff, 0xef, 0xc2],

            bench: [0xf0, 0xee, 0xe8],
            bench2: [0xe8, 0xe5, 0xdd],
            board: [0xfa, 0xf9, 0xf5],
            rule: [0xcc, 0xc8, 0xbc],
            kbd: [0xfb, 0xfa, 0xf6],
            kbd_edge: [0x8a, 0x90, 0x9c],
            kbd_ctrl: [0xd9, 0xe3, 0xf4],
            screen: [0xfe, 0xfd, 0xfa],
            // Crimson: redder than the copper, darker than the gold.
            hot: [0xb3, 0x00, 0x3c],
            like: Theme::like_default(Palette::Light),
            highlight: MARKER_YELLOW.0,
            highlight_edge: MARKER_YELLOW.1,
            // `selected`'s navy, lightened until a link on it reads on the
            // bench and the selection still shows (1.3:1).
            text_selected: [0x46, 0x5b, 0x89],
        }
        .finish()
    }

    /// Fills today's names from the Silicon roles (a look's palette ends
    /// with this too).
    pub fn finish(mut self) -> Theme {
        self.bg = self.die;
        self.bg_dark = self.bench;
        self.bg_light = self.raised;
        self.fg = self.ink;
        self.fg_dim = self.ink2;
        self.fg_bright = self.ink_bright;
        self.muted = self.dim;
        self.accent = self.cell_edge;
        self.accent_bright = self.link;
        self.documented = self.label_documented;
        self.disputed = self.label_disputed;
        self.false_ = self.label_false;
        self
    }

    /// Every role by name, for the swatch sheet.
    pub fn roles(&self) -> Vec<Named> {
        vec![
            ("die", self.die),
            ("die_fill", self.die_fill),
            ("frame", self.frame),
            ("seal", self.seal),
            ("seal_outer", self.seal_outer),
            ("cell", self.cell),
            ("cell_out", self.cell_out),
            ("cell_edge", self.cell_edge),
            ("hub", self.hub),
            ("hub_edge", self.hub_edge),
            ("hub_ring", self.hub_ring),
            ("raised", self.raised),
            ("selected", self.selected),
            ("selected_ink", self.selected_ink),
            ("selected_ink2", self.selected_ink2),
            ("selected_agent", self.selected_agent),
            ("focus", self.focus),
            ("ink", self.ink),
            ("ink2", self.ink2),
            ("dim", self.dim),
            ("ink_bright", self.ink_bright),
            ("notes", self.notes),
            ("link", self.link),
            ("label_documented", self.label_documented),
            ("label_disputed", self.label_disputed),
            ("label_false", self.label_false),
            ("alarm", self.alarm),
            ("bus_parents", self.bus_parents),
            ("bus_beside", self.bus_beside),
            ("bus_jumps", self.bus_jumps),
            ("bus_children", self.bus_children),
            ("trace_documented", self.trace_documented),
            ("trace_disputed", self.trace_disputed),
            ("trace_false", self.trace_false),
            ("trace_none", self.trace_none),
            ("agent", self.agent),
            ("agent_bg", self.agent_bg),
            ("via", self.via),
            ("pad", self.pad),
            ("pad_edge", self.pad_edge),
            ("pad_core", self.pad_core),
            ("signal", self.signal),
            ("signal_agent", self.signal_agent),
            ("lamp_off", self.lamp_off),
            ("lamp_running", self.lamp_running),
            ("lamp_done", self.lamp_done),
            ("lamp_unsaved", self.lamp_unsaved),
            ("lamp_sending", self.lamp_sending),
            ("lamp_waiting", self.lamp_waiting),
            ("guard", self.guard),
            ("new_ink", self.new_ink),
            ("new_bg", self.new_bg),
            ("bench", self.bench),
            ("bench2", self.bench2),
            ("board", self.board),
            ("rule", self.rule),
            ("kbd", self.kbd),
            ("kbd_edge", self.kbd_edge),
            ("kbd_ctrl", self.kbd_ctrl),
            ("screen", self.screen),
            ("hot", self.hot),
            ("like", self.like),
            ("highlight", self.highlight),
            ("highlight_edge", self.highlight_edge),
            ("text_selected", self.text_selected),
        ]
    }

    /// A role by its name in `roles` (a theme file's `[colours]` key), to
    /// set it. None for a name that isn't a role.
    pub fn role_mut(&mut self, name: &str) -> Option<&mut Rgb> {
        Some(match name {
            "die" => &mut self.die,
            "die_fill" => &mut self.die_fill,
            "frame" => &mut self.frame,
            "seal" => &mut self.seal,
            "seal_outer" => &mut self.seal_outer,
            "cell" => &mut self.cell,
            "cell_out" => &mut self.cell_out,
            "cell_edge" => &mut self.cell_edge,
            "hub" => &mut self.hub,
            "hub_edge" => &mut self.hub_edge,
            "hub_ring" => &mut self.hub_ring,
            "raised" => &mut self.raised,
            "selected" => &mut self.selected,
            "selected_ink" => &mut self.selected_ink,
            "selected_ink2" => &mut self.selected_ink2,
            "selected_agent" => &mut self.selected_agent,
            "focus" => &mut self.focus,
            "ink" => &mut self.ink,
            "ink2" => &mut self.ink2,
            "dim" => &mut self.dim,
            "ink_bright" => &mut self.ink_bright,
            "notes" => &mut self.notes,
            "link" => &mut self.link,
            "label_documented" => &mut self.label_documented,
            "label_disputed" => &mut self.label_disputed,
            "label_false" => &mut self.label_false,
            "alarm" => &mut self.alarm,
            "bus_parents" => &mut self.bus_parents,
            "bus_beside" => &mut self.bus_beside,
            "bus_jumps" => &mut self.bus_jumps,
            "bus_children" => &mut self.bus_children,
            "trace_documented" => &mut self.trace_documented,
            "trace_disputed" => &mut self.trace_disputed,
            "trace_false" => &mut self.trace_false,
            "trace_none" => &mut self.trace_none,
            "agent" => &mut self.agent,
            "agent_bg" => &mut self.agent_bg,
            "via" => &mut self.via,
            "pad" => &mut self.pad,
            "pad_edge" => &mut self.pad_edge,
            "pad_core" => &mut self.pad_core,
            "signal" => &mut self.signal,
            "signal_agent" => &mut self.signal_agent,
            "lamp_off" => &mut self.lamp_off,
            "lamp_running" => &mut self.lamp_running,
            "lamp_done" => &mut self.lamp_done,
            "lamp_unsaved" => &mut self.lamp_unsaved,
            "lamp_sending" => &mut self.lamp_sending,
            "lamp_waiting" => &mut self.lamp_waiting,
            "guard" => &mut self.guard,
            "new_ink" => &mut self.new_ink,
            "new_bg" => &mut self.new_bg,
            "bench" => &mut self.bench,
            "bench2" => &mut self.bench2,
            "board" => &mut self.board,
            "rule" => &mut self.rule,
            "kbd" => &mut self.kbd,
            "kbd_edge" => &mut self.kbd_edge,
            "kbd_ctrl" => &mut self.kbd_ctrl,
            "screen" => &mut self.screen,
            "hot" => &mut self.hot,
            "like" => &mut self.like,
            "highlight" => &mut self.highlight,
            "highlight_edge" => &mut self.highlight_edge,
            "text_selected" => &mut self.text_selected,
            _ => return None,
        })
    }

    /// Every pairing that has to read: (colour, its name, background, its
    /// name, the ratio needed). Text needs 4.5:1, marks and lines 3:1.
    /// Decoration isn't here: `die_fill`, `seal_outer`, `hub_ring`, `rule`,
    /// `raised` (a fill), `kbd_edge`, `pad` and `pad_core` (the rim is the
    /// mark), and the pulses (motion over a bus that's already checked).
    pub fn checks(&self) -> Vec<Check> {
        let mut out = Vec::new();
        let mut add = |kind: CheckKind, fg: Named, bgs: &[Named]| {
            for &bg in bgs {
                out.push(Check { kind, fg, bg });
            }
        };
        let die = ("die", self.die);
        let fill = ("die_fill", self.die_fill);
        let cell = ("cell", self.cell);
        let cell_out = ("cell_out", self.cell_out);
        let hub = ("hub", self.hub);
        let bench = ("bench", self.bench);
        let bench2 = ("bench2", self.bench2);
        let board = ("board", self.board);
        let raised = ("raised", self.raised);
        let surfaces = [die, fill, cell, cell_out, hub, bench, bench2, board, raised];

        use CheckKind::{Mark, Text};
        add(Text, ("ink", self.ink), &surfaces);
        add(Text, ("ink2", self.ink2), &surfaces);
        add(Text, ("dim", self.dim), &surfaces);
        add(Text, ("ink_bright", self.ink_bright), &surfaces);
        add(Text, ("notes", self.notes), &[bench, raised, ("screen", self.screen)]);
        add(Text, ("link", self.link), &[bench, raised, die]);
        for label in [("label_documented", self.label_documented), ("label_disputed", self.label_disputed), ("label_false", self.label_false)] {
            add(Text, label, &[die, cell, bench, bench2, board, raised]);
        }
        add(Text, ("agent", self.agent), &[die, fill, cell, cell_out, hub, bench, bench2, board, raised, ("agent_bg", self.agent_bg)]);
        let selected = ("selected", self.selected);
        add(Text, ("selected_ink", self.selected_ink), &[selected]);
        add(Text, ("selected_ink2", self.selected_ink2), &[selected]);
        add(Text, ("selected_agent", self.selected_agent), &[selected]);
        add(Text, ("new_ink", self.new_ink), &[("new_bg", self.new_bg)]);
        add(Text, ("ink", self.ink), &[("kbd", self.kbd)]);
        add(Text, ("alarm", self.alarm), &[die, bench, bench2, board, raised]);
        add(Mark, ("alarm", self.alarm), &[die, bench, bench2, board]);

        for bus in [("bus_parents", self.bus_parents), ("bus_beside", self.bus_beside), ("bus_jumps", self.bus_jumps), ("bus_children", self.bus_children)] {
            add(Mark, bus, &[die, fill, cell]);
        }
        for trace in [("trace_documented", self.trace_documented), ("trace_disputed", self.trace_disputed), ("trace_false", self.trace_false), ("trace_none", self.trace_none), ("agent", self.agent)] {
            add(Mark, trace, &[die, fill, bench, bench2]);
        }
        add(Mark, ("cell_edge", self.cell_edge), &[die, fill, cell, cell_out]);
        add(Mark, ("hub_edge", self.hub_edge), &[die, hub]);
        add(Mark, ("frame", self.frame), &[die, fill]);
        add(Mark, ("seal", self.seal), &[die, fill]);
        add(Mark, ("pad_edge", self.pad_edge), &[die]);
        add(Mark, ("focus", self.focus), &[die, bench, bench2, board]);
        add(Mark, ("selected", self.selected), &[die]);
        for lamp in [
            ("lamp_off", self.lamp_off),
            ("lamp_running", self.lamp_running),
            ("lamp_done", self.lamp_done),
            ("lamp_unsaved", self.lamp_unsaved),
            ("lamp_sending", self.lamp_sending),
            ("lamp_waiting", self.lamp_waiting),
            ("guard", self.guard),
        ] {
            add(Mark, lamp, &[board, bench, bench2, die]);
        }
        // The Silicon window's words in colour (agent S): "yours now" and
        // "just changed" off their own ground, the agent working on the hub.
        // (Bus names, the lens and Keep all are ink beside a coloured mark.)
        add(Text, ("new_ink", self.new_ink), &[board, bench, raised]);
        add(Text, ("signal_agent", self.signal_agent), &[hub]);
        add(Mark, ("focus", self.focus), &[raised]);
        add(Mark, ("lamp_done", self.lamp_done), &[raised]);
        // The "new" light's lamp on its own ground.
        add(Mark, ("lamp_running", self.lamp_running), &[("new_bg", self.new_bg)]);
        // The machine panel: words and keys on both key colours, the
        // screen's lines on its glass, and the keys' lamps.
        let kbd = ("kbd", self.kbd);
        let kbd_ctrl = ("kbd_ctrl", self.kbd_ctrl);
        let screen = ("screen", self.screen);
        add(Text, ("ink", self.ink), &[kbd_ctrl]);
        add(Text, ("ink2", self.ink2), &[kbd, kbd_ctrl]);
        for line in [("ink", self.ink), ("ink2", self.ink2), ("dim", self.dim), ("new_ink", self.new_ink), ("alarm", self.alarm), ("label_disputed", self.label_disputed)] {
            add(Text, line, &[screen]);
        }
        add(Mark, ("lamp_running", self.lamp_running), &[kbd, kbd_ctrl]);
        add(Mark, ("agent", self.agent), &[kbd, kbd_ctrl]);
        // The banks' tabs on their wells.
        for tab in [("bus_parents", self.bus_parents), ("bus_jumps", self.bus_jumps), ("bus_beside", self.bus_beside), ("bus_children", self.bus_children)] {
            add(Mark, tab, &[board]);
        }
        // A hot bus's trunk on the die, and its ▲ beside the badge's words
        // and in the health pane.
        add(Mark, ("hot", self.hot), &[die, fill, cell, bench]);
        // LIKE THIS (10.1c): its head and "far on the map" are words, its
        // dashed box a mark, on the side panel's grounds.
        add(Text, ("like", self.like), &[bench, bench2, board]);
        add(Mark, ("like", self.like), &[bench, bench2, board]);
        // The PDF reader's highlight (10.2e-2b-2): its line under the
        // words, on the white page (its tint: `highlight_checks`).
        add(Mark, ("highlight_edge", self.highlight_edge), &[("white paper", WHITE_PAPER)]);
        // Selected text (9.3e): the notes' words and a link on the
        // selection's fill over the notes' glass, blended as the GPU does.
        let selection = ("text_selected at the selection's alpha over screen", laid_over(self.text_selected, SELECTION_ALPHA, self.screen));
        add(Text, ("notes", self.notes), &[selection]);
        add(Text, ("link", self.link), &[selection]);
        out
    }

    /// Colours that mean different things side by side, which should stay
    /// apart for the common colour blindnesses (the words and shapes carry
    /// the meaning anyway). Each pair with the least distance it needs.
    pub fn apart(&self) -> Vec<(Named, Named)> {
        let labels = [
            ("label_documented", self.label_documented),
            ("label_disputed", self.label_disputed),
            ("label_false", self.label_false),
            ("agent", self.agent),
        ];
        let lamps = [("lamp_off", self.lamp_off), ("lamp_running", self.lamp_running), ("lamp_done", self.lamp_done), ("lamp_waiting", self.lamp_waiting)];
        let buses = [
            ("bus_parents", self.bus_parents),
            ("bus_beside", self.bus_beside),
            ("bus_jumps", self.bus_jumps),
            ("bus_children", self.bus_children),
            ("agent", self.agent),
            ("trace_none", self.trace_none),
        ];
        let mut out = Vec::new();
        for group in [&labels[..], &lamps[..], &buses[..]] {
            for (i, a) in group.iter().enumerate() {
                for b in &group[i + 1..] {
                    out.push((*a, *b));
                }
            }
        }
        // A hot trunk against the copper it replaces, the gold it meets
        // and the jumps' bus beside it.
        let hot = ("hot", self.hot);
        out.push((hot, ("bus_children", self.bus_children)));
        out.push((hot, ("bus_parents", self.bus_parents)));
        out.push((hot, ("bus_jumps", self.bus_jumps)));
        out
    }

    /// The `like` colour (step 10.1c) a theme file without it gets: a
    /// green that reads on the side panel's grounds of every built-in
    /// theme of that palette (`checks`).
    pub const fn like_default(palette: Palette) -> Rgb {
        match palette {
            Palette::Dark => [0x7f, 0xd6, 0xa4],
            Palette::Light => [0x17, 0x66, 0x3f],
        }
    }

    /// The highlight pair (step 10.2e-2b-2) a theme file without the keys
    /// gets, for its selection colour `selected`: the marker yellow, or the
    /// pink where the yellow's tint on the paper sits nearer the
    /// selection's tint than `APART` under some vision (a yellow selection).
    pub fn highlight_default(selected: Rgb) -> (Rgb, Rgb) {
        let near = least_distance(marked(MARKER_YELLOW.0, HIGHLIGHT_ALPHA, WHITE_PAPER), marked(selected, SELECTION_ALPHA, WHITE_PAPER)) < APART;
        if near { MARKER_PINK } else { MARKER_YELLOW }
    }

    /// The highlight's checks on the white page: (what, ratio or distance,
    /// needed). Its line 3:1 on the paper; black print 4.5:1 under one
    /// tint, two, and one or two with the selection's over them; and its
    /// tint `APART` from the selection's, both on the paper.
    pub fn highlight_checks(&self) -> Vec<(String, f32, f32)> {
        const PRINT: Rgb = [0, 0, 0];
        // The tints and the selection's multiply (`Quad::multiply`), so
        // the print under them stays black.
        let one = marked(self.highlight, HIGHLIGHT_ALPHA, WHITE_PAPER);
        let two = marked(self.highlight, HIGHLIGHT_ALPHA, one);
        let print = marked(self.selected, SELECTION_ALPHA, marked(self.highlight, HIGHLIGHT_ALPHA, PRINT));
        let selected = |under: Rgb| marked(self.selected, SELECTION_ALPHA, under);
        vec![
            ("mark: the highlight's underline on white paper".into(), contrast(self.highlight_edge, WHITE_PAPER), 3.0),
            ("words: black text under one highlight".into(), contrast(marked(self.highlight, HIGHLIGHT_ALPHA, PRINT), one), 4.5),
            ("words: black text under two highlights".into(), contrast(PRINT, two), 4.5),
            ("words: black text under one highlight and the selection".into(), contrast(print, selected(one)), 4.5),
            ("words: black text under two highlights and the selection".into(), contrast(print, selected(two)), 4.5),
            ("apart: the highlight's tint and the selection's on white paper (least ΔE)".into(), least_distance(one, selected(WHITE_PAPER)), APART),
        ]
    }
}

impl Default for Theme {
    /// The dark palette, Delve's default.
    fn default() -> Self {
        Theme::dark()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    Text,
    Mark,
}

impl CheckKind {
    pub fn needs(self) -> f32 {
        match self {
            CheckKind::Text => 4.5,
            CheckKind::Mark => 3.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Check {
    pub kind: CheckKind,
    pub fg: Named,
    pub bg: Named,
}

impl Check {
    pub fn ratio(&self) -> f32 {
        contrast(self.fg.1, self.bg.1)
    }
    pub fn passes(&self) -> bool {
        self.ratio() >= self.kind.needs()
    }
}

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn luminance(c: Rgb) -> f32 {
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

/// WCAG contrast ratio, 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A colour blindness, simulated at full strength (Machado, Oliveira and
/// Fernandes 2009), on linear RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vision {
    Typical,
    Protan,
    Deutan,
    Tritan,
}

impl Vision {
    pub const ALL: [Vision; 4] = [Vision::Typical, Vision::Protan, Vision::Deutan, Vision::Tritan];

    fn matrix(self) -> [[f32; 3]; 3] {
        match self {
            Vision::Typical => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Vision::Protan => [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
            Vision::Deutan => [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
            Vision::Tritan => [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Vision::Typical => "typical",
            Vision::Protan => "protan",
            Vision::Deutan => "deutan",
            Vision::Tritan => "tritan",
        }
    }
}

/// CIELAB (D65) of a colour as seen with `vision`.
fn lab(c: Rgb, vision: Vision) -> [f32; 3] {
    let rgb = [linear(c[0]), linear(c[1]), linear(c[2])];
    let m = vision.matrix();
    let s = [0, 1, 2].map(|i| (m[i][0] * rgb[0] + m[i][1] * rgb[1] + m[i][2] * rgb[2]).clamp(0.0, 1.0));
    let x = (0.4124 * s[0] + 0.3576 * s[1] + 0.1805 * s[2]) / 0.95047;
    let y = 0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2];
    let z = (0.0193 * s[0] + 0.1192 * s[1] + 0.9505 * s[2]) / 1.08883;
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// How far apart two colours look with `vision` (CIE76 ΔE; about 2 is
/// just noticeable, 10 or more is plainly different).
pub fn distance(a: Rgb, b: Rgb, vision: Vision) -> f32 {
    let (p, q) = (lab(a, vision), lab(b, vision));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// The least distance an `apart` pair keeps under every vision.
pub const APART: f32 = 10.0;

/// Where the palette is kept: `$XDG_STATE_HOME/delve/palette`, or
/// `~/.local/state/delve/palette`.
pub fn state_file() -> PathBuf {
    delve_base::state::home().join("delve/palette")
}

/// The palette kept in `path`. Missing, unreadable or anything but "light":
/// dark.
pub fn read_palette(path: &Path) -> Palette {
    std::fs::read_to_string(path).ok().and_then(|text| Palette::parse(&text)).unwrap_or(Palette::Dark)
}

/// Keeps the palette for next time.
pub fn write_palette(path: &Path, palette: Palette) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    std::fs::write(path, format!("{}\n", palette.name())).map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// The other palette than `palette`, kept in `path` for next time. If it
/// couldn't be kept, the switch still happens and the problem comes back
/// to say in the strip. (The scene draws it in the shown look's colours.)
pub fn toggle_in(path: &Path, palette: Palette) -> (Palette, Option<String>) {
    let next = palette.other();
    (next, write_palette(path, next).err())
}

/// A sheet of every role's colour and every check's ratio, both palettes
/// side by side, as RGBA pixels (width, height, data). `delve shot OUT.png
/// --swatches` writes it.
pub fn swatch_sheet(engine: &mut crate::text::TextEngine) -> (u32, u32, Vec<u8>) {
    let column = |t: Theme| Column { title: format!("Silicon {} · roles", t.palette.name()), theme: t, roles: Vec::new(), checks: Vec::new() };
    swatch_sheet_of(engine, &[column(Theme::dark()), column(Theme::light())])
}

/// One column of a swatch sheet: its title, the theme's roles and checks,
/// and a look's own colours and checks after them (Silicon rig's
/// materials, for a theme file: `delve theme check`).
pub struct Column {
    pub title: String,
    pub theme: Theme,
    pub roles: Vec<Named>,
    pub checks: Vec<Check>,
}

/// A sheet of `columns` side by side, as `swatch_sheet` draws Silicon's
/// two palettes: every colour, every check's ratio (FAILS where it does),
/// and the pairs kept apart.
pub fn swatch_sheet_of(engine: &mut crate::text::TextEngine, columns: &[Column]) -> (u32, u32, Vec<u8>) {
    use crate::text::{Bitmap, Look};
    const COLUMN: u32 = 760;
    const ROW: i32 = 22;
    let rows = |c: &Column| c.theme.roles().len() + c.roles.len() + c.theme.checks().len() + c.checks.len() + c.theme.apart().len() + 8;
    let height = columns.iter().map(|c| rows(c) as u32).max().unwrap_or(0) * ROW as u32 + 40;
    let mut sheet = Bitmap::filled(COLUMN * columns.len() as u32, height, [0, 0, 0, 255]);

    let fill = |sheet: &mut Bitmap, x: i32, y: i32, w: i32, h: i32, rgb: Rgb| {
        for dy in 0..h {
            for dx in 0..w {
                sheet.blend(x + dx, y + dy, rgb, 255);
            }
        }
    };
    let mut write = |sheet: &mut Bitmap, x: i32, y: i32, text: &str, rgb: Rgb, look: Look| {
        let line = engine.line(text, look);
        for row in 0..line.h as i32 {
            for col in 0..line.w as i32 {
                let a = line.data[((row as u32 * line.w + col as u32) * 4 + 3) as usize];
                sheet.blend(x + col, y + row, rgb, a);
            }
        }
    };
    let hex = |c: Rgb| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);

    for (i, column) in columns.iter().enumerate() {
        let t = &column.theme;
        let left = i as i32 * COLUMN as i32;
        fill(&mut sheet, left, 0, COLUMN as i32, height as i32, t.bench);
        let mut y = 10;
        write(&mut sheet, left + 14, y, &column.title, t.ink, Look::read(16.0).bold());
        y += ROW + 6;
        for (name, colour) in t.roles().into_iter().chain(column.roles.iter().copied()) {
            fill(&mut sheet, left + 14, y + 2, 40, ROW - 6, colour);
            for (dx, dy, w, h) in [(0, 0, 40, 1), (0, ROW - 7, 40, 1), (0, 0, 1, ROW - 6), (39, 0, 1, ROW - 6)] {
                fill(&mut sheet, left + 14 + dx, y + 2 + dy, w, h, t.dim);
            }
            write(&mut sheet, left + 64, y, name, t.ink, Look::data(13.0));
            write(&mut sheet, left + 230, y, &hex(colour), t.ink2, Look::data(13.0));
            y += ROW;
        }
        y += 10;
        write(&mut sheet, left + 14, y, "Contrast: sample on its background · ratio · needs", t.ink, Look::read(16.0).bold());
        y += ROW + 6;
        for check in t.checks().into_iter().chain(column.checks.iter().copied()) {
            fill(&mut sheet, left + 14, y, 300, ROW - 2, check.bg.1);
            let sample = match check.kind {
                CheckKind::Text => format!("{} on {}", check.fg.0, check.bg.0),
                CheckKind::Mark => {
                    fill(&mut sheet, left + 20, y + ROW / 2 - 3, 40, 4, check.fg.1);
                    format!("      {} on {}", check.fg.0, check.bg.0)
                }
            };
            let colour = if check.kind == CheckKind::Text { check.fg.1 } else { if contrast(t.ink, check.bg.1) >= 4.5 { t.ink } else { t.selected_ink } };
            write(&mut sheet, left + 20, y + 1, &sample, colour, Look::data(12.5));
            let verdict = format!("{:5.2}:1  needs {}  {}", check.ratio(), check.kind.needs(), if check.passes() { "ok" } else { "FAILS" });
            write(&mut sheet, left + 326, y + 1, &verdict, t.ink, Look::data(12.5));
            y += ROW;
        }
        y += 10;
        write(&mut sheet, left + 14, y, "Kept apart for colour blindness (least ΔE, which vision)", t.ink, Look::read(16.0).bold());
        y += ROW + 6;
        for (a, b) in t.apart() {
            fill(&mut sheet, left + 14, y + 3, 18, ROW - 8, a.1);
            fill(&mut sheet, left + 34, y + 3, 18, ROW - 8, b.1);
            let (least, vision) = Vision::ALL.iter().map(|&v| (distance(a.1, b.1, v), v)).fold((f32::MAX, Vision::Typical), |m, x| if x.0 < m.0 { x } else { m });
            let verdict = if least >= APART { "ok" } else { "TOO CLOSE" };
            let words = format!("{} / {}   ΔE {:.1} ({})  needs {APART}  {verdict}", a.0, b.0, least, vision.name());
            write(&mut sheet, left + 62, y, &words, t.ink, Look::data(12.5));
            y += ROW;
        }
    }
    (sheet.w, sheet.h, sheet.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silicon's two palettes (the base every look starts from), then every
    /// built look's, each named for the failures ("silicon-rig dark").
    fn every_palette() -> Vec<(String, Theme)> {
        use crate::looks::{built, Style};
        let mut out = vec![("dark".to_string(), Theme::dark()), ("light".to_string(), Theme::light())];
        for style in Style::ALL {
            if let Some(look) = built(style) {
                for palette in [Palette::Dark, Palette::Light] {
                    if let Some(theme) = look.palette(palette) {
                        out.push((format!("{} {}", style.word(), palette.name()), theme));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_text_and_mark_reads_in_every_palette() {
        let mut failures = Vec::new();
        for (name, theme) in every_palette() {
            for check in theme.checks() {
                if !check.passes() {
                    failures.push(format!("{name} {} on {}: {:.2} (needs {})", check.fg.0, check.bg.0, check.ratio(), check.kind.needs()));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// 9.3e, case 6: the checks hold the selection's text contrast (the
    /// notes' ink and a link on `text_selected` at the selection's alpha
    /// over the notes' glass), so a theme whose selection is too bright for
    /// its words fails the theme check.
    #[test]
    fn the_checks_hold_the_selections_text_contrast() {
        for (name, theme) in every_palette() {
            let checks = theme.checks();
            for ink in ["notes", "link"] {
                assert!(checks.iter().any(|c| c.fg.0 == ink && c.bg.0.contains("text_selected")), "{name}: {ink} on the selection checked");
            }
        }
        let mut bright = Theme::dark();
        *bright.role_mut("text_selected").expect("a role") = bright.selected;
        let low: Vec<String> = bright.checks().iter().filter(|c| c.bg.0.contains("text_selected") && !c.passes()).map(|c| format!("{} {:.2}", c.fg.0, c.ratio())).collect();
        assert!(!low.is_empty(), "silicon dark's bright yellow under its words fails");
    }

    #[test]
    fn the_idle_pulse_shows_on_every_bus_and_an_agents_stands_out() {
        let ratio = |x: f32, y: f32| (x.max(y) + 0.05) / (x.min(y) + 0.05);
        let mut failures = Vec::new();
        for (palette, theme) in every_palette() {
            for (name, bus) in [("parents", theme.bus_parents), ("beside", theme.bus_beside), ("jumps", theme.bus_jumps), ("children", theme.bus_children)] {
                // The top of a breath against the bus at rest.
                let top = crate::motion::breathe(bus, theme.signal, crate::motion::breath_top(bus, theme.signal));
                let idle = ratio(luminance(top), luminance(bus));
                // Barely there: a breath you notice only if you look, never
                // a flash (the moving pulses caught his eye, Nov 26 2026).
                // (1.15 was too faint to see at all, Nov 26 2026.)
                if !(1.25..=1.5).contains(&idle) {
                    failures.push(format!("{palette} idle pulse on {name}: {idle:.2}"));
                }
            }
            // The agent's pulse is another colour and a dense, fast train.
            for vision in Vision::ALL {
                let d = distance(theme.signal, theme.signal_agent, vision);
                if d < APART {
                    failures.push(format!("{palette} idle and agent pulses alike for {}: ΔE {d:.1}", vision.name()));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn meanings_stay_apart_for_colour_blindness() {
        let mut failures = Vec::new();
        for (name, theme) in every_palette() {
            for (a, b) in theme.apart() {
                for vision in Vision::ALL {
                    let d = distance(a.1, b.1, vision);
                    if d < APART {
                        failures.push(format!("{name} {} / {} {}: ΔE {d:.1}", a.0, b.0, vision.name()));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The hot trunk (Nov 29 2026): a mark at 3:1 on the die in every
    /// palette, and apart from the copper it replaces and the gold it
    /// meets for every vision (the mock-up's `guard` was 1.6:1 from copper).
    #[test]
    fn the_hot_trunk_reads_on_the_die_and_stays_apart_from_copper_and_gold() {
        let mut failures = Vec::new();
        for (name, t) in every_palette() {
            for (bg, colour) in [("die", t.die), ("die_fill", t.die_fill), ("cell", t.cell)] {
                if contrast(t.hot, colour) < 3.0 {
                    failures.push(format!("{name} hot on {bg}: {:.2}", contrast(t.hot, colour)));
                }
            }
            for (bus, colour) in [("bus_children", t.bus_children), ("bus_parents", t.bus_parents)] {
                for vision in Vision::ALL {
                    if distance(t.hot, colour, vision) < APART {
                        failures.push(format!("{name} hot / {bus} {}: ΔE {:.1}", vision.name(), distance(t.hot, colour, vision)));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn contrast_matches_wcag() {
        assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
        assert!((contrast([0x77, 0x77, 0x77], [255, 255, 255]) - 4.48).abs() < 0.01);
        assert_eq!(distance([10, 20, 30], [10, 20, 30], Vision::Deutan), 0.0);
        // Red and green, plainly apart normally, close for a deutan.
        assert!(distance([0xd0, 0x40, 0x30], [0x50, 0x90, 0x30], Vision::Typical) > 3.0 * distance([0xd0, 0x40, 0x30], [0x50, 0x90, 0x30], Vision::Deutan));
    }

    #[test]
    fn the_light_palette_is_its_own_not_the_dark_one_turned_over() {
        let (dark, light) = (Theme::dark(), Theme::light());
        assert!(luminance(light.die) > 0.5 && luminance(dark.die) < 0.05);
        // Metal darker than the silicon in light, lighter in dark.
        assert!(luminance(light.bus_parents) < luminance(light.die));
        assert!(luminance(dark.bus_parents) > luminance(dark.die));
        assert_eq!(dark.palette, Palette::Dark);
        assert_eq!(light.palette, Palette::Light);
        assert_eq!(Theme::default(), dark);
    }

    #[test]
    fn todays_names_follow_the_roles() {
        for t in [Theme::dark(), Theme::light()] {
            assert_eq!(t.bg, t.die);
            assert_eq!(t.fg, t.ink);
            assert_eq!(t.bg_dark, t.bench);
            assert_eq!(t.documented, t.label_documented);
            assert_eq!(t.accent_bright, t.link);
        }
    }

    /// The palette file's path in a fresh folder, and the folder's guard.
    fn scratch(name: &str) -> (delve::testdir::TestDir, PathBuf) {
        let dir = delve::testdir::TestDir::unmade(&format!("palette-{name}"));
        let path = dir.join("delve/palette");
        (dir, path)
    }

    #[test]
    fn the_palette_is_kept_and_a_bad_file_means_dark() {
        let (_dir, path) = scratch("kept");
        assert_eq!(read_palette(&path), Palette::Dark, "missing file");
        write_palette(&path, Palette::Light).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "light\n");
        assert_eq!(read_palette(&path), Palette::Light);
        std::fs::write(&path, "  LIGHT \n").unwrap();
        assert_eq!(read_palette(&path), Palette::Light);
        std::fs::write(&path, "purple").unwrap();
        assert_eq!(read_palette(&path), Palette::Dark, "unknown word");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(read_palette(&path), Palette::Dark, "not text");
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn toggling_switches_and_remembers() {
        let (_dir, path) = scratch("toggle");
        let (light, problem) = toggle_in(&path, Palette::Dark);
        assert_eq!((light, problem), (Palette::Light, None));
        assert_eq!(read_palette(&path), Palette::Light);
        let (dark, _) = toggle_in(&path, light);
        assert_eq!(dark, Palette::Dark);
        assert_eq!(read_palette(&path), Palette::Dark);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn a_palette_that_cant_be_kept_still_switches() {
        // A file where the folder should be.
        let (_dir, path) = scratch("blocked");
        let blocker = path.parent().unwrap();
        std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
        std::fs::write(blocker, "not a folder").unwrap();
        let (palette, problem) = toggle_in(&path, Palette::Dark);
        assert_eq!(palette, Palette::Light);
        assert!(problem.is_some_and(|p| p.contains("can't")));
        let _ = std::fs::remove_dir_all(blocker.parent().unwrap());
    }
}
