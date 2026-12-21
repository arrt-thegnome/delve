//! The two text sizes: the UI's and reading text's,
//! each 80% to 160% in steps of 10, kept in the settings file.
//!
//! - **UI size** zooms the whole window's drawing on top of its own scale
//!   (`Scene::scale` is the window's times it): the bars, cards, hub, side
//!   panel, bottom panel, menus and boxes grow with their text, so the
//!   layout (`plex.rs` and `plex/`, in logical pixels) sees a smaller window. Fewer
//!   cards fit and the overflow shows the rest; the panel's height steps
//!   (full from 1100, medium from 720 logical pixels) come sooner, so a
//!   large UI drops to the medium panel on a shorter window. A window too
//!   small to hold the size at Delve's smallest layout (560×480 logical)
//!   draws the largest whole step it holds, and the panel's screen says so.
//!   Below 100%, a window where the busiest die (or the explainer player's)
//!   would be compact (its plates one line of name over one of words), or
//!   the panel the strip, draws at 100%: those plates and keys can't hold
//!   two lines of 12 px text any smaller. Both holds go by the window
//!   alone, so moving about or opening the chat never changes the size.
//! - **Reading size** sizes reading text alone (`Look::reading`: the notes
//!   and text being written, the preview's text, the chat, the debrief, the
//!   run log), reflowed in the same boxes.
//!
//! Text never draws under 12 px at scale 1 because a size shrank it: below
//! 100%, a look is drawn at least at 12 px (or its own size at 100%, if
//! that's smaller), times the window's scale.
//!
//! Keys, anywhere, even while writing (like Ctrl+Shift+T): Ctrl+= and
//! Ctrl+- the reading size, Ctrl+Shift+= and Ctrl+Shift+- the UI size,
//! Ctrl+0 both back to 100%. The settings' two rows step the same values
//! through the same handler.

#[cfg(test)]
use winit::keyboard::Key;

use super::Scene;
use crate::settings::{SIZES, SIZE_DEFAULT};
use crate::text::Look;

/// The least text drawn at scale 1 where a size shrank it.
pub(super) const FLOOR: f32 = 12.0;

/// Which size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Ui,
    Reading,
}

impl Which {
    /// What the panel's screen calls it.
    fn word(self) -> &'static str {
        match self {
            Which::Ui => "UI",
            Which::Reading => "Reading text",
        }
    }
}

/// The size key `key` is, with these modifiers: which size and which way
/// (+1 up, -1 down), or `None` for Ctrl+0 (both back to 100%). Accepts what
/// a US layout delivers with Shift held (+ and _) and the keypad's + and -.
#[cfg(test)]
pub fn size_key(key: &Key, ctrl: bool, shift: bool, alt: bool) -> Option<Option<(Which, i32)>> {
    if !ctrl || alt {
        return None;
    }
    let Key::Character(c) = key else { return None };
    let which = if shift { Which::Ui } else { Which::Reading };
    match c.as_str() {
        "=" | "+" => Some(Some((which, 1))),
        "-" | "_" => Some(Some((which, -1))),
        "0" | ")" => Some(None),
        _ => None,
    }
}

impl Scene {
    /// `look` in physical pixels, as it's drawn: its size times the
    /// window's scale and its text size (the UI's, or reading text's), and
    /// never under `FLOOR` (times the window's scale) where a size below
    /// 100% shrank it.
    pub(super) fn px(&self, look: Look) -> Look {
        let (size, k) = if look.reading {
            let k = self.reading_k();
            (look.size * self.window_scale * k, k)
        } else {
            (look.size * self.scale, self.ui_k)
        };
        let size = if k < 1.0 { size.max(look.size.min(FLOOR) * self.window_scale) } else { size };
        Look { size, ..look }
    }

    /// `look`'s size in logical pixels, as it's drawn (`px`): its own at
    /// 100%.
    pub(super) fn logical_size(&self, look: Look) -> f32 {
        let size = self.px(look).size;
        if size == look.size * self.scale {
            look.size
        } else {
            size / self.scale
        }
    }

    /// How much taller `look`'s lines are than at 100% (logically): 1 but
    /// where the 12 px floor lifted it, so a fixed line step holds it.
    pub(super) fn line_k(&self, look: Look) -> f32 {
        let size = self.logical_size(look);
        if size == look.size {
            1.0
        } else {
            (size / look.size).max(1.0)
        }
    }

    /// `text`'s width in logical pixels at `look` as it's drawn. At 100%
    /// it's measured at the logical size, as before sizes.
    pub(super) fn measure_logical(&mut self, text: &str, look: Look) -> f32 {
        let size = self.px(look).size;
        if size == look.size * self.scale {
            self.text.measure(text, look)
        } else {
            self.text.measure(text, Look { size: size / self.scale, ..look })
        }
    }

