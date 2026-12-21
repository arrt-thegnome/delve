//! Silicon rig: Silicon's die mounted in a 1980s chip
//! probe station. The die, its buses, traces, vias, marks and kind
//! outlines are Silicon's own (this look inherits them), so every meaning
//! The user knows stays. Around them is the tester: an anodised chuck with a
//! reticle scale and fiducials round the die, two probe needles touching
//! gold pads on the selected cell, a status strip with dark LED windows and
//! seven-segment counts, a terminal for the notes, membrane switches for
//! This link, test channels with LED bar graphs, and a console of square
//! tact keys under a red dot-matrix screen.
//!
//! Two cabinets: charcoal (dark, over Silicon's dark die) and putty (light,
//! over Silicon's light die). The LED glass stays dark in both.
//!
//! The theme's roles keep the window's own contrast checks (`theme.rs`):
//! every word the scene puts on a role ground reads. Words on this look's
//! own materials (the terminal glass, the membrane, the keys, the LED glass)
//! take this file's inks (`key_inks`, `screen_ink`, `bank_ink`, `ctrl_ink`)
//! or the theme's, and are checked for both cabinets (`material_checks`
//! in `silicon_rig/checks.rs`, tested in `silicon_rig/tests.rs`).
//!
//! How each state shows: on the die, as Silicon (documented a solid trace
//! with a via per source, disputed a resistor, false a blown fuse, no label
//! a dashed ratsnest line, an agent's a hollow violet route; kinds by the
//! cell's outline; outside the lens dashed; from an agent a violet edge).
//! The selected cell also has the probes on it. Off the die: a running
//! agent's channel has a red LED bar graph of its time; a dim key is faded
//! in place; a pressed key sinks onto its well.
//!
//! The polish pass (Nov 27 2026) uses the renderer's gradients: moulded
//! cabinets, a machined chuck band, recessed LED windows with a glow,
//! shadowed glass and wells, shaded keys (README, Silicon rig).
//!
//! Left out (the mock-up's notes allow it): the dot-matrix face (Doto; the
//! LED windows use the data face in LED red, a bloom for their glow), the
//! chuck's machined rings and clamp bolts, the engraved words on the
//! chuck's lip (no room in its 5 px band), the arms' focal blur (a fading
//! arm instead), the probes' own 0.36 s lift (they ride the selection's
//! glide), the seven-segment latch flash and the screen's shift-in.

#[cfg(test)]
use super::Fonts;
use super::{px, Ctx, KeyCap, KeyState, KeyWords, LabelWords, Look, PlateWords, Style, TextureFile, Trace};
use crate::gpu::{Quad, Stroke};
use crate::plex::Rect;
use crate::theme::{Check, Palette, Rgb, Theme};

mod checks;
mod packages;
mod paint;
mod parts;
use checks::material_checks;
#[cfg(test)]
use packages::Package;
use packages::{package, pkg, KEY_PARTS};
use paint::{cabinet, edge, edge_rounded, glow, membrane_radius, solid};
use parts::{arrow, corners, led_window, membrane, probes, screw, seven_segment, slide, tact_key, terminal};

pub struct SiliconRig;

/// A struct's fields by name, for theme files: `NAMES` in order, `values`
/// to read them, `get_mut` to set one by its name.
macro_rules! by_name {
    ($ty:ident, $value:ty, [$($field:ident),* $(,)?]) => {
        impl $ty {
            pub const NAMES: &'static [&'static str] = &[$(stringify!($field)),*];
            #[allow(dead_code, reason = "Effects' values are read by the tests only")]
            pub fn values(&self) -> Vec<(&'static str, $value)> {
                vec![$((stringify!($field), self.$field)),*]
            }
            pub fn get_mut(&mut self, name: &str) -> Option<&mut $value> {
                match name {
                    $(stringify!($field) => Some(&mut self.$field),)*
                    _ => None,
                }
            }
        }
    };
}

/// Silicon rig's part of a theme (`Theme::rig`): its materials and its
/// effect strengths, from the theme file (`themes/silicon-rig-*.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rig {
    pub mat: Mat,
    pub fx: Effects,
}

/// How strong the rig's effects are, and its corners and bevel (logical
/// px): a theme file's `[effects]`. Only values the look already had as
/// numbers; the drawing stays the look's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Effects {
    /// The LEDs' bloom in the middle of the Just changed screen.
    pub screen_bloom: f32,
    /// The glow in the lens's and the held page's LED windows.
    pub window_glow: f32,
    /// The glow round the depth digit's lit segments.
    pub digit_glow: f32,
    /// A dim key's cap is drawn at this strength over the well.
    pub dim_cap: f32,
    /// How far a pressed key's face darkens toward its side.
    pub press: f32,
    /// The terminal glass's inner shadow at its darkest.
    pub term_shade: f32,
    /// The probes' shadow on the die.
    pub probe_shadow: f32,
    /// A tact key's corner.
    pub key_corner: f32,
    /// A membrane pad's corner (at most a third of its height).
    pub membrane_corner: f32,
    /// The terminal glass's corner at a closed end.
    pub terminal_corner: f32,
    /// The terminal's bezel down each side.
    pub terminal_bezel: f32,
    /// The console wells' corner.
    pub well_corner: f32,
}

by_name!(Effects, f32, [screen_bloom, window_glow, digit_glow, dim_cap, press, term_shade, probe_shadow, key_corner, membrane_corner, terminal_corner, terminal_bezel, well_corner]);

