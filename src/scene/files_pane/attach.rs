//! A on the chosen file: a box naming the page it attaches to. The box
//! starts with the centre page's title, all of it selected, so a dictated
//! name takes its place. The list under it is the pages that match, the
//! same matching as `[[` plus an `aka:` name (`Graph::find_with_aka`).
//! Enter writes `file:` when that page is a work with no file yet, and
//! `![[name]]` at the end of the text otherwise. A page that already
//! names the file is left as it is. Esc writes nothing.

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, InputHit, InputStyle, TextInput};
use super::super::Scene;
use crate::gpu::{Gpu, Quad};
use crate::graph::What;
use crate::plex::Rect;
use crate::text::Look;
use crate::write::BodyError;

const PICKS: usize = 6;
const LOOK_BOX: Look = Look::read(17.0);
const LOOK_ROW: Look = Look::read(14.0).for_reading();
const LOOK_TAG: Look = Look::data(13.0);

/// The highlighted page uses the same raised surface as a chosen file.
pub(super) fn chosen_ink(t: &crate::theme::Theme) -> crate::theme::Rgb {
    t.ink_bright
}

/// A's box, and the page list under it.
#[derive(Debug, Clone)]
pub struct Attaching {
    /// The file being attached, a name in `files/`.
    pub file: String,
    pub input: TextInput,
    /// The list row Enter takes (the exact title, when there is one, is
    /// first, and a change to the text puts this back at 0).
    pub chosen: usize,
    /// As last drawn: the box, then each page row (layout pixels).
    pub hit: Option<InputHit>,
    pub rows: Vec<(Rect, String)>,
}

impl Scene {
    /// Whether A's box is open.
    pub fn files_attaching(&self) -> bool {
        self.files_pane.as_ref().is_some_and(|p| p.attaching.is_some())
    }

    /// A: the box, holding the centre page's title.
    pub(super) fn files_start_attach(&mut self) {
        let Some(file) = self.files_chosen().map(|r| r.name.clone()) else {
            return self.say("No file to attach: files/ is empty".into(), false);
        };
        let title = self.graph.get(&self.focus).map(|t| t.title.clone()).unwrap_or_default();
        let mut input = TextInput::with_text(title);
        input.select_all();
        let Some(pane) = self.files_pane.as_mut() else { return };
        pane.renaming = None;
        pane.del_asked = None;
        pane.attaching = Some(Attaching { file: file.clone(), input, chosen: 0, hit: None, rows: Vec::new() });
        self.say(format!("Attach {file} · the page in the centre is filled in · Enter attaches · Esc leaves it"), false);
    }

