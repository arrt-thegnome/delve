//! The key caps are buttons: the machine panel's keys
//! along the window's bottom (grouped by job, `bar.rs`; drawn in
//! `panel.rs`, `Bar::Bottom`), and Ctrl+K
//! FIND in the top bar. A click on a cap does what pressing that key does
//! now: the window sends the cap's key, with its modifiers, through the
//! same handler the keyboard uses (`src/app.rs`, `key_on`), so a cap can't drift from
//! its key.
//!
//! The feel: at rest a cap is drawn as it always was. Under the pointer it
//! lifts (a brighter fill, a highlight on its top edge, a shadow under it,
//! its words beside it brighter), easing in over `LIFT_IN` and out over
//! `LIFT_OUT`. Pressed (the mouse held on it, or its key held on the
//! keyboard) it sinks at once: a darker fill, 1 px down, no shadow or
//! highlight. Letting go over it fires the key and it springs back to lifted;
//! letting go off it cancels, as a button does. With motion off the lift
//! is at once. Nothing loops.
//!
//! A hint is written keys then words ("Ctrl+L label"); the bar draws it
//! word first ("label L"). Arrow pairs ("↑↓ choose") are one button split
//! between two keys. A hint that isn't a key ("wheel, Page
//! Up/Down scroll", "click a value", "[[ links a page") is
//! words, never a button: `WORDS` lists each one, and a test walks every
//! mode so a new hint can't silently become a dead button.

use std::time::{Duration, Instant};

use winit::keyboard::{Key, ModifiersState, NamedKey, PhysicalKey};

use super::{Button, Scene};
use crate::plex::Rect;

/// The lift under the pointer eases in over this…
pub const LIFT_IN: Duration = Duration::from_millis(80);
/// …and back down over this.
pub const LIFT_OUT: Duration = Duration::from_millis(120);
/// A cap's height (logical pixels): the top bar's Ctrl+K.
pub const CAP_H: f32 = 17.0;

/// The hints that are words on purpose: no key to press for them. (Checked
/// against every mode's hints in a test; a hint that's neither a key nor
/// listed here fails it.)
#[cfg(test)]
pub const WORDS: &[&str] = &[
    "click a value",
    "wheel, Page Up/Down scroll",
    "arrows move on the map",
    "dictation types here too",
    "[[ links a page",
    "Alt+1..3 tabs",
];

/// Which bar a cap is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    Top,
    Bottom,
}

/// A cap, by its bar and its label ("Ctrl+K").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapId {
    pub bar: Bar,
    pub label: String,
}

/// A key with its modifiers, as the keyboard would send it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord {
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Chord {
    pub fn modifiers(&self) -> ModifiersState {
        let mut m = ModifiersState::empty();
        m.set(ModifiersState::CONTROL, self.ctrl);
        m.set(ModifiersState::SHIFT, self.shift);
        m.set(ModifiersState::ALT, self.alt);
        m
    }

    /// What the key would type, as the keyboard sends it with the key: a
    /// plain character (or Space) types itself; with Ctrl or Alt, nothing.
    pub fn text(&self) -> Option<String> {
        if self.ctrl || self.alt {
            return None;
        }
        match &self.key {
            Key::Character(c) => Some(c.to_string()),
            _ => None,
        }
    }

    /// True when the keyboard's `key` with these modifiers is this cap's
    /// key. Shift counts for letters and named keys only: `?` comes with
    /// Shift on most layouts, and its cap says just `?`.
    pub fn is(&self, key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        if self.ctrl != ctrl || self.alt != alt {
            return false;
        }
        match (&self.key, key) {
            // Space counts Shift, as the named key it was before winit 0.31.
            (Key::Character(a), Key::Character(b)) if a == " " => b == " " && self.shift == shift,
            (Key::Character(a), Key::Character(b)) => a.eq_ignore_ascii_case(b) && (!a.chars().all(char::is_alphabetic) || self.shift == shift),
            (Key::Named(a), Key::Named(b)) => a == b && self.shift == shift,
            _ => false,
        }
    }
}

/// The key a cap's label names ("Ctrl+Shift+A", "Esc", "Ctrl+,", "↑"), or
/// None when it isn't one.
pub fn chord(label: &str) -> Option<Chord> {
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    let mut rest = label;
    loop {
        // "Ctrl++" would be Ctrl and +; a bare "Ctrl+" isn't a key.
        let (flag, after) = if let Some(after) = rest.strip_prefix("Ctrl+") {
            (&mut ctrl, after)
        } else if let Some(after) = rest.strip_prefix("Shift+") {
            (&mut shift, after)
        } else if let Some(after) = rest.strip_prefix("Alt+") {
            (&mut alt, after)
        } else {
            break;
        };
        if after.is_empty() {
            return None;
        }
        *flag = true;
        rest = after;
    }
    let named = |k| Some(Key::Named(k));
    let key = match rest {
        "Enter" => named(NamedKey::Enter),
        "Esc" => named(NamedKey::Escape),
        "Del" => named(NamedKey::Delete),
        "Tab" => named(NamedKey::Tab),
        "Backspace" => named(NamedKey::Backspace),
        "Home" => named(NamedKey::Home),
        "Space" => Some(Key::Character(" ".into())),
        "F1" => named(NamedKey::F1),
        "F2" => named(NamedKey::F2),
        "F3" => named(NamedKey::F3),
        "F4" => named(NamedKey::F4),
        "F5" => named(NamedKey::F5),
        "F6" => named(NamedKey::F6),
        "F7" => named(NamedKey::F7),
        "F8" => named(NamedKey::F8),
        "F9" => named(NamedKey::F9),
        "F10" => named(NamedKey::F10),
        "F11" => named(NamedKey::F11),
        "F12" => named(NamedKey::F12),
        "↑" => named(NamedKey::ArrowUp),
        "↓" => named(NamedKey::ArrowDown),
        "←" => named(NamedKey::ArrowLeft),
        "→" => named(NamedKey::ArrowRight),
        // The explainer player's (`player_pane.rs`).
        "End" => named(NamedKey::End),
        "Page Up" | "PgUp" => named(NamedKey::PageUp),
        "Page Down" | "PgDn" => named(NamedKey::PageDown),
        one if one.chars().count() == 1 => {
            let c = one.chars().next()?;
            (c.is_ascii_alphanumeric() || c.is_ascii_punctuation()).then(|| Key::Character(c.to_ascii_lowercase().to_string().into()))
        }
        _ => None,
    }?;
    Some(Chord { key, ctrl, shift, alt })
}

