//! `shot --sides`: the Sides view opened for a shot (moved out of
//! `sides.rs`, 7.6b-3b, to keep it under 400 lines).

use super::*;

impl Scene {
    /// `shot --sides WHAT`: the view open on the centre: `open`,
    /// `crux:N` (that crux chosen, 1-based) or `end` (scrolled to the end).
    pub fn shot_sides(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if what == "refused" {
            self.toggle_sides(now);
            return if self.sides_view().is_some() { Err("--sides refused: the view opened".into()) } else { Ok(()) };
        }
        if let Some(why) = self.sides_refusal() {
            return Err(format!("--sides: {why} ({})", self.focus));
        }
        self.toggle_sides(now);
        match what.split_once(':') {
            None if what == "open" => {}
            None if what == "end" => {
                self.sides_choose_row(isize::MAX / 2);
                self.sides_layout();
            }
            Some(("crux", n)) => {
                // `crux:N:M`: and its Mth card (← → order) chosen.
                let (n, card) = n.split_once(':').map_or((n, "0"), |(n, m)| (n, m));
                let (Ok(n), Ok(card)) = (n.parse::<usize>(), card.parse::<isize>()) else { return Err(format!("--sides crux:N[:M] takes numbers, not '{what}'")) };
                let have = self.sides_view().map_or(0, |v| v.data.cruxes.len());
                if n == 0 || n > have {
                    return Err(format!("--sides crux:{n}: the question has {have} cruxes"));
                }
                self.sides_choose_row(n as isize - 1);
                if card > 0 {
                    self.sides_choose_card(card);
                }
            }
            _ => return Err(format!("--sides takes open, crux:N[:M], end or refused, not '{what}'")),
        }
        Ok(())
    }
}
