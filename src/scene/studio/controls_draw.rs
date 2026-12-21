//! Controls tab (`Alt+3`) renderer: conflict banner, filter bar, action rows,
//! `[bar.banks]` live reorder/hide list, and Reset defaults row.

use delve::actions::{ActionDef, ActionScope, BindingConflict, BANK_NAMES};

use super::controls::{is_protected_id, ControlsState};
use super::draw::{
    DrawCtx, CHIP_GAP, CHIP_H, CHIP_PAD, LOOK_BTN, LOOK_HINT, LOOK_NAME, LOOK_SECTION, LOOK_VALUE,
    ROW_GAP,
};
use super::StudioHit;
use crate::gpu::Gpu;
use crate::plex::Rect;
use crate::scene::Scene;

impl Scene {
    pub(super) fn draw_controls_tab(&mut self, d: &mut DrawCtx, gpu: &Gpu, mut cy: f32, chosen: usize) -> f32 {
        let Some(ctrl) = self.studio.as_ref().map(|p| p.controls.clone()) else {
            return cy;
        };
        let conflicts = self.actions.conflicts().to_vec();
        if !conflicts.is_empty() {
            cy = self.draw_conflict_banner(d, gpu, cy, &conflicts) + ROW_GAP;
        }
        if let Some(err) = ctrl.err.as_deref() {
            cy = self.draw_controls_error(d, gpu, cy, err) + ROW_GAP;
        }

        let filter_end = self.draw_filter_row(d, gpu, cy, chosen == 0, &ctrl);
        cy = d.record_row(cy, filter_end);

        let actions: Vec<ActionDef> = self
            .actions
            .all_actions()
            .iter()
            .filter(|a| ctrl.matches(a))
            .cloned()
            .collect();
        let count_line = format!("ACTION REGISTRY · {} shown of {}", actions.len(), self.actions.all_actions().len());
        let (sec_txt, _) = self.fitted(gpu, &count_line, LOOK_SECTION, d.w - 12.0);
        self.put(&mut d.quads, &sec_txt, d.x + 8.0, cy, d.t.ink2, 1.0);
        cy += sec_txt.h + 6.0;

        let mut row_idx = 1usize;
        if actions.is_empty() {
            let empty = self.text(gpu, "No matching actions", LOOK_HINT);
            self.put(&mut d.quads, &empty, d.x + 8.0, cy, d.t.ink2, 1.0);
            cy += empty.h + ROW_GAP;
        } else {
            for act in &actions {
                let rec = ctrl.recording_action.as_deref() == Some(act.id.as_str());
                let conflict_key = conflicts
                    .iter()
                    .find(|c| c.dropped_action == act.id || c.kept_action == act.id)
                    .map(|c| c.key.as_str());
                let end = self.draw_action_row(d, gpu, cy, act, (chosen == row_idx, rec, conflict_key));
                cy = d.record_row(cy, end);
                row_idx += 1;
            }
        }

        cy += 4.0;
        self.solid(&mut d.quads, Rect::new(d.x + 4.0, cy, d.w - 4.0, 1.0), d.t.rule, 1.0);
        cy += 8.0;
        let (bar_head, _) = self.fitted(gpu, "BOTTOM KEY BAR ([bar.banks])", LOOK_SECTION, d.w - 12.0);
        self.put(&mut d.quads, &bar_head, d.x + 8.0, cy, d.t.ink2, 1.0);
        cy += bar_head.h + 6.0;

        let bank_row_end = self.draw_bar_controls(d, gpu, cy, chosen == row_idx, ctrl.selected_bank);
        cy = d.record_row(cy, bank_row_end);
        row_idx += 1;

        let bank_ids = self.controls_bank_ids(ctrl.selected_bank);
        let hidden_list = self.actions.bar().hide.clone();
        for (i, id) in bank_ids.iter().enumerate() {
            let is_hidden = hidden_list.iter().any(|h| h == id);
            let end = self.draw_bar_item_row(
                d,
                gpu,
                cy,
                (ctrl.selected_bank, i, bank_ids.len()),
                (id, is_hidden, chosen == row_idx),
            );
            cy = d.record_row(cy, end);
            row_idx += 1;
        }

        let reset_end = self.draw_reset_defaults_row(d, gpu, cy, chosen == row_idx);
        d.record_row(cy, reset_end)
    }

