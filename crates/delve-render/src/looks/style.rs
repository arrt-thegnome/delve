//! The styles' registration: which styles there are, their words and
//! names, the order Ctrl+Shift+S goes round them, and the look that draws
//! each (`built`). Moved out of `looks/mod.rs` (over 800 lines) before
//! Living Garden touched it.

use super::{default, silicon_rig, Look};

/// The styles, in the order Ctrl+Shift+S goes round them. Default (Deep
/// Obsidian) is the startup default; Silicon rig stays installed beside it.
/// Living Garden (10.12a) is Default with a garden grown behind the map
/// (`garden/`, `scene/garden.rs`): Default's look, themes and connectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum Style {
    #[default]
    Default,
    SiliconRig,
    LivingGarden,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::Default, Style::SiliconRig, Style::LivingGarden];

    /// The style whose look and themes it draws with: Default's for
    /// Living Garden, else its own.
    pub fn base(self) -> Style {
        match self {
            Style::LivingGarden => Style::Default,
            other => other,
        }
    }

    /// The style kept when a theme drawn by `look` is picked: this one
    /// where it draws that look's themes (Living Garden keeps its garden
    /// with any Default theme), else `look`.
    pub fn with_theme_of(self, look: Style) -> Style {
        if self.base() == look { self } else { look }
    }

    /// Its word in the settings file and on the command line.
    pub fn word(self) -> &'static str {
        match self {
            Style::SiliconRig => "silicon-rig",
            Style::Default => "default",
            Style::LivingGarden => "living-garden",
        }
    }

    /// Its name, as the panel's screen and the settings say it.
    pub fn name(self) -> &'static str {
        match self {
            Style::SiliconRig => "Silicon rig",
            Style::Default => "Default",
            Style::LivingGarden => "Living Garden",
        }
    }

    /// The style a word names (any case), if any. A retired style's word
    /// (silicon, machine, oscilloscope, bakelite) names none: the settings
    /// file then keeps the default.
    pub fn parse(word: &str) -> Option<Style> {
        let word = word.trim().to_ascii_lowercase();
        Style::ALL.into_iter().find(|s| s.word() == word)
    }

    /// The next one, going round (Ctrl+Shift+S).
    pub fn next(self) -> Style {
        let at = Style::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Style::ALL[(at + 1) % Style::ALL.len()]
    }
}

/// What Ctrl+Shift+S and the settings' Style row say while there's only
/// one style.
pub const ONE_STYLE: &str = "One style for now";

/// The look for `style`, once it's built.
pub fn built(style: Style) -> Option<&'static dyn Look> {
    match style {
        Style::SiliconRig => Some(&silicon_rig::SiliconRig),
        Style::Default | Style::LivingGarden => Some(&default::DefaultLook),
    }
}

/// The look drawn for `style`: its own, or Silicon rig until it's built.
pub fn shown(style: Style) -> &'static dyn Look {
    built(style).unwrap_or(&silicon_rig::SiliconRig)
}

/// What the panel's screen says when `style` is chosen.
pub fn chosen_words(style: Style) -> String {
    match built(style) {
        Some(_) => format!("Style: {}", style.name()),
        None => format!("{} isn't built yet: showing Silicon rig", style.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_styles_go_round_and_read_back() {
        let mut s = Style::Default;
        let mut seen = Vec::new();
        for _ in 0..Style::ALL.len() {
            seen.push(s);
            s = s.next();
        }
        assert_eq!(seen, Style::ALL.to_vec(), "every style once, in order");
        assert_eq!(s, Style::Default, "and back round to the first");
        for style in Style::ALL {
            assert_eq!(Style::parse(style.word()), Some(style));
            assert_eq!(Style::parse(&style.word().to_uppercase()), Some(style));
        }
        assert_eq!(Style::parse("plaid"), None);
        for retired in ["silicon", "machine", "oscilloscope", "bakelite"] {
            assert_eq!(Style::parse(retired), None, "{retired} is retired");
        }
    }

    /// Dec 6 2026: Default (Deep Obsidian) is the startup default; Silicon rig
    /// stays installed beside it and cycles with Ctrl+Shift+S. Dec 20 2026
    /// (10.12a): Living Garden after them, round again to Default.
    #[test]
    fn both_styles_are_installed_and_cycle() {
        assert_eq!(Style::ALL.to_vec(), vec![Style::Default, Style::SiliconRig, Style::LivingGarden]);
        assert_eq!(Style::Default.next(), Style::SiliconRig);
        assert_eq!(Style::SiliconRig.next(), Style::LivingGarden);
        assert_eq!(Style::LivingGarden.next(), Style::Default);
        assert_eq!(Style::parse("default"), Some(Style::Default));
        assert_eq!(Style::parse("silicon-rig"), Some(Style::SiliconRig));
        assert_eq!(Style::parse("living-garden"), Some(Style::LivingGarden));
        assert_eq!(Style::default(), Style::Default);
    }

    #[test]
    fn every_style_is_built_and_draws_itself() {
        // Since Nov 27 2026. A style added later can still choose `None` in
        // `built()`: it then draws Silicon rig and the screen says so.
        // Living Garden draws with Default's look (its base).
        for style in Style::ALL {
            assert!(built(style).is_some(), "{style:?} is built");
            assert_eq!(shown(style).style(), style.base());
            assert_eq!(chosen_words(style), format!("Style: {}", style.name()));
        }
    }

    #[test]
    fn living_garden_keeps_itself_with_a_default_theme_only() {
        assert_eq!(Style::LivingGarden.base(), Style::Default);
        assert_eq!(Style::LivingGarden.with_theme_of(Style::Default), Style::LivingGarden);
        assert_eq!(Style::LivingGarden.with_theme_of(Style::SiliconRig), Style::SiliconRig);
        assert_eq!(Style::Default.with_theme_of(Style::SiliconRig), Style::SiliconRig);
        assert_eq!(Style::SiliconRig.with_theme_of(Style::Default), Style::Default);
    }
}