/// The cabinet's own materials, for one palette (the mock-up's CSS
/// variables of the same names).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Mat {
    pub cab: Rgb,
    pub cab2: Rgb,
    pub cabhi: Rgb,
    pub cablo: Rgb,
    /// Engraved words on the cabinet.
    pub eng: Rgb,
    pub eng2: Rgb,
    /// The LED glass, its unlit segments, and its lit ones.
    pub glass: Rgb,
    pub ledoff: Rgb,
    pub led: Rgb,
    pub led2: Rgb,
    pub ledhi: Rgb,
    /// The terminal's glass and bezel line.
    pub term: Rgb,
    pub termb: Rgb,
    /// Plain keys: face, its lower half, side, words.
    pub key: Rgb,
    pub key2: Rgb,
    pub keyside: Rgb,
    pub keyink: Rgb,
    pub keyink2: Rgb,
    /// Ctrl keys.
    pub ckey: Rgb,
    pub ckey2: Rgb,
    pub ckeyside: Rgb,
    pub ckeyink: Rgb,
    pub ckeyink2: Rgb,
    /// A dim key's words (its cap is faded to `Effects::dim_cap` over the
    /// well).
    pub dimink: Rgb,
    pub cdimink: Rgb,
    /// The keys' well.
    pub well: Rgb,
    /// The membrane strip and its pads.
    pub memb: Rgb,
    pub membpad: Rgb,
    /// The test channels' ground and their rules.
    pub chan: Rgb,
    pub chanrule: Rgb,
    /// The probes: needle, arm, and the shadow they cast (its strength is
    /// `Effects::probe_shadow`).
    pub needle: Rgb,
    pub arm: Rgb,
    pub shadow: Rgb,
    /// The chuck: anodised (its gradient's middle stop), its reticle
    /// ticks, its lip.
    pub chuck: Rgb,
    pub tick: Rgb,
    pub lip: Rgb,
    /// The chuck's gradient: its lit and far stops round `chuck` (the
    /// mock-up's chuckA and chuckC).
    pub chuck_lit: Rgb,
    pub chuck_far: Rgb,
    /// The probe readout's ground.
    pub pvbg: Rgb,
    /// The gold probe pads: fill and edge.
    pub padc: Rgb,
    pub pade: Rgb,
    /// LOCAL's amber on the LED glass (the mock-up's dark `--amber`).
    pub amber: Rgb,
}

by_name!(
    Mat,
    Rgb,
    [
        cab, cab2, cabhi, cablo, eng, eng2, glass, ledoff, led, led2, ledhi, term, termb, key, key2, keyside, keyink, keyink2, ckey, ckey2, ckeyside, ckeyink, ckeyink2, dimink, cdimink, well, memb, membpad, chan, chanrule, needle, arm, shadow, chuck, tick, lip, chuck_lit, chuck_far, pvbg, padc, pade,
        amber
    ]
);

// ----- The values as they were before the theme files (Nov 30 2026) -----
// Silicon rig draws from its theme now (`themes/silicon-rig-*.toml`, built
// in). These stay, for tests only, as the reference the built-in files are
// held to field by field: with them, Delve draws exactly as before.

/// The charcoal cabinet.
#[cfg(test)]
pub const DARK: Mat = Mat {
    cab: [0x1c, 0x20, 0x28],
    cab2: [0x25, 0x2a, 0x33],
    cabhi: [0x3b, 0x42, 0x4e],
    cablo: [0x0a, 0x0c, 0x10],
    eng: [0xaa, 0xb2, 0xbe],
    eng2: [0x80, 0x89, 0x97],
    glass: [0x07, 0x08, 0x0b],
    ledoff: [0x2a, 0x0f, 0x0b],
    led: [0xff, 0x5a, 0x3c],
    led2: [0xe0, 0x56, 0x3f],
    ledhi: [0xff, 0xd0, 0xc4],
    term: [0x0b, 0x10, 0x17],
    termb: [0x2c, 0x34, 0x44],
    key: [0xbf, 0xc3, 0xc9],
    key2: [0xa6, 0xab, 0xb3],
    keyside: [0x5a, 0x5f, 0x68],
    keyink: [0x12, 0x15, 0x19],
    // A shade under the mock-up's #383d45, so it reads on a pressed key.
    keyink2: [0x2f, 0x34, 0x3b],
    ckey: [0x4b, 0x63, 0x85],
    ckey2: [0x3a, 0x50, 0x6f],
    ckeyside: [0x18, 0x22, 0x2f],
    ckeyink: [0xf4, 0xf7, 0xfb],
    ckeyink2: [0xd6, 0xe1, 0xee],
    // Light enough for a faded cap over the well or, in the strip (no
    // well), over the cabinet.
    dimink: [0xe6, 0xe8, 0xeb],
    cdimink: [0xaa, 0xb4, 0xc3],
    well: [0x0c, 0x0e, 0x12],
    memb: [0x2a, 0x2f, 0x38],
    // A shade under the mock-up's #373d47, so the dimmest words read on it.
    membpad: [0x30, 0x35, 0x3e],
    chan: [0x0a, 0x0d, 0x12],
    chanrule: [0x23, 0x2a, 0x37],
    needle: [0xd3, 0xd8, 0xe0],
    arm: [0x8c, 0x95, 0xa3],
    shadow: [0x00, 0x00, 0x00],
    chuck: [0x1b, 0x22, 0x2e],
    // A shade over the mock-up's #6e7c94, so it reads on the chuck's lit stop.
    tick: [0x78, 0x86, 0x9e],
    lip: [0x07, 0x09, 0x0d],
    chuck_lit: [0x2a, 0x34, 0x46],
    chuck_far: [0x14, 0x1a, 0x24],
    pvbg: [0x0e, 0x13, 0x1c],
    padc: [0xc9, 0xa6, 0x4a],
    // Darker than the mock-up's #f0d58a, so a pad shows on the pale
    // selected plate.
    pade: [0x8a, 0x6d, 0x22],
    amber: [0xff, 0xb6, 0x27],
};

/// The charcoal cabinet's effects.
#[cfg(test)]
pub const DARK_FX: Effects = Effects {
    screen_bloom: 0.03,
    window_glow: 0.06,
    digit_glow: 0.12,
    dim_cap: 0.4,
    press: 0.08,
    term_shade: 0.45,
    probe_shadow: 0.45,
    key_corner: 3.0,
    membrane_corner: 5.0,
    terminal_corner: 6.0,
    terminal_bezel: 3.0,
    well_corner: 4.0,
};