    /// A key while A's box is open (true: it took the key). Ctrl+Z is left
    /// for undo. ↑ ↓ move the page list; Enter attaches the chosen page.
    pub(super) fn files_attach_key(&mut self, press: &PanePress) -> bool {
        if !self.files_attaching() {
            return false;
        }
        if press.ctrl && !press.alt && matches!(press.key, Key::Character(c) if c.eq_ignore_ascii_case("z")) {
            return false;
        }
        match press.key {
            Key::Named(NamedKey::Enter) => self.files_attach_enter(),
            Key::Named(NamedKey::Escape) => {
                let file = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()).map(|a| a.file.clone()).unwrap_or_default();
                self.files_attach_close();
                self.say(format!("Left {file} unattached"), false);
            }
            Key::Named(NamedKey::ArrowUp) => self.files_attach_move(-1),
            Key::Named(NamedKey::ArrowDown) => self.files_attach_move(1),
            _ if press.alt => {}
            key => {
                let text = press.text.or(crate::scene::caps::is_space(key).then_some(" "));
                let action = {
                    let Some(input) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()).map(|a| &mut a.input) else { return true };
                    input.key(key, text, press.ctrl, press.shift, press.paste)
                };
                let changed = matches!(action, InputAction::Changed);
                match action {
                    InputAction::Copy(s) | InputAction::Cut(s) => self.copied = Some(s),
                    InputAction::Ignored | InputAction::Changed | InputAction::Moved => {}
                }
                if changed {
                    if let Some(a) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) {
                        a.chosen = 0;
                    }
                }
            }
        }
        true
    }

    /// Dictation into A's box, or F2's when that one is open (true: one took it).
    pub(in crate::scene) fn files_box_ime(&mut self, text: &str) -> bool {
        if let Some(r) = self.files_pane.as_mut().and_then(|p| p.renaming.as_mut()) {
            r.input.insert_single_line(text);
            return true;
        }
        if let Some(a) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) {
            if a.input.insert_single_line(text) {
                a.chosen = 0;
            }
            return true;
        }
        false
    }

    /// A click while A's box is open: in the box it moves the caret, on a
    /// page row it attaches that page, and anywhere else in the pane it
    /// does nothing more (true: the pane took it).
    pub(super) fn files_attach_click(&mut self, x: f32, y: f32) -> bool {
        if !self.files_attaching() || !self.files_rect().is_some_and(|r| r.contains(x, y)) {
            return false;
        }
        if let Some(geom) = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()?.hit).filter(|g| g.rect.contains(x, y)) {
            let (phys, s) = (self.px(geom.look), self.scale);
            if let Some(a) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) {
                geom.click(&mut a.input, &mut self.text, phys, s, x);
                a.chosen = 0;
            }
            return true;
        }
        if let Some(id) = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()?.rows.iter().find(|(r, _)| r.contains(x, y)).map(|(_, id)| id.clone())) {
            self.files_attach_to(&id);
        }
        true
    }

    fn files_attach_move(&mut self, by: isize) {
        let n = self.files_attach_picks().len();
        let Some(a) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) else { return };
        if n == 0 {
            a.chosen = 0;
            return;
        }
        let next = a.chosen as isize + by;
        a.chosen = next.clamp(0, n as isize - 1) as usize;
    }

    fn files_attach_enter(&mut self) {
        let picks = self.files_attach_picks();
        if picks.is_empty() {
            let empty = self.files_pane.as_ref().is_some_and(|p| p.attaching.as_ref().is_some_and(|a| a.input.as_str().trim().is_empty()));
            let why = if empty { "Type a page's name" } else { "No page by that name" };
            return self.say(why.into(), true);
        }
        let at = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()).map(|a| a.chosen).unwrap_or(0);
        let id = picks[at.min(picks.len() - 1)].0.clone();
        self.files_attach_to(&id);
    }

    /// The pages matching the box, at most [`PICKS`]. One page whose title
    /// or `aka:` name is the whole box goes first.
    fn files_attach_picks(&self) -> Vec<(String, String)> {
        let Some(query) = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()).map(|a| a.input.as_str().trim().to_string()) else {
            return Vec::new();
        };
        if query.is_empty() {
            return Vec::new();
        }
        let mut list: Vec<(String, String)> = self.graph.find_with_aka(&query, PICKS).into_iter().map(|(t, _)| (t.id.clone(), t.title.clone())).collect();
        let exact: Vec<_> = self.graph.thoughts.values().filter(|t| titled(t, &query)).map(|t| t.id.clone()).collect();
        if let [id] = exact.as_slice() {
            let title = self.graph.get(id).map(|t| t.title.clone()).unwrap_or_default();
            if let Some(i) = list.iter().position(|(row, _)| row == id) {
                let row = list.remove(i);
                list.insert(0, row);
            } else {
                list.insert(0, (id.clone(), title));
                list.truncate(PICKS);
            }
        }
        list
    }

    /// Enter's write. The box stays open when the page can't be written,
    /// or when the name can't be a `![[name]]` line.
    fn files_attach_to(&mut self, id: &str) {
        let Some(file) = self.files_pane.as_ref().and_then(|p| p.attaching.as_ref()).map(|a| a.file.clone()) else { return };
        let Some(thought) = self.graph.get(id) else {
            return self.say("No page by that name".into(), true);
        };
        let title = thought.title.clone();
        if thought.file == file || crate::wiki::embeds(&thought.body).iter().any(|e| e.name == file) {
            self.files_attach_close();
            return self.say(format!("\"{title}\" already names {file}"), false);
        }
        let as_file = thought.what == What::Work && thought.file.is_empty();
        let result = if as_file {
            crate::write::set_file(&self.graph, id, &file)
        } else {
            let Some(line) = embed_line(&file) else {
                return self.say(format!("{file} can't be named in a page's text"), true);
            };
            let body = thought.body.clone();
            let body = if body.trim().is_empty() { line } else { format!("{}\n\n{line}", body.trim_end()) };
            match crate::write::write_body(&self.graph, id, &body, None) {
                Ok(mut change) => {
                    change.what = format!("\"{title}\" names {file} in its text");
                    Ok(change)
                }
                Err(BodyError::ChangedOnDisk) => Err("the file changed while it was being written".into()),
                Err(BodyError::Failed(why)) => Err(why),
            }
        };
        if result.is_ok() {
            self.files_attach_close();
        }
        self.done(result);
    }

    fn files_attach_close(&mut self) {
        if let Some(pane) = self.files_pane.as_mut() {
            pane.attaching = None;
            pane.follow = true;
        }
    }

    /// The box and its page list, over the rows, inside `area`. Nothing
    /// while A's box is closed.
    pub(super) fn files_attach_quads(&mut self, gpu: &Gpu, area: Rect) -> Vec<Quad> {
        if !self.files_attaching() || area.h < 36.0 || area.w < 40.0 {
            return Vec::new();
        }
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let picks = self.files_attach_picks();
        let query_empty = self.files_pane.as_ref().is_some_and(|p| p.attaching.as_ref().is_some_and(|a| a.input.as_str().trim().is_empty()));
        let none = if query_empty { "Type a page's name" } else { "No page by that name" };
        let rows = if picks.is_empty() { 1 } else { picks.len() };
        let box_h = 36.0;
        let tag = self.text(gpu, "ATTACH", LOOK_TAG);
        let available = area.h - tag.h - 4.0 - box_h - 6.0;
        let row_h = (available / rows as f32).floor().clamp(20.0, 28.0);
        let block_h = (12.0 + box_h + 8.0 + rows as f32 * row_h + 8.0).min(area.h);
        let mut quads = Vec::new();
        self.solid(&mut quads, Rect::new(area.x - 8.0, area.y, area.w + 16.0, block_h), t.bench, 1.0);
        self.put(&mut quads, &tag, area.x, area.y, t.accent_bright, 1.0);
        let b = Rect::new(area.x, area.y + tag.h + 4.0, area.w, box_h);
        quads.push(Quad::rounded(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), t.bench, 1.0));
        quads.push(Quad::outline(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), round(1.0).max(1.0), 0.0, t.accent_bright, 1.0));
        let text_h = self.text(gpu, "Ag", LOOK_BOX).h;
        let ty = b.y + (b.h - text_h) / 2.0;
        let avail_w = (b.w - 16.0).max(20.0);
        let geom = InputHit { rect: b, clip: Rect::new(b.x + 8.0, b.y + 2.0, avail_w, b.h - 4.0), text_x: b.x + 8.0, avail_w, look: LOOK_BOX };
        let phys = self.px(LOOK_BOX);
        let (snap, chosen) = match self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) {
            Some(a) => {
                a.hit = Some(geom);
                a.rows.clear();
                a.input.sync_scroll(&mut self.text, phys, s, avail_w);
                (a.input.clone(), a.chosen)
            }
            None => return quads,
        };
        let style = InputStyle {
            look: LOOK_BOX,
            text_color: t.fg_bright,
            placeholder_color: t.muted,
            selection_color: t.text_selected,
            caret_color: t.accent_bright,
            caret_top: ty + 1.0,
            caret_h: (text_h - 2.0).max(12.0),
            text_y: Some(ty),
            placeholder_gap: 6.0,
            show_caret: true,
        };
        quads.extend(self.text_input_quads(gpu, &snap, &geom, "Type a page's name", style));
        let mut y = b.bottom() + 6.0;
        let chosen = if picks.is_empty() { 0 } else { chosen.min(picks.len() - 1) };
        if picks.is_empty() {
            let words = self.text(gpu, none, LOOK_TAG);
            if y + words.h <= area.bottom() {
                self.put(&mut quads, &words, area.x + 8.0, y, t.muted, 1.0);
            }
            return quads;
        }
        let look = self.look();
        let c = self.ctx();
        let visible = (available / row_h).floor() as usize;
        let first = (chosen + 1).saturating_sub(visible);
        for (i, (id, title)) in picks.iter().enumerate().skip(first) {
            if y + row_h > area.bottom() {
                break;
            }
            let row = Rect::new(area.x, y, area.w, row_h);
            if i == chosen {
                quads.extend(look.row_lit(&c, row));
            }
            let (shown, _) = self.fitted(gpu, title, LOOK_ROW, (area.w - 16.0).max(20.0));
            self.put(&mut quads, &shown, area.x + 8.0, y + (row_h - shown.h) / 2.0, if i == chosen { chosen_ink(&t) } else { t.ink }, 1.0);
            if let Some(a) = self.files_pane.as_mut().and_then(|p| p.attaching.as_mut()) {
                a.rows.push((row, id.clone()));
            }
            y += row_h;
        }
        quads
    }
}

/// `name` with its spaces made single, ends trimmed.
fn one_spaced(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The box is this page's title, or one of its `aka:` names. Case and
/// spacing don't count.
fn titled(thought: &crate::graph::Thought, name: &str) -> bool {
    let name = one_spaced(name);
    thought.title.eq_ignore_ascii_case(&name) || thought.aka_names().into_iter().any(|aka| one_spaced(aka).eq_ignore_ascii_case(&name))
}

/// `![[name]]` when that line reads back as `name`.
fn embed_line(name: &str) -> Option<String> {
    let line = format!("![[{name}]]");
    crate::wiki::embeds(&line).first().is_some_and(|e| e.name == name).then_some(line)
}
