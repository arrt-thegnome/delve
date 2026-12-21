//! Step 10.2e-2b-2, case 6: the highlight colours. Every built-in theme
//! names `highlight` and `highlight_edge`, and they read on the white
//! paper (`Theme::highlight_checks`); a theme file without them loads with
//! `Theme::highlight_default` for its own selection colour.

use super::*;
use crate::theme::{Palette, Theme};

/// What `highlight_checks` must name, each passing.
const PARTS: [&str; 5] = [
    "the highlight's underline on white paper",
    "black text under one highlight",
    "black text under two highlights",
    "black text under two highlights and the selection",
    "the highlight's tint and the selection's on white paper",
];

const YELLOW: ([u8; 3], [u8; 3]) = ([0xf5, 0xd6, 0x4a], [0x9a, 0x73, 0x00]);
const PINK: ([u8; 3], [u8; 3]) = ([0xf2, 0x9b, 0xc7], [0xa3, 0x30, 0x6e]);

fn reads(name: &str, theme: &Theme) {
    let list = theme.highlight_checks();
    for part in PARTS {
        assert!(list.iter().any(|(what, _, _)| what.contains(part)), "{name}: {part} checked: {list:?}");
    }
    let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
    assert!(low.is_empty(), "{name}: {low:#?}");
}

/// Every built-in theme names both keys: the marker yellow, but pink in
/// silicon-rig-dark, whose selection is yellow; each reads.
#[test]
fn every_built_in_theme_has_highlight_colours_that_read() {
    let r = Registry::built_in();
    for (file, text) in BUILT_IN {
        for key in ["highlight =", "highlight_edge ="] {
            assert!(text.lines().any(|l| l.trim_start().starts_with(key)), "{file} names {key}");
        }
    }
    for name in r.names() {
        let theme = r.get(name).unwrap().theme.clone().unwrap_or_else(|why| panic!("{name}: {why}"));
        let want = if name == "silicon-rig-dark" { PINK } else { YELLOW };
        assert_eq!((theme.highlight, theme.highlight_edge), want, "{name}");
        reads(name, &theme);
    }
}

/// A theme file without the keys (written before them) loads, and gets
/// the default for its own selection colour, which reads: a dark and a
/// light file, and one whose selection is yellow (pink, then).
#[test]
fn a_theme_file_without_the_highlight_keys_loads_with_defaults_that_read() {
    for (file, palette, want) in [("obsidian-dark.toml", Palette::Dark, YELLOW), ("silicon-rig-light.toml", Palette::Light, YELLOW), ("silicon-rig-dark.toml", Palette::Dark, PINK)] {
        let text = BUILT_IN.iter().find(|(f, _)| *f == file).unwrap().1;
        let old: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("highlight") && !l.contains("HIGHLIGHTS"))
            .map(|l| if l.starts_with("name =") { "name = \"an-old-file\"".to_string() } else if l.starts_with("pair =") { String::new() } else { l.to_string() })
            .collect::<Vec<_>>()
            .join("\n");
        let mut r = Registry::built_in();
        r.add("an-old-file.toml", &old, None);
        let theme = r.get("an-old-file").expect("listed").theme.clone().unwrap_or_else(|why| panic!("{file} without the keys: {why}"));
        assert_eq!(theme.palette, palette);
        assert_eq!((theme.highlight, theme.highlight_edge), Theme::highlight_default(theme.selected), "{file}");
        assert_eq!(Theme::highlight_default(theme.selected), want, "{file}: selected {:?}", theme.selected);
        reads(&format!("{file} without the keys"), &theme);
    }
}
