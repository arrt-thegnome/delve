//! Find's boxes over the map (refactor 3d moved them here from
//! `scene.rs`): Find (Ctrl+K), Add, Rename, `/`, `?`, Expand, the lens
//! list and the review list. Their state is `Scene::find`; `modal.rs`
//! asks them through its `modal_` methods. Also the lens: its names, the
//! file it's kept in, and which pages it holds.

use super::review_list::review_sets::{Heading, Line};
use super::text_input::{InputAction, InputHit, InputStyle, TextInput};
use super::*;
use super::find_go::LOOK_FIND_SNIPPET;
use crate::graph::aka::FindHit;

/// The gap between a LINK row's title and the `aka:` name that matched it.
const AKA_GAP: f32 = 10.0;

/// The text box over the map: find a thought, add one, rename one, or run a command.
pub struct Find {
    pub input: TextInput,
    pub(super) input_hit: Option<InputHit>,
    pub chosen: usize,
    pub scroll: usize,
    pub(super) wheel: f32,
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Find a thought and go to it.
    Go,
    /// Name a new thought, or find one, to link to the centre as this role.
    Add(Role),
    /// A new name for the centre.
    Rename,
    /// A request for a research agent, starting from the centre (`/`).
    Agent,
    /// A question to answer on the map, under the centre (`?`).
    Ask,
    /// Ctrl+Shift+E: an Expand from the centre, on the model it shows.
    Expand,
    /// Pick a lens: "All", or one subject.
    Lens,
    /// The labels agents set that the user hasn't confirmed (Ctrl+R).
    Review,
    /// Fuzzy Command Palette (`Ctrl+P`, or `>` in `Ctrl+K`).
    Commands { from_find: bool },
}

impl Find {
    pub fn new(mode: Mode) -> Self { Find { input: TextInput::new(), input_hit: None, chosen: 0, scroll: 0, wheel: 0.0, mode } }
    pub fn with_query(mode: Mode, query: impl Into<String>) -> Self { Find { input: TextInput::with_text(query), input_hit: None, chosen: 0, scroll: 0, wheel: 0.0, mode } }
    pub fn query(&self) -> &str { self.input.as_str() }
    pub fn set_query(&mut self, query: impl Into<String>) { self.input.set_text(query); }
}

/// A lens on what a model made: `model:NAME`, or `model:user` for pages
/// no model made.
pub const LENS_MODEL: &str = "model:";
pub const LENS_USER: &str = "model:user";

/// The lens's name as shown in the UI: a subject, "made by opus 5.5", or
/// "made by you".
pub fn lens_name(lens: &str) -> String {
    match lens.strip_prefix(LENS_MODEL) {
        Some("user") => "made by you".into(),
        Some(model) => format!("made by {}", chat::short_model(model)),
        None => lens.to_string(),
    }
}

/// The models a page names: its own `model:`, its own label's, and the
/// labels on links written in it.
fn page_models(graph: &Graph, thought: &Thought) -> Vec<String> {
    let mut out: Vec<String> = [thought.model.clone(), thought.label_model.clone()].into_iter().flatten().collect();
    out.extend(graph.links.iter().filter(|l| l.on == thought.id).filter_map(|l| l.label_model.clone()));
    out
}

/// Where the lens is kept between runs.
pub fn lens_file() -> PathBuf {
    delve::state::home().join("delve/lens")
}

/// The lens kept in `path`. Missing, unreadable, empty or "All": no lens.
pub fn read_lens(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let word = text.trim().to_lowercase();
    (!word.is_empty() && word != "all").then_some(word)
}

/// Keeps the lens for next time; "All" takes the file away.
pub fn write_lens(path: &Path, lens: Option<&str>) -> Result<(), String> {
    match lens {
        Some(word) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
            }
            std::fs::write(path, format!("{word}\n")).map_err(|e| format!("can't write {}: {e}", path.display()))
        }
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("can't remove {}: {e}", path.display())),
            _ => Ok(()),
        },
    }
}

/// Whether a page is seen through `lens` (None: All, everything is). A
/// model's lens holds the pages that model made or labelled; the user's, the
/// pages no agent made and no model is named on.
pub(super) fn in_lens_of(lens: Option<&str>, graph: &Graph, thought: &Thought) -> bool {
    match lens.map(|l| (l, l.strip_prefix(LENS_MODEL))) {
        None => true,
        Some((_, Some("user"))) => !thought.proposed && page_models(graph, thought).is_empty(),
        Some((_, Some(model))) => page_models(graph, thought).iter().any(|m| m == model),
        Some((lens, None)) => thought.subjects.iter().any(|s| s == lens),
    }
}

/// The id of the add box's "already linked here" row.
pub(super) const TAKEN: &str = "=";
/// Its LOOK UP row's (a DOI or ISBN, 10.10a-2b).
pub(super) use super::add_lookup::LOOK_UP;

impl Scene {
    /// Which box is open (None: none). The guide's first walk asks.
    pub(super) fn find_mode(&self) -> Option<Mode> {
        self.find.as_ref().map(|f| f.mode)
    }

    /// Switches the open Add box to `role` without closing it or clearing typed text.
    pub(super) fn set_add_role(&mut self, role: Role) {
        if let Some(find) = &mut self.find {
            if matches!(find.mode, Mode::Add(_)) {
                find.mode = Mode::Add(role);
                find.chosen = 0;
            }
        }
    }

    // ---- Find's keys and hints (moved from `key_on` and `mode_hints` in
    // refactor 3b; `modal.rs` dispatches to them) ----

    /// Toggles Find (`Mode::Go`), Review (`Mode::Review`), Lens (`Mode::Lens`),
    /// or Command Palette (`Mode::Commands`). Saves open text edits first.
    pub fn toggle_box(&mut self, mode: Mode) {
        if self.end_edit() {
            let open = self.find.as_ref().map(|f| f.mode);
            let same = match (open, mode) {
                (Some(Mode::Commands { .. }), Mode::Commands { .. }) => true,
                (Some(a), b) => a == b,
                _ => false,
            };
            if open.is_some() && (mode == Mode::Go || same) {
                self.close_find();
            } else {
                self.modal_close(Modal::Status);
                self.review.review_filter = None;
                match mode {
                    Mode::Review => self.start_review(),
                    Mode::Lens => self.start_lens(),
                    Mode::Commands { from_find } => self.find = Some(Find::new(Mode::Commands { from_find })),
                    _ => self.find = Some(Find::new(Mode::Go)),
                }
            }
        }
    }

