//! Step 10.1c, case 13: the `like` colour. Every built-in theme has it,
//! reading on the side panel's grounds in both palettes; a theme file
//! without it loads and draws with its palette's default.

use super::*;
use crate::theme::{CheckKind, Palette, Theme};

/// Every built-in theme names `like`, and its words (4.5:1) and marks
/// (3:1) read on the pane's grounds.
#[test]
fn every_built_in_theme_has_a_like_colour_that_reads() {
    let r = Registry::built_in();
    for (file, text) in BUILT_IN {
        assert!(text.lines().any(|l| l.trim_start().starts_with("like =")), "{file} names like");
    }
    for name in r.names() {
        let theme = r.get(name).unwrap().theme.clone().unwrap_or_else(|why| panic!("{name}: {why}"));
        let checks: Vec<_> = theme.checks().into_iter().filter(|c| c.fg.0 == "like").collect();
        assert!(checks.iter().any(|c| c.kind == CheckKind::Mark) && checks.iter().any(|c| c.kind == CheckKind::Text), "{name}");
        for c in checks {
            assert!(c.passes(), "{name}: like on {} is {:.2}:1", c.bg.0, c.ratio());
            assert!(c.ratio() >= 3.0);
        }
    }
}

/// A theme file without `like` (written before it) loads, and gets its
/// palette's default.
#[test]
fn a_theme_file_without_like_loads_with_the_default() {
    for (file, palette) in [("silicon-rig-light.toml", Palette::Light), ("obsidian-dark.toml", Palette::Dark)] {
        let text = BUILT_IN.iter().find(|(f, _)| *f == file).unwrap().1;
        let old: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("like =") && !l.contains("LIKE THIS"))
            .map(|l| if l.starts_with("name =") { "name = \"an-old-file\"".to_string() } else if l.starts_with("pair =") { String::new() } else { l.to_string() })
            .collect::<Vec<_>>()
            .join("\n");
        let mut r = Registry::built_in();
        r.add("an-old-file.toml", &old, None);
        let theme = r.get("an-old-file").expect("listed").theme.clone().unwrap_or_else(|why| panic!("{file} without like: {why}"));
        assert_eq!(theme.palette, palette);
        assert_eq!(theme.like, Theme::like_default(palette), "{file}");
        assert!(theme.checks().iter().filter(|c| c.fg.0 == "like").all(|c| c.passes()), "{file}: the default reads");
    }
}
