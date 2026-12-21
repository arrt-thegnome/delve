//! Fuzzy Command Palette (`Ctrl+P`, or `>` in `Ctrl+K`): indexes every action
//! in `ActionRegistry` (`core.*`, enabled `plugin.*`, `workflow.*`) with live
//! active keybindings, shared availability/refusal checks, keyboard/wheel
//! scrolling, and theme-role rendering.

use delve::actions::{ActionDef, ActionKind, ActionScope, CoreAction};

use super::line::Spend;
use super::text_input::{InputHit, InputStyle, TextInput};
use super::{Scene, SidePane};
use crate::gpu::{Gpu, Quad};
use crate::looks::{ActionIcon, MENU_ICON_SIDE};
use crate::plex::Rect;
use crate::text::Look;

/// Typography constants (>= 12 px at 2560x1402).
const LOOK_CMD_TAG: Look = Look::data(12.0);
const LOOK_CMD_KEY: Look = Look::data(12.5);
const LOOK_CMD_LABEL: Look = Look::read(15.0);
const LOOK_CMD_EMPTY: Look = Look::data(13.0);

const ROW_H: f32 = 32.0;
const ROW_STEP: f32 = 34.0;
const HEADER_TOP: f32 = 30.0;
const INPUT_RULE: f32 = HEADER_TOP + 36.0;

/// One ranked row displayed in the Command Palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRow {
    pub id: String,
    pub label: String,
    pub category: &'static str,
    pub key: String,
    pub dimmed: bool,
    pub score: u32,
    /// The icon before its label (`action_icons.rs`), in a look that draws one.
    pub icon: Option<ActionIcon>,
}

/// Subtle category tag (`PAGE`, `MOVE`, `AI`, `OPEN`, `VIEW`, `GLOBAL`, `PLUGIN`, `WORKFLOW`).
pub fn category_of(act: &ActionDef) -> &'static str {
    match act.kind {
        ActionKind::Plugin => "PLUGIN",
        ActionKind::Workflow => "WORKFLOW",
        ActionKind::Core => match act.bank.as_deref() {
            Some("page") => "PAGE",
            Some("move") => "MOVE",
            Some("ai") => "AI",
            Some("open") => "OPEN",
            Some("view") => "VIEW",
            _ => match CoreAction::from_id(&act.id) {
                Some(CoreAction::Home | CoreAction::Forward) => "MOVE",
                Some(CoreAction::OpenLink | CoreAction::OpenLinkBrowser | CoreAction::OpenFile) => "OPEN",
                Some(CoreAction::ToggleIdlePulse | CoreAction::ToggleAgentPages) => "VIEW",
                _ if act.scope == ActionScope::Global => "GLOBAL",
                _ => "PAGE",
            },
        },
    }
}

/// Fuzzy match score for lowercase `needle` against lowercase `haystack`.
/// Exact > exact prefix > word-boundary prefix > substring > ordered subsequence.
pub fn fuzzy_score(needle: &str, haystack: &str) -> Option<u32> {
    if needle.is_empty() {
        return Some(1);
    }
    if haystack.is_empty() {
        return None;
    }
    let len_pen = (haystack.len().min(400) as u32) / 2;
    if haystack == needle {
        return Some(10_000);
    }
    if haystack.starts_with(needle) {
        return Some(8_000u32.saturating_sub(len_pen));
    }
    if let Some(pos) = find_word_prefix(haystack, needle) {
        return Some(6_500u32.saturating_sub((pos.min(200) as u32) * 4 + len_pen));
    }
    if let Some(pos) = haystack.find(needle) {
        return Some(5_000u32.saturating_sub((pos.min(200) as u32) * 4 + len_pen));
    }
    subsequence_score(needle, haystack)
}

fn is_boundary(b: u8) -> bool {
    matches!(b, b' ' | b'_' | b'.' | b'/' | b'-' | b'+')
}