    /// Ctrl+K finds, Ctrl+R reviews, Ctrl+Shift+L picks a lens, Ctrl+P opens Command Palette (or their rebound keys).
    pub fn box_key(&mut self, key: &winit::keyboard::Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        use delve::actions::{ActionScope, CoreAction};
        let mode = super::caps::key_spec_from_winit(key, ctrl, shift, alt)
            .and_then(|spec| self.actions.resolve(ActionScope::Global, &spec))
            .and_then(CoreAction::from_id)
            .and_then(|act| match act {
                CoreAction::OpenFind => Some(Mode::Go),
                CoreAction::OpenReview => Some(Mode::Review),
                CoreAction::OpenLens => Some(Mode::Lens),
                CoreAction::CommandPalette => Some(Mode::Commands { from_find: false }),
                _ => None,
            });
        let Some(mode) = mode else { return false };
        self.toggle_box(mode);
        true
    }

    /// Scrolls the Command Palette or Find (`Mode::Go`) list with the mouse wheel (`lines > 0` scrolls down).
    /// Returns true only when `Mode::Commands` or `Mode::Go` is open.
    pub(super) fn find_list_scroll(&mut self, lines: f32) -> bool {
        let Some(mode) = self.find.as_ref().map(|f| f.mode) else {
            return false;
        };
        let max_scroll = match mode {
            Mode::Commands { .. } => {
                let total = self.find_results().len();
                let fit = self.commands_fit();
                total.saturating_sub(fit)
            }
            Mode::Go => {
                let query = self.find.as_ref().map(|f| f.query().to_string()).unwrap_or_default();
                let rows = self.find_go_rows(&query);
                Self::find_go_max_scroll(&rows, self.find_go_max_list_h())
            }
            _ => return false,
        };
        if let Some(find) = &mut self.find {
            if find.wheel.signum() != lines.signum() {
                find.wheel = 0.0;
            }
            find.wheel += lines;
            let step = find.wheel.trunc();
            if step != 0.0 {
                find.wheel -= step;
                find.scroll = (find.scroll as isize + step as isize).clamp(0, max_scroll as isize) as usize;
            }
        }
        true
    }

