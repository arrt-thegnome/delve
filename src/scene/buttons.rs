//! The buttons drawn on the board, the desk and the top bar: which one is
//! under a point, and what each does.

use super::*;

impl Scene {
    /// The button under a point, drawn last frame (the last drawn is on top).
    pub(super) fn button_at(&self, x: f32, y: f32) -> Option<Button> {
        self.buttons.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, b)| b.clone())
    }

    /// What a button does.
    pub(super) fn press(&mut self, button: Button, now: Instant) {
        // The settings pane has the keys: no box opens behind it.
        if matches!(button, Button::Lens | Button::Review | Button::Runs) && self.side_pane_refuses(side_pane::Behind::Box) {
            return;
        }
        match button {
            Button::Card(id) => self.card_clicked(&id, now),
            Button::Close(id) => {
                let running = self.board.agents.cards.iter().any(|c| c.id == id && c.state == State::Running);
                if running && self.board.agents.is_outside(&id) {
                    self.board.agents.stop(&id);
                    self.say("Ended this run in Delve. The agent outside Delve keeps going until its own session stops".into(), false);
                } else if running {
                    self.board.agents.stop(&id);
                    self.say("Stopped the agent. What it already proposed stays".into(), false);
                } else {
                    self.board.agents.dismiss(&id);
                    self.board.records.remove(&id);
                    // Its debrief goes with it (the run log keeps the run).
                    if self.debrief_is_of(&id) {
                        self.close_debrief();
                    }
                    self.refresh_runs();
                }
                self.relayout();
            }
            Button::Keep(id) => self.keep_run(&id),
            Button::PutBack(id) => self.put_back_run(&id, now),
            Button::Label(label) => self.set_selected_label(label),
            Button::Stance(stance) => self.set_selected_stance(stance),
            Button::Lens => self.start_lens(),
            Button::LetGo => self.let_go(),
            Button::Review => self.start_review(),
            Button::Runs => self.toggle_run_log(),
            Button::Line => self.press_line_switch(),
            // The cost readout: its detail on the panel's screen.
            Button::Cost => {
                if let Some((_, detail)) = self.cost_readout() {
                    self.say(detail, false);
                }
            }
            Button::Out => self.back(now),
            Button::Ancestor(at) => self.up_to(at, now),
            Button::Up => self.level_up(now),
            Button::Down => self.level_down(now),
            Button::ChatModel => self.open_picker(Picking::Chat),
            Button::BoxModel => {
                if let Some(picking) = self.box_picking() {
                    self.open_picker(picking);
                }
            }
            Button::AddRole(role) => self.set_add_role(role),
            Button::Pick(row) => self.picker_choose(Some(row)),
            Button::ChatStop => {
                self.chat_stop();
            }
            Button::Setting(row, value) => self.settings_pick(row, value),
            Button::Player(hit) => self.player_click(hit, now),
            Button::HealthRow(row) => self.health_click_row(row, now),
            Button::BoardFold => self.toggle_board_fold(),
            Button::DebriefReturn => self.debrief_return(now),
            Button::DebriefDecide(choice) => self.debrief_decide(choice, now),
            Button::DebriefStop(at) => self.debrief_go_stop(at, now),
            Button::DebriefPage(id) => self.debrief_go_page(&id, now),
            Button::DebriefView(page) => self.debrief_view(page),
            Button::DebriefSummary => self.debrief_go_stop(0, now),
            Button::DebriefClose => self.close_debrief(),
            Button::DebriefList => self.debrief_list_toggle(),
            Button::MapView(view) => self.open_map_view(view, now),
            Button::ToggleDeck => self.set_deck_expanded(!self.deck_expanded()),
            Button::StatusScreen => self.toggle_status_popover(),
            Button::Library => self.board.want_library_hub = true,
            Button::HomeUtil(util) => self.home_strip_press(util, now),
        }
    }

    /// Takes a queued request to open the Library Hub (from clicking the top-bar chip).
    pub fn take_library_hub(&mut self) -> bool {
        std::mem::take(&mut self.board.want_library_hub)
    }
}
