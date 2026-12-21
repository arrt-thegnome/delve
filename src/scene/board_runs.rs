//! A run's card on the board: Keep all and Put back all, and the records
//! the cards show.

use super::*;

impl Scene {
    /// Keep all, from a run's card: confirms what that run proposed. The
    /// record is read fresh here, never a cached one, so a page changed
    /// since the board last looked is seen as changed.
    /// Not for the run under review while another page is previewed.
    pub fn keep_run(&mut self, run: &str) {
        if let Some(why) = self.preview_refused().filter(|_| self.debrief_is_of(run)) {
            return self.say(why, false);
        }
        let record = match self.board.agents.record(run) {
            Ok(record) => record,
            Err(error) => return self.say(error, true),
        };
        let result = write::keep_run(&self.dir.clone(), &self.graph, &record);
        if self.done(result) {
            self.refresh_records();
        }
    }

    /// Put back all, from a run's card: takes out what that run added. The
    /// record is read fresh, as for keep.
    pub fn put_back_run(&mut self, run: &str, now: Instant) {
        if let Some(why) = self.preview_refused().filter(|_| self.debrief_is_of(run)) {
            return self.say(why, false);
        }
        let record = match self.board.agents.record(run) {
            Ok(record) => record,
            Err(error) => return self.say(error, true),
        };
        // The page you're on may be one it made: note it now, since the
        // reload after writing sends a missing focus to the root.
        let was_on = self.focus.clone();
        let standing_on_its_page = record.pages.contains(&was_on);
        let result = write::put_back_run(&self.dir.clone(), &self.graph, &record);
        if self.done(result) {
            self.refresh_records();
            if standing_on_its_page && !self.graph.thoughts.contains_key(&was_on) {
                self.back(now);
            }
        }
    }

    /// Reads the records of the runs on the board (Expand and Ask), for
    /// their cards. Call after polling the agents.
    pub fn refresh_records(&mut self) {
        let runs: Vec<String> = self.board.agents.cards.iter().take(3).filter(|c| c.mode != agents::RunMode::Free).map(|c| c.id.clone()).collect();
        self.board.records.retain(|id, _| runs.contains(id));
        for run in runs {
            if let Ok(record) = self.board.agents.record(&run) {
                self.board.records.insert(run, record);
            }
        }
    }
}