    /// The open box's keys (`modal_key`): Esc closes it, Enter does what
    /// it says, ↑ ↓ choose, Tab steps Add's role (or goes to a review
    /// row); a box with a line routes editing keys through `TextInput`.
    /// Returns `Some(action_id)` when a Command Palette row was activated.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn find_key(&mut self, key: &winit::keyboard::Key, text: Option<&str>, ctrl: bool, shift: bool, alt: bool, now: Instant, paste: &dyn Fn() -> Option<String>) -> Option<String> {
        use winit::keyboard::{Key, NamedKey};
        let fit = self.commands_fit();
        let go_step = self
            .find
            .as_ref()
            .filter(|f| f.mode == Mode::Go)
            .map(|f| self.find_go_page_step(f.query(), f.scroll))
            .unwrap_or(1);
        // Any key but ⇧Delete (or a modifier on its own) calls a first
        // ⇧Delete's ask off.
        let modifier = matches!(key, Key::Named(NamedKey::Shift | NamedKey::Control | NamedKey::Alt | NamedKey::Meta));
        if !modifier && !(shift && matches!(key, Key::Named(NamedKey::Delete))) {
            self.review.asked = None;
        }
        // RUN reads the runs again if the library reloaded since.
        self.review_fresh();
        let Some(find) = &mut self.find else { return None };
        let list = matches!(find.mode, Mode::Lens | Mode::Review | Mode::Expand);
        let review = find.mode == Mode::Review;
        let commands = matches!(find.mode, Mode::Commands { .. });
        let is_go = find.mode == Mode::Go;
        let mut chosen_action = None;
        let mut moved_selection = false;
        // `>` on empty Find (Ctrl+K) switches into Command Palette.
        if find.mode == Mode::Go && !ctrl && !alt && find.input.is_empty() && (text == Some(">") || matches!(key, Key::Character(c) if c == ">")) {
            find.mode = Mode::Commands { from_find: true };
            find.input.clear();
            find.chosen = 0;
            find.scroll = 0;
            find.wheel = 0.0;
            return None;
        }
        // Backspace on empty Command Palette opened via `>` returns to Find (Ctrl+K).
        if matches!(find.mode, Mode::Commands { from_find: true })
            && !ctrl
            && !shift
            && !alt
            && find.input.is_empty()
            && matches!(key, Key::Named(NamedKey::Backspace))
        {
            find.mode = Mode::Go;
            find.chosen = 0;
            find.scroll = 0;
            find.wheel = 0.0;
            return None;
        }
        match key {
            Key::Named(NamedKey::Escape) => self.close_find(),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("m") => {
                if let Some(picking) = self.box_picking() { self.next_model(picking); }
            }
            // In RUN, ⇧Enter and ⇧Delete are the run card's KEEP ALL and PUT BACK ALL (9.5a).
            Key::Named(NamedKey::Enter) if review && shift && !ctrl && !alt => self.review_keep_set(),
            Key::Named(NamedKey::Delete) if review && shift && !ctrl && !alt => self.review_put_back_set(now),
            Key::Named(NamedKey::Enter) if review => self.review_confirm(),
            Key::Named(NamedKey::Delete) if review => self.review_remove(),
            Key::Named(NamedKey::Tab) if review => self.review_go(now),
            Key::Character(c) if review && ctrl && c.eq_ignore_ascii_case("z") => {
                self.undo();
                self.review_written();
            }
            // ↑↓ move the map with the chosen row; G groups by run; Space opens OLDER RUNS.
            Key::Named(NamedKey::ArrowDown) if review => self.review_step(true, now),
            Key::Named(NamedKey::ArrowUp) if review => self.review_step(false, now),
            Key::Character(c) if review && !ctrl && !alt && c.eq_ignore_ascii_case("g") => self.review_toggle_runs(),
            k if super::caps::is_space(k) && review && !ctrl && !alt => self.review_space(),
            Key::Named(NamedKey::Enter) => chosen_action = self.find_choose(now),
            Key::Named(NamedKey::ArrowDown) => { find.chosen += 1; moved_selection = true; }
            Key::Named(NamedKey::ArrowUp) => { find.chosen = find.chosen.saturating_sub(1); moved_selection = true; }
            Key::Named(NamedKey::PageDown) if commands => { find.chosen = find.chosen.saturating_add(fit); moved_selection = true; }
            Key::Named(NamedKey::PageUp) if commands => { find.chosen = find.chosen.saturating_sub(fit); moved_selection = true; }
            Key::Named(NamedKey::PageDown) if is_go => { find.chosen = find.chosen.saturating_add(go_step); moved_selection = true; }
            Key::Named(NamedKey::PageUp) if is_go => { find.chosen = find.chosen.saturating_sub(go_step); moved_selection = true; }
            Key::Named(NamedKey::Tab) => {
                if let Mode::Add(role) = find.mode {
                    find.mode = Mode::Add(if shift { role.prev() } else { role.next() });
                    find.chosen = 0;
                }
            }
            _ if list || alt => {}
            _ => match find.input.key(key, text, ctrl, shift, paste) {
                InputAction::Changed => { find.chosen = 0; find.scroll = 0; }
                InputAction::Copy(s) => self.copied = Some(s),
                InputAction::Cut(s) => { find.chosen = 0; find.scroll = 0; self.copied = Some(s); }
                InputAction::Moved | InputAction::Ignored => {}
            },
        }
        if self.find.is_some() {
            let count = self.find_results().len();
            let follow_go = self
                .find
                .as_ref()
                .filter(|f| f.mode == Mode::Go && moved_selection)
                .map(|f| (f.query().to_string(), f.chosen.min(count.saturating_sub(1)), f.scroll));
            let next_go_scroll = follow_go.map(|(q, ch, sc)| self.find_go_follow_chosen(&q, ch, sc));
            if let Some(find) = &mut self.find {
                find.chosen = find.chosen.min(count.saturating_sub(1));
                if matches!(find.mode, Mode::Commands { .. }) && moved_selection {
                    if find.chosen < find.scroll {
                        find.scroll = find.chosen;
                    } else if find.chosen >= find.scroll + fit {
                        find.scroll = find.chosen + 1 - fit;
                    }
                    find.scroll = find.scroll.min(count.saturating_sub(fit));
                } else if let Some(sc) = next_go_scroll {
                    find.scroll = sc;
                }
            }
        }
        chosen_action
    }

    pub(super) fn find_input_mouse_down(&mut self, lx: f32, ly: f32) -> bool {
        let Some(hit) = self.find.as_ref().and_then(|f| f.input_hit).filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) else { return false };
        let (phys, s) = (self.px(hit.look), self.scale);
        let Some(find) = self.find.as_mut().filter(|f| !matches!(f.mode, Mode::Lens | Mode::Review | Mode::Expand)) else { return false };
        hit.mouse_down(&mut find.input, &mut self.text, phys, s, lx);
        true
    }
    pub(super) fn find_input_mouse_drag(&mut self, lx: f32) -> bool {
        let Some(hit) = self.find.as_ref().and_then(|f| f.input_hit).filter(|h| self.here(h.rect)) else { return false };
        let (phys, s) = (self.px(hit.look), self.scale);
        self.find.as_mut().is_some_and(|f| hit.drag(&mut f.input, &mut self.text, phys, s, lx))
    }
    pub(super) fn find_input_mouse_up(&mut self) -> bool { self.find.as_mut().is_some_and(|f| f.input.mouse_up()) }
    pub(super) fn find_input_dragging(&self) -> bool { self.find.as_ref().is_some_and(|f| f.input.is_dragging()) }
    pub(super) fn find_input_click(&mut self, lx: f32, ly: f32) -> bool {
        let Some(hit) = self.find.as_ref().and_then(|f| f.input_hit).filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) else { return false };
        let (phys, s) = (self.px(hit.look), self.scale);
        let Some(find) = self.find.as_mut().filter(|f| !matches!(f.mode, Mode::Lens | Mode::Review | Mode::Expand)) else { return false };
        hit.click(&mut find.input, &mut self.text, phys, s, lx);
        true
    }

    /// The open box's tag and its keys in words (`modal_hints`).
    pub(super) fn find_hints(&self) -> Option<(&'static str, String)> {
        let find = self.find.as_ref()?;
        Some(match find.mode {
            // RUN (9.5a): the run's set keys; on OLDER RUNS, Space.
            Mode::Review if self.review_by_run() && self.review.on_older => ("REVIEW", "↑↓ choose · Space opens or folds the older runs · G by risk · Esc closes".into()),
            Mode::Review if self.review_by_run() => ("REVIEW", "↑↓ choose · Enter one row · Shift+Enter keeps the run · Shift+Del puts it back · G by risk · Esc closes".into()),
            // On a merge row Enter merges and Delete takes the mark away (the mock-up's words).
            Mode::Review if self.review_rows().get(find.chosen).is_some_and(|r| r.merge) => ("REVIEW", "↑↓ choose · Enter merges · Del takes the mark away · G by run · Tab goes there · Esc closes · Ctrl+Z undo".into()),
            // On a page an agent made: the phone's Keep and Put back (Dec 3 2026).
            Mode::Review if self.review_rows().get(find.chosen).is_some_and(|r| r.keep) => ("REVIEW", "↑↓ choose · Enter keeps · Del puts it back · G by run · Tab goes there · Esc closes · Ctrl+Z undo".into()),
            Mode::Review => ("REVIEW", "↑↓ choose · Enter confirms · Del takes it away · G by run · Tab goes there · Esc closes".into()),
            Mode::Lens => ("LENS", "↑↓ choose · Enter turns the lens · Esc closes".into()),
            Mode::Ask => ("ASK", "Enter starts it · Esc closes · dictation types here too · Ctrl+M next model".into()),
            Mode::Expand => ("EXPAND", "Enter starts it · Esc closes · Ctrl+M next model".into()),
            Mode::Agent => ("AGENT", "Enter starts it · Esc closes · dictation types here too".into()),
            Mode::Go => ("FIND", "↑↓ choose · Enter goes there · Esc closes · wheel, Page Up/Down scroll".into()),
            Mode::Rename => ("RENAME", "Enter renames · Esc closes · dictation types here too".into()),
            Mode::Add(_) => ("ADD", self.lookup_hints(find.chosen, find.query()).unwrap_or_else(|| "↑↓ choose · Enter adds it · Tab child, parent, jump · Esc closes".into())),
            Mode::Commands { .. } => ("COMMANDS", "↑↓ choose · Enter runs · Esc closes · wheel, Page Up/Down scroll".into()),
        })
    }

    /// The rows under the box, as (id, title). In the add box, an empty id
    /// is "make a new thought with this name".
    pub fn find_results(&self) -> Vec<(String, String)> {
        match &self.find {
            Some(find) => self.with_held(find.mode, find.query(), self.find_results_for(find.mode, find.query())),
            None => Vec::new(),
        }
    }

    pub(super) fn find_results_for(&self, mode: Mode, query: &str) -> Vec<(String, String)> {
        match mode {
            Mode::Go => self
                .find_go_rows(query)
                .into_iter()
                .map(|r| (r.id, r.title))
                .collect(),
            Mode::Rename | Mode::Agent | Mode::Ask | Mode::Expand => Vec::new(),
            // All, the subjects, then "made by": the user, and each model named
            // in the library.
            Mode::Lens => std::iter::once((String::new(), "All".to_string()))
                .chain(self.graph.all_subjects().into_iter().map(|s| (s.clone(), s)))
                .chain(std::iter::once((LENS_USER.to_string(), "Made by you".to_string())))
                .chain(chat::library_models(&self.graph).into_iter().map(|m| (format!("{LENS_MODEL}{m}"), format!("Made by {}", chat::short_model(&m)))))
                .collect(),
            Mode::Review => {
                let title = |id: &str| self.graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
                self.review_rows()
                    .into_iter()
                    .map(|r| match &r.other {
                        None => (r.page.clone(), title(&r.page)),
                        // A merge says so after KEEP ("Drop → Keep, merge", as the mock-up).
                        Some(other) => (format!("{}\n{other}", r.page), format!("{} → {}{}", title(&r.page), title(other), if r.merge { ", merge" } else { "" })),
                    })
                    .collect()
            }
            // A DOI or ISBN: LOOK UP first, then today's rows (10.10a-2b).
            Mode::Add(_) => self.with_lookup_row(query, 'rows: {
                let name = query.split_whitespace().collect::<Vec<_>>().join(" ");
                if name.is_empty() {
                    break 'rows Vec::new();
                }
                // Thoughts already linked here, and the centre, can't be added again.
                let here = |t: &crate::graph::Thought| t.id == self.focus || write::role_between(&self.graph, &self.focus, &t.id).is_some();
                // Titles, then `aka:` names (step 7.5g), as `delve find` matches.
                let all = self.graph.find_with_aka(&name, usize::MAX);
                let free: Vec<&(&crate::graph::Thought, FindHit)> = all.iter().filter(|(t, _)| !here(t)).collect();
                // A likely duplicate, linked first (the rule is the
                // library's, shared with the phone: `write::likely_same`).
                let first = write::likely_same(&self.graph, &self.focus, &name).and_then(|same| free.iter().position(|(t, _)| t.id == same.id));
                let row = |(t, _): &&(&crate::graph::Thought, FindHit)| (t.id.clone(), t.title.clone());
                let picked: Vec<(String, String)> = first.map(|at| row(&free[at])).into_iter().collect();
                let others: Vec<(String, String)> = free.iter().enumerate().filter(|(i, _)| Some(*i) != first).take(7 - picked.len()).map(|(_, hit)| row(hit)).collect();
                // The words and the rule are the library's (shared with the phone).
                let what = |t: &crate::graph::Thought| write::taken_words(&self.graph, &self.focus, t);
                let new = (String::new(), name.clone());
                // A name that's already the centre or linked here: say so, and
                // don't offer to make a second thought with the same name.
                if let Some(said) = write::taken_here(&self.graph, &self.focus, &name) {
                    break 'rows [vec![(TAKEN.to_string(), said)], picked, others].concat();
                }
                // Typing an existing name exactly, or nearly (the user's match
                // first, Nov 26 2026), links that one first; NEW is one
                // arrow down.
                if !picked.is_empty() {
                    break 'rows [picked, vec![new], others].concat();
                }
                // Nearly the name of one linked here: say so first (Enter
                // only says it), with NEW one arrow down.
                if let Some(t) = all.iter().find(|(t, h)| h.close && here(t)).map(|(t, _)| *t) {
                    break 'rows [vec![(TAKEN.to_string(), what(t)), new], others].concat();
                }
                // Nothing close: NEW first.
                [vec![new], others].concat()
            }),
            Mode::Commands { .. } => self
                .command_rows(query)
                .into_iter()
                .map(|r| (r.id, r.label))
                .collect(),
        }
    }

    /// The add box's rows matched by an `aka:` name (step 7.5g): each
    /// page's id and its words for it, "aka: Eddie Bernays", as Ctrl+K says
    /// it. A title match has none.
    pub(super) fn add_akas(&self, query: &str) -> HashMap<String, String> {
        let name = query.split_whitespace().collect::<Vec<_>>().join(" ");
        self.graph.find_with_aka(&name, usize::MAX).into_iter().filter_map(|(t, h)| Some((t.id.clone(), format!("aka: {}", h.aka?)))).collect()
    }

    /// Enter in the box: go, link, add, rename, or activate a Command Palette action.
    /// Returns `Some(action_id)` when a Command Palette row was chosen (after closing the palette).
    pub fn find_choose(&mut self, now: Instant) -> Option<String> {
        let results = self.find_results();
        let find = self.find.take()?;
        let row = results.get(find.chosen).or(results.first()).map(|(id, _)| id.clone());
        match find.mode {
            Mode::Go => match row {
                Some(id) => self.go(&id, now, true),
                None => self.find = Some(find),
            },
            Mode::Commands { .. } => match row {
                Some(action_id) => return Some(action_id),
                None => self.find = Some(find),
            },
            Mode::Lens => self.set_lens(row.filter(|id| !id.is_empty())),
            // A click on a row goes there; Enter (confirm) is its own key.
            Mode::Review => {
                self.find = Some(find);
                // The clicked row is chosen, not the OLDER RUNS heading.
                self.review.on_older = false;
                self.review_go(now);
            }
            mode => self.write_from_box(mode, find.query(), row),
        }
        None
    }

    // ---- Find's drawing ----

    /// The find box's width in `mode` on a window `window` px wide: 560
    /// (less on a window under 600). The review list grows with the window
    /// ("Widen on big screens"), so a link's two page
    /// names read: 40% of it, kept 560 to 1000. 40% holds 560 up to a
    /// 1400 px window (a laptop's box is as it was) and reaches the 1000
    /// cap at 2500, so the user's 2548 window gets the whole 1000 and the
    /// map still shows either side. Command Palette uses 42% clamped 560..760.
    pub(super) fn find_box_w(mode: Mode, window: f32) -> f32 {
        let w = match mode {
            Mode::Review => (window * 0.4).clamp(560.0, 1000.0),
            Mode::Commands { .. } | Mode::Go => (window * 0.42).clamp(560.0, 760.0),
            _ => 560.0,
        };
        w.min(window - 40.0)
    }

    pub(super) fn find_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        self.found.clear();
        self.find_box = None;
        #[cfg(test)]
        self.review.review_names.clear();
        let Some(find) = &mut self.find else { return Vec::new() };
        find.input_hit = None;
        if matches!(find.mode, Mode::Commands { .. }) {
            let (mut input, chosen, scroll) = (find.input.clone(), find.chosen, find.scroll);
            let (quads, hit, clamped_scroll) = self.commands_quads(gpu, &mut input, chosen, scroll);
            if let Some(find) = &mut self.find {
                find.input = input;
                find.input_hit = Some(hit);
                find.scroll = clamped_scroll;
            }
            return quads;
        }
        if find.mode == Mode::Go {
            let (mut input, chosen, scroll) = (find.input.clone(), find.chosen, find.scroll);
            let (quads, hit, clamped_scroll) = self.find_go_quads(gpu, &mut input, chosen, scroll);
            if let Some(find) = &mut self.find {
                find.input = input;
                find.input_hit = Some(hit);
                find.scroll = clamped_scroll;
            }
            return quads;
        }
        let (query, chosen, mode) = (find.query().to_string(), find.chosen, find.mode);
        let t = self.theme.clone();
        let s = self.scale;
        // RUN reads the runs again first if the library reloaded, so the
        // rows, their titles and the tag all come from the same read.
        if mode == Mode::Review {
            self.review_fresh();
        }
        let results = self.find_results();
        let w = Self::find_box_w(mode, self.layout.size.0);
        let x = (self.layout.size.0 - w) / 2.0;
        let y = self.layout.top.bottom() + 12.0;
        // The add and rename boxes say what they'll do on a line above the text.
        let title = self.thought().title.clone();
        let tag = match mode {
            Mode::Go => None,
            Mode::Add(_) => Some(format!("ADD TO  {title}")),
            Mode::Rename => Some(format!("RENAME  {title}  ·  ENTER SAVES  ·  ESC CANCELS")),
            Mode::Agent => Some(format!("ASK AN AGENT  ·  ON  {title}  ·  ENTER STARTS  ·  {} OF {} RUNNING", self.board.agents.running(), agents::AT_ONCE)),
            Mode::Ask => Some(format!("ASK  ·  A QUESTION, ANSWERED UNDER  {title}  ·  ENTER STARTS  ·  {} OF {} RUNNING", self.board.agents.running(), agents::AT_ONCE)),
            Mode::Expand => {
                let (least, most) = agents::EXPAND_PAGES;
                Some(format!("EXPAND  ·  {least} TO {most} PAGES, PROPOSED  ·  ENTER STARTS  ·  {} OF {} RUNNING  ·  ON  {title}", self.board.agents.running(), agents::AT_ONCE))
            }
            Mode::Lens => Some("LENS  ·  PAGES OUTSIDE IT FADE BACK  ·  ENTER PUTS IT ON".to_string()),
            Mode::Commands { .. } => None,
            Mode::Review if self.review_by_run() => Some(self.review_run_tag(w - 40.0)),
            Mode::Review => {
                let rows = self.review_rows();
                // On a page an agent made, the keys say what they do to it.
                let keys = if rows.get(chosen).is_some_and(|r| r.keep) { "ENTER KEEPS  ·  DEL PUTS IT BACK" } else { "ENTER CONFIRMS  ·  DEL TAKES IT AWAY" };
                let head = match &self.review.review_filter {
                    Some(pages) => {
                        let n = pages.len();
                        let s = if n == 1 { "" } else { "S" };
                        format!("REVIEW · FOCUSED ({n} PAGE{s})")
                    }
                    None => "REVIEW".to_string(),
                };
                Some(format!("{head}  ·  {}  ·  {keys}  ·  TAB GOES THERE", Self::review_count(&rows, "  ·  ")))
            }
        };
        // The lens picker and the review list are lists only: no text to type.
        let typed = !matches!(mode, Mode::Lens | Mode::Review | Mode::Expand);
        let top = if matches!(mode, Mode::Add(_)) {
            68.0
        } else if tag.is_some() {
            30.0
        } else {
            14.0
        };
        let rule = if typed { top + 36.0 } else { top + 2.0 };
        // The Expand and `?` boxes show the model they'll run on.
        let picking = self.box_picking();
        let model_row = if picking.is_some() { 40.0 } else { 0.0 };
        // As many rows as fit above the machine panel (its keys are the
        // box's), scrolled to keep the chosen one in view.
        let floor = self.layout.panel.y + 12.0;
        let fit_all = (((floor - 24.0 - (y + rule + 14.0)) / 34.0).floor() as usize).max(1);
        let done = if mode == Mode::Review { self.review.review_done.len() } else { 0 };
        let (review, lines) = if mode == Mode::Review { self.review_lines() } else { (Vec::new(), Vec::new()) };
        // The add box: which `aka:` name matched a LINK row (step 7.5g).
        let akas = if matches!(mode, Mode::Add(_)) { self.add_akas(&query) } else { HashMap::new() };
        // The review list's headings (RISK's groups, Dec 1 2026; RUN's
        // runs, 9.5a): each takes a row's place above its first row.
        // `None` is a heading, its words in `heads`; other lists are their
        // rows alone.
        let (slots, heads): (Vec<Option<usize>>, Vec<Option<Heading>>) = if mode == Mode::Review {
            lines.into_iter().map(|l| match l {
                Line::Row(i) => (Some(i), None),
                Line::Head(h) => (None, Some(h)),
            }).unzip()
        } else {
            ((0..results.len()).map(Some).collect(), Vec::new())
        };
        // RUN's OLDER RUNS heading is a stop for ↑↓: lit when chosen.
        let on_older = mode == Mode::Review && self.review_by_run() && self.review.on_older;
        let older_slot = heads.iter().position(|h| matches!(h, Some(Heading::Older(_))));
        let chosen_slot = if on_older { older_slot } else { slots.iter().position(|s| *s == Some(chosen)) }.unwrap_or(0);
        // The review list keeps up to 3 rows at the bottom for labels just
        // confirmed (yours now, their routes filling in), so a long list
        // never hides what Enter did.
        let reserve = if slots.len() + done > fit_all { done.min(3).min(fit_all.saturating_sub(1)) } else { 0 };
        // A window with no side pane: the chosen merge row says what it does
        // in a strip under it (DROP, KEEP, PAIRED, MOVES, THEN), three rows tall.
        let strip_need = self.merge_strip_rows();
        let strip = if mode == Mode::Review && !on_older && fit_all - reserve > strip_need + 1 {
            self.layout.side.is_none().then(|| self.review_rows().get(chosen).filter(|r| r.merge).and_then(|r| self.merge_view(&r.page, r.other.as_deref()?))).flatten()
        } else {
            None
        };
        let strip_rows = if strip.is_some() { strip_need } else { 0 };
        let fit_all = fit_all - strip_rows;
        let fit = fit_all - reserve;
        let first = chosen_slot.saturating_sub(fit - 1).min(slots.len().saturating_sub(fit));
        // Clicks count rows, not headings: the first row shown.
        self.found_first = slots.iter().skip(first).find_map(|s| *s).unwrap_or(0);
        let rows = if matches!(mode, Mode::Rename | Mode::Agent | Mode::Ask | Mode::Expand) { 0 } else { (slots.len() + done).clamp(1, fit_all) };
        let h = if rows == 0 { rule + model_row } else { rule + 6.0 + (rows + strip_rows) as f32 * 34.0 + 8.0 };
        self.find_box = Some(Rect::new(x, y, w, h));
        // The veil stops at the machine panel: its keys are the box's.
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), Rect::new(x, y, w, h), veil);
        if let Some(tag) = &tag {
            let tag_look = if matches!(mode, Mode::Add(_)) { LOOK_GROUP } else { LOOK_TAG };
            let (shown, _) = self.fitted(gpu, tag, tag_look, w - 40.0);
            self.put(&mut quads, &shown, x + 20.0, y + 12.0, t.accent_bright, 1.0);
        }
        if let Mode::Add(active_role) = mode {
            self.add_role_pills_quads(gpu, &mut quads, x + 20.0, y + 34.0, w - 40.0, active_role);
        }
        let placeholder = match mode {
            Mode::Go => "Type to find a thought",
            Mode::Add(Role::Child) => "Name a new child, or find one to link",
            Mode::Add(Role::Parent) => "Name a new parent, or find one to link",
            Mode::Add(Role::Jump) => "Name a new jump, or find one to link",
            Mode::Rename => "Type the new name",
            Mode::Agent => "Say what to research, or what to change",
            Mode::Ask => "Ask a question (it becomes a page, answered on the map)",
            Mode::Lens | Mode::Review | Mode::Expand | Mode::Commands { .. } => "",
        };
        if typed {
            let (look, avail_w) = (Look::read(17.0), (w - 44.0).max(20.0));
            let geom = InputHit { rect: Rect::new(x + 12.0, y + top - 4.0, (w - 24.0).max(20.0), (rule - top + 4.0).max(24.0)), clip: Rect::new(x + 20.0, y + top - 2.0, (w - 40.0).max(20.0), 26.0), text_x: x + 20.0, avail_w, look };
            let (phys, s) = (self.px(look), self.scale);
            let snap = self.find.as_mut().map_or_else(TextInput::new, |f| { f.input_hit = Some(geom); f.input.sync_scroll(&mut self.text, phys, s, avail_w); f.input.clone() });
            let style = InputStyle { look, text_color: t.fg_bright, placeholder_color: t.muted, selection_color: t.text_selected, caret_color: t.accent_bright, caret_top: y + top + 1.0, caret_h: 20.0, text_y: Some(y + top), placeholder_gap: 6.0, show_caret: true };
            quads.extend(self.text_input_quads(gpu, &snap, &geom, placeholder, style));
        }
        if let Some(picking) = picking {
            self.box_model_row(gpu, &mut quads, x + 20.0, y + rule + 4.0, w - 40.0, picking);
        }
        if matches!(mode, Mode::Rename | Mode::Agent | Mode::Ask | Mode::Expand) {
            return quads;
        }
        self.solid(&mut quads, Rect::new(x, y + rule, w, 1.0), t.bg_light, 1.0);
        // (Every run folded under OLDER RUNS: its heading shows, not "Nothing".)
        if slots.is_empty() {
            let none = match mode {
                Mode::Add(_) => "Type a name",
                Mode::Review if self.review.review_filter.is_some() => "All requested pages are reviewed.",
                Mode::Review => "Nothing to review.",
                _ if query.is_empty() => "",
                _ => "Nothing by that name",
            };
            if !none.is_empty() {
                let none = self.text(gpu, none, LOOK_META);
                self.put(&mut quads, &none, x + 20.0, y + rule + 12.0, t.muted, 1.0);
            }
        }
        for (k, slot) in slots.iter().enumerate().skip(first).take(fit) {
            let below = if k > chosen_slot { strip_rows } else { 0 };
            let ry = y + rule + 6.0 + (k - first + below) as f32 * 34.0;
            // A heading: its words and how many rows it holds, in the box's
            // heading colour, on the slot's lower half (a run's question cut
            // with "…" to the box). OLDER RUNS is lit when ↑↓ stop on it.
            let Some(i) = *slot else {
                if let Some(head) = heads.get(k).cloned().flatten() {
                    if on_older && Some(k) == older_slot {
                        quads.extend(self.look().row_lit(&self.ctx(), Rect::new(x + 6.0, ry, w - 12.0, 32.0)));
                    }
                    // RISK's words fit as before; a run's question is cut to
                    // leave its count whole.
                    let words = match &head {
                        Heading::Run(..) => {
                            let (name, count) = head.parts();
                            let look = self.px(LOOK_GROUP);
                            let room = (w - 40.0) * s - self.text.measure(&count, look);
                            format!("{}{count}", self.text.fit(&name, look, room.max(0.0)).0)
                        }
                        _ => head.words(),
                    };
                    let (shown, _) = self.fitted(gpu, &words, LOOK_GROUP, w - 40.0);
                    self.put(&mut quads, &shown, x + 20.0, ry + 32.0 - shown.h - 4.0, t.accent_bright, 1.0);
                }
                continue;
            };
            let Some((id, title)) = results.get(i) else { continue };
            let row = Rect::new(x + 6.0, ry, w - 12.0, 32.0);
            if i == chosen && !on_older {
                quads.extend(self.look().row_lit(&self.ctx(), row));
                if let Some(view) = &strip {
                    quads.extend(self.merge_strip(gpu, view, Rect::new(x + 20.0, ry + 34.0, w - 40.0, strip_rows as f32 * 34.0 - 2.0)));
                }
            }
            // In the add box each row says what Enter does with it; in the
            // review list, the label; in the lens picker, which one is on.
            let label_colour = |label: Label| match label {
                Label::Documented => t.label_documented,
                Label::Disputed => t.label_disputed,
                Label::False => t.label_false,
                Label::None => t.dim,
            };
            // The review list: each label is a switch under a guard, still
            // the agent's; Enter lifts the guard and flips it (see below).
            let switch_w = if mode == Mode::Review { 40.0 + REVIEW_ROUTE + 14.0 } else { 0.0 };
            if mode == Mode::Review {
                quads.extend(self.look().review_switch(&self.ctx(), row.right() - 12.0 - 30.0, ry + 16.0, false));
                // The agent's route, hollow until it's confirmed.
                quads.extend(self.look().review_route(&self.ctx(), row.right() - 12.0 - 30.0 - 14.0 - REVIEW_ROUTE, ry + 16.0, REVIEW_ROUTE, None));
            }
            let row = Rect::new(row.x, row.y, row.w - switch_w, row.h);
            let hint = match mode {
                Mode::Add(_) if id == TAKEN => Some(("LINKED", t.muted)),
                Mode::Add(_) if id == LOOK_UP => Some(("LOOK UP", self.lookup_hint_colour())),
                Mode::Add(_) if id.is_empty() => Some(("NEW", t.accent_bright)),
                Mode::Add(_) => Some(("LINK", t.fg_dim)),
                Mode::Review => review.get(i).map(|r| if r.merge { ("MERGE", t.agent) } else if r.keep { ("KEEP", t.agent) } else { (r.label.word(), label_colour(r.label)) }),
                Mode::Lens if (id.is_empty() && self.lens.is_none()) || Some(id) == self.lens.as_ref() => Some(("ON", t.accent_bright)),
                _ => None,
            };
            let mut hint_w = match hint {
                Some((word, colour)) => {
                    let shown = self.text(gpu, word, LOOK_TAG);
                    self.put(&mut quads, &shown, row.right() - 14.0 - shown.w, ry + (32.0 - shown.h) / 2.0, colour, 1.0);
                    shown.w + 20.0
                }
                None => 0.0,
            };
            // The review list: which model set the label, short (its full
            // name on hover).
            // Paid or free in a word, and a paid one in the guard's edge.
            if let Some(model) = review.get(i).and_then(|r| r.model.clone()).filter(|_| mode == Mode::Review) {
                let tag_w = self.model_tag(gpu, &mut Vec::new(), &model, 0.0, 0.0, LOOK_TAG).w;
                let mx = row.right() - 14.0 - hint_w - tag_w;
                let tag = self.model_tag(gpu, &mut quads, &model, mx, ry + 5.0, LOOK_TAG);
                self.model_tip(Rect::new(tag.x, tag.y, tag.w, tag.h), &format!("Set by {model}"));
                hint_w += tag_w + 8.0;
            }
            // "Made by" starts after the subjects in the lens picker.
            if mode == Mode::Lens && id.starts_with(LENS_MODEL) && results.get(i.wrapping_sub(1)).is_some_and(|(prev, _)| !prev.starts_with(LENS_MODEL)) {
                self.solid(&mut quads, Rect::new(x + 20.0, ry - 1.0, w - 40.0, 1.0), t.rule, 1.0);
            }
            // The review list is grouped by page: a page's later rows in a
            // group are dimmer.
            // (Not across a heading: in RUN, another run's row.)
            let repeat = mode == Mode::Review && i > 0 && k > 0 && slots[k - 1].is_some() && review.get(i - 1).map(|r| (&r.page, r.group)) == review.get(i).map(|r| (&r.page, r.group));
            let colour = if id == TAKEN || (repeat && i != chosen) {
                t.fg_dim
            } else if id.is_empty() && mode != Mode::Lens {
                t.accent_bright
            } else if i == chosen {
                t.fg_bright
            } else {
                t.fg
            };
            let room = w - 40.0 - hint_w - switch_w;
            // A link's row: "Page → Other", each cut to its share, so a
            // long page name never hides the other end.
            let link = review.get(i).and_then(|r| Some((r.page.clone(), r.other.clone()?, r.merge)));
            let name_look = self.px(LOOK_NAME);
            match link.filter(|_| self.text.measure(title, name_look) > room * s) {
                Some((page, other, merge)) => {
                    let name = |id: &str| self.graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
                    let (page, other) = (name(&page), format!("→ {}", name(&other)));
                    // A merge keeps its ", merge" whole after KEEP's cut name.
                    let tail = if merge { Some(self.text(gpu, ", merge", LOOK_NAME)) } else { None };
                    let tail_w = tail.as_ref().map_or(0.0, |s| s.w);
                    let (left, _) = self.fitted(gpu, &page, LOOK_NAME, (room - tail_w) * 0.45);
                    let (right, _) = self.fitted(gpu, &other, LOOK_NAME, room - tail_w - left.w - 8.0);
                    #[cfg(test)]
                    {
                        let mut cut = |text: &str, max: f32| self.text.fit(text, name_look, max * s).0;
                        let names = (cut(&page, (room - tail_w) * 0.45), cut(&other, room - tail_w - left.w - 8.0));
                        self.review.review_names.push(names);
                    }
                    self.put(&mut quads, &left, x + 20.0, ry + (32.0 - left.h) / 2.0, colour, 1.0);
                    self.put(&mut quads, &right, x + 20.0 + left.w + 8.0, ry + (32.0 - right.h) / 2.0, colour, 1.0);
                    if let Some(tail) = tail {
                        self.put(&mut quads, &tail, x + 20.0 + left.w + 8.0 + right.w, ry + (32.0 - tail.h) / 2.0, colour, 1.0);
                    }
                }
                None => {
                    // A LINK row matched by an `aka:` name says which, after
                    // the title, in Ctrl+K's words and look; the title keeps
                    // at least half the room, and the name is cut at a word.
                    let aka = akas.get(id.as_str()).filter(|_| id != TAKEN);
                    let aka_w = aka.map_or(0.0, |a| self.text.measure(a, self.px(LOOK_FIND_SNIPPET)) / s + AKA_GAP);
                    let title_room = if aka.is_some() { (room - aka_w).max(room * 0.5) } else { room };
                    let (shown, _) = self.fitted(gpu, title, LOOK_NAME, title_room);
                    self.put(&mut quads, &shown, x + 20.0, ry + (32.0 - shown.h) / 2.0, colour, 1.0);
                    if let Some(aka) = aka {
                        let cut = self.word_cut(aka, LOOK_FIND_SNIPPET, room - shown.w - AKA_GAP);
                        let said = self.text(gpu, &cut, LOOK_FIND_SNIPPET);
                        let ink = if i == chosen { t.ink2 } else { t.muted };
                        self.put(&mut quads, &said, x + 20.0 + shown.w + AKA_GAP, ry + (32.0 - said.h) / 2.0, ink, 1.0);
                    }
                }
            }
            self.found.push((Rect::new(row.x, row.y, row.w + switch_w, row.h), id.clone()));
        }
        // Labels confirmed while the list is open: the guard up, the switch
        // flipped, "yours now". Under the rest, as far as they fit.
        if mode == Mode::Review {
            let shown_rows = slots.len().saturating_sub(first).min(fit);
            let done: Vec<ReviewRow> = self.review.review_done.iter().rev().take(fit_all.saturating_sub(shown_rows)).cloned().collect();
            for (k, r) in done.iter().enumerate() {
                let ry = y + rule + 6.0 + (shown_rows + strip_rows + k) as f32 * 34.0;
                if ry + 32.0 > floor - 12.0 {
                    break;
                }
                let row = Rect::new(x + 6.0, ry, w - 12.0, 32.0);
                quads.extend(self.look().review_switch(&self.ctx(), row.right() - 12.0 - 30.0, ry + 16.0, true));
                let name = |id: &str| self.graph.get(id).map(|p| p.title.clone()).unwrap_or_else(|| id.to_string());
                let title = match &r.other {
                    Some(other) => format!("{} → {}", name(&r.page), name(other)),
                    None => name(&r.page),
                };
                // The route fills in solid (over a moment, where motion is on).
                let filled = match self.review_filled.get(&(r.page.clone(), r.other.clone())) {
                    Some(start) if self.signals_traces_on() => crate::motion::fill(*start, self.frame_now),
                    _ => 1.0,
                };
                quads.extend(self.look().review_route(&self.ctx(), row.right() - 12.0 - 30.0 - 14.0 - REVIEW_ROUTE, ry + 16.0, REVIEW_ROUTE, Some(filled)));
                let tag = format!("YOURS NOW · {}", r.label.word());
                let hint = self.text(gpu, &tag, LOOK_TAG);
                self.put(&mut quads, &hint, row.right() - 54.0 - REVIEW_ROUTE - 14.0 - hint.w, ry + (32.0 - hint.h) / 2.0, t.new_ink, 1.0);
                let (shown, _) = self.fitted(gpu, &title, LOOK_NAME, w - 100.0 - REVIEW_ROUTE - 14.0 - hint.w);
                self.put(&mut quads, &shown, x + 20.0, ry + (32.0 - shown.h) / 2.0, t.ink2, 1.0);
            }
        }
        quads
    }
}