    /// The notes' text size in physical pixels (reading text).
    pub(super) fn notes_px(&self) -> f32 {
        self.px(Look::read(super::NOTES_SIZE).for_reading()).size
    }

    /// Reading text's size as a factor.
    pub(super) fn reading_k(&self) -> f32 {
        f32::from(self.settings.reading_size) / 100.0
    }

    /// The UI size drawn, as a factor: the setting's, or (above 100%) the
    /// largest whole step the window holds at Delve's smallest layout, or
    /// (below 100%) 100% where the window wouldn't hold the smaller size
    /// (`holds_below`). By the window alone: never by the page or what's
    /// open, so moving about never changes it.
    pub(super) fn ui_fit(&self) -> f32 {
        let want = f32::from(self.settings.ui_size) / 100.0;
        if want < 1.0 {
            return if self.holds_below(want) { want } else { 1.0 };
        }
        if want == 1.0 {
            return want;
        }
        let holds = (self.size.0 / (self.window_scale * crate::plex::MIN_W)).min(self.size.1 / (self.window_scale * crate::plex::MIN_H));
        let step = (holds * 10.0 + 1e-3).floor() / 10.0;
        want.min(step).max(1.0)
    }

    /// The window holds a UI size `k` under 100%: at that zoom the busiest
    /// die (parents, jumps, many children and siblings) with the chat open,
    /// and the explainer player's die, are full size, and the panel isn't
    /// the strip. Compact plates and the strip's keys can't hold two lines
    /// of 12 px words any smaller.
    fn holds_below(&self, k: f32) -> bool {
        let s = self.window_scale * k;
        let (w, h) = (self.size.0 / s, self.size.1 / s);
        if crate::plex::PanelSize::of(h) == crate::plex::PanelSize::Strip {
            return false;
        }
        let busiest = crate::plex::Counts { parents: 3, jumps: 6, children: 12, siblings: 12, hub_lines: crate::plex::HUB_LINES, ..crate::plex::Counts::default() };
        let die = crate::plex::layout_with(w, h, busiest, 300.0, [0; 4], 200.0, false, crate::plex::CHAT_MIN);
        let player = crate::plex::layout_player(w, h, busiest, 300.0, [0; 4], false);
        !die.compact && !player.compact
    }

    /// The UI size the window draws now, in percent (under the setting
    /// where the window can't hold it).
    pub fn ui_shown(&self) -> u16 {
        (self.ui_k * 100.0).round() as u16
    }

    /// One size's value, in percent.
    pub fn text_size(&self, which: Which) -> u16 {
        match which {
            Which::Ui => self.settings.ui_size,
            Which::Reading => self.settings.reading_size,
        }
    }

    /// A size key (Ctrl+=, Ctrl+-, Ctrl+Shift+= or Ctrl+Shift+-): one step
    /// up or down; at the end of the range nothing changes and the panel's
    /// screen says so.
    pub fn step_text_size(&mut self, which: Which, by: i32) {
        let at = SIZES.iter().position(|v| *v == self.text_size(which)).unwrap_or(2) as i32;
        let next = at + by;
        if next < 0 || next >= SIZES.len() as i32 {
            let (end, value) = if next < 0 { ("smallest", SIZES[0]) } else { ("largest", SIZES[SIZES.len() - 1]) };
            let verb = if which == Which::Ui { "UI is" } else { "Reading text is" };
            self.say(format!("{verb} at its {end}, {value}%"), false);
            return;
        }
        self.set_text_size(which, SIZES[next as usize]);
    }

    /// One size set to `value` percent (a key, or the settings' row): drawn
    /// at once, kept at once, and said.
    pub fn set_text_size(&mut self, which: Which, value: u16) {
        if !SIZES.contains(&value) || self.text_size(which) == value {
            return;
        }
        match which {
            Which::Ui => self.settings.ui_size = value,
            Which::Reading => self.settings.reading_size = value,
        }
        self.apply_sizes();
        let mut word = format!("{} {value}%", which.word());
        if which == Which::Ui && self.ui_shown() != value {
            word.push_str(&format!(" (this window holds {}%)", self.ui_shown()));
        }
        self.keep_settings_still(&word, true);
    }

    /// Ctrl+0: both sizes back to 100%.
    pub fn reset_text_sizes(&mut self) {
        if self.settings.ui_size == SIZE_DEFAULT && self.settings.reading_size == SIZE_DEFAULT {
            self.say("UI and reading text are at 100%".into(), false);
            return;
        }
        self.settings.ui_size = SIZE_DEFAULT;
        self.settings.reading_size = SIZE_DEFAULT;
        self.apply_sizes();
        self.keep_settings_still("UI and reading text back to 100%", true);
    }

