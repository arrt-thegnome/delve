//! Keyboard, IME, mouse click/drag, and wheel input handling for the
//! inline Properties drawer (`props.rs` sibling).

use winit::keyboard::{Key, NamedKey};

use super::{PropsField, PropsHit, READ_HOWS};
use crate::graph::What;
use crate::scene::text_input::InputAction;
use crate::scene::Scene;

impl Scene {
    /// Inserts IME-committed text (dictation through the input method) into the focused
    /// Properties `TextInput` field.
    pub fn props_ime(&mut self, text: &str) -> bool {
        if !self.props_wants_ime() {
            return false;
        }
        let Some(pane) = self.props.as_mut() else { return false };
        let focused = pane.focused;
        pane.input_mut(focused).is_some_and(|inp| inp.insert_single_line(text))
    }

    /// Handles a key press while Properties is open. Map shortcuts never leak.
    pub fn props_key(
        &mut self,
        key: &Key,
        text: Option<&str>,
        ctrl: bool,
        shift: bool,
        alt: bool,
        paste: &dyn Fn() -> Option<String>,
    ) -> bool {
        let Some(focused) = self.props.as_ref().map(|p| p.focused) else { return false };
        match key {
            Key::Named(NamedKey::Tab) if !ctrl && !alt => {
                let settles_on = self.props_settles_on();
                if let Some(pane) = self.props.as_mut() {
                    let step = |f: PropsField| if shift { f.prev() } else { f.next() };
                    let next = step(pane.focused);
                    // Settles where it isn't drawn: past it.
                    pane.focused = if next == PropsField::Settles && !settles_on { step(next) } else { next };
                }
                self.props_follow_focus();
                true
            }
            Key::Named(NamedKey::Escape) if !ctrl && !alt => {
                let reverted = self.props.as_mut().is_some_and(|p| p.revert_any_dirty());
                if reverted {
                    self.say("Reverted unsaved property edits · Esc again to close".into(), false);
                } else if !self.page_props_esc() {
                    // (In page mode Esc gives the keys back to the list.)
                    self.close_properties();
                }
                true
            }
            Key::Named(NamedKey::Enter) if !ctrl && !alt => {
                self.props_activate(focused);
                true
            }
            Key::Named(NamedKey::ArrowLeft) if !ctrl && !alt && focused == PropsField::Kind => {
                if let Some(pane) = self.props.as_mut() {
                    pane.kind_cursor = (pane.kind_cursor + What::ALL.len() - 1) % What::ALL.len();
                }
                true
            }
            Key::Named(NamedKey::ArrowRight) if !ctrl && !alt && focused == PropsField::Kind => {
                if let Some(pane) = self.props.as_mut() {
                    pane.kind_cursor = (pane.kind_cursor + 1) % What::ALL.len();
                }
                true
            }
            Key::Named(NamedKey::ArrowLeft) if !ctrl && !alt && focused == PropsField::ReadDepth => {
                self.props_step_read_how(-1);
                true
            }
            Key::Named(NamedKey::ArrowRight) if !ctrl && !alt && focused == PropsField::ReadDepth => {
                self.props_step_read_how(1);
                true
            }
            k if crate::scene::caps::is_space(k) && !ctrl && !alt && !focused.is_text() => {
                match focused {
                    PropsField::ReadDepth => self.props_step_read_how(1),
                    _ => self.props_activate(focused),
                }
                true
            }
            _ if alt => true,
            _ if focused.is_text() => {
                let act = self
                    .props
                    .as_mut()
                    .and_then(|p| p.input_mut(focused))
                    .map_or(InputAction::Ignored, |inp| inp.key(key, text, ctrl, shift, paste));
                match act {
                    InputAction::Copy(s) | InputAction::Cut(s) => self.copied = Some(s),
                    InputAction::Changed | InputAction::Moved | InputAction::Ignored => {}
                }
                true
            }
            _ => true,
        }
    }

    fn props_step_read_how(&mut self, delta: isize) {
        if let Some(pane) = self.props.as_mut() {
            let cur = READ_HOWS.iter().position(|h| *h == pane.read_how).unwrap_or(1) as isize;
            let next = (cur + delta).rem_euclid(READ_HOWS.len() as isize) as usize;
            pane.read_how = READ_HOWS[next];
        }
    }

    fn props_activate(&mut self, focused: PropsField) {
        match focused {
            PropsField::Kind => {
                if let Some(what) = self.props.as_ref().and_then(|p| What::ALL.get(p.kind_cursor).copied()) {
                    self.props_commit_kind(what);
                }
            }
            PropsField::When => self.props_commit_when(),
            PropsField::Where => self.props_commit_where(),
            PropsField::Subjects => self.props_commit_subjects(),
            PropsField::Stops => self.props_commit_stops(),
            PropsField::Settles => self.props_commit_settles(),
            PropsField::Source | PropsField::ReadDepth | PropsField::AddSource => self.props_commit_source(),
        }
    }