/// The putty cabinet's: its terminal's inner shadow is the mock-up's 0.2,
/// a shade lighter so the link's blue reads under it.
#[cfg(test)]
pub const LIGHT_FX: Effects = Effects { term_shade: 0.15, probe_shadow: 0.32, ..DARK_FX };

/// The putty cabinet.
#[cfg(test)]
pub const LIGHT: Mat = Mat {
    cab: [0xd9, 0xd3, 0xc5],
    cab2: [0xcd, 0xc6, 0xb6],
    cabhi: [0xf3, 0xee, 0xe3],
    cablo: [0x9b, 0x93, 0x7f],
    eng: [0x2f, 0x2c, 0x26],
    eng2: [0x57, 0x52, 0x4a],
    glass: [0x0b, 0x07, 0x06],
    ledoff: [0x2a, 0x0f, 0x0b],
    led: [0xff, 0x5a, 0x3c],
    led2: [0xe0, 0x56, 0x3f],
    ledhi: [0xff, 0xd0, 0xc4],
    term: [0xf7, 0xf6, 0xf1],
    termb: [0xb5, 0xae, 0x9e],
    key: [0xf1, 0xef, 0xe9],
    key2: [0xde, 0xda, 0xd1],
    keyside: [0xa0, 0x99, 0x8a],
    keyink: [0x12, 0x15, 0x19],
    keyink2: [0x47, 0x4c, 0x54],
    ckey: [0x43, 0x5c, 0x7c],
    ckey2: [0x35, 0x4b, 0x69],
    ckeyside: [0x1b, 0x27, 0x39],
    ckeyink: [0xff, 0xff, 0xff],
    ckeyink2: [0xdb, 0xe5, 0xf1],
    dimink: [0x3a, 0x3d, 0x42],
    cdimink: [0x0c, 0x0f, 0x13],
    well: [0xa9, 0xa2, 0x90],
    memb: [0xe7, 0xe1, 0xd3],
    membpad: [0xf4, 0xf0, 0xe7],
    chan: [0xef, 0xeb, 0xe2],
    chanrule: [0xd2, 0xcc, 0xbe],
    needle: [0x2c, 0x31, 0x38],
    arm: [0x5b, 0x63, 0x6e],
    shadow: [0x28, 0x1e, 0x0a],
    chuck: [0xc3, 0xbf, 0xb5],
    // Darker than the mock-up's #6b675d, so it reads on the chuck's far stop.
    tick: [0x55, 0x51, 0x48],
    lip: [0x8f, 0x8a, 0x7e],
    chuck_lit: [0xd6, 0xd3, 0xcb],
    chuck_far: [0xb3, 0xae, 0xa3],
    pvbg: [0xfb, 0xfa, 0xf6],
    padc: [0xc0, 0x9a, 0x38],
    pade: [0x6a, 0x4f, 0x0a],
    // The glass is dark in both cabinets, so one amber serves both.
    amber: [0xff, 0xb6, 0x27],
};

/// The cabinet's materials in a theme.
pub fn mat(t: &Theme) -> &Mat {
    &t.rig.mat
}

/// The rig's effect strengths in a theme. (The GPU blends in linear
/// light, so a red glow on near-black glass is much brighter than its
/// alpha suggests; the glows are checked that way, `material_checks`.)
pub fn fx(t: &Theme) -> &Effects {
    &t.rig.fx
}

const WHITE: Rgb = [0xff, 0xff, 0xff];
const BLACK: Rgb = [0x00, 0x00, 0x00];

/// The putty terminal's inner shadow: a warm brown, not black.
const PUTTY_SHADE: Rgb = [0x3c, 0x32, 0x1e];

/// IBM Plex Sans to read and for titles and the name, IBM Plex Mono for
/// data (the mock-up's faces; ⇧ comes from Silicon's data face). The data
/// face is Plex Mono's Medium and SemiBold ("Delve Mono", `text.rs`),
/// as the mock-up's engraved 500 and 600 labels. (The theme files' `[fonts]`
/// say so now; these are the reference the tests hold them to.)
#[cfg(test)]
const READ_FACES: &[&str] = &["IBM Plex Sans", "Noto Sans"];
#[cfg(test)]
const DATA_FACES: &[&str] = &["Delve Mono", "IBM Plex Mono", "JetBrainsMono Nerd Font", "JetBrains Mono", "Liberation Mono"];
#[cfg(test)]
const FONTS: Fonts = Fonts { read: READ_FACES, data: DATA_FACES, display: READ_FACES, brand: READ_FACES };

const BUNDLED: &[&[u8]] = &[
    include_bytes!("../../../../share/fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../../../share/fonts/IBMPlexSans-Bold.ttf"),
    delve_base::fonts::IBM_PLEX_MONO_REGULAR,
    delve_base::fonts::IBM_PLEX_MONO_MEDIUM,
    include_bytes!("../../../../share/fonts/IBMPlexMono-SemiBold.ttf"),
];

const TEXTURES: &[TextureFile] = &[TextureFile { name: "rig-ledmask", png: include_bytes!("../../../../share/textures/ledmask.png") }];

/// The charcoal cabinet's theme: Silicon's dark die and words, the
/// cabinet's grounds round it.
#[cfg(test)]
pub fn dark() -> Theme {
    let m = &DARK;
    Theme {
        name: "silicon-rig-dark",
        rig: Rig { mat: DARK, fx: DARK_FX },
        fonts: FONTS,
        bench: m.cab,
        bench2: m.cab2,
        board: m.chan,
        rule: m.cabhi,
        screen: m.glass,
        // Lighter than Silicon's, so a dark lamp's rim shows on the cabinet.
        lamp_off: [0x74, 0x80, 0x98],
        // Selected text on the glass: the yellow dimmed until links read.
        text_selected: [0xac, 0x8d, 0x16],
        ..Theme::dark()
    }
    .finish()
}