/// One hint of a mode's bar: its keys and what they do, or words alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint<'a> {
    Keys(Vec<&'a str>, &'a str),
    Words(&'a str),
}

/// A hint ("Ctrl+L label", "↑↓ choose", "wheel, Page Up/Down scroll").
pub fn hint(part: &str) -> Hint<'_> {
    let part = part.trim();
    // A run of digit keys ("1 2 3 sort", HUNCHES') is one button with a
    // face for each, as an arrow pair is.
    let digits: Vec<&str> = part.split(' ').take_while(|w| w.len() == 1 && w.chars().all(|c| c.is_ascii_digit())).collect();
    if digits.len() > 1 {
        let what = part.splitn(digits.len() + 1, ' ').nth(digits.len()).unwrap_or("");
        return Hint::Keys(digits, what);
    }
    let (first, what) = part.split_once(' ').unwrap_or((part, ""));
    let caps = match first {
        "↑↓" => vec!["↑", "↓"],
        "←→" => vec!["←", "→"],
        one => vec![one],
    };
    if caps.iter().all(|c| chord(c).is_some()) {
        Hint::Keys(caps, what)
    } else {
        Hint::Words(part)
    }
}

/// Space, which winit 0.31 sends as the character `" "` (0.30 had
/// `NamedKey::Space`): every key match that meant Space asks this.
pub fn is_space(key: &Key) -> bool {
    matches!(key, Key::Character(c) if c == " ")
}