    fn draw_conflict_banner(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, conflicts: &[BindingConflict]) -> f32 {
        let head_str = if conflicts.len() == 1 {
            "KEYBINDING CONFLICT".to_string()
        } else {
            format!("{} KEYBINDING CONFLICTS", conflicts.len())
        };
        let head = self.text(gpu, &head_str, LOOK_SECTION);
        let mut cy = y + 6.0;
        let top_idx = d.quads.len();
        self.put(&mut d.quads, &head, d.x + 12.0, cy, d.t.alarm, 1.0);
        cy += head.h + 5.0;
        for c in conflicts {
            let msg = format!("{}: {} vs {} ({})", c.key, c.kept_action, c.dropped_action, c.scope.as_str());
            for line in self.text.wrap(&msg, self.px(LOOK_HINT), (d.w - 24.0) * d.s, 3) {
                let (txt, _) = self.fitted(gpu, &line, LOOK_HINT, d.w - 24.0);
                self.put(&mut d.quads, &txt, d.x + 12.0, cy, d.t.ink_bright, 1.0);
                cy += txt.h + 2.0;
            }
            cy += 2.0;
            let swap_w = self.text(gpu, "Swap", LOOK_BTN).w + CHIP_PAD;
            let dis_w = self.text(gpu, "Dismiss", LOOK_BTN).w + CHIP_PAD;
            self.draw_chip(
                d, gpu, Rect::new(d.x + 12.0, cy, swap_w, CHIP_H),
                ("Swap", LOOK_BTN, true),
                StudioHit::SwapConflict(c.kept_action.clone(), c.dropped_action.clone()),
            );
            self.draw_chip(
                d, gpu, Rect::new(d.x + 12.0 + swap_w + CHIP_GAP, cy, dis_w, CHIP_H),
                ("Dismiss", LOOK_BTN, false),
                StudioHit::DismissConflict(c.kept_action.clone(), c.dropped_action.clone()),
            );
            cy += CHIP_H + 6.0;
        }
        let br = Rect::new(d.x + 4.0, y, d.w - 4.0, (cy - y).max(32.0));
        let tail = d.quads.split_off(top_idx);
        self.draw_pill(d, br, d.t.cell, d.t.alarm);
        d.quads.extend(tail);
        br.bottom()
    }

    fn draw_controls_error(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, err: &str) -> f32 {
        let wrapped = self.text.wrap(err, self.px(LOOK_HINT), (d.w - 24.0) * d.s, 4);
        let line_h = self.text(gpu, "Ag", LOOK_HINT).h + 2.0;
        let br = Rect::new(d.x + 4.0, y, d.w - 4.0, 10.0 + wrapped.len().max(1) as f32 * line_h);
        self.draw_pill(d, br, d.t.cell, d.t.alarm);
        let mut cy = br.y + 5.0;
        for line in wrapped {
            let (txt, _) = self.fitted(gpu, &line, LOOK_HINT, br.w - 16.0);
            self.put(&mut d.quads, &txt, br.x + 8.0, cy, d.t.alarm, 1.0);
            cy += line_h;
        }
        br.bottom()
    }