/// The putty cabinet's theme: Silicon's light die, the putty round it.
/// Its words are a shade darker than Silicon's light ones where they sit
/// on the putty, and the theme's `screen` is the terminal's glass (the LED
/// glass is this look's own, with its own inks: `screen_ink`).
#[cfg(test)]
pub fn light() -> Theme {
    let m = &LIGHT;
    Theme {
        name: "silicon-rig-light",
        rig: Rig { mat: LIGHT, fx: LIGHT_FX },
        fonts: FONTS,
        bench: m.cab,
        bench2: [0xe3, 0xde, 0xd2],
        board: m.chan,
        rule: m.cablo,
        raised: [0xeb, 0xe6, 0xda],
        screen: m.term,
        dim: [0x46, 0x4d, 0x5a],
        ink2: [0x34, 0x3c, 0x4a],
        label_false: [0x46, 0x4d, 0x5a],
        lamp_off: [0x62, 0x67, 0x71],
        // Selected text on the light glass: `selected` itself reads there.
        text_selected: [0x26, 0x31, 0x4a],
        ..Theme::light()
    }
    .finish()
}

impl Look for SiliconRig {
    fn style(&self) -> Style {
        Style::SiliconRig
    }

    /// Its built-in themes: silicon-rig-dark and silicon-rig-light, from
    /// their files (`themes/`, compiled in).
    fn palette(&self, palette: Palette) -> Option<Theme> {
        Some(crate::themes::built_in_theme(palette))
    }