/// Converts a live `winit` key event + modifiers into a headless [`delve::actions::KeySpec`].
pub fn key_spec_from_winit(key: &Key, ctrl: bool, shift: bool, alt: bool) -> Option<delve::actions::KeySpec> {
    use delve::actions::{KeyCodeSpec, KeySpec};
    let code = match key {
        Key::Named(NamedKey::Enter) => KeyCodeSpec::Enter,
        Key::Named(NamedKey::Escape) => KeyCodeSpec::Escape,
        Key::Named(NamedKey::Delete) => KeyCodeSpec::Delete,
        Key::Named(NamedKey::Tab) => KeyCodeSpec::Tab,
        Key::Named(NamedKey::Backspace) => KeyCodeSpec::Backspace,
        Key::Named(NamedKey::Home) => KeyCodeSpec::Home,
        Key::Named(NamedKey::End) => KeyCodeSpec::End,
        k if is_space(k) => KeyCodeSpec::Space,
        Key::Named(NamedKey::PageUp) => KeyCodeSpec::PageUp,
        Key::Named(NamedKey::PageDown) => KeyCodeSpec::PageDown,
        Key::Named(NamedKey::ArrowUp) => KeyCodeSpec::ArrowUp,
        Key::Named(NamedKey::ArrowDown) => KeyCodeSpec::ArrowDown,
        Key::Named(NamedKey::ArrowLeft) => KeyCodeSpec::ArrowLeft,
        Key::Named(NamedKey::ArrowRight) => KeyCodeSpec::ArrowRight,
        Key::Named(NamedKey::F1) => KeyCodeSpec::F(1),
        Key::Named(NamedKey::F2) => KeyCodeSpec::F(2),
        Key::Named(NamedKey::F3) => KeyCodeSpec::F(3),
        Key::Named(NamedKey::F4) => KeyCodeSpec::F(4),
        Key::Named(NamedKey::F5) => KeyCodeSpec::F(5),
        Key::Named(NamedKey::F6) => KeyCodeSpec::F(6),
        Key::Named(NamedKey::F7) => KeyCodeSpec::F(7),
        Key::Named(NamedKey::F8) => KeyCodeSpec::F(8),
        Key::Named(NamedKey::F9) => KeyCodeSpec::F(9),
        Key::Named(NamedKey::F10) => KeyCodeSpec::F(10),
        Key::Named(NamedKey::F11) => KeyCodeSpec::F(11),
        Key::Named(NamedKey::F12) => KeyCodeSpec::F(12),
        Key::Character(c) if c.chars().count() == 1 => {
            let ch = c.chars().next()?;
            if ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation() {
                KeyCodeSpec::Char(ch.to_ascii_lowercase())
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(KeySpec { ctrl, shift, alt, key: code })
}

/// A cap drawn this frame: where, which, its optional key chord, and its optional action ID.
#[derive(Debug, Clone)]
pub struct Placed {
    pub rect: Rect,
    pub id: CapId,
    pub chord: Option<Chord>,
    pub action: Option<String>,
    /// Drawn dim: the selection can't take it (`bar.rs`). It doesn't sink.
    pub dim: bool,
}

/// Transient pointer-in, mouse-down, swallow, and keyboard-held/tapped state for caps.
#[derive(Debug, Clone, Default)]
pub(super) struct CapInput {
    pub(super) pointer_in: bool,
    pub(super) down: Option<CapId>,
    pub(super) swallow: bool,
    pub(super) keyed: Option<(Chord, PhysicalKey)>,
    pub(super) tapped: Option<(Chord, Instant)>,
    /// Whether the bottom panel is expanded to the full multi-bank key deck
    /// (false by default: slim single-row bar with core this-page actions).
    pub(crate) deck_expanded: bool,
}

/// The lift under the pointer: the cap pointed at eases up, the one left
/// eases down (each on its own, so moving along the row hands over softly).
#[derive(Debug, Clone, Default)]
pub struct Hover {
    fades: Vec<Fade>,
}

#[derive(Debug, Clone)]
struct Fade {
    id: CapId,
    up: bool,
    from: f32,
    since: Option<Instant>,
}

impl Fade {
    fn level(&self, now: Instant) -> f32 {
        let target = if self.up { 1.0 } else { 0.0 };
        let Some(since) = self.since else { return target };
        let length = if self.up { LIFT_IN } else { LIFT_OUT };
        let d = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
        if self.up { (self.from + d).min(1.0) } else { (self.from - d).max(0.0) }
    }
}

impl Hover {
    /// The pointer is on `want` now (None: on no cap). With `motion` off
    /// the lift is there, or gone, at once.
    pub fn set(&mut self, want: Option<&CapId>, now: Instant, motion: bool) {
        for f in &mut self.fades {
            let up = want == Some(&f.id);
            if up != f.up {
                f.from = f.level(now);
                f.since = Some(now);
                f.up = up;
            }
            if !motion {
                f.since = None;
            }
        }
        if let Some(id) = want {
            if !self.fades.iter().any(|f| &f.id == id) {
                self.fades.push(Fade { id: id.clone(), up: true, from: 0.0, since: motion.then_some(now) });
            }
        }
        self.fades.retain(|f| f.up || f.level(now) > 0.0);
    }

    /// The cap the pointer is on, as last set.
    #[cfg(test)]
    pub fn wanted(&self) -> Option<&CapId> {
        self.fades.iter().find(|f| f.up).map(|f| &f.id)
    }

    /// How lifted `id` is, 0 to 1, eased.
    pub fn level(&self, id: &CapId, now: Instant) -> f32 {
        self.fades.iter().find(|f| &f.id == id).map(|f| crate::motion::smooth(f.level(now))).unwrap_or(0.0)
    }

    /// True while a lift eases (frames keep coming).
    pub fn busy(&self, now: Instant) -> bool {
        self.fades.iter().any(|f| {
            let level = f.level(now);
            f.since.is_some() && if f.up { level < 1.0 } else { level > 0.0 }
        })
    }
}

// A cap's colours (`CapLook`) moved to the looks, which draw them
// (refactor 2c, Dec 3 2026: the render crate doesn't reach back into the
// scene).

/// What clicking a cap fires: a named action ID and/or a keyboard chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapFire {
    pub action: Option<String>,
    pub chord: Option<Chord>,
}

/// What a mouse button let go over the bars means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Release {
    /// Not a cap's: the click goes on as usual.
    NotCaps,
    /// Pressed on a cap and let go off it (or let go on one that wasn't
    /// pressed): nothing happens, and nothing under it is clicked.
    Cancelled,
    /// Pressed and let go on the same cap: its action and/or key.
    Fire(CapFire),
}

impl Scene {
    /// The cap under a point (logical), drawn last frame. Not under the
    /// open menu, a model list's rows or Find's rows, which sit on top.
    pub(super) fn cap_at(&self, x: f32, y: f32) -> Option<&Placed> {
        if self.modal_covers(x, y) || self.scrim_covers(x, y) {
            return None;
        }
        if matches!(self.button_at(x, y), Some(Button::Pick(_))) || self.found.iter().any(|(r, _)| r.contains(x, y)) {
            return None;
        }
        self.caps.iter().rev().find(|c| {
            c.rect.contains(x, y)
                && !(c.id.bar == Bar::Bottom && self.studio_controls_active())
        })
    }

    /// Each pointer move: which cap it's on, and its lift. True when that changed.
    pub(super) fn caps_point(&mut self, x: f32, y: f32, now: Instant) -> bool {
        self.cap_input.pointer_in = true;
        let on = self.cap_at(x, y).map(|c| c.id.clone());
        self.cap_point_on(on, now)
    }

    /// The pointer is on cap `on` now (None: on none): its lift starts,
    /// the last one's settles. True when that changed.
    fn cap_point_on(&mut self, on: Option<CapId>, now: Instant) -> bool {
        let moved = on != self.cap_pointer;
        let live = self.hover_motion_on();
        self.cap_hover.set(on.as_ref(), now, live);
        if moved {
            self.peek_point(on.as_ref(), now);
        }
        self.cap_pointer = on;
        moved
    }

    /// The pointer left the window: no cap lifted. True when one was.
    pub(super) fn caps_away(&mut self) -> bool {
        self.cap_input.pointer_in = false;
        let was = self.cap_pointer.take().is_some();
        let live = self.hover_motion_on();
        let now = crate::clock::now();
        self.cap_hover.set(None, now, live);
        self.peek_point(None, now);
        was
    }

    /// While drawing a cap at `r`: is the pointer on it, as the row is laid
    /// out now? A click or a key can change the row under a pointer that
    /// hasn't moved, so the cap now under it lifts (and the one that was
    /// there settles) in the same frame, not on the next move.
    pub(super) fn cap_drawn(&mut self, id: &CapId, r: Rect, now: Instant) {
        let (x, y) = self.pointer;
        let under = self.cap_input.pointer_in
            && r.contains(x, y)
            && !self.modal_covers(x, y)
            && !self.scrim_covers(x, y)
            && !(id.bar == Bar::Bottom && self.studio_controls_active());
        if under != (self.cap_pointer.as_ref() == Some(id)) {
            self.cap_point_on(under.then(|| id.clone()), now);
        }
    }

    /// After drawing: a cap the pointer was on that isn't drawn any more
    /// isn't lifted.
    pub(super) fn caps_drawn(&mut self, now: Instant) {
        if self.cap_pointer.as_ref().is_some_and(|id| !self.caps.iter().any(|c| &c.id == id)) {
            self.cap_point_on(None, now);
        }
    }

    /// The mouse went down at (x, y), physical. True when it's on a cap
    /// (it sinks, and the press is the cap's alone).
    pub fn cap_press(&mut self, x: f32, y: f32) -> bool {
        let (lx, ly) = (x / self.scale, y / self.scale);
        // A press on a plain Del cap keeps Del's ask on the marked strays,
        // so a second click archives them as a second Del would (9.5b).
        let del_cap = self.cap_at(lx, ly).and_then(|c| c.chord.as_ref()).is_some_and(|c| matches!(c.key, Key::Named(NamedKey::Delete)) && !c.ctrl && !c.shift && !c.alt);
        // Any press calls off the chat's close ask, but a press on a plain
        // Esc cap keeps it, so a second click closes as a second Esc would.
        let esc_cap = self.cap_at(lx, ly).and_then(|c| c.chord.as_ref()).is_some_and(|c| matches!(c.key, Key::Named(NamedKey::Escape)) && !c.ctrl && !c.shift && !c.alt);
        if !esc_cap {
            self.chat_call_off_close_ask();
        }
        // A press while HEALTH's paid question waits only calls it off:
        // nothing fires when it's let go, a cap's key or a click (
        // any click; "starts it" on the bar never starts a paid run).
        if self.health_unask_for_cap(del_cap) {
            self.cap_input.down = None;
            self.cap_input.swallow = true;
            return true;
        }
        let (x, y) = (lx, ly);
        self.cap_input.down = self.cap_at(x, y).map(|c| c.id.clone());
        if self.cap_input.down.is_some() && self.cap_input.down != self.cap_pointer {
            self.cap_input.pointer_in = true;
            self.cap_point_on(self.cap_input.down.clone(), crate::clock::now());
        }
        self.cap_input.down.is_some()
    }

    /// The mouse let go at (x, y), physical.
    pub fn cap_release(&mut self, x: f32, y: f32) -> Release {
        if std::mem::take(&mut self.cap_input.swallow) {
            self.cap_input.down = None;
            return Release::Cancelled;
        }
        let (x, y) = (x / self.scale, y / self.scale);
        let over = self.cap_at(x, y).cloned();
        match (self.cap_input.down.take(), over) {
            (Some(down), Some(over)) if down == over.id => {
                Release::Fire(CapFire { action: over.action, chord: over.chord })
            }
            (Some(_), _) | (None, Some(_)) => Release::Cancelled,
            (None, None) => Release::NotCaps,
        }
    }

    /// A key went down on the keyboard (`physical` is the key itself): its
    /// cap sinks too, while it's held. True when a cap on screen is that
    /// key, or one was down (redraw).
    pub fn cap_key_down(&mut self, key: &Key, physical: PhysicalKey, ctrl: bool, shift: bool, alt: bool) -> bool {
        let on = if self.studio_is_recording() {
            None
        } else {
            self.caps
                .iter()
                .find(|c| {
                    !c.dim
                        && !(c.id.bar == Bar::Bottom && self.studio_controls_active())
                        && !(c.id.bar == Bar::Top && self.studio_is_expanded())
                        && c.chord.as_ref().is_some_and(|ch| ch.is(key, ctrl, shift, alt))
                })
                .and_then(|c| c.chord.clone().map(|ch| (ch, physical)))
        };
        let changed = on.is_some() || self.cap_input.keyed.is_some();
        if on.is_some() {
            self.cap_input.tapped = None;
        }
        self.cap_input.keyed = on;
        changed
    }

    /// A key let go: its cap comes back up. Matched by the key itself, not
    /// what it means: `?` let go after Shift comes up as `/`. True when one
    /// was down.
    pub fn cap_key_up(&mut self, physical: PhysicalKey) -> bool {
        if self.cap_input.keyed.as_ref().is_some_and(|(_, held)| *held == physical) {
            // With motion on, the cap stays down a moment (frames keep
            // coming till it's up); with it off, nothing would bring it up.
            self.cap_input.tapped = self.cap_input.keyed.take().filter(|_| self.tap_sink_on()).map(|(chord, _)| (chord, crate::clock::now()));
            return true;
        }
        false
    }

    /// A cap let go less than `TAP_SINK` ago, still drawn sunk.
    pub(super) fn cap_tap_sinking(&self, now: Instant) -> bool {
        self.cap_input.tapped.as_ref().is_some_and(|(_, at)| now.saturating_duration_since(*at) < crate::motion::TAP_SINK)
    }

    /// The window lost the keyboard: no key is held any more.
    pub fn caps_let_go(&mut self) -> bool {
        self.cap_input.tapped = None;
        self.cap_input.keyed.take().is_some() | self.cap_input.down.take().is_some()
    }

    /// How a cap is drawn now: how lifted (0 to 1) and whether it's down.
    pub(super) fn cap_state(&self, id: &CapId, chord: Option<&Chord>, now: Instant) -> (f32, bool) {
        let clicked = self.cap_input.down.as_ref() == Some(id) && self.cap_pointer.as_ref() == Some(id);
        let keyed = chord.is_some_and(|c| self.cap_input.keyed.as_ref().is_some_and(|(held, _)| held == c) || (self.cap_tap_sinking(now) && self.cap_input.tapped.as_ref().is_some_and(|(tapped, _)| tapped == c)));
        (self.cap_hover.level(id, now), clicked || keyed)
    }

    /// The centre of a cap drawn last frame, physical pixels (tests, shots).
    pub fn cap_centre(&self, bar: Bar, label: &str) -> Option<(f32, f32)> {
        let c = self.caps.iter().find(|c| c.id.bar == bar && c.id.label == label)?;
        let (x, y) = c.rect.mid();
        Some((x * self.scale, y * self.scale))
    }

    /// The labels of the caps drawn last frame on a bar (tests).
    #[cfg(test)]
    pub fn cap_labels(&self, bar: Bar) -> Vec<String> {
        self.caps.iter().filter(|c| c.id.bar == bar).map(|c| c.id.label.clone()).collect()
    }
}

/// Tests: a small library in a temp folder (Library › Topic › Claim, with a
/// child, a jump and a sibling), and a scene on Claim (came from Topic, so
/// Backspace has somewhere to go) that never calls a model or writes state.
/// Its Home is the README root, which a drop, an import or a lookup turns
/// away before writing; a write path's Home case needs `make_home`.
#[cfg(test)]
pub fn test_scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    // Its own folder each time (the helper's count): tests run at once,
    // and may share a name. Removed when the test drops the guard.
    let dir = delve::testdir::TestDir::new(&format!("caps-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n"),
        ("claim", "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nSee [[Kid]].\n\n## Sources\n\n1. A book.\n"),
        ("kid", "---\ntitle: Kid\nkind: claim\n---\nA kid.\n"),
        ("jump", "---\ntitle: Jump\nkind: claim\n---\nA jump.\n"),
        ("sib", "---\ntitle: Sibling\nparents:\n  - topic\n---\nA sibling.\n"),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.actions = delve::actions::ActionRegistry::default_only();
    scene.said = None;
    scene.dry = Some(super::Dry::default());
    scene.lens_file = dir.join("state/lens");
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(w, h, 1.0);
    let now = Instant::now();
    scene.go("topic", now, true);
    scene.go("claim", now, true);
    (scene, dir)
}

/// Tests: page `id` made the library's Home as Set as Home makes it
/// (`home: true` in its file), and the scene reloaded: a Home page with a
/// file of its own, which takes writes where `test_scene`'s README root
/// doesn't (10.10a-2b's Parent and Jump on such a Home passed every test
/// until one used it).
#[cfg(test)]
pub fn make_home(scene: &mut Scene, id: &str) {
    delve::write::set_home(&scene.graph, id).expect("set as Home");
    scene.reload();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Kind;
    use crate::looks::CapLook;
    use crate::plex::{Group, Selection};
    use crate::scene::{Find, Mode};
    use crate::theme::{Rgb, Theme};
    use delve_render::shared_gpu::test_gpu as gpu;

    /// Space is a character since winit 0.31: the "Space" cap names it,
    /// types a space and matches it (Shift counted, as before), and the
    /// action registry reads it as Space.
    #[test]
    fn space_is_the_character_key() {
        let space = Key::Character(" ".into());
        let cap = chord("Space").unwrap();
        assert_eq!(cap.key, space);
        assert_eq!(cap.text().as_deref(), Some(" "));
        assert!(cap.is(&space, false, false, false));
        assert!(!cap.is(&space, false, true, false), "Shift+Space isn't the Space cap");
        assert!(!chord("Shift+Space").unwrap().is(&space, false, false, false), "nor Space the Shift+Space cap");
        let spec = key_spec_from_winit(&space, false, false, false).expect("Space has a key spec");
        assert_eq!(spec.key, delve::actions::KeyCodeSpec::Space);
    }

    #[test]
    fn labels_are_keys() {
        let c = chord("Ctrl+Shift+A").unwrap();
        assert_eq!((c.ctrl, c.shift, c.alt, c.key.clone()), (true, true, false, Key::Character("a".into())));
        assert_eq!(chord("Ctrl+,").unwrap().key, Key::Character(",".into()));
        assert_eq!(chord("Esc").unwrap().key, Key::Named(NamedKey::Escape));
        assert_eq!(chord("Del").unwrap().key, Key::Named(NamedKey::Delete));
        assert_eq!(chord("Alt+←").unwrap(), Chord { key: Key::Named(NamedKey::ArrowLeft), ctrl: false, shift: false, alt: true });
        assert_eq!(chord("P").unwrap().text().as_deref(), Some("p"));
        assert_eq!(chord("?").unwrap().text().as_deref(), Some("?"));
        assert_eq!(chord("Ctrl+K").unwrap().text(), None);
        for not in ["Ctrl+", "wheel,", "[[", "Settings", "click", "", "Page"] {
            assert!(chord(not).is_none(), "{not:?} isn't a key");
        }
        // The keyboard's `?` comes with Shift; its cap still matches it.
        assert!(chord("?").unwrap().is(&Key::Character("?".into()), false, true, false));
        assert!(chord("Ctrl+K").unwrap().is(&Key::Character("K".into()), true, false, false));
        assert!(!chord("Ctrl+K").unwrap().is(&Key::Character("k".into()), false, false, false));
        assert!(!chord("Ctrl+Shift+A").unwrap().is(&Key::Character("a".into()), true, false, false));
    }

    #[test]
    fn hints_split_into_caps_and_words() {
        assert_eq!(hint("Ctrl+L label"), Hint::Keys(vec!["Ctrl+L"], "label"));
        assert_eq!(hint("↑↓ choose a row"), Hint::Keys(vec!["↑", "↓"], "choose a row"));
        assert_eq!(hint("←→ or Enter change it"), Hint::Keys(vec!["←", "→"], "or Enter change it"));
        assert_eq!(hint("Esc or Ctrl+, closes"), Hint::Keys(vec!["Esc"], "or Ctrl+, closes"));
        assert_eq!(hint("- up a level"), Hint::Keys(vec!["-"], "up a level"));
        assert_eq!(hint("wheel, Page Up/Down scroll"), Hint::Words("wheel, Page Up/Down scroll"));
        assert_eq!(hint("[[ links a page"), Hint::Words("[[ links a page"));
    }

    #[test]
    fn the_lift_eases_in_and_out_and_holds_still() {
        let id = CapId { bar: Bar::Bottom, label: "Esc".into() };
        let other = CapId { bar: Bar::Bottom, label: "Tab".into() };
        let t0 = Instant::now();
        let mut h = Hover::default();
        h.set(Some(&id), t0, true);
        assert!(h.busy(t0) && h.level(&id, t0) == 0.0);
        let mid = t0 + LIFT_IN / 2;
        assert!((0.2..0.8).contains(&h.level(&id, mid)));
        let up = t0 + LIFT_IN;
        assert_eq!(h.level(&id, up), 1.0);
        assert!(!h.busy(up), "held still under the pointer: no frames");
        // On to the next cap: the old one eases down over LIFT_OUT while the new one rises.
        h.set(Some(&other), up, true);
        assert_eq!(h.wanted(), Some(&other));
        assert!(h.level(&id, up + LIFT_OUT / 2) > 0.0 && h.level(&id, up + LIFT_OUT) == 0.0);
        assert_eq!(h.level(&other, up + LIFT_IN), 1.0);
        h.set(None, up + LIFT_OUT, true);
        assert!(!h.busy(up + LIFT_OUT + LIFT_OUT));
        // Motion off: at once.
        let mut h = Hover::default();
        h.set(Some(&id), t0, false);
        assert_eq!(h.level(&id, t0), 1.0);
        assert!(!h.busy(t0));
        h.set(None, t0, false);
        assert_eq!(h.level(&id, t0), 0.0);
    }

    #[test]
    fn lifted_and_pressed_caps_keep_their_words_readable() {
        for (theme, key) in [Theme::dark(), Theme::light()].into_iter().flat_map(|t| [(t.clone(), t.kbd), (t.clone(), t.kbd_ctrl)]) {
            let look = CapLook::of_fill(&theme, key);
            for fill in [look.rest, look.lifted, look.pressed] {
                assert!(crate::theme::contrast(theme.ink, fill) >= 4.5, "{:?} ink on {fill:?}", theme.palette);
                // The key under the word, and a dim key's words are on the bench.
                assert!(crate::theme::contrast(theme.ink2, fill) >= 4.5, "{:?} ink2 on {fill:?}", theme.palette);
            }
            assert_ne!(look.lifted, look.rest);
            assert_ne!(look.pressed, look.rest);
            // Lifted is lighter than rest, pressed darker (or as near as the palette allows).
            let lum = |c: Rgb| c.iter().map(|&v| v as u32).sum::<u32>();
            assert!(lum(look.lifted) > lum(look.rest) && lum(look.pressed) < lum(look.rest), "{:?}", theme.palette);
        }
    }

    /// Under the pointer a cap lifts; pressed it sinks, only while the
    /// pointer is on it; its key held on the keyboard sinks it too. The lift
    /// takes frames while it eases and none once it's still. On a fake
    /// clock (an hour from the real one, so nothing reads the real one
    /// unseen): a loaded machine can't make it late.
    #[test]
    fn hover_lifts_press_sinks_and_rest_draws_nothing() {
        let Some(gpu) = gpu() else { return };
        let later = Instant::now() + Duration::from_secs(3600);
        crate::clock::fake(later);
        let (mut scene, dir) = scene("feel");
        scene.motion = true;
        scene.ambient = true;
        scene.focused = true;
        scene.settings.idle_pulse = false;
        scene.arrived = None;
        let tab = CapId { bar: Bar::Bottom, label: "Tab".into() };
        scene.frame(&gpu, later);
        assert_eq!(scene.next_frame(later), None, "at rest: no frames");
        assert_eq!(scene.cap_state(&tab, None, later), (0.0, false));
        // The pointer on Tab: it lifts (frames only while it eases), from
        // the moment it came (the fake clock's).
        let (x, y) = scene.cap_centre(Bar::Bottom, "Tab").unwrap();
        assert!(scene.point_at(x, y), "a redraw");
        assert!(scene.pointing(x, y), "a hand over a cap");
        assert_eq!(scene.cap_hover.wanted(), Some(&tab));
        assert!(scene.next_frame(later + LIFT_IN / 2).is_some(), "easing: frames");
        let up = later + LIFT_IN;
        assert_eq!(scene.cap_state(&tab, None, up), (1.0, false));
        // Resting there also shows the button's preview, after its delay.
        use crate::scene::signal::{PEEK_DELAY, PEEK_IN};
        let still = up.max(later + PEEK_DELAY + PEEK_IN);
        assert!(scene.next_frame(later + PEEK_DELAY + PEEK_IN / 2).is_some(), "the preview easing in: frames");
        assert_eq!(scene.next_frame(still), None, "lifted, its preview shown, and still: no frames");
        // Pressed: down at once, only while the pointer stays on it.
        assert!(scene.cap_press(x, y));
        assert!(scene.cap_state(&tab, None, up).1);
        scene.point_at(5.0, 5.0);
        assert!(!scene.cap_state(&tab, None, up).1, "dragged off: up");
        scene.point_at(x, y);
        assert!(scene.cap_state(&tab, None, up).1, "back on: down");
        assert_eq!(
            scene.cap_release(x, y),
            Release::Fire(CapFire { action: Some("core.notes".into()), chord: chord("Tab") })
        );
        assert!(!scene.cap_state(&tab, None, up).1, "let go: back to lifted");
        // The real key: its cap sinks while it's held.
        crate::clock::fake(up);
        use winit::keyboard::KeyCode;
        let key = Key::Named(NamedKey::Tab);
        let tab_key = PhysicalKey::Code(KeyCode::Tab);
        assert!(scene.cap_key_down(&key, tab_key, false, false, false));
        assert!(scene.cap_state(&tab, chord("Tab").as_ref(), up).1);
        assert!(!scene.cap_key_up(PhysicalKey::Code(KeyCode::KeyA)), "another key let go");
        assert!(scene.cap_key_up(tab_key));
        // With motion on, a tap stays down a moment, with frames till it's up.
        let gone = up;
        assert_eq!(scene.cap_state(&tab, chord("Tab").as_ref(), gone).1, scene.motion, "a tap shows (with motion on)");
        assert_eq!(scene.next_frame(gone).is_some(), scene.motion);
        let after = gone + crate::motion::TAP_SINK;
        assert!(!scene.cap_state(&tab, chord("Tab").as_ref(), after).1);
        assert!(!scene.cap_state(&tab, chord("Tab").as_ref(), up.max(after)).1);
        // With motion off it comes up at once (no frame would bring it up).
        let motion = scene.motion;
        scene.motion = !motion;
        scene.cap_key_down(&key, tab_key, false, false, false);
        scene.cap_key_up(tab_key);
        assert_eq!(scene.cap_state(&tab, chord("Tab").as_ref(), up).1, !motion);
        scene.motion = motion;
        scene.caps_let_go();
        // A key with no cap on screen sinks nothing; a lost keyboard lets go.
        assert!(!scene.cap_key_down(&Key::Character("x".into()), PhysicalKey::Code(KeyCode::KeyX), true, false, false));
        scene.cap_key_down(&key, tab_key, false, false, false);
        assert!(scene.caps_let_go());
        // `?` (Shift and /), with Shift let go first: the key comes up as
        // `/`, and its cap still comes up (matched by the key itself).
        scene.selection = Selection::Center;
        scene.frame(&gpu, up);
        let slash = PhysicalKey::Code(KeyCode::Slash);
        assert!(scene.cap_key_down(&Key::Character("?".into()), slash, false, true, false));
        let ask = CapId { bar: Bar::Bottom, label: "?".into() };
        assert!(scene.cap_state(&ask, chord("?").as_ref(), up).1);
        assert!(scene.cap_key_up(slash));
        assert!(!scene.cap_state(&ask, chord("?").as_ref(), up + crate::motion::TAP_SINK).1);
        // Left: it settles, then nothing more is drawn.
        assert!(scene.point_away());
        assert_eq!(scene.cap_hover.wanted(), None);
        // (Its ease, on the test's clock: lifted at `up`, left then.)
        scene.cap_hover = Hover::default();
        scene.cap_hover.set(Some(&tab), up - LIFT_IN, true);
        scene.cap_hover.set(None, up, true);
        assert!(scene.next_frame(up + LIFT_OUT / 2).is_some());
        assert_eq!(scene.next_frame(up + LIFT_OUT), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Each test scene has its own folder. Tests run at once, and three
    /// shared "still": one clearing it pulled the library out from under
    /// another (motion_off_no_pulse failing under load, Nov 29 2026).
    #[test]
    fn test_scenes_never_share_a_folder() {
        let (_, first) = test_scene("same", 560.0, 480.0);
        let (_, second) = test_scene("same", 560.0, 480.0);
        assert_ne!(first.path(), second.path());
        assert!(first.join("pages/claim.md").exists(), "the first library left alone");
        let _ = std::fs::remove_dir_all(&first);
        let _ = std::fs::remove_dir_all(&second);
    }

    /// A click that changes the row under a pointer that doesn't move: the
    /// next frame lifts the cap now under it, and a second click shows sunk
    /// (not the cap that was there before).
    #[test]
    fn a_row_changed_under_a_still_pointer_follows_it() {
        let Some(gpu) = gpu() else { return };
        for motion in [true, false] {
            // The map's bar starts with archive (Del).
            let (mut scene, dir) = test_scene("still", 2560.0, 1400.0);
            scene.set_deck_expanded(true);
            scene.motion = motion;
            scene.ambient = true;
            scene.settings.idle_pulse = false;
            let now = Instant::now();
            scene.frame(&gpu, now);
            let (x, y) = scene.cap_centre(Bar::Bottom, "Del").unwrap();
            scene.point_at(x, y);
            assert!(scene.cap_press(x, y));
            let Release::Fire(_) = scene.cap_release(x, y) else { panic!("Del fires") };
            // Opening the Ask box replaces the bar with a mode group whose Enter lands where Del was.
            scene.start_ask_box();
            let later = now + Duration::from_secs(1);
            scene.frame(&gpu, later);
            let enter = CapId { bar: Bar::Bottom, label: "Enter".into() };
            assert_eq!(scene.cap_pointer.as_ref(), Some(&enter), "motion {motion}: the cap laid out under the pointer now");
            // Drawn lifted once it has eased (at once with motion off).
            let settled = later + LIFT_OUT;
            scene.frame(&gpu, settled);
            assert_eq!(scene.cap_state(&enter, None, settled).0, 1.0, "motion {motion}");
            assert_eq!(scene.cap_state(&CapId { bar: Bar::Bottom, label: "Del".into() }, None, settled).0, 0.0);
            assert!(scene.cap_press(x, y));
            assert!(scene.cap_state(&enter, None, settled).1, "motion {motion}: the second press shows sunk");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The light palette and the narrow board draw their caps too, and the
    /// top bar's Ctrl+K is one.
    #[test]
    fn the_bars_draw_their_caps() {
        let Some(gpu) = gpu() else { return };
        for (w, h) in [(2560.0, 1400.0), (560.0, 480.0)] {
            let (mut scene, dir) = test_scene("bars", w, h);
            scene.set_deck_expanded(true);
            scene.frame(&gpu, Instant::now());
            let bottom = scene.cap_labels(Bar::Bottom);
            // Each group keeps its first button, however narrow.
            for first in ["?", "Enter", "F1"] {
                assert!(bottom.iter().any(|l| l == first), "{w}: {first} in {bottom:?}");
            }
            // (And LINE / LOCAL's key, at the bar's right.)
            assert_eq!(scene.cap_labels(Bar::Top) == ["Ctrl+Shift+O", "Ctrl+K"], w > 600.0, "{w}: the top bar's find and LINE / LOCAL (not in a small top bar)");
            let right = scene.size.0 / scene.scale;
            for c in &scene.caps {
                assert!(c.rect.right() <= right, "{w}: {} inside the window", c.id.label);
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // ---- every mode's hints: keys or words on purpose ----

    fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        test_scene(name, 2560.0, 1400.0)
    }

    /// Each group of the bar, in this mode: every button a real key (each
    /// key once in the whole bar), every word item listed on purpose.
    fn check(scene: &Scene, mode: &str, seen: &mut Vec<String>) {
        use crate::scene::bar::Item;
        let groups = scene.bar_groups();
        assert!(!groups.is_empty(), "{mode}: a group");
        // A cap is known by its bar and label, so one row never shows the same key twice.
        let mut labels: Vec<&str> = groups.iter().flat_map(|g| g.buttons()).flat_map(|b| b.keys.iter().map(String::as_str)).collect();
        let all = labels.len();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), all, "{mode}: a key twice in one row: {groups:?}");
        for g in &groups {
            assert!(!g.tag.is_empty() && g.tag == g.tag.to_uppercase(), "{mode}: a tag in capitals");
            for item in &g.items {
                match item {
                    Item::Btn(b) => {
                        for c in &b.keys {
                            assert!(chord(c).is_some(), "{mode} {}: {c:?} is a button that presses no key", g.tag);
                        }
                        assert!(!b.word.is_empty(), "{mode}: {:?} has its word", b.keys);
                        seen.push(b.word.clone());
                    }
                    Item::Words(words) => {
                        assert!(WORDS.contains(&words.as_str()), "{mode}: \"{words}\" is words: a button with a key, or add it to WORDS on purpose");
                        seen.push(words.clone());
                    }
                    // The player's readings: only in its banks.
                    Item::Readout { .. } => assert!(g.job.player(), "{mode}: a readout outside the player"),
                }
            }
        }
    }

    /// Every mode's bar, walked group by group: each button presses a real
    /// key, and words are listed on purpose.
    #[test]
    fn every_hint_in_every_mode_is_a_key_or_words_on_purpose() {
        let (mut scene, dir) = scene("modes");
        let now = Instant::now();
        let mut seen = Vec::new();
        assert_eq!(scene.thought().kind, Kind::Thought);
        check(&scene, "centre", &mut seen);
        scene.hold = Some("kid".into());
        for selection in [Selection::Cell(Group::Children, 0), Selection::Cell(Group::Jumps, 0), Selection::Cell(Group::Siblings, 0), Selection::Cell(Group::Parents, 0)] {
            scene.selection = selection;
            check(&scene, &format!("{selection:?}"), &mut seen);
        }
        scene.hold = None;
        scene.selection = Selection::Center;
        scene.go("topic", now, true);
        check(&scene, "a topic's centre", &mut seen);
        scene.go("claim", now, true);
        for mode in [Mode::Review, Mode::Lens, Mode::Ask, Mode::Expand, Mode::Agent, Mode::Go, Mode::Rename, Mode::Add(crate::write::Role::Child), Mode::Commands { from_find: false }] {
            scene.find = Some(Find::new(mode));
            check(&scene, &format!("{mode:?} box"), &mut seen);
        }
        scene.find = None;
        scene.find = Some(Find::new(Mode::Expand));
        if let Some(picking) = scene.box_picking() {
            scene.open_picker(picking);
            check(&scene, "a model list", &mut seen);
        }
        scene.picker = None;
        scene.find = None;
        assert!(scene.toggle_settings());
        check(&scene, "settings", &mut seen);
        scene.toggle_settings();
        assert!(scene.toggle_studio());
        check(&scene, "studio", &mut seen);
        scene.toggle_studio();
        scene.shot_answer("agent").unwrap();
        check(&scene, "a debrief", &mut seen);
        scene.close_debrief();
        scene.toggle_run_log();
        assert!(scene.run_log_open());
        check(&scene, "the run log", &mut seen);
        scene.toggle_run_log();
        scene.toggle_chat();
        assert!(scene.chat.is_some());
        check(&scene, "the chat", &mut seen);
        scene.toggle_chat();
        scene.start_edit();
        assert!(scene.edit.is_some());
        check(&scene, "writing", &mut seen);
        scene.end_edit();
        assert!(scene.keys_to_notes());
        check(&scene, "the notes", &mut seen);
        scene.keys_to_map();
        scene.selection = Selection::Cell(Group::Children, 0);
        scene.menu_for_selection(now);
        assert!(scene.menu.is_some());
        check(&scene, "the menu", &mut seen);
        scene.menu = None;
        scene.toggle_label_picker(now);
        assert!(scene.menu.as_ref().is_some_and(|m| m.label_only));
        check(&scene, "the label picker", &mut seen);
        // Every word hint listed is one a mode really shows (no dead entries).
        for words in WORDS {
            assert!(seen.iter().any(|s| s == words), "{words}: not shown in any mode walked");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