    /// Click at logical `(lx, ly)` when Properties is open. Returns true if consumed.
    pub(in crate::scene) fn props_click(&mut self, lx: f32, ly: f32) -> bool {
        let Some(rect) = self.props.as_ref().and_then(|p| p.rect).filter(|_| self.props_shown()) else { return false };
        if !self.here(rect) || !rect.contains(lx, ly) {
            return self.props_scrim_covers(lx, ly);
        }
        // (Page mode: the press saved the writing first. Still writing means
        // that save failed, and the click stops: a second try would stop
        // writing and keep a copy, which is Esc's to do, not a release.)
        if self.edit.is_some() && self.props_in_page() {
            return true;
        }
        self.page_props_pressed(lx, ly);
        let hit = self.props.as_ref().and_then(|p| p.hits.iter().rev().find(|(r, _)| r.contains(lx, ly)).map(|(_, h)| *h));
        let Some(hit) = hit else { return true };
        match hit {
            PropsHit::Close => {
                let reverted = self.props.as_mut().is_some_and(|p| p.revert_any_dirty());
                if reverted {
                    self.say("Reverted unsaved property edits · click × again to close".into(), false);
                } else {
                    // (In page mode it stays closed until Ctrl+I: shut first,
                    // so nothing the close does, HUNCHES' return among
                    // them, opens it again.)
                    self.page_props_shut();
                    self.close_properties();
                }
            }
            PropsHit::Kind(what) => {
                if let Some(pane) = self.props.as_mut() {
                    pane.focused = PropsField::Kind;
                    pane.kind_cursor = What::ALL.iter().position(|w| *w == what).unwrap_or(0);
                }
                self.props_commit_kind(what);
            }
            PropsHit::Input(field) => {
                let geom = self.props.as_ref().and_then(|p| p.input_hits.iter().find(|(f, _)| *f == field).map(|(_, g)| *g));
                let phys_s = geom.map(|g| (self.px(g.look), self.scale));
                if let Some(pane) = self.props.as_mut() {
                    pane.focused = field;
                    if let (Some(g), Some((phys, s)), Some(inp)) = (geom, phys_s, pane.input_mut(field)) {
                        g.click(inp, &mut self.text, phys, s, lx);
                    }
                }
            }
            PropsHit::ReadDepth(how) => {
                if let Some(pane) = self.props.as_mut() {
                    pane.focused = PropsField::ReadDepth;
                    pane.read_how = how;
                }
            }
            PropsHit::AddSource => {
                if let Some(pane) = self.props.as_mut() {
                    pane.focused = PropsField::AddSource;
                }
                self.props_commit_source();
            }
        }
        true
    }

    /// Mouse press inside a Properties `TextInput` (begins caret/drag selection).
    pub(in crate::scene) fn props_input_mouse_down(&mut self, lx: f32, ly: f32) -> bool {
        if self.props_shown() && !self.page_props_pressed(lx, ly) {
            return true;
        }
        if !self.props_active() {
            return false;
        }
        let found = self.props.as_ref().and_then(|p| {
            p.input_hits.iter().find(|(_, g)| self.here(g.rect) && g.rect.contains(lx, ly)).map(|(f, g)| (*f, *g))
        });
        let Some((field, g)) = found else { return false };
        let (phys, s) = (self.px(g.look), self.scale);
        if let Some(pane) = self.props.as_mut() {
            pane.focused = field;
            pane.dragging = Some(field);
            if let Some(inp) = pane.input_mut(field) {
                g.mouse_down(inp, &mut self.text, phys, s, lx);
            }
        }
        true
    }

    pub(in crate::scene) fn props_input_mouse_drag(&mut self, lx: f32) -> bool {
        let found = self.props.as_ref().and_then(|p| {
            let field = p.dragging?;
            p.input_hits.iter().find(|(f, _)| *f == field).map(|(_, g)| (field, *g))
        });
        let Some((field, g)) = found else { return false };
        let (phys, s) = (self.px(g.look), self.scale);
        self.props.as_mut().and_then(|p| p.input_mut(field)).is_some_and(|inp| g.drag(inp, &mut self.text, phys, s, lx))
    }

    pub(in crate::scene) fn props_input_mouse_up(&mut self) -> bool {
        let Some(pane) = self.props.as_mut() else { return false };
        let Some(field) = pane.dragging.take() else { return false };
        pane.input_mut(field).is_some_and(|inp| inp.mouse_up())
    }

    pub(in crate::scene) fn props_input_dragging(&self) -> bool {
        self.props.as_ref().is_some_and(|p| p.dragging.is_some())
    }

    /// Scrolls the Properties drawer when `(lx, ly)` lies inside its rect (or consumes wheel over floating scrim).
    pub(in crate::scene) fn props_scroll_at(&mut self, lx: f32, ly: f32, lines: f32) -> bool {
        let Some(rect) = self.props.as_ref().and_then(|p| p.rect).filter(|_| self.props_shown()) else { return false };
        if !self.here(rect) || !rect.contains(lx, ly) {
            return self.props_scrim_covers(lx, ly);
        }
        if let Some(pane) = self.props.as_mut().filter(|p| p.scroll_max > 0.0) {
            pane.scroll = (pane.scroll + lines * 36.0).clamp(0.0, pane.scroll_max);
        }
        true
    }

    pub(in crate::scene) fn props_contains(&self, lx: f32, ly: f32) -> bool {
        self.props.as_ref().and_then(|p| p.rect).is_some_and(|r| self.props_shown() && self.here(r) && r.contains(lx, ly))
    }

    pub(in crate::scene) fn props_pointing(&self, lx: f32, ly: f32) -> Option<bool> {
        let pane = self.props.as_ref().filter(|_| self.props_shown())?;
        let rect = pane.rect?;
        if !self.here(rect) || !rect.contains(lx, ly) {
            return self.props_scrim_covers(lx, ly).then_some(false);
        }
        Some(pane.hits.iter().any(|(r, _)| r.contains(lx, ly)))
    }
}