impl Scene {
    /// LIKE THIS's Ctrl+N: the open box's query set to `query`, and the
    /// result for page `id` chosen (when it's among them).
    pub(super) fn find_fill(&mut self, query: &str, id: &str) {
        let Some(find) = self.find.as_mut() else { return };
        find.set_query(query);
        let at = self.find_results().iter().position(|(i, _)| i == id);
        if let (Some(find), Some(at)) = (self.find.as_mut(), at) {
            find.chosen = at;
        }
    }

    /// Draws the 3 clickable role pills (`Child`, `Parent`, `Jump`) and a quiet
    /// `Tab` hint inside the `Ctrl+N` Add box header.
    fn add_role_pills_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, x: f32, y: f32, max_w: f32, active: Role) {
        const PILL_H: f32 = 24.0;
        const PAD_X: f32 = 12.0;
        const GAP: f32 = 8.0;
        const ROLES: [(Role, &str); 3] = [(Role::Child, "Child"), (Role::Parent, "Parent"), (Role::Jump, "Jump")];
        let t = self.theme.clone();
        let s = self.scale;
        let mut cx = x;
        for (role, label) in ROLES {
            let is_active = role == active;
            let look = if is_active { Look::read(13.0).bold() } else { Look::read(13.0) };
            let shown = self.text(gpu, label, look);
            let pw = (shown.w + PAD_X * 2.0).ceil();
            let rect = Rect::new(cx, y, pw, PILL_H);
            let (rx, ry, rw, rh) = ((rect.x * s).round(), (rect.y * s).round(), (rect.w * s).round(), (rect.h * s).round());
            let rad = (6.0 * s).round().min(rh / 2.0);
            let (fill, border, bw, ink) = if is_active {
                (t.raised, t.focus, (1.5 * s).max(1.0), t.ink_bright)
            } else {
                (t.cell, t.cell_edge, (1.0 * s).max(1.0), t.ink)
            };
            quads.push(Quad::rounded(rx, ry, rw, rh, rad, fill, 1.0));
            quads.push(Quad::outline(rx, ry, rw, rh, rad, bw, 0.0, border, 1.0));
            self.put(quads, &shown, rect.x + (rect.w - shown.w) / 2.0, rect.y + (rect.h - shown.h) / 2.0, ink, 1.0);
            self.button(rect, Button::AddRole(role));
            cx += pw + GAP;
        }
        // Quiet Tab hint on the right; shorten or drop before ever clipping a pill.
        let right = x + max_w;
        for hint in ["Tab switches", "Tab"] {
            let shown = self.text(gpu, hint, LOOK_GROUP);
            if right - cx >= shown.w + 8.0 {
                self.put(quads, &shown, right - shown.w, y + (PILL_H - shown.h) / 2.0, t.ink2, 1.0);
                break;
            }
        }
    }
}