    fn bundled_fonts(&self) -> &'static [&'static [u8]] {
        BUNDLED
    }

    fn textures(&self) -> &'static [TextureFile] {
        TEXTURES
    }

    // ----- The status strip -----

    /// The moulded cabinet: lit along its top, shading down to the face
    /// (the mock-up's `cabhi 0, cab2 2px, cab 70%`), a lit line over its
    /// foot.
    fn top_bar(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let r = Rect::new(0.0, 0.0, r.w, r.h);
        vec![cabinet(c, r, &[(0.0, m.cabhi), (2.0 / r.h, m.cab2), (0.7, m.cab)]), solid(c, Rect::new(r.x, r.bottom() - 3.0, r.w, 1.0), m.cabhi, 0.7)]
    }
    fn top_rule(&self, c: &Ctx, top: Rect) -> Vec<Quad> {
        vec![solid(c, Rect::new(0.0, top.bottom() - 2.0, top.w, 2.0), mat(&c.t).cablo, 1.0)]
    }
    /// How far in: a dark LED window with the level as a seven-segment
    /// digit (the words beside it say it too).
    /// (In the top bar the window grows round its `size` square, as the
    /// mock-up's: a deep recess with the digit glowing in it.)
    fn depth(&self, c: &Ctx, x: f32, y: f32, size: f32, levels: usize) -> Vec<Quad> {
        let m = mat(&c.t);
        let big = size >= 14.0;
        let (gx, gy) = if big { (3.0, 4.0) } else { (0.0, 0.0) };
        let r = Rect::new(x - gx, y - gy, size + 2.0 * gx, size + 2.0 * gy);
        let mut q = led_window(c, r, 3.0);
        let pad = if big { 1.0 } else { 1.5 };
        let h = size + 2.0 * gy - 2.0 * (pad + if big { 3.0 } else { 0.0 });
        let w = (h * 0.56).min(r.w - 4.0);
        let digit = Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h);
        if big {
            q.push(glow(c, digit.inset(-4.0), m.led, fx(&c.t).digit_glow));
        }
        q.extend(seven_segment(c, digit, levels.min(9) as u8, m));
        q
    }
    /// A membrane switch: a soft pad; lit, sunk with an edge in its ink
    /// and a green LED in its corner.
    fn word_button(&self, c: &Ctx, r: Rect, lit: bool, ink: Rgb) -> Vec<Quad> {
        membrane(c, r, lit, ink)
    }
    /// The held page: its name in LED words in a recessed window (dark
    /// glass in both cabinets), its dashed edge saying held.
    fn held(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let mut q = led_window(c, r, 3.0);
        q.push(Quad::outline(x, y, w, h, 3.0 * c.s, px(1.0, c.s), 4.0 * c.s, mat(&c.t).led2, 1.0));
        q
    }

    // ----- The chuck round the die (the die itself is Silicon's) -----

    /// Silicon's die, seated in the chuck: an anodised band round its edge
    /// with a reticle scale (a tick every 10 px, longer every 50), its dark
    /// lip, and four fiducial arrows on the die's axes.
    fn die_ground(&self, c: &Ctx, d: Rect, fill: Option<&crate::gpu::Picture>) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = super::silicon::die_ground(c, d, fill);
        const BAND: f32 = 5.0;
        // The die's pocket in shadow under the chuck's lip (inset 0 0 18px).
        let (px_, py, pw, ph) = c.round(d.inset(BAND));
        q.push(Quad::outline(px_, py, pw, ph, 0.01, (18.0 * c.s).round(), 0.0, m.shadow, if c.t.palette == Palette::Dark { 0.35 } else { 0.18 }).feather());
        // The band: machined anodising, lit from the top left (the
        // mock-up's 165° chuckA, chuckB 58%, chuckC), one shaded ring.
        let (x, y, w, h) = c.round(d);
        let (a, b, cc) = (m.chuck_lit, m.chuck, m.chuck_far);
        q.push(Quad::outline(x, y, w, h, 0.01, (BAND * c.s).round(), 0.0, a, 1.0).linear(165.0, cc, 1.0).mid(0.58, b, 1.0));
        // A lit chamfer along its top and left inner edge, the lip dark.
        q.push(edge(c, d.inset(BAND), 1.0, m.lip, 1.0));
        q.push(edge(c, d.inset(BAND - 1.0), 1.0, m.cabhi, 0.25));
        q.push(edge(c, d, 1.0, m.cabhi, 0.6));
        // The reticle: along the top and bottom, then down the sides.
        let mut x = d.x + 10.0;
        let mut i = 1;
        while x < d.right() - 6.0 {
            let long = i % 5 == 0;
            let len = if long { 4.0 } else { 2.0 };
            q.push(solid(c, Rect::new(x, d.y + 0.5, 1.0, len), m.tick, 1.0));
            q.push(solid(c, Rect::new(x, d.bottom() - 0.5 - len, 1.0, len), m.tick, 1.0));
            x += 10.0;
            i += 1;
        }
        let mut y = d.y + 10.0;
        let mut i = 1;
        while y < d.bottom() - 6.0 {
            let long = i % 5 == 0;
            let len = if long { 4.0 } else { 2.0 };
            q.push(solid(c, Rect::new(d.x + 0.5, y, len, 1.0), m.tick, 1.0));
            q.push(solid(c, Rect::new(d.right() - 0.5 - len, y, len, 1.0), m.tick, 1.0));
            y += 10.0;
            i += 1;
        }
        // Fiducials: small arrows on the band, pointing in.
        let (cx, cy) = d.mid();
        for (p, dir) in [([cx, d.y + 2.5], [0.0, 1.0]), ([cx, d.bottom() - 2.5], [0.0, -1.0]), ([d.x + 2.5, cy], [1.0, 0.0]), ([d.right() - 2.5, cy], [-1.0, 0.0])] {
            q.extend(arrow(c, p, dir, 4.0, m.eng2));
        }
        q
    }

    // ----- The key, the preview, tooltips -----

    /// The key: a placard on the cabinet with two screws.
    fn legend(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let (x, y, w, h) = c.round(r);
        let one = px(1.0, c.s);
        let mut q = vec![
            Quad::solid(x, y + 2.0 * one, w, h, BLACK, 0.3),
            Quad::solid(x, y, w, h, c.t.bench, 1.0),
            Quad::solid(x, y, w, one, m.cabhi, 1.0),
            Quad::outline(x, y, w, h, 0.01, one, 0.0, m.cablo, 1.0),
        ];
        if r.w > 60.0 && r.h > 30.0 {
            for sx in [r.x + 6.0, r.right() - 6.0] {
                q.extend(screw(c, sx, r.y + 6.0, 6.0));
            }
        }
        q
    }
    /// The probe readout: a dark (or bright) plate with viewfinder corners.
    fn preview(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let (x, y, w, h) = c.round(r);
        let mut q = vec![Quad::solid(x, y, w, h, m.pvbg, 1.0), Quad::outline(x, y, w, h, 0.01, px(1.5, c.s), 0.0, c.t.cell_edge, 1.0)];
        q.extend(corners(c, r.inset(4.0), 16.0, 2.0, c.t.ink2));
        q
    }
    fn tooltip(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let (x, y, w, h) = c.round(r);
        let one = px(1.0, c.s);
        vec![Quad::solid(x, y + 2.0 * one, w, h, BLACK, 0.35), Quad::solid(x, y, w, h, c.t.board, 1.0), Quad::outline(x, y, w, h, 0.01, one, 0.0, m.termb, 1.0)]
    }

    // ----- The terminal, This link, the channels -----

    /// The terminal's top: the cabinet, then the glass's bezel opening
    /// (the notes continue it below); and the cabinet's seam down the left.
    fn heading(&self, c: &Ctx, r: Rect, bottom: f32) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.cab, 1.0)];
        let g = Rect::new(r.x + 8.0, r.y + 6.0, r.w - 14.0, r.h - 6.0);
        q.extend(terminal(c, g, true, false));
        if r.x <= 0.5 {
            q.push(solid(c, Rect::new(r.right() - 2.0, r.y, 2.0, bottom - r.y), m.cablo, 1.0));
            q.push(solid(c, Rect::new(r.right() - 3.0, r.y, 1.0, bottom - r.y), m.cabhi, 1.0));
        } else {
            q.push(solid(c, Rect::new(r.x, r.y, 2.0, bottom - r.y), m.cablo, 1.0));
            q.push(solid(c, Rect::new(r.x + 2.0, r.y, 1.0, bottom - r.y), m.cabhi, 1.0));
        }
        q
    }
    /// A dashed rule under the heading, on the glass.
    fn heading_rule(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let s = c.s;
        let y = (r.bottom() * s).round() - px(1.0, s);
        vec![Quad::segment([(r.x + 14.0) * s, y], [(r.right() - 12.0) * s, y], Stroke::new(px(1.0, s)).dashed(3.0 * s, 3.0 * s), mat(&c.t).termb, 1.0)]
    }
    /// The terminal's glass under the heading.
    fn notes(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.cab, 1.0)];
        q.extend(terminal(c, Rect::new(r.x + 8.0, r.y, r.w - 14.0, r.h - 6.0), false, true));
        q
    }
    /// The words stop inside the glass: above the cabinet's 6 px under it
    /// and the bezel's 4 px along its foot.
    fn notes_glass(&self, r: Rect) -> Rect {
        Rect::new(r.x, r.y, r.w, (r.h - 10.0).max(0.0))
    }
    /// A pane in the notes' place: a whole terminal.
    fn pane(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.cab, 1.0)];
        q.extend(terminal(c, Rect::new(r.x + 8.0, r.y + 4.0, r.w - 14.0, r.h - 10.0), true, true));
        q
    }
    /// This link: the membrane strip.
    fn desk(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.cab, 1.0)];
        let p = Rect::new(r.x + 8.0, r.y + 4.0, r.w - 14.0, r.h - 8.0);
        let (x, y, w, h) = c.round(p);
        let one = px(1.0, c.s);
        q.push(Quad::rounded(x, y, w, h, 4.0 * c.s, m.memb, 1.0));
        q.push(Quad::solid(x + 3.0 * one, y + one, w - 6.0 * one, one, m.cabhi, 0.8));
        q.push(Quad::outline(x, y, w, h, 4.0 * c.s, one, 0.0, m.cablo, 1.0));
        q
    }
    /// The test channels: a dark rack under the cabinet's edge.
    fn board(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.cab, 1.0)];
        let p = if r.w > 200.0 && r.h > 40.0 { Rect::new(r.x + 8.0, r.y + 4.0, r.w - 14.0, r.h - 8.0) } else { r };
        let (x, y, w, h) = c.round(p);
        let one = px(1.0, c.s);
        q.push(Quad::rounded(x, y, w, h, 4.0 * c.s, m.chan, 1.0));
        q.push(Quad::outline(x, y, w, h, 4.0 * c.s, one, 0.0, m.cablo, 1.0));
        q
    }
    /// A channel: its rule along the top; a running one marked down its left.
    fn card(&self, c: &Ctx, r: Rect, running: bool) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = vec![solid(c, r, m.chan, 1.0), solid(c, Rect::new(r.x, r.y, r.w, 1.0), m.chanrule, 1.0)];
        if running {
            q.push(solid(c, Rect::new(r.x, r.y + 3.0, 2.0, r.h - 6.0), c.t.lamp_running, 1.0));
        }
        q
    }
    /// A round lamp in a ring; lit, it glows.
    fn lamp(&self, c: &Ctx, cx: f32, cy: f32, size: f32, colour: Rgb, lit: bool) -> Vec<Quad> {
        let s = c.s;
        let d = (size + 1.0) * s;
        let mut q = Vec::new();
        if lit {
            q.push(Quad::circle(cx * s, cy * s, d + 6.0 * s, colour, 0.22));
            q.push(Quad::circle(cx * s, cy * s, d, colour, 1.0));
        } else {
            q.push(Quad::circle(cx * s, cy * s, d, c.t.lamp_off, 0.5));
        }
        q.push(Quad::ring(cx * s, cy * s, d + 3.0 * s, px(1.5, s), c.t.lamp_off, 1.0));
        q
    }
    /// The register as an LED bar graph on its glass: a running agent's in
    /// red, its newest segment brighter; a finished one's in the done
    /// lamp's green; the rest dark.
    #[allow(clippy::too_many_arguments)] // As the trait's.
    fn register(&self, c: &Ctx, x: f32, y: f32, light: f32, gap: f32, lit: usize, total: usize, on: Rgb) -> Vec<Quad> {
        let m = mat(&c.t);
        let running = on != c.t.lamp_done;
        let h = (light * 1.6).round();
        let width = total as f32 * (light + gap) - gap;
        let mut q = led_window(c, Rect::new(x - 3.0, y - h / 2.0 - 3.0, width + 6.0, h + 6.0), 2.0);
        for i in 0..total {
            let sx = x + i as f32 * (light + gap);
            let colour = if i >= lit {
                m.ledoff
            } else if !running {
                c.t.lamp_done
            } else if i + 1 == lit {
                m.ledhi
            } else {
                m.led
            };
            q.push(solid(c, Rect::new(sx, y - h / 2.0, light, h), colour, 1.0));
        }
        q
    }
    /// No blink on the bar graph (the mock-up's: nothing loops).
    fn register_off(&self, _c: &Ctx, _cx: f32, _y: f32, _light: f32) -> Vec<Quad> {
        Vec::new()
    }

    // ----- Boxes, menus, lists: the terminal's glass -----

    fn modal(&self, c: &Ctx, r: Rect, veil: (f32, f32)) -> Vec<Quad> {
        let s = c.s;
        let mut q = vec![Quad::solid(0.0, 0.0, veil.0, veil.1, c.t.board, 0.6)];
        let (x, y, w, h) = c.round(r);
        q.push(Quad::rounded(x, y + 12.0 * s, w, h, 6.0 * s, BLACK, 0.4));
        q.extend(terminal(c, r, true, true));
        q
    }
    fn menu(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let mut q = vec![Quad::rounded(x, y + 4.0 * c.s, w, h, 4.0 * c.s, BLACK, 0.4)];
        q.extend(terminal(c, r, true, true));
        q
    }
    fn pick_list(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        self.menu(c, r)
    }
    /// The chosen row: raised, with an edge and the focus bar.
    fn row_lit(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        let one = px(1.0, c.s);
        vec![Quad::solid(x, y, w, h, c.t.raised, 1.0), Quad::outline(x, y, w, h, 0.01, one, 0.0, mat(&c.t).termb, 1.0), Quad::solid(x, y, 2.0 * one, h, c.t.focus, 1.0)]
    }
    fn input(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let (x, y, w, h) = c.round(r);
        let one = px(1.0, c.s);
        vec![Quad::rounded(x, y, w, h, 3.0 * c.s, m.term, 1.0), Quad::solid(x + 2.0 * one, y, w - 4.0 * one, 2.0 * one, BLACK, 0.3), Quad::outline(x, y, w, h, 3.0 * c.s, one, 0.0, c.t.focus, 1.0)]
    }
    fn model_chip(&self, c: &Ctx, r: Rect, paid: bool) -> Vec<Quad> {
        let ring = if paid { c.t.guard } else { c.t.agent };
        membrane(c, r, false, c.t.agent).into_iter().chain(edge_rounded(c, r, 1.0, ring)).collect()
    }
    /// A settings value: a membrane pad, the one set filled in the
    /// selection's colour (its words take the selection's ink).
    fn setting_chip(&self, c: &Ctx, r: Rect, on: bool) -> Vec<Quad> {
        let (x, y, w, h) = c.round(r);
        if on {
            vec![Quad::rounded(x, y, w, h, membrane_radius(c, r), c.t.selected, 1.0)]
        } else {
            membrane(c, r, false, c.t.ink)
        }
    }

    // ----- The console -----

    /// The moulded cabinet: a dark groove along its top, then the face lit
    /// under it and shading down, darker again at its foot (the mock-up's
    /// five stops, `cabhi 0, cab2 3px, cab 30%, cab 80%, cab2`, as two
    /// quads). (No screws: the screen and banks fill its corners.)
    fn panel(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let m = mat(&c.t);
        let face = Rect::new(r.x, r.y + 2.0, r.w, r.h - 2.0);
        let foot = Rect::new(r.x, face.y + face.h * 0.8, r.w, face.h * 0.2);
        vec![
            cabinet(c, face, &[(0.0, m.cabhi), (3.0 / face.h, m.cab2), (0.3, m.cab)]),
            cabinet(c, foot, &[(0.0, m.cab), (1.0, m.cab2)]),
            solid(c, Rect::new(r.x, r.y, r.w, 2.0), m.cablo, 1.0),
        ]
    }
    /// The dot-matrix screen: dark LED glass in a bezel, its dots faint.
    fn panel_screen(&self, c: &Ctx, r: Rect, lines: usize) -> Vec<Quad> {
        let m = mat(&c.t);
        let bezel = if lines <= 1 { 3.0 } else { 4.0 };
        let b = r.inset(-bezel);
        let (bx, by, bw, bh) = c.round(b);
        let one = px(1.0, c.s);
        // The bezel shading from the cabinet's dark to its face (the
        // mock-up's `cablo, cab2`), lit under its foot.
        let mut q = vec![Quad::rounded(bx, by, bw, bh, 4.0 * c.s, m.cablo, 1.0).linear(180.0, m.cab2, 1.0), Quad::solid(bx + 3.0 * one, by + bh, bw - 6.0 * one, one, m.cabhi, 1.0)];
        q.extend(led_window(c, r, 2.0));
        // The LEDs' bloom on the glass (their glow, which the renderer
        // can't blur round each word), strongest where the newest line is.
        if lines > 1 {
            q.push(glow(c, Rect::new(r.x, r.y, r.w * 0.85, r.h * 0.75), m.led, fx(&c.t).screen_bloom));
        } else {
            q.push(glow(c, r, m.led, fx(&c.t).screen_bloom * 0.7));
        }
        q
    }
    /// The screen's lines in LED red: the newest bright, the rest dimmer, a
    /// problem in the pale hot red.
    fn screen_ink(&self, t: &Theme, n: usize, colour: Rgb) -> Rgb {
        let m = mat(t);
        if colour == t.alarm {
            m.ledhi
        } else if n == 0 {
            m.led
        } else {
            m.led2
        }
    }
    /// A bank: its name on the cabinet, a tab in its bus colour, and the
    /// keys in a black well below (in the strip, a bar down its left).
    fn bank(&self, c: &Ctx, well_r: Rect, tab: Rect, colour: Rgb, strip: bool) -> Vec<Quad> {
        let m = mat(&c.t);
        if strip {
            return vec![solid(c, tab, colour, 1.0)];
        }
        let mut q = Vec::new();
        // The well starts under the name's line, clear of its tab.
        let top = (tab.bottom() + 5.0).min(well_r.bottom() - 10.0).max(well_r.y);
        let w = Rect::new(well_r.x, top, well_r.w, well_r.bottom() - top);
        let (x, y, ww, h) = c.round(w);
        let one = px(1.0, c.s);
        q.push(Quad::rounded(x, y, ww, h, fx(&c.t).well_corner * c.s, m.well, 1.0));
        // Its inner shadow (inset 0 2px 4px): dark along the top, fading.
        let (shade, a) = if c.t.palette == Palette::Dark { (BLACK, 0.7) } else { (PUTTY_SHADE, 0.45) };
        q.push(Quad::outline(x, y, ww, h, fx(&c.t).well_corner * c.s, (5.0 * c.s).round(), 0.0, shade, a).feather().linear(180.0, shade, 0.0).span(0.0, (14.0 / w.h).min(0.5)));
        q.push(Quad::solid(x + 3.0 * one, y + h, ww - 6.0 * one, one, m.cabhi, 1.0));
        // The tab: wider than tall in the bus colour, ringed in the
        // cabinet's dark, clear of the name after it.
        let cy = tab.y + tab.h / 2.0;
        let t = Rect::new(tab.x - 2.0, cy - 4.0, tab.w + 4.0, 8.0);
        q.push(solid(c, t.inset(-1.0), m.cablo, 1.0));
        q.push(solid(c, t, colour, 1.0));
        q
    }
    fn bank_ink(&self, t: &Theme) -> Rgb {
        mat(t).eng
    }
    fn panel_key(&self, c: &Ctx, key: KeyCap) -> Vec<Quad> {
        tact_key(c, key)
    }
    fn key_inks(&self, t: &Theme, ctrl: bool, state: KeyState) -> (Rgb, Rgb) {
        let m = mat(t);
        match (ctrl, state) {
            (false, KeyState::Dim) => (m.dimink, m.dimink),
            (true, KeyState::Dim) => (m.cdimink, m.cdimink),
            (false, _) => (m.keyink, m.keyink2),
            (true, _) => (m.ckeyink, m.ckeyink2),
        }
    }
    /// The CTRL groove: a dark cut with a lit edge, above and below the word.
    fn ctrl_divider(&self, c: &Ctx, r: Rect, word: Rect, strip: bool) -> Vec<Quad> {
        let m = mat(&c.t);
        let mut q = Vec::new();
        let cx = r.x + r.w / 2.0;
        let mut groove = |from: f32, to: f32| {
            if to - from > 4.0 {
                q.push(solid(c, Rect::new(cx - 1.5, from, 1.5, to - from), BLACK, 0.8));
                q.push(solid(c, Rect::new(cx, from, 1.5, to - from), m.cabhi, 0.8));
            }
        };
        let gap = if strip { 2.0 } else { 3.0 };
        groove(r.y, word.y - gap);
        groove(word.bottom() + gap, r.bottom());
        q
    }
    fn ctrl_ink(&self, t: &Theme) -> Rgb {
        mat(t).eng
    }

    // ----- The key's words -----

    fn trace_word(&self, trace: Trace) -> Option<&'static str> {
        Some(match trace {
            Trace::Documented(_) => "documented · vias = sources",
            Trace::Disputed => "disputed · resistive",
            Trace::False => "false · fuse blown",
            Trace::None => "no label yet · not routed",
            Trace::Agent => "agent says · proposed",
        })
    }

    // ----- The probes -----

    fn probes(&self, c: &Ctx, r: Rect, lift: f32) -> Vec<Quad> {
        probes(c, r, lift)
    }

    // ----- How words are set (the polish pass) -----

    /// The word over the key at the cap's left, bold, in Plex Sans (the
    /// key under it in Plex Mono's SemiBold).
    fn key_words(&self) -> KeyWords {
        KeyWords { centred: false, bold: true }
    }
    fn key_words_read(&self) -> bool {
        true
    }
    /// Names centred and bold, as the mock-up's. The kind stays on its own
    /// line over the name (not under it, as the mock-up has it): on the
    /// taller children's one foot line, "claim · agent's · for · agent:
    /// documented" would be cut to "claim · a… agent…".
    fn plate_words(&self) -> PlateWords {
        PlateWords { centred: true, bold: true, kind_under: false }
    }
    /// Eyebrows and kind lines in sentence case ("Open question"); the
    /// panels' headings stay engraved capitals (`engraved_headings`); the
    /// tester's model and serial over its screen.
    fn label_words(&self) -> LabelWords {
        LabelWords { sentence: true, italic: false, ink: None, screen_mark: Some("DP-7 · No. 0412") }
    }
    fn engraved_headings(&self) -> bool {
        true
    }
    fn heading_name(&self) -> Option<&'static str> {
        Some("TERMINAL")
    }
    /// The lens's subject and the held page in LED red on dark glass.
    fn led_ink(&self, t: &Theme) -> Option<Rgb> {
        Some(mat(t).led)
    }
    fn led_window(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let mut q = led_window(c, r, 3.0);
        q.push(glow(c, r.inset(2.0), mat(&c.t).led, fx(&c.t).window_glow));
        q
    }

    // ----- Chip packages, legs and LINE / LOCAL (Nov 30 2026) -----

    /// The page's kind as a real part (`package`), violet when an agent
    /// made it. No neighbour dots: the plate's legs carry its links.
    fn kind_mark(&self, c: &Ctx, r: Rect, mini: super::Mini, kind: &str, outline: super::Outline, proposed: bool, _selected: bool) -> Vec<Quad> {
        let col = if proposed { c.t.agent } else { c.t.ink };
        pkg(c, r, package(kind, outline, mini.root), col)
    }
    /// A 46 px part at the hub's left, 14 px to the words (the mock-up's).
    fn hub_mark_room(&self) -> f32 {
        60.0
    }
    fn hub_mark(&self, c: &Ctx, r: Rect, mini: super::Mini, kind: &str, outline: super::Outline, proposed: bool) -> Vec<Quad> {
        let col = if proposed { c.t.agent } else { c.t.ink };
        pkg(c, r, package(kind, outline, mini.root), col)
    }
    fn key_parts(&self) -> &'static [(&'static str, super::Outline, &'static str)] {
        KEY_PARTS
    }
    fn legs(&self) -> bool {
        true
    }
    fn line_switch(&self, c: &Ctx, r: Rect, k: f32) -> Vec<Quad> {
        slide(c, r, k)
    }
    /// LOCAL in amber on the LED glass (dark in both cabinets).
    fn local_ink(&self, t: &Theme) -> Rgb {
        mat(t).amber
    }

    fn material_checks(&self, t: &Theme) -> Vec<Check> {
        material_checks(t)
    }

    fn home_hub(&self, c: &Ctx, r: Rect, outline: super::Outline, selected: bool) -> Vec<Quad> {
        let (t, s) = (&c.t, c.s);
        let (x, y, w, h) = c.round(r);
        let gap = (2.0 * s).round().max(2.0);
        let ring_w = px(if selected { 2.0 } else { 1.5 }, s);
        let outer = gap + ring_w;
        let mut quads = vec![
            Quad::solid(x - gap, y - gap, w + gap * 2.0, h + gap * 2.0, t.die, 1.0),
            Quad::outline(
                x - outer,
                y - outer,
                w + outer * 2.0,
                h + outer * 2.0,
                0.01,
                ring_w,
                0.0,
                if selected { t.focus } else { t.hub_ring },
                if selected { 0.85 } else { 0.70 },
            ),
        ];
        quads.extend(super::silicon::cell(r, outline, t.hub, t.hub_edge, 2.0, false, s));
        let bw = px(2.0, s);
        let ix = x + bw;
        let iy = y + bw;
        let iw = (w - bw * 2.0).max(0.0);
        let crest_h = (3.0 * s).round().max(3.0);
        let split = (iw * 0.36).round();
        if iw > 0.0 {
            quads.push(Quad::solid(ix, iy, split, crest_h, t.bus_parents, 1.0));
            quads.push(Quad::solid(ix + split, iy, (iw - split).max(0.0), crest_h, t.hub_edge, 1.0));
        }
        quads
    }

    fn home_plate_crest(&self, c: &Ctx, r: Rect) -> Vec<Quad> {
        let s = c.s;
        let (x, y, w, _h) = c.round(r);
        let bw = px(1.0, s);
        let iw = (w - bw * 2.0).max(0.0);
        let crest_h = (2.0 * s).round().max(2.0);
        if iw <= 0.0 {
            return Vec::new();
        }
        vec![Quad::solid(x + bw, y + bw, iw, crest_h, c.t.bus_parents, 1.0)]
    }
}

// Last, so `drawing_code_has_no_bare_colour_literals` (which reads a file
// up to its `mod tests`) still reads all of this one.
#[cfg(test)]
mod tests;