    fn draw_filter_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, lit: bool, ctrl: &ControlsState) -> f32 {
        let scopes: [(&str, Option<ActionScope>); 3] = [
            ("all", None), ("global", Some(ActionScope::Global)), ("map", Some(ActionScope::Map)),
        ];
        let sws: Vec<f32> = scopes.iter().map(|(l, _)| self.text(gpu, l, LOOK_BTN).w + CHIP_PAD).collect();
        let scopes_w: f32 = sws.iter().sum::<f32>() + CHIP_GAP * 2.0;
        let clear_w = if ctrl.filter_buf.is_empty() { 0.0 } else { self.text(gpu, "Clear", LOOK_BTN).w + CHIP_PAD + CHIP_GAP };
        let beside = d.w - 8.0 >= 150.0 + scopes_w + clear_w + 8.0;
        let box_w = if beside { (d.w - 8.0 - scopes_w - clear_w - 8.0).max(110.0) } else { (d.w - 8.0 - clear_w).max(90.0) };
        let br = Rect::new(d.x + 8.0, y, box_w, CHIP_H);
        self.draw_pill(d, br, d.t.cell, if ctrl.editing_filter { d.t.focus } else { d.t.rule });
        let display = if ctrl.editing_filter {
            format!("{}_", ctrl.filter_buf)
        } else if ctrl.filter_buf.is_empty() {
            "Filter actions, keys, plugins...".to_string()
        } else {
            ctrl.filter_buf.clone()
        };
        let ink = if !ctrl.editing_filter && ctrl.filter_buf.is_empty() { d.t.ink2 } else { d.t.ink_bright };
        let (ftxt, _) = self.fitted(gpu, &display, LOOK_VALUE, br.w - 10.0);
        self.put(&mut d.quads, &ftxt, br.x + 6.0, br.y + (br.h - ftxt.h) * 0.5, ink, 1.0);
        d.hits.push((br, StudioHit::FocusFilter));
        if !ctrl.filter_buf.is_empty() {
            let cw = self.text(gpu, "Clear", LOOK_BTN).w + CHIP_PAD;
            self.draw_chip(d, gpu, Rect::new(br.right() + CHIP_GAP, y, cw, CHIP_H), ("Clear", LOOK_BTN, false), StudioHit::ClearFilter);
        }

        let (mut sx, sy) = if beside { (d.x + d.w - scopes_w, y) } else { (d.x + 8.0, y + CHIP_H + 5.0) };
        for ((lbl, scope), sw) in scopes.into_iter().zip(sws) {
            self.draw_chip(d, gpu, Rect::new(sx, sy, sw, CHIP_H), (lbl, LOOK_BTN, ctrl.scope_filter == scope), StudioHit::FilterScope(scope));
            sx += sw + CHIP_GAP;
        }
        let end = sy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    fn draw_action_row(
        &mut self,
        d: &mut DrawCtx,
        gpu: &Gpu,
        y: f32,
        act: &ActionDef,
        flags: (bool, bool, Option<&str>),
    ) -> f32 {
        let (lit, recording, conflict_key) = flags;
        let protected = is_protected_id(&act.id);
        let key_lbl = act.active_key.as_deref().unwrap_or("unbound");
        let rec_lbl = if recording { "Cancel" } else { "Record" };
        let key_w = (self.text(gpu, key_lbl, LOOK_VALUE).w + CHIP_PAD).max(46.0);
        let rec_w = self.text(gpu, rec_lbl, LOOK_BTN).w + CHIP_PAD;
        let unbind_w = self.text(gpu, "Unbind", LOOK_BTN).w + CHIP_PAD;
        let ctrls_w = key_w + rec_w + unbind_w + CHIP_GAP * 2.0;

        let tag = if protected {
            format!("{} · {} · protected", act.scope.as_str(), act.label)
        } else {
            format!("{} · {}", act.scope.as_str(), act.label)
        };
        let beside = d.w > ctrls_w + 170.0;
        let id_max = if beside { d.w - ctrls_w - 20.0 } else { d.w - 16.0 };

        let mut cy = y + 4.0;
        let top_idx = d.quads.len();
        let (id_txt, _) = self.fitted(gpu, &act.id, LOOK_NAME, id_max);
        self.put(&mut d.quads, &id_txt, d.x + 12.0, cy, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (tag_txt, _) = self.fitted(gpu, &tag, LOOK_HINT, id_max);
        self.put(&mut d.quads, &tag_txt, d.x + 12.0, cy + id_txt.h + 2.0, d.t.ink2, 1.0);
        let text_end = cy + id_txt.h + 2.0 + tag_txt.h;

        let (mut cx, ctrl_y) = if beside { (d.x + d.w - ctrls_w - 6.0, cy + 4.0) } else { (d.x + 12.0, text_end + 4.0) };
        self.draw_chip(d, gpu, Rect::new(cx, ctrl_y, key_w, CHIP_H), (key_lbl, LOOK_VALUE, act.active_key.is_some()), StudioHit::RecordKey(act.id.clone()));
        cx += key_w + CHIP_GAP;
        let rec_hit = if recording { StudioHit::CancelRecord } else { StudioHit::RecordKey(act.id.clone()) };
        self.draw_chip(d, gpu, Rect::new(cx, ctrl_y, rec_w, CHIP_H), (rec_lbl, LOOK_BTN, recording), rec_hit);
        cx += rec_w + CHIP_GAP;
        self.draw_chip(d, gpu, Rect::new(cx, ctrl_y, unbind_w, CHIP_H), ("Unbind", LOOK_BTN, false), StudioHit::UnbindAction(act.id.clone()));

        cy = text_end.max(ctrl_y + CHIP_H) + 3.0;
        if recording {
            let (prompt, _) = self.fitted(gpu, "Press a chord · Esc cancels", LOOK_HINT, d.w - 24.0);
            self.put(&mut d.quads, &prompt, d.x + 12.0, cy, d.t.focus, 1.0);
            cy += prompt.h + 3.0;
        } else if let Some(ck) = conflict_key {
            let (note, _) = self.fitted(gpu, &format!("Conflict on {ck}"), LOOK_HINT, d.w - 24.0);
            self.put(&mut d.quads, &note, d.x + 12.0, cy, d.t.alarm, 1.0);
            cy += note.h + 3.0;
        }
        let br = Rect::new(d.x + 4.0, y, d.w - 4.0, (cy - y + 2.0).max(36.0));
        let edge = if recording { d.t.focus } else if conflict_key.is_some() { d.t.alarm } else { d.t.rule };
        let tail = d.quads.split_off(top_idx);
        self.draw_pill(d, br, d.t.cell, edge);
        d.quads.extend(tail);
        self.draw_row_marker(d, y, br.bottom(), lit);
        br.bottom()
    }

    fn draw_bar_controls(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, lit: bool, selected_bank: &str) -> f32 {
        let (mut cx, mut cy) = (d.x + 8.0, y);
        let hide_lbl = if self.actions.bar().hidden { "Hide bar: on" } else { "Hide bar: off" };
        let hw = self.text(gpu, hide_lbl, LOOK_BTN).w + CHIP_PAD;
        self.draw_chip(d, gpu, Rect::new(cx, cy, hw, CHIP_H), (hide_lbl, LOOK_BTN, self.actions.bar().hidden), StudioHit::BarToggleHidden);
        cx += hw + CHIP_GAP + 4.0;
        for &bank in BANK_NAMES {
            let bw = self.text(gpu, bank, LOOK_BTN).w + CHIP_PAD;
            if cx > d.x + 8.0 && cx + bw > d.x + d.w {
                cx = d.x + 8.0;
                cy += CHIP_H + 4.0;
            }
            self.draw_chip(d, gpu, Rect::new(cx, cy, bw, CHIP_H), (bank, LOOK_BTN, bank == selected_bank), StudioHit::BarBank(bank));
            cx += bw + CHIP_GAP;
        }
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    fn draw_bar_item_row(
        &mut self,
        d: &mut DrawCtx,
        gpu: &Gpu,
        y: f32,
        bank: (&'static str, usize, usize),
        item: (&str, bool, bool),
    ) -> f32 {
        let ((bank_name, idx, total), (id, is_hidden, lit)) = (bank, item);
        let btn_w = 24.0;
        let vis_lbl = if is_hidden { "Show" } else { "Hide" };
        let vis_w = self.text(gpu, vis_lbl, LOOK_BTN).w + CHIP_PAD;
        let ctrls_w = btn_w * 2.0 + vis_w + CHIP_GAP * 2.0;
        let title = if is_hidden { format!("{id} (hidden)") } else { id.to_string() };
        let beside = d.w - 16.0 >= ctrls_w + 120.0;
        let (txt, _) = self.fitted(gpu, &title, LOOK_VALUE, if beside { d.w - ctrls_w - 20.0 } else { d.w - 16.0 });
        let ink = if is_hidden { d.t.ink2 } else if lit { d.t.ink_bright } else { d.t.ink };
        self.put(&mut d.quads, &txt, d.x + 8.0, if beside { y + (CHIP_H - txt.h) * 0.5 } else { y }, ink, 1.0);
        let (mut cx, cy) = if beside { (d.x + d.w - ctrls_w, y) } else { (d.x + 8.0, y + txt.h + 4.0) };
        if idx > 0 {
            self.draw_chip(d, gpu, Rect::new(cx, cy, btn_w, CHIP_H), ("↑", LOOK_BTN, false), StudioHit::BarMove(bank_name, idx, -1));
        } else {
            self.draw_pill(d, Rect::new(cx, cy, btn_w, CHIP_H), d.t.cell, d.t.rule);
            let u = self.text(gpu, "↑", LOOK_BTN);
            self.put(&mut d.quads, &u, cx + (btn_w - u.w) * 0.5, cy + (CHIP_H - u.h) * 0.5, d.t.ink2, 1.0);
        }
        cx += btn_w + CHIP_GAP;
        if idx + 1 < total {
            self.draw_chip(d, gpu, Rect::new(cx, cy, btn_w, CHIP_H), ("↓", LOOK_BTN, false), StudioHit::BarMove(bank_name, idx, 1));
        } else {
            self.draw_pill(d, Rect::new(cx, cy, btn_w, CHIP_H), d.t.cell, d.t.rule);
            let dn = self.text(gpu, "↓", LOOK_BTN);
            self.put(&mut d.quads, &dn, cx + (btn_w - dn.w) * 0.5, cy + (CHIP_H - dn.h) * 0.5, d.t.ink2, 1.0);
        }
        cx += btn_w + CHIP_GAP;
        self.draw_chip(d, gpu, Rect::new(cx, cy, vis_w, CHIP_H), (vis_lbl, LOOK_BTN, is_hidden), StudioHit::BarToggleHide(id.to_string()));
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    fn draw_reset_defaults_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, lit: bool) -> f32 {
        let bw = self.text(gpu, "Reset defaults", LOOK_BTN).w + CHIP_PAD + 6.0;
        self.draw_chip(d, gpu, Rect::new(d.x + 8.0, y, bw, CHIP_H), ("Reset defaults", LOOK_BTN, false), StudioHit::ResetDefaults);
        let end = y + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }
}
