//! The Silicon rig's contrast checks: every word and mark on its own
//! materials (the terminal glass, the membrane, the keys, the LED glass),
//! in the GPU's linear-light blend. Moved out of `silicon_rig.rs`
//! (split 1e); the look's `material_checks` calls `material_checks` here.

use super::paint::{dim_face, mix};
use super::{fx, mat, Look, SiliconRig, BLACK, PUTTY_SHADE, WHITE};
use crate::theme::{Check, CheckKind, Palette, Rgb, Theme};

fn check(kind: CheckKind, fg: (&'static str, Rgb), bg: (&'static str, Rgb)) -> Check {
    Check { kind, fg, bg }
}

/// `over` at `alpha` on `base`, blended as the GPU blends: in linear
/// light, back to sRGB.
pub(super) fn blend(base: Rgb, over: Rgb, alpha: f32) -> Rgb {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let srgb = |v: f32| {
        let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [0, 1, 2].map(|i| srgb(lin(base[i]) + (lin(over[i]) - lin(base[i])) * alpha))
}

/// Words and marks on the rig's own materials (the theme's roles are
/// checked by `Theme::checks`). Run on every theme as it loads
/// (`themes.rs`); the built-in ones pass (tested).
pub(super) fn material_checks(t: &Theme) -> Vec<Check> {
    use CheckKind::{Mark, Text};
    let m = mat(t);
    let f = fx(t);
    let mut out = Vec::new();
    // The terminal's glass: the notes, the boxes, menus and lists.
    let words = [
        ("ink", t.ink),
        ("ink2", t.ink2),
        ("dim", t.dim),
        ("ink_bright", t.ink_bright),
        ("notes", t.notes),
        ("link", t.link),
        ("label_documented", t.label_documented),
        ("label_disputed", t.label_disputed),
        ("label_false", t.label_false),
        ("agent", t.agent),
        ("alarm", t.alarm),
    ];
    for ground in [("term", m.term), ("memb", m.memb), ("membpad", m.membpad), ("chan", m.chan), ("pvbg", m.pvbg)] {
        for w in words {
            out.push(check(Text, w, ground));
        }
    }
    // The held page's window (dark: the glass; light: bench2, a role).
    if t.palette == Palette::Dark {
        out.push(check(Text, ("ink", t.ink), ("glass", m.glass)));
    }
    // The LED glass.
    for ink in [("led", m.led), ("led2", m.led2), ("ledhi", m.ledhi)] {
        out.push(check(Text, ink, ("glass", m.glass)));
    }
    // Lit bar-graph segments against the dark ones.
    out.push(check(Mark, ("led", m.led), ("ledoff", m.ledoff)));
    // The keys, at rest, lifted all the way, and pressed.
    for (name, face) in [("key", m.key), ("key2", m.key2), ("key lifted", mix(m.key2, WHITE, 0.3)), ("key pressed", mix(m.key2, m.keyside, f.press))] {
        out.push(check(Text, ("keyink", m.keyink), (name, face)));
        out.push(check(Text, ("keyink2", m.keyink2), (name, face)));
    }
    for (name, face) in [("ckey", m.ckey), ("ckey2", m.ckey2), ("ckey pressed", mix(m.ckey2, m.ckeyside, f.press))] {
        out.push(check(Text, ("ckeyink", m.ckeyink), (name, face)));
        out.push(check(Text, ("ckeyink2", m.ckeyink2), (name, face)));
    }
    // A dim key: drawn opaque in its faded colours (whatever is under
    // it, the well or in the strip the cabinet).
    for (name, face) in [("dim key", m.key), ("dim key2", m.key2)] {
        out.push(check(Text, ("dimink", m.dimink), (name, dim_face(&t.rig, face))));
    }
    for (name, face) in [("dim ckey", m.ckey), ("dim ckey2", m.ckey2)] {
        out.push(check(Text, ("cdimink", m.cdimink), (name, dim_face(&t.rig, face))));
    }
    // The bar graph: running in LED red, done in the done lamp's green.
    out.push(check(Mark, ("lamp_done", t.lamp_done), ("glass", m.glass)));
    // A key's LED socket on either key (and the lit LED in it).
    out.push(check(Mark, ("led socket", m.ledoff), ("key", m.key)));
    out.push(check(Mark, ("led socket", m.ledoff), ("key2", m.key2)));
    out.push(check(Mark, ("led socket", m.ckeyink2), ("ckey2", m.ckey2)));
    out.push(check(Mark, ("led", m.led), ("led socket", m.ledoff)));
    // The banks' names and CTRL on the cabinet and in the well.
    let ctrl = SiliconRig.ctrl_ink(t);
    for ground in [("cab", m.cab), ("cab2", m.cab2), ("well", m.well)] {
        out.push(check(Text, ("bank_ink", m.eng), ground));
        out.push(check(Text, ("ctrl_ink", ctrl), ground));
    }
    // The reticle on the chuck, the probes on the die, the pads. The
    // chuck is a gradient: its ticks read on every stop.
    out.push(check(Mark, ("tick", m.tick), ("chuck", m.chuck)));
    out.push(check(Mark, ("tick", m.tick), ("chuck lit stop", m.chuck_lit)));
    out.push(check(Mark, ("tick", m.tick), ("chuck far stop", m.chuck_far)));
    // Words on the gradients (the polish pass), on their lightest and
    // darkest stops: the LED words on the screen's bloom, the held
    // page's dashed edge on its glass, the terminal's words where its
    // inner shadow is darkest, the top bar's and console's words on
    // their cabinet stops.
    // (Glows blended as the GPU blends them: in linear light.)
    let bloom = blend(m.glass, m.led, f.screen_bloom);
    for ink in [("led", m.led), ("led2", m.led2), ("ledhi", m.ledhi)] {
        out.push(check(Text, ink, ("glass in bloom", bloom)));
    }
    let window = blend(m.glass, m.led, f.window_glow);
    out.push(check(Text, ("led", m.led), ("LED window's glow", window)));
    out.push(check(Mark, ("led", m.led), ("depth digit's glow", blend(m.glass, m.led, f.digit_glow))));
    out.push(check(Mark, ("held edge", m.led2), ("glass", m.glass)));
    let shaded = if t.palette == Palette::Dark { blend(m.term, BLACK, f.term_shade) } else { blend(m.term, PUTTY_SHADE, f.term_shade) };
    for w in words {
        out.push(check(Text, w, ("term under its shadow", shaded)));
    }
    for ground in [("cabhi", m.cabhi), ("cab", m.cab), ("cab2", m.cab2)] {
        out.push(check(Text, ("ink2", t.ink2), ground));
        out.push(check(Text, ("eng", m.eng), ground));
    }
    out.push(check(Mark, ("needle", m.needle), ("die", t.die)));
    out.push(check(Mark, ("arm", m.arm), ("die", t.die)));
    out.push(check(Mark, ("arm", m.arm), ("cell", t.cell)));
    // The pads on the selected plate: the rim in the dark cabinet, the
    // gold itself on the light one's dark selection.
    let pad = if t.palette == Palette::Dark { ("pade", m.pade) } else { ("padc", m.padc) };
    out.push(check(Mark, pad, ("selected", t.selected)));
    // A lit membrane's LED and edge on its pad.
    out.push(check(Mark, ("lamp_done", t.lamp_done), ("membpad", m.membpad)));
    out.push(check(Mark, ("focus", t.focus), ("term", m.term)));
    // Chip packages (Nov 30 2026): their lines and pins in the ink or
    // violet, on the die and on the part's own body (the cell's
    // colour) and its glass window (the hub's).
    for col in [("ink", t.ink), ("agent", t.agent)] {
        for ground in [("die", t.die), ("cell", t.cell), ("hub", t.hub)] {
            out.push(check(Mark, col, ground));
        }
    }
    // The figure's head and shoulders (the cell's colour) on its solid block.
    out.push(check(Mark, ("cell", t.cell), ("ink", t.ink)));
    out.push(check(Mark, ("cell", t.cell), ("agent", t.agent)));
    // The legs and their count boxes: the legs and the boxes' edges on
    // the die and on the plate; the number on the die's ground.
    for col in [("bus_children", t.bus_children), ("bus_jumps", t.bus_jumps)] {
        out.push(check(Mark, col, ("die", t.die)));
        out.push(check(Mark, col, ("cell", t.cell)));
    }
    out.push(check(Text, ("ink", t.ink), ("die", t.die)));
    // LINE / LOCAL: LINE in LED red and LOCAL in amber on the glass
    // (and its glow), the switch's knob on its well.
    out.push(check(Text, ("amber", m.amber), ("glass", m.glass)));
    out.push(check(Text, ("amber", m.amber), ("LED window's glow", window)));
    // (Charcoal: the pale face shows on the black well; putty: the dark edge.)
    out.push(if t.palette == Palette::Dark { check(Mark, ("knob face key2", m.key2), ("well", m.well)) } else { check(Mark, ("knob edge keyink2", m.keyink2), ("well", m.well)) });
    out.push(check(Mark, ("grip keyink2", m.keyink2), ("key2", m.key2)));
    out
}