fn find_word_prefix(haystack: &str, needle: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(needle) {
        let idx = start + rel;
        if idx == 0 || is_boundary(bytes[idx - 1]) {
            return Some(idx);
        }
        start = idx + haystack[idx..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn subsequence_score(needle: &str, haystack: &str) -> Option<u32> {
    let (n_chars, h_chars): (Vec<char>, Vec<char>) = (needle.chars().collect(), haystack.chars().collect());
    let (mut ni, mut prev, mut bonus, mut penalty) = (0usize, None::<usize>, 0u32, 0u32);
    for (hi, &hc) in h_chars.iter().enumerate() {
        if ni < n_chars.len() && hc == n_chars[ni] {
            if hi == 0 || (h_chars[hi - 1].is_ascii() && is_boundary(h_chars[hi - 1] as u8)) {
                bonus += 40;
            }
            match prev {
                Some(p) if hi == p + 1 => bonus += 25,
                Some(p) => penalty += ((hi - p - 1).min(30) as u32) * 2,
                None => penalty += (hi.min(40) as u32) * 2,
            }
            prev = Some(hi);
            ni += 1;
            if ni == n_chars.len() {
                break;
            }
        }
    }
    if ni < n_chars.len() {
        return None;
    }
    Some((2_000 + bonus).saturating_sub(penalty + (h_chars.len().min(200) as u32)).max(100))
}

fn score_action_fields(q: &str, act: &ActionDef, category: &str) -> Option<u32> {
    let label = act.label.to_lowercase();
    let id = act.id.to_lowercase();
    let short_id = id.strip_prefix("core.").or_else(|| id.strip_prefix("plugin.")).or_else(|| id.strip_prefix("workflow.")).unwrap_or(&id);
    let key = act.active_key.as_deref().unwrap_or("").to_lowercase();
    let cat = category.to_lowercase();
    let mut best = 0u32;
    for (field, weight) in [(&label[..], 40u32), (&key[..], 35), (short_id, 30), (&id[..], 25)] {
        if !field.is_empty() {
            if let Some(v) = fuzzy_score(q, field) {
                best = best.max(v + weight);
            }
        }
    }
    // Metadata fields (category, namespace, bank) rank below direct label/key/id prefix hits.
    for meta in [cat.as_str(), act.kind.as_str(), act.bank.as_deref().unwrap_or("")] {
        if !meta.is_empty() {
            if let Some(v) = fuzzy_score(q, meta) {
                best = best.max((v / 10).max(50));
            }
        }
    }
    (best > 0).then_some(best)
}

/// Scores one action against a raw user query (supporting single or multi-token queries).
pub fn score_action(query: &str, act: &ActionDef, category: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(1);
    }
    let single = score_action_fields(&q, act, category);
    let tokens: Vec<&str> = q.split_whitespace().collect();
    if tokens.len() <= 1 {
        return single;
    }
    let mut sum = 0u32;
    for tok in &tokens {
        let Some(s) = score_action_fields(tok, act, category) else { return single };
        sum += s;
    }
    let multi = (sum / tokens.len() as u32).min(7_500);
    Some(single.map_or(multi, |s| s.max(multi)))
}

impl Scene {
    /// Single shared availability/refusal helper used by both Command Palette row
    /// dimming and execution (`App::run_palette_action`).
    pub fn command_refusal(&self, action_id: &str) -> Option<Option<String>> {
        if let Some(why) = self.debrief_action_refused(action_id) {
            return Some(Some(why));
        }
        let local_why = match action_id {
            "core.ask" => self.local_refusal(Spend::Ask, &self.ask_model),
            "core.agent" => self.local_refusal(Spend::Agent, &self.agent_model()),
            "core.expand" => self.local_refusal(Spend::Expand, &self.expand_model),
            _ => None,
        };
        if let Some(why) = local_why {
            return Some(Some(why));
        }
        if action_id.starts_with("plugin.") {
            let Some(pa) = self.actions.plugin_action(action_id) else {
                return Some(Some(format!("Plugin action '{action_id}' is not enabled")));
            };
            if let Some(why) = self.plugin_action_scope_refusal(&pa.spec).or_else(|| self.plugin_action_local_refusal(&pa.spec)) {
                return Some(Some(why));
            }
        }
        if self.actions.action(action_id).is_some_and(|a| a.scope == ActionScope::Map) {
            if self.side_pane_is_open(SidePane::Health) {
                return Some(Some("Close HEALTH to run map actions".into()));
            }
            if self.side_pane_is_open(SidePane::Player) {
                return Some(Some("Close the explainer player to run map actions".into()));
            }
        }
        if let Some(core) = CoreAction::from_id(action_id) {
            let btn = self.map_button_raw(action_id);
            match core {
                CoreAction::Accept if btn.is_none() => return Some(Some("Nothing selected to accept".into())),
                CoreAction::PutBack if btn.is_none() => return Some(Some("Only proposed agent pages can be put back".into())),
                CoreAction::DropHeld if btn.is_none() => return Some(Some("No page is held; Ctrl+C picks one up first".into())),
                // Dimmed as Ctrl+Shift+W refuses (running one says why);
                // with the reader open both use its link.
                CoreAction::OpenLink | CoreAction::OpenLinkBrowser if !self.side_pane_is_open(SidePane::Web) => {
                    if !self.web_link_is_here() {
                        return Some(None);
                    }
                }
                CoreAction::OpenFile if self.thought().path.is_none() => return Some(Some("This page has no file on disk".into())),
                CoreAction::ToggleProperties => {
                    if let Some(why) = self.props_refusal() {
                        return Some(Some(why));
                    }
                }
                CoreAction::SetAsHome => {
                    if let Some((why, _)) = self.set_home_refusal(&self.focus) {
                        return Some(Some(why));
                    }
                }
                CoreAction::ImportReferences => {
                    if let Some(why) = self.import_refusal() {
                        return Some(Some(why));
                    }
                }
                CoreAction::LookUpWork => {
                    if let Some(why) = self.lookup_refusal() {
                        return Some(Some(why));
                    }
                }
                CoreAction::ToggleDebrief if btn.as_ref().is_some_and(|b| b.dim) => {
                    return Some(Some("No finished run to debrief (Ctrl+H lists them all)".into()));
                }
                _ if btn.as_ref().is_some_and(|b| b.dim) => return Some(btn.and_then(|b| b.why)),
                _ => {}
            }
        }
        None
    }

    /// Ranked Command Palette rows for `query` (excluding `core.command_palette` itself).
    pub fn command_rows(&self, query: &str) -> Vec<CommandRow> {
        let mut ranked: Vec<(usize, CommandRow)> = self
            .actions
            .all_actions()
            .iter()
            .enumerate()
            .filter(|(_, act)| act.id != CoreAction::CommandPalette.id())
            .filter_map(|(idx, act)| {
                let category = category_of(act);
                // Del says what the bar says ("archive" on the hub, "unlink"
                // with a card chosen), and either word finds it.
                let (label, score) = if act.id == CoreAction::Delete.id() {
                    let either = ["archive", "unlink"].map(|word| score_action(query, &ActionDef { label: word.into(), ..act.clone() }, category));
                    (self.del_says().0.to_string(), either.into_iter().flatten().max()?)
                } else {
                    (act.label.clone(), score_action(query, act, category)?)
                };
                let key = act.active_key.clone().unwrap_or_else(|| "—".into());
                let dimmed = self.command_refusal(&act.id).is_some();
                let icon = super::action_icons::row_icon(self, &act.id);
                Some((idx, CommandRow { id: act.id.clone(), label, category, key, dimmed, score, icon }))
            })
            .collect();
        ranked.sort_by(|(ia, a), (ib, b)| b.score.cmp(&a.score).then_with(|| ia.cmp(ib)));
        ranked.into_iter().map(|(_, row)| row).collect()
    }

    /// How many Command Palette rows fit vertically above the bottom machine panel.
    pub(super) fn commands_fit(&self) -> usize {
        let y = self.layout.top.bottom() + 12.0;
        let floor = self.layout.panel.y + 12.0;
        (((floor - 24.0 - (y + INPUT_RULE + 14.0)) / ROW_STEP).floor() as usize).max(1)
    }

    /// Draws the Command Palette modal (`Mode::Commands`), returning its quads,
    /// the recorded `InputHit` for the search field, and the clamped scroll offset.
    pub(super) fn commands_quads(&mut self, gpu: &Gpu, input: &mut TextInput, chosen: usize, scroll: usize) -> (Vec<Quad>, InputHit, usize) {
        let t = self.theme.clone();
        let rows = self.command_rows(input.as_str());
        let total = rows.len();
        let w = Self::find_box_w(super::Mode::Commands { from_find: false }, self.layout.size.0);
        let x = (self.layout.size.0 - w) / 2.0;
        let y = self.layout.top.bottom() + 12.0;
        let fit = self.commands_fit();
        let first = scroll.min(total.saturating_sub(fit));
        self.found_first = first;
        let h = INPUT_RULE + 6.0 + total.clamp(1, fit) as f32 * ROW_STEP + 8.0;
        self.find_box = Some(Rect::new(x, y, w, h));

        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), Rect::new(x, y, w, h), veil);

        let tag = if total > fit {
            format!("COMMANDS · {total} ACTIONS ({}–{}) · ENTER RUNS · ESC CLOSES", first + 1, (first + fit).min(total))
        } else {
            let noun = if total == 1 { "ACTION" } else { "ACTIONS" };
            format!("COMMANDS · {total} {noun} · ENTER RUNS · ESC CLOSES")
        };
        let (shown_tag, _) = self.fitted(gpu, &tag, LOOK_CMD_TAG, (w - 40.0).max(40.0));
        self.put(&mut quads, &shown_tag, x + 20.0, y + 11.0, t.accent_bright, 1.0);

        let look = Look::read(17.0);
        let avail_w = (w - 44.0).max(20.0);
        let geom = InputHit {
            rect: Rect::new(x + 12.0, y + HEADER_TOP - 4.0, (w - 24.0).max(20.0), (INPUT_RULE - HEADER_TOP + 4.0).max(24.0)),
            clip: Rect::new(x + 20.0, y + HEADER_TOP - 2.0, (w - 40.0).max(20.0), 26.0),
            text_x: x + 20.0,
            avail_w,
            look,
        };
        let (phys, s) = (self.px(look), self.scale);
        input.sync_scroll(&mut self.text, phys, s, avail_w);
        let style = InputStyle {
            look, text_color: t.fg_bright, placeholder_color: t.muted, selection_color: t.text_selected,
            caret_color: t.accent_bright, caret_top: y + HEADER_TOP + 1.0, caret_h: 20.0,
            text_y: Some(y + HEADER_TOP), placeholder_gap: 6.0, show_caret: true,
        };
        quads.extend(self.text_input_quads(gpu, input, &geom, "Type a command (e.g. studio, timeline, dark/light)", style));
        self.solid(&mut quads, Rect::new(x, y + INPUT_RULE, w, 1.0), t.bg_light, 1.0);

        if rows.is_empty() {
            let none = self.text(gpu, "No matching commands", LOOK_CMD_EMPTY);
            self.put(&mut quads, &none, x + 20.0, y + INPUT_RULE + 12.0, t.muted, 1.0);
            return (quads, geom, first);
        }

        let min_key_col = if w >= 600.0 { 118.0 } else { 110.0 };
        let max_key_w = (w * 0.30).max(88.0);
        let icon_room = self.look().menu_icon_room();
        for (k, cmd) in rows.iter().enumerate().skip(first).take(fit) {
            let ry = y + INPUT_RULE + 6.0 + (k - first) as f32 * ROW_STEP;
            let row = Rect::new(x + 6.0, ry, w - 12.0, ROW_H);
            if k == chosen {
                quads.extend(self.look().row_lit(&self.ctx(), row));
            }
            let right_edge = row.right() - 14.0;
            let (key_shown, _) = self.fitted(gpu, &cmd.key, LOOK_CMD_KEY, max_key_w);
            let key_colour = if cmd.dimmed { t.fg_dim } else if cmd.key == "—" { t.muted } else if k == chosen { t.fg_bright } else { t.ink2 };
            self.put(&mut quads, &key_shown, right_edge - key_shown.w, ry + (ROW_H - key_shown.h) / 2.0, key_colour, 1.0);

            let key_slot = key_shown.w.max(min_key_col);
            let cat_shown = self.text(gpu, cmd.category, LOOK_CMD_TAG);
            let cat_x = (right_edge - key_slot - 12.0 - cat_shown.w).max(x + 120.0);
            let cat_colour = if cmd.dimmed { t.fg_dim } else if matches!(cmd.category, "PLUGIN" | "WORKFLOW") { t.accent_bright } else { t.muted };
            self.put(&mut quads, &cat_shown, cat_x, ry + (ROW_H - cat_shown.h) / 2.0, cat_colour, 1.0);

            // The icon column (in a look that draws one), then the label.
            let label_x = x + 20.0 + icon_room;
            let label_room = (cat_x - label_x - 12.0).max(40.0);
            let label_colour = if cmd.dimmed { t.fg_dim } else if k == chosen { t.fg_bright } else { t.fg };
            if let Some(icon) = cmd.icon {
                let square = Rect::new(x + 20.0, ry + (ROW_H - MENU_ICON_SIDE) / 2.0, MENU_ICON_SIDE, MENU_ICON_SIDE);
                quads.extend(self.look().menu_icon(&self.ctx(), square, icon, label_colour));
            }
            let (label_shown, _) = self.fitted(gpu, &cmd.label, LOOK_CMD_LABEL, label_room);
            self.put(&mut quads, &label_shown, label_x, ry + (ROW_H - label_shown.h) / 2.0, label_colour, 1.0);
            self.found.push((row, cmd.id.clone()));
        }
        (quads, geom, first)
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
