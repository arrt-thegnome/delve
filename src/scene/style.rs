//! The window's style: which look draws it
//! (`looks/`), switched with Ctrl+Shift+S or the settings' Style row, and
//! its palette, switched with Ctrl+Shift+T where the look has two. One
//! style for now (Nov 30 2026): Silicon rig, and Ctrl+Shift+S says so.
//!
//! The style is kept in the settings file, the palette in its own. A style
//! that isn't built yet draws Silicon rig, and the strip says so. A dark-only
//! style draws dark whatever palette is kept, and Ctrl+Shift+T on it says
//! so and changes nothing (the kept palette stays for the styles that
//! have it).

use std::collections::HashMap;
use std::rc::Rc;

use super::Scene;
use crate::gpu::Gpu;
use crate::looks::{self, Ctx, Look, Style};
use crate::theme::Palette;

impl Scene {
    /// The look drawing the window now.
    pub fn look(&self) -> &'static dyn Look {
        #[cfg(test)]
        if let Some(look) = self.look_override {
            return look;
        }
        looks::shown(self.settings.style)
    }

    /// What every part draws with now.
    pub(super) fn ctx(&self) -> Ctx {
        Ctx { t: self.theme.clone(), s: self.scale, textures: self.textures.clone() }
    }

    /// A label's words (written in capitals) as the look sets labels:
    /// capitals, or sentence case (`Look::label_words`).
    pub(super) fn label(&self, words: &str) -> String {
        if self.look().label_words().sentence { looks::sentence_case(words) } else { words.to_string() }
    }

    /// An engraved heading's words (written in capitals): as `label`, but
    /// kept in capitals where the look engraves its headings
    /// (`Look::engraved_headings`).
    pub(super) fn heading_label(&self, words: &str) -> String {
        if self.look().engraved_headings() { words.to_string() } else { self.label(words) }
    }

    /// A page title inside a label: in capitals with them, else its own case.
    pub(super) fn label_title(&self, title: &str) -> String {
        if self.look().label_words().sentence { title.to_string() } else { title.to_uppercase() }
    }

    /// A heading's or eyebrow's ink on the dark grounds: the look's, or
    /// `ink2`.
    pub(super) fn label_colour(&self) -> crate::theme::Rgb {
        self.look().label_words().ink.unwrap_or(self.theme.ink2)
    }

    /// `face` as the look sets labels (reading face and/or italic where it says).
    pub(super) fn label_face(&self, face: crate::text::Look) -> crate::text::Look {
        let face_kind = if self.look().label_words_read() && face.face == crate::text::Face::Data { crate::text::Face::Read } else { face.face };
        crate::text::Look { face: face_kind, italic: face.italic || self.look().label_words().italic, ..face }
    }

    /// Takes the chosen style's look and the kept theme (`settings.theme`,
    /// or its light/dark pair when that's the kept palette; `themes.rs`):
    /// its colours, effects and fonts. A theme name no theme has falls back
    /// to the active look's built-in theme, and Just changed says so. Call
    /// after the settings change by hand (the window, a shot).
    pub fn apply_style(&mut self) {
        let look = self.look();
        let (theme, warning) = self.themes.pick(self.settings.theme, self.palette);
        // Use the picked theme when it belongs to the active look; otherwise
        // (e.g. after cycling Style, or with a test look override) fall back
        // to the look's own palette.
        let own = theme.look == look.style();
        #[cfg(test)]
        let own = own && self.look_override.is_none();
        self.theme = if own { theme } else { looks::theme_of(look, self.palette) };
        if let Some(connectors) = self.settings.connectors.override_connectors() {
            self.theme.shape.connectors = connectors;
        }
        let fonts = self.theme.fonts;
        if self.look_shown != Some(look.style()) || self.fonts_shown != Some(fonts) {
            self.look_shown = Some(look.style());
            self.fonts_shown = Some(fonts);
            self.text.set_faces(&fonts);
            self.forget_drawn();
            // The hub's and heading's sizes were measured in the old faces.
            // (Text being written keeps its face until it's opened again.)
            self.relayout();
        }
        // The notes are drawn in the old colours.
        self.notes = None;
        self.side_pane_theme_changed();
        if let Some(mut warning) = warning {
            if self.theme.name != crate::themes::DEFAULT {
                let tail = format!(": showing {}", crate::themes::DEFAULT);
                if let Some(prefix) = warning.strip_suffix(&tail) {
                    warning = format!("{prefix}: showing {}", self.theme.name);
                }
            }
            self.say(warning, true);
        }
    }

    /// The settings' Theme row: `name` from now on, kept, drawn in its own
    /// palette (the palette file follows, so Ctrl+Shift+T goes on from it).
    pub fn pick_theme(&mut self, name: &str) {
        // A test's scene keeps its palette beside its own settings file,
        // never in the user's.
        #[cfg(test)]
        let file = self.settings_file.with_file_name("palette");
        #[cfg(not(test))]
        let file = crate::theme::state_file();
        self.pick_theme_in(name, &file);
    }

    pub(super) fn pick_theme_in(&mut self, name: &str, palette_file: &std::path::Path) {
        let Some(Ok(theme)) = self.themes.get(name).map(|e| e.theme.clone()) else {
            self.say(format!("Theme {name} can't be drawn: delve theme check its file"), true);
            return;
        };
        self.settings.theme = crate::themes::intern(name);
        // Living Garden keeps its garden with a Default theme.
        self.settings.style = self.settings.style.with_theme_of(theme.look);
        let mut problem = None;
        if theme.palette != self.palette {
            self.palette = theme.palette;
            problem = crate::theme::write_palette(palette_file, theme.palette).err();
        }
        self.apply_style();
        let failing = self.contrast_said(name);
        let word = format!("Theme: {name}{failing}");
        // Kept in the settings either way; both problems said together.
        let saved = self.save_settings().err();
        let problems: Vec<String> = problem.into_iter().chain(saved).collect();
        if problems.is_empty() {
            // A failing pair is a warning, as on reload and at open.
            self.say(word, !failing.is_empty());
        } else {
            self.say(format!("{word}, but {}", problems.join("; ")), true);
        }
    }

    /// " · contrast fails: led on glass: 3.1:1, needs 4.5 (+N more: the
    /// Theme row)" for a theme failing contrast; empty when it passes.
    fn contrast_said(&self, name: &str) -> String {
        let pairs = self.themes.get(name).map(|e| e.contrast.clone()).unwrap_or_default();
        match pairs.split_first() {
            None => String::new(),
            Some((first, [])) => format!(" · contrast fails: {first}"),
            Some((first, rest)) => format!(" · contrast fails: {first} (+{} more: the Theme row)", rest.len()),
        }
    }

    /// Reads the user's theme folder (`themes::user_dir`, or `dir`), and from
    /// now on (`watch`) notices a theme file saved there.
    pub fn load_user_themes(&mut self, dir: &std::path::Path, watch: bool) {
        self.themes = crate::themes::Registry::with_dir(dir);
        if watch {
            self.theme_watch = Some(crate::themes::Watch::new(dir.to_path_buf()));
        }
        self.apply_style();
        // A theme file that didn't load, said once as the window opens (the
        // Theme row lists them all).
        if let Some(first) = self.themes.all_problems().into_iter().find(|p| p.error) {
            self.say(format!("Theme file {first}: not loaded (the settings' Theme row)"), true);
        } else {
            // The kept theme failing contrast, said once too.
            let name = self.theme.name;
            let failing = self.contrast_said(name);
            if !failing.is_empty() {
                self.say(format!("Theme {name}{failing}"), true);
            }
        }
    }

    /// About once a second (the window): a theme file saved, added or
    /// removed is read again and the window redrawn in it. A file that
    /// doesn't read keeps the last good theme, and Just changed says why,
    /// with the line. True when something changed.
    pub fn poll_themes(&mut self, now: std::time::Instant) -> bool {
        let Some(watch) = self.theme_watch.as_mut() else { return false };
        if watch.next.is_some_and(|at| now < at) {
            return false;
        }
        watch.next = Some(now + crate::themes::WATCH_EVERY);
        if !watch.changed() {
            return false;
        }
        let dir = watch.dir.clone();
        let before = (self.theme.clone(), self.themes.all_problems());
        self.themes = self.themes.reloaded(&dir);
        // Says so itself when the kept theme can't be drawn now (its file
        // removed): showing the active look's built-in theme.
        self.apply_style();
        let fell_back = self.themes.pick(self.settings.theme, self.palette).1.is_some();
        let now = self.themes.all_problems();
        let problems: Vec<String> = now.iter().filter(|p| !before.1.contains(p)).map(|p| p.to_string()).collect();
        if let Some(first) = problems.first() {
            let error = now.iter().any(|p| p.error && p.to_string() == *first);
            let more = if problems.len() > 1 { format!(" (+{} more: the Theme row)", problems.len() - 1) } else { String::new() };
            let kept = if error { " · kept the last good one" } else { "" };
            self.say(format!("Theme file {first}{kept}{more}"), true);
        } else if self.theme != before.0 && !fell_back {
            let tail = self.contrast_said(self.theme.name);
            self.say(format!("Theme {} reloaded{tail}", self.theme.name), !tail.is_empty());
        }
        // Drawn again in the new colours.
        self.forget_drawn();
        true
    }

    /// When the window should next look at the theme folder.
    pub fn theme_check_at(&self) -> Option<std::time::Instant> {
        self.theme_watch.as_ref().and_then(|w| w.next)
    }

    /// Text and pictures drawn in the old look's fonts and pattern (or at
    /// the old text sizes, `sizes.rs`).
    pub(super) fn forget_drawn(&mut self) {
        self.cache.clear();
        // Both windows' text: the page window's, and whichever one
        // `on_page` or `off_page` holds aside right now.
        self.forget_page_text();
        self.fits.clear();
        self.notes = None;
        self.edit_mouse.clear_cache();
        self.preview.cache = None;
        self.preview.kid_need = None;
        self.fill = None;
        // The run log's wrapped rows (`runlog.rs`).
        self.run_log_restyle();
        // The chat's and a debrief's (`side_pane.rs`).
        self.side_pane_restyle();
    }

    /// `delve shot --palette`: the shown look in `palette`.
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette;
        self.apply_style();
    }

    /// Ctrl+Shift+T: the other palette, kept for next time. A look with
    /// only one says so and changes nothing.
    pub fn toggle_palette(&mut self) {
        #[cfg(test)]
        let file = self.settings_file.with_file_name("palette");
        #[cfg(not(test))]
        let file = crate::theme::state_file();
        self.toggle_palette_in(&file);
    }

    fn toggle_palette_in(&mut self, file: &std::path::Path) {
        let look = self.look();
        if look.palette(Palette::Dark).is_none() || look.palette(Palette::Light).is_none() {
            let only = if look.palette(Palette::Light).is_some() { "light" } else { "dark" };
            self.say(format!("{} is {only} only: Ctrl+Shift+T changes nothing", look.style().name()), false);
            return;
        }
        // Within the shown theme's pair (`themes.rs`): a theme with none
        // changes nothing, and says so.
        #[cfg(test)]
        let themed = self.look_override.is_none();
        #[cfg(not(test))]
        let themed = true;
        let pair = self.themes.pair_of(self.theme.name).and_then(|e| e.theme.as_ref().ok()).map(|t| t.palette);
        if themed && pair.is_none_or(|p| p == self.theme.palette) {
            self.say("This theme has no light/dark pair".into(), false);
            return;
        }
        // The pair's palette, kept in the palette file as before.
        let (next, problem) = match pair.filter(|_| themed) {
            Some(next) => (next, crate::theme::write_palette(file, next).err()),
            None => crate::theme::toggle_in(file, self.palette),
        };
        self.palette = next;
        self.apply_style();
        if let Some(problem) = problem {
            self.say(format!("Switched colours, but {problem}"), true);
        }
    }

    /// Ctrl+Shift+S: the next style, going round, kept for next time. With
    /// one style (Nov 30 2026) it changes nothing and says so.
    pub fn cycle_style(&mut self) {
        let next = self.settings.style.next();
        if next == self.settings.style {
            self.say(looks::ONE_STYLE.to_string(), false);
            return;
        }
        self.set_style(next);
    }

    /// `style` from now on (Ctrl+Shift+S, the settings' Style row), kept.
    /// The strip says what changed, or that it isn't built yet.
    pub fn set_style(&mut self, style: Style) {
        self.settings.style = style;
        self.apply_style();
        self.ripples.clear();
        // A style isn't motion: no "nothing moves" with animations off.
        self.keep_settings_still(&looks::chosen_words(style), true);
    }

    /// The settings' Connectors row: follow the theme, or force curved or
    /// orthogonal connectors, kept for next time.
    pub fn set_connectors(&mut self, connectors: crate::settings::ConnectorsSetting) {
        self.settings.connectors = connectors;
        self.apply_style();
        let word = match connectors {
            crate::settings::ConnectorsSetting::Theme => "Connectors: follow theme",
            crate::settings::ConnectorsSetting::Curved => "Connectors: curved",
            crate::settings::ConnectorsSetting::Orthogonal => "Connectors: orthogonal",
        };
        self.keep_settings_still(word, true);
    }

    /// Puts the shown look's textures on the GPU, once per look and theme:
    /// the theme's own PNG where it names one (`[textures]`), else the
    /// look's. A theme's file that can't be read keeps the look's, and the
    /// strip says why.
    pub(super) fn load_textures(&mut self, gpu: &Gpu) {
        let look = self.look();
        let key = (look.style(), self.theme.textures);
        if self.textures_of == Some(key) {
            return;
        }
        let mut loaded = HashMap::new();
        for file in look.textures() {
            let own = self.theme.textures.iter().find(|(name, _)| *name == file.name).map(|(_, path)| *path);
            let theirs = own.map(|path| std::fs::read(path).map_err(|e| format!("can't read {path}: {e}")).and_then(|png| looks::decode(&png)));
            let bitmap = match theirs {
                Some(Ok(bitmap)) => Ok(bitmap),
                Some(Err(why)) => {
                    self.say(format!("Theme {}: the texture {} {why}; using the look's", self.theme.name, file.name), true);
                    looks::decode(file.png)
                }
                None => looks::decode(file.png),
            };
            match bitmap {
                Ok(bitmap) => {
                    loaded.insert(file.name, gpu.tile(&bitmap));
                }
                // A bundled file; its test decodes it, so this is a bug.
                Err(why) => eprintln!("delve: the texture {} can't be read: {why}", file.name),
            }
        }
        self.textures = Rc::new(loaded);
        self.textures_of = Some(key);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::settings::Settings;
    use crate::theme::Theme;

    fn library(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("style-{name}"));
        std::fs::create_dir_all(dir.join("thoughts")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        std::fs::write(dir.join("thoughts/topic.md"), "---\nparents: [library]\n---\n# Topic\n\nText.\n").unwrap();
        dir
    }

    fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = library(name);
        let mut scene = Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.settings_file = dir.join("state/settings");
        scene.pulse_file = dir.join("state/pulse");
        scene.palette = Palette::Dark;
        scene.apply_style();
        scene.resize(1440.0, 900.0, 1.0);
        scene.go("topic", Instant::now(), false);
        (scene, dir)
    }

    fn kept(scene: &Scene) -> Settings {
        crate::settings::read(&scene.settings_file, &scene.pulse_file)
    }

    fn strip(scene: &Scene) -> String {
        scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
    }

    /// Dec 6 2026: with Default and Silicon rig installed, Ctrl+Shift+S cycles
    /// between them and saves the choice.
    #[test]
    fn ctrl_shift_s_cycles_between_installed_styles() {
        let (mut scene, dir) = scene("cycle-style");
        assert_eq!(scene.settings.style, Style::Default, "the default");
        scene.cycle_style();
        assert_eq!(scene.settings.style, Style::SiliconRig, "cycled to Silicon rig");
        assert_eq!(kept(&scene).style, Style::SiliconRig, "and saved to the file");
        assert_eq!(scene.look().style(), Style::SiliconRig);
        assert_eq!(strip(&scene), "Style: Silicon rig");
        scene.cycle_style();
        assert_eq!(scene.settings.style, Style::LivingGarden, "then Living Garden");
        assert_eq!(kept(&scene).style, Style::LivingGarden);
        assert_eq!(scene.look().style(), Style::Default, "drawn in the Default look");
        scene.cycle_style();
        assert_eq!(scene.settings.style, Style::Default, "and back round");
        assert_eq!(kept(&scene).style, Style::Default);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_motion_off_a_style_change_says_only_what_changed() {
        let (mut scene, dir) = scene("still");
        scene.motion = false;
        scene.set_style(Style::SiliconRig);
        assert_eq!(strip(&scene), "Style: Silicon rig", "a style isn't motion");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stand-in dark-only look (its own bench, so the test sees it drawn).
    struct DarkOnly;
    impl Look for DarkOnly {
        fn style(&self) -> Style {
            Style::SiliconRig
        }
        fn palette(&self, palette: Palette) -> Option<Theme> {
            (palette == Palette::Dark).then(|| Theme { bench: [9, 9, 9], ..Theme::dark() })
        }
    }

    #[test]
    fn a_dark_only_style_refuses_ctrl_shift_t() {
        let (mut scene, dir) = scene("dark-only");
        let file = dir.join("state/palette");
        // Light kept from Silicon rig; the dark-only look draws dark anyway.
        scene.toggle_palette_in(&file);
        assert_eq!(scene.palette, Palette::Light);
        let light = scene.theme.clone();
        scene.look_override = Some(&DarkOnly);
        scene.apply_style();
        assert_eq!((scene.theme.palette, scene.theme.bench), (Palette::Dark, [9, 9, 9]));
        scene.toggle_palette_in(&file);
        assert_eq!(strip(&scene), "Silicon rig is dark only: Ctrl+Shift+T changes nothing");
        assert_eq!(scene.palette, Palette::Light, "the kept palette stays");
        assert_eq!(crate::theme::read_palette(&file), Palette::Light, "and so does its file");
        assert_eq!(scene.theme.bench, [9, 9, 9], "still dark");
        // Back on Silicon rig, the light palette it kept comes back.
        scene.look_override = None;
        scene.apply_style();
        assert_eq!(scene.theme, light);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn silicon_rig_switches_its_cabinet_with_ctrl_shift_t() {
        let (mut scene, dir) = scene("silicon-rig");
        let file = dir.join("state/palette");
        scene.set_style(Style::SiliconRig);
        assert_eq!(strip(&scene), "Style: Silicon rig");
        assert_eq!(scene.look().style(), Style::SiliconRig, "built: Silicon rig draws it");
        let dark = scene.theme.clone();
        assert_eq!((dark.palette, dark.die), (Palette::Dark, Theme::dark().die), "the charcoal cabinet round Silicon's dark die");
        assert_ne!(dark.bench, Theme::dark().bench, "its own cabinet");
        scene.toggle_palette_in(&file);
        assert_eq!((scene.palette, crate::theme::read_palette(&file)), (Palette::Light, Palette::Light), "kept");
        assert_eq!(scene.theme, scene.look().palette(Palette::Light).unwrap(), "the putty cabinet");
        assert_eq!(scene.theme.die, Theme::light().die, "round Silicon's light die");
        scene.toggle_palette_in(&file);
        assert_eq!(scene.theme, dark, "and back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    const GREEN_DARK: &str = "name = \"green-dark\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\npair = \"green-light\"\n\n[colours]\nled = \"#5cff7a\"\n";
    const GREEN_LIGHT: &str = "name = \"green-light\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-light\"\n\n[colours]\nled = \"#5cff7a\"\n";
    const MONO: &str = "name = \"mono\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n";

    /// Ctrl+Shift+T keeps switching light and dark,
    /// within a theme's pair (`pair = "<name>"`, either way round).
    #[test]
    fn ctrl_shift_t_switches_within_a_themes_pair() {
        let (mut scene, dir) = scene("pair");
        let file = dir.join("state/palette");
        // The built-in default pair (obsidian).
        assert_eq!(scene.theme.name, "obsidian-dark");
        scene.toggle_palette_in(&file);
        assert_eq!((scene.theme.name, scene.palette), ("obsidian-light", Palette::Light));
        scene.toggle_palette_in(&file);
        assert_eq!(scene.theme.name, "obsidian-dark");
        // the user's own pair: the dark one names the light one.
        scene.themes.add("green-dark.toml", GREEN_DARK, None);
        scene.themes.add("green-light.toml", GREEN_LIGHT, None);
        scene.settings.style = Style::SiliconRig;
        scene.settings.theme = "green-dark";
        scene.apply_style();
        assert_eq!(scene.theme.name, "green-dark");
        scene.toggle_palette_in(&file);
        assert_eq!((scene.theme.name, scene.theme.palette), ("green-light", Palette::Light));
        assert_eq!(crate::theme::read_palette(&file), Palette::Light, "the palette file keeps working");
        scene.toggle_palette_in(&file);
        assert_eq!(scene.theme.name, "green-dark", "and back, though the light one names no pair");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_theme_with_no_pair_refuses_ctrl_shift_t_and_says_so() {
        let (mut scene, dir) = scene("no-pair");
        let file = dir.join("state/palette");
        scene.themes.add("mono.toml", MONO, None);
        scene.settings.style = Style::SiliconRig;
        scene.settings.theme = "mono";
        scene.apply_style();
        assert_eq!(scene.theme.name, "mono");
        let before = (scene.theme.clone(), scene.palette);
        scene.toggle_palette_in(&file);
        assert_eq!(strip(&scene), "This theme has no light/dark pair");
        assert_eq!((scene.theme.clone(), scene.palette), before, "nothing changes");
        assert!(!file.exists(), "nor the palette file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A theme name kept in the settings that no theme has (a file since
    /// removed): obsidian-dark, with a warning naming it.
    #[test]
    fn a_missing_theme_falls_back_to_default_with_a_warning() {
        let (mut scene, dir) = scene("missing-theme");
        scene.settings.theme = "gone-theme";
        scene.apply_style();
        assert_eq!(scene.theme.name, "obsidian-dark");
        assert_eq!(scene.theme, scene.look().palette(Palette::Dark).unwrap());
        let said = strip(&scene);
        assert!(said.contains("gone-theme") && said.contains("obsidian-dark"), "{said}");
        assert!(scene.said.as_ref().is_some_and(|s| s.error), "a warning");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_retired_style_kept_opens_in_default() {
        let (scene, dir) = scene("kept");
        // A settings file from before Nov 30 2026, on a retired style.
        std::fs::create_dir_all(scene.settings_file.parent().unwrap()).unwrap();
        std::fs::write(&scene.settings_file, "ripple: wake\nstyle: bakelite\n").unwrap();
        // A new window reads the settings, as `app::open` does.
        let mut next = Scene::new(dir.to_path_buf());
        next.settings = crate::settings::read(&scene.settings_file, &scene.pulse_file);
        next.palette = Palette::Dark;
        next.apply_style();
        assert_eq!(next.settings.style, Style::Default);
        assert_eq!(next.look().style(), Style::Default);
        assert_eq!(next.theme, next.look().palette(Palette::Dark).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The brief (Nov 30 2026): a theme file saved while Delve is open is
    /// drawn again within about a second; one that doesn't read keeps the
    /// last good theme, and Just changed says why, with the line.
    #[test]
    fn a_saved_theme_file_redraws_and_a_broken_one_keeps_the_last_good() {
        let (mut scene, dir) = scene("live-theme");
        let themes = dir.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        let file = themes.join("live.toml");
        let head = "name = \"live\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\n";
        std::fs::write(&file, format!("{head}led = \"#5cff7a\"\n")).unwrap();
        scene.settings.style = Style::SiliconRig;
        scene.settings.theme = "live";
        scene.load_user_themes(&themes, true);
        assert_eq!((scene.theme.name, scene.theme.rig.mat.led), ("live", [0x5c, 0xff, 0x7a]));
        let start = Instant::now();
        assert!(!scene.poll_themes(start), "nothing saved yet");
        // Saved with a new LED colour (a longer file, so the change shows
        // within the same second too).
        std::fs::write(&file, format!("{head}led = \"#ff5c7a\"\n# warmer\n")).unwrap();
        assert!(!scene.poll_themes(start + Duration::from_millis(500)), "about once a second");
        assert!(scene.poll_themes(start + Duration::from_millis(1100)), "seen within the second");
        assert_eq!(scene.theme.rig.mat.led, [0xff, 0x5c, 0x7a], "drawn in the new colour");
        assert_eq!(strip(&scene), "Theme live reloaded");
        // Saved broken: the last good theme stays, and the strip says why,
        // with the line.
        std::fs::write(&file, format!("{head}led = \"#zz5c7a\"\n# a typo, line 6\n")).unwrap();
        assert!(scene.poll_themes(start + Duration::from_millis(2200)));
        assert_eq!((scene.theme.name, scene.theme.rig.mat.led), ("live", [0xff, 0x5c, 0x7a]), "the last good one kept");
        let said = strip(&scene);
        assert!(said.starts_with("Theme file live.toml, line 6: ") && said.contains("kept the last good one"), "{said}");
        // Mended: drawn in it again, the Theme row's problem gone (its
        // contrast is checked as ever: this green's led2 on glass isn't
        // changed with it).
        std::fs::write(&file, format!("{head}led = \"#3dff6e\"\n")).unwrap();
        assert!(scene.poll_themes(start + Duration::from_millis(3300)));
        assert_eq!(scene.theme.rig.mat.led, [0x3d, 0xff, 0x6e]);
        assert!(scene.themes.problems.is_empty(), "{:?}", scene.themes.problems);
        assert!(scene.theme_row_lines().iter().all(|(line, error)| !error && line.starts_with("Contrast fails: ")), "only its contrast, if any");
        // Saved with a based-on no theme has (it reads, but can't be
        // built): the last good one stays too, and the strip and the Theme
        // row say why (the reviewer, Nov 30 2026).
        std::fs::write(&file, format!("{}led = \"#3dff6e\"\n", head.replace("silicon-rig-dark", "silicon-rig-drak"))).unwrap();
        assert!(scene.poll_themes(start + Duration::from_millis(4400)));
        assert_eq!((scene.theme.name, scene.theme.rig.mat.led), ("live", [0x3d, 0xff, 0x6e]), "the last good one kept");
        let said = strip(&scene);
        assert!(said.starts_with("Theme file live.toml: can't be drawn: based-on \"silicon-rig-drak\"") && said.contains("kept the last good one"), "{said}");
        assert!(scene.theme_row_lines().iter().any(|(line, error)| *error && line.starts_with("Not loaded: live.toml: can't be drawn")));
        // Removed: falls back to the active look's built-in theme, and the strip says so (not "reloaded").
        std::fs::remove_file(&file).unwrap();
        assert!(scene.poll_themes(start + Duration::from_millis(5500)));
        assert_eq!(scene.theme.name, "silicon-rig-dark");
        assert_eq!(strip(&scene), "No theme named live: showing silicon-rig-dark");
        let _ = std::fs::remove_dir_all(&dir);
    }

    const DIM_LED: &str = "name = \"dim-led\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\nled = \"#401010\"\n";

    /// The brief (Nov 30 2026): Just changed names each failing pair, with
    /// its ratio ("led on glass: 3.1:1, needs 4.5"), when the theme is
    /// picked and when the window opens on it (the post-merge reviewer).
    #[test]
    fn just_changed_names_a_failing_contrast_pair() {
        let (mut first, dir) = scene("contrast-said");
        let file = dir.join("state/palette");
        first.themes.add("dim-led.toml", DIM_LED, None);
        let pairs = first.themes.get("dim-led").unwrap().contrast.clone();
        assert!(!pairs.is_empty());
        first.pick_theme_in("dim-led", &file);
        let said = strip(&first);
        assert!(said.starts_with("Theme: dim-led · contrast fails: ") && said.contains(&pairs[0]), "{said}");
        assert!(first.said.as_ref().is_some_and(|s| s.error), "a warning, as on reload and at open");
        if pairs.len() > 1 {
            assert!(said.contains(&format!("(+{} more: the Theme row)", pairs.len() - 1)), "{said}");
        }
        // A window opening on it, kept from last time.
        let themes = dir.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("dim-led.toml"), DIM_LED).unwrap();
        let (mut next, next_dir) = scene("contrast-open");
        next.settings.style = Style::SiliconRig;
        next.settings.theme = "dim-led";
        next.load_user_themes(&themes, false);
        assert_eq!(next.theme.name, "dim-led");
        let said = strip(&next);
        assert!(said.contains("dim-led") && said.contains(&pairs[0]), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&next_dir);
    }

    /// A palette file that can't be written still leaves the theme picked
    /// kept in the settings, and the strip says both (the post-merge
    /// reviewer, Nov 30 2026).
    #[test]
    fn a_picked_theme_is_kept_when_the_palette_file_cant_be_written() {
        let (mut scene, dir) = scene("palette-unwritable");
        // A folder where the palette file goes: writing it fails.
        let file = dir.join("state/palette");
        std::fs::create_dir_all(&file).unwrap();
        scene.pick_theme_in("silicon-rig-light", &file);
        assert_eq!(scene.theme.name, "silicon-rig-light");
        let kept = crate::settings::read(&scene.settings_file, &scene.pulse_file);
        assert_eq!(kept.theme, "silicon-rig-light", "theme: written all the same");
        let said = strip(&scene);
        assert!(said.starts_with("Theme: silicon-rig-light, but ") && scene.said.as_ref().is_some_and(|s| s.error), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn label_face_switches_data_to_read_in_default_look_only() {
        let (mut scene, dir) = scene("label-face");
        let data = crate::text::Look::data(12.0);
        let display = crate::text::Look::display(19.0).bold();
        assert_eq!(scene.look().style(), Style::Default);
        assert_eq!(scene.label_face(data).face, crate::text::Face::Read, "DefaultLook sets UI labels in Face::Read");
        assert_eq!(scene.label_face(display).face, crate::text::Face::Display, "non-Data faces stay unchanged");
        scene.set_style(Style::SiliconRig);
        assert_eq!(scene.label_face(data).face, crate::text::Face::Data, "SiliconRig keeps UI labels in Face::Data");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