    /// Draws at the sizes the settings say: the scale again, every text
    /// picture and wrap made afresh, the layout again, and text being
    /// written laid out at the new size with its cursor kept in view. Call
    /// after the settings change by hand (the window, a shot).
    pub fn apply_sizes(&mut self) {
        // (`relayout` sets the scale.)
        self.forget_drawn();
        self.relayout();
        if self.edit.is_some() {
            let (_, width) = self.body_column();
            let (size, s) = self.on_notes_window(|scene| (scene.notes_px(), scene.scale));
            if let Some(edit) = self.edit.as_mut() {
                edit.fit(&mut self.text, size, width * s);
            }
            self.edit_follow();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use winit::keyboard::{Key, NamedKey};

    use super::*;

    fn library(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("sizes-{name}"));
        std::fs::create_dir_all(dir.join("thoughts")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        std::fs::write(dir.join("thoughts/topic.md"), "---\nparents: [library]\n---\n# Topic\n\nText.\n").unwrap();
        dir
    }

    fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = library(name);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.settings_file = dir.join("state/settings");
        scene.pulse_file = dir.join("state/pulse");
        scene.resize(1440.0, 900.0, 1.0);
        scene.go("topic", Instant::now(), false);
        (scene, dir)
    }

    fn said(scene: &Scene) -> String {
        scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
    }

    #[test]
    fn the_keys_are_read_as_us_keyboards_send_them() {
        let c = |s: &str| Key::Character(s.into());
        assert_eq!(size_key(&c("="), true, false, false), Some(Some((Which::Reading, 1))));
        assert_eq!(size_key(&c("+"), true, false, false), Some(Some((Which::Reading, 1))), "keypad +");
        assert_eq!(size_key(&c("-"), true, false, false), Some(Some((Which::Reading, -1))));
        assert_eq!(size_key(&c("+"), true, true, false), Some(Some((Which::Ui, 1))), "Ctrl+Shift+= on US");
        assert_eq!(size_key(&c("="), true, true, false), Some(Some((Which::Ui, 1))));
        assert_eq!(size_key(&c("_"), true, true, false), Some(Some((Which::Ui, -1))), "Ctrl+Shift+- on US");
        assert_eq!(size_key(&c("-"), true, true, false), Some(Some((Which::Ui, -1))));
        assert_eq!(size_key(&c("0"), true, false, false), Some(None));
        // Not without Ctrl (- and = climb the scale bar), nor with Alt.
        assert_eq!(size_key(&c("-"), false, false, false), None);
        assert_eq!(size_key(&c("="), true, false, true), None);
        assert_eq!(size_key(&Key::Named(NamedKey::Enter), true, false, false), None);
    }

    #[test]
    fn at_100_everything_is_drawn_as_before() {
        let (scene, dir) = scene("same");
        for look in [Look::read(15.0), Look::data(11.5), Look::read(14.5).for_reading(), Look::display(23.0).bold()] {
            assert_eq!(scene.px(look).size, look.size, "{look:?}");
            assert_eq!(scene.logical_size(look), look.size);
        }
        assert_eq!(scene.scale, 1.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_keys_step_by_ten_and_say_so_and_stop_at_the_ends() {
        let (mut scene, dir) = scene("keys");
        scene.step_text_size(Which::Reading, 1);
        assert_eq!(scene.settings.reading_size, 110);
        assert_eq!(said(&scene), "Reading text 110%");
        assert_eq!(crate::settings::read(&scene.settings_file, &scene.pulse_file).reading_size, 110, "kept at once");
        for _ in 0..10 {
            scene.step_text_size(Which::Reading, 1);
        }
        assert_eq!(scene.settings.reading_size, 160);
        assert_eq!(said(&scene), "Reading text is at its largest, 160%");
        scene.step_text_size(Which::Ui, 1);
        assert_eq!((scene.settings.ui_size, said(&scene)), (110, "UI 110%".to_string()));
        assert!((scene.scale - 1.1).abs() < 1e-6, "the UI zooms the window's scale");
        for _ in 0..5 {
            scene.step_text_size(Which::Ui, -1);
        }
        assert_eq!(scene.settings.ui_size, 80);
        assert_eq!(said(&scene), "UI is at its smallest, 80%");
        scene.reset_text_sizes();
        assert_eq!((scene.settings.ui_size, scene.settings.reading_size, scene.scale), (100, 100, 1.0));
        assert_eq!(said(&scene), "UI and reading text back to 100%");
        scene.reset_text_sizes();
        assert_eq!(said(&scene), "UI and reading text are at 100%");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_text_takes_the_reading_size_and_the_rest_the_ui_size() {
        let (mut scene, dir) = scene("which");
        scene.set_text_size(Which::Reading, 160);
        assert_eq!(scene.px(Look::read(15.0)).size, 15.0, "UI text stays");
        assert!((scene.px(Look::read(15.0).for_reading()).size - 24.0).abs() < 1e-4);
        scene.set_text_size(Which::Ui, 150);
        assert!((scene.px(Look::read(14.0)).size - 21.0).abs() < 1e-4);
        assert!((scene.px(Look::read(15.0).for_reading()).size - 24.0).abs() < 1e-4, "reading text doesn't follow the UI");
        assert!((scene.logical_size(Look::read(15.0).for_reading()) - 16.0).abs() < 1e-4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_shrinks_under_12_px() {
        let (mut scene, dir) = scene("floor");
        scene.set_text_size(Which::Ui, 80);
        scene.set_text_size(Which::Reading, 80);
        assert_eq!(scene.px(Look::data(12.0)).size, 12.0);
        assert_eq!(scene.px(Look::read(14.0)).size, 12.0, "11.2 is lifted to 12");
        assert!((scene.px(Look::display(23.0)).size - 18.4).abs() < 1e-4, "above the floor it shrinks");
        assert_eq!(scene.px(Look::read(14.5).for_reading()).size, 12.0);
        assert_eq!(scene.px(Look::data(11.5)).size, 11.5, "a look under 12 at 100% stays its own size, never smaller");
        // At scale 2 the floor is 24 physical pixels.
        scene.resize(2880.0, 1800.0, 2.0);
        assert_eq!(scene.px(Look::read(14.0)).size, 24.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_window_too_small_for_the_ui_size_draws_what_it_holds() {
        let (mut scene, dir) = scene("small");
        scene.resize(560.0, 480.0, 1.0);
        scene.set_text_size(Which::Ui, 160);
        assert_eq!((scene.settings.ui_size, scene.ui_shown()), (160, 100));
        assert_eq!(said(&scene), "UI 160% (this window holds 100%)");
        // 1440×700 holds 700 / 480: 140%.
        scene.resize(1440.0, 700.0, 1.0);
        assert_eq!(scene.ui_shown(), 140);
        let (w, h) = scene.logical();
        assert!(w >= crate::plex::MIN_W && h >= crate::plex::MIN_H, "{w}×{h}");
        scene.resize(2560.0, 1400.0, 1.0);
        assert_eq!(scene.ui_shown(), 160);
        // Below 100%, a compact die is held at 100% (its plates can't hold
        // 12 px words any smaller); a roomy window shrinks.
        for i in 0..12 {
            std::fs::write(dir.join(format!("thoughts/kid-{i}.md")), format!("---\nparents: [topic]\n---\n# A child with a long name, number {i}\n\nText.\n")).unwrap();
        }
        scene.reload();
        scene.set_text_size(Which::Ui, 80);
        assert_eq!(scene.ui_shown(), 80);
        scene.resize(560.0, 480.0, 1.0);
        assert!(scene.layout.compact);
        assert_eq!((scene.ui_shown(), scene.scale), (100, 1.0));
        // The hold goes by the window alone: opening the chat (more room
        // for the notes, so a die more likely compact) never changes it.
        for (w, h) in [(560.0, 480.0), (1440.0, 700.0), (1440.0, 900.0), (900.0, 1100.0), (2560.0, 1400.0)] {
            scene.resize(w, h, 1.0);
            let shut = scene.ui_shown();
            scene.toggle_chat();
            assert_eq!(scene.ui_shown(), shut, "{w}×{h} with the chat open");
            scene.toggle_chat();
            assert_eq!(scene.ui_shown(), shut, "{w}×{h} with the chat shut");
        }
        // A resize that changes the zoom forgets the text drawn at the old
        // one (a 12 px word keeps its size across it); one that doesn't keeps it.
        scene.resize(2560.0, 1400.0, 1.0);
        assert_eq!(scene.ui_shown(), 80);
        let key = super::super::TextKey { text: "word".into(), face: crate::text::Face::Data, size: 12, bold: false, italic: false };
        scene.fits.insert((key, 1), (String::new(), true));
        scene.resize(2400.0, 1400.0, 1.0);
        assert!(!scene.fits.is_empty(), "same zoom: kept");
        scene.resize(560.0, 480.0, 1.0);
        assert_eq!(scene.ui_shown(), 100);
        assert!(scene.fits.is_empty(), "new zoom: forgotten");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
