//! The explainer kit's type: its own font system holding only the bundled
//! faces (no system fonts, so a frame renders the same on every machine),
//! shaping through cosmic-text, and each glyph's outline as a tiny-skia path,
//! filled like any other shape (antialiased, transformable, faded).
//!
//! The faces are the web kit's (`_hk.ts`): Noto Serif Display for words and
//! Greek, Noto Sans Math for symbols it lacks (↔ → ∫ …), IBM Plex Mono for
//! labels and sources. Licences: `share/fonts/Noto-OFL.txt`, `IBMPlexMono-OFL.txt`.

use std::collections::HashMap;

use cosmic_text::{fontdb, Attrs, Buffer, CacheKey, CacheKeyFlags, Command, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight};
use tiny_skia::{Path, PathBuilder};

/// The bundled faces' files, loaded into the kit's font system only (Delve's
/// own text engine never sees them, so its map and panels draw as before).
const FILES: [&[u8]; 6] = [
    include_bytes!("../../../share/fonts/NotoSerifDisplay-Regular.ttf"),
    include_bytes!("../../../share/fonts/NotoSerifDisplay-Italic.ttf"),
    include_bytes!("../../../share/fonts/NotoSerifDisplay-Light.ttf"),
    include_bytes!("../../../share/fonts/NotoSansMath-Regular.ttf"),
    delve_base::fonts::IBM_PLEX_MONO_REGULAR,
    delve_base::fonts::IBM_PLEX_MONO_MEDIUM,
];

const SERIF: &str = "Noto Serif Display";
const MATH: &str = "Noto Sans Math";
const MONO: &str = "IBM Plex Mono";

/// A face, by the name a cue sheet uses for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Serif,
    SerifLight,
    SerifItalic,
    Math,
    Mono,
    MonoMedium,
}

impl Face {
    pub const ALL: [Face; 6] = [Face::Serif, Face::SerifLight, Face::SerifItalic, Face::Math, Face::Mono, Face::MonoMedium];

    pub fn name(self) -> &'static str {
        match self {
            Face::Serif => "serif",
            Face::SerifLight => "serif-light",
            Face::SerifItalic => "serif-italic",
            Face::Math => "math",
            Face::Mono => "mono",
            Face::MonoMedium => "mono-medium",
        }
    }

    pub fn parse(name: &str) -> Option<Face> {
        Face::ALL.into_iter().find(|face| face.name() == name)
    }

    fn family(self) -> &'static str {
        match self {
            Face::Serif | Face::SerifLight | Face::SerifItalic => SERIF,
            Face::Math => MATH,
            Face::Mono | Face::MonoMedium => MONO,
        }
    }

    fn attrs(self) -> Attrs<'static> {
        let attrs = Attrs::new().family(Family::Name(self.family()));
        match self {
            Face::SerifLight => attrs.weight(Weight::LIGHT),
            Face::SerifItalic => attrs.style(Style::Italic),
            Face::MonoMedium => attrs.weight(Weight::MEDIUM),
            _ => attrs.weight(Weight::NORMAL),
        }
    }
}

/// One glyph of a shaped line: where its origin sits from the line's start
/// (x right, y down from the baseline), and what to draw there.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub font_id: fontdb::ID,
    pub weight: Weight,
    pub glyph_id: u16,
    pub size: f32,
    /// The text's character this glyph starts (for coverage checks).
    pub start: usize,
}

#[derive(Debug, Clone)]
pub struct Shaped {
    pub width: f32,
    pub glyphs: Vec<Placed>,
}

pub struct Fonts {
    system: FontSystem,
    cache: SwashCache,
    outlines: HashMap<(fontdb::ID, u16, u32, u16), Option<Path>>,
    lines: HashMap<(String, Face, u32), Shaped>,
}

impl Fonts {
    // Loading the bundled faces isn't a cheap default; `new` says so. (A
    // lint for public types since the kit became a crate, refactor 2a.)
    #[allow(clippy::new_without_default)]
    pub fn new() -> Fonts {
        let mut system = FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new());
        for bytes in FILES {
            system.db_mut().load_font_source(fontdb::Source::Binary(std::sync::Arc::new(bytes)));
        }
        Fonts { system, cache: SwashCache::new(), outlines: HashMap::new(), lines: HashMap::new() }
    }

    /// The line of `text` in `face` at `size` px, laid out with the font's
    /// kerning, unwrapped. Kept, since a frame draws the same lines again.
    pub fn shape(&mut self, text: &str, face: Face, size: f32) -> Shaped {
        let key = (text.to_string(), face, size.to_bits());
        if let Some(shaped) = self.lines.get(&key) {
            return shaped.clone();
        }
        let mut buffer = Buffer::new(&mut self.system, Metrics::new(size, size * 1.25));
        buffer.set_size(None, None);
        buffer.set_text(text, &face.attrs(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        let mut shaped = Shaped { width: 0.0, glyphs: Vec::new() };
        for run in buffer.layout_runs() {
            shaped.width = shaped.width.max(run.line_w);
            for g in run.glyphs {
                shaped.glyphs.push(Placed {
                    x: g.x + g.font_size * g.x_offset,
                    y: g.y - g.font_size * g.y_offset,
                    font_id: g.font_id,
                    weight: g.font_weight,
                    glyph_id: g.glyph_id,
                    size: g.font_size,
                    start: g.start,
                });
            }
        }
        if self.lines.len() > 4096 {
            self.lines.clear();
        }
        self.lines.insert(key, shaped.clone());
        shaped
    }

    pub fn measure(&mut self, text: &str, face: Face, size: f32) -> f32 {
        self.shape(text, face, size).width
    }

    /// The glyph's outline at its size, origin on its baseline, y down;
    /// unhinted, so it sits where the layout put it (as a browser draws
    /// display type). None for a glyph with no ink (a space).
    pub fn outline(&mut self, glyph: &Placed) -> Option<Path> {
        let key = (glyph.font_id, glyph.glyph_id, glyph.size.to_bits(), glyph.weight.0);
        if let Some(path) = self.outlines.get(&key) {
            return path.clone();
        }
        let (cache_key, _, _) = CacheKey::new(glyph.font_id, glyph.glyph_id, glyph.size, (0.0, 0.0), glyph.weight, CacheKeyFlags::DISABLE_HINTING);
        let path = self.cache.get_outline_commands_uncached(&mut self.system, cache_key).and_then(|commands| {
            let mut pb = PathBuilder::new();
            for command in commands.iter() {
                match *command {
                    Command::MoveTo(p) => pb.move_to(p.x, -p.y),
                    Command::LineTo(p) => pb.line_to(p.x, -p.y),
                    Command::QuadTo(c, p) => pb.quad_to(c.x, -c.y, p.x, -p.y),
                    Command::CurveTo(a, b, p) => pb.cubic_to(a.x, -a.y, b.x, -b.y, p.x, -p.y),
                    Command::Close => pb.close(),
                }
            }
            pb.finish()
        });
        self.outlines.insert(key, path.clone());
        path
    }

    /// The characters of `text` that `face` itself can't draw: shaped to the
    /// missing glyph (.notdef), or drawn from another bundled face by
    /// fallback. Spaces are never missing.
    pub fn missing(&mut self, text: &str, face: Face) -> Vec<char> {
        let shaped = self.shape(text, face, 40.0);
        let want = face.family();
        let mut out = Vec::new();
        for g in &shaped.glyphs {
            let family_ok = self.system.db().face(g.font_id).is_some_and(|info| info.families.iter().any(|(name, _)| name == want));
            if g.glyph_id == 0 || !family_ok {
                if let Some(ch) = text[g.start..].chars().next() {
                    if !ch.is_whitespace() && !out.contains(&ch) {
                        out.push(ch);
                    }
                }
            }
        }
        // Text that shaped to nothing at all.
        if shaped.glyphs.is_empty() {
            out.extend(text.chars().filter(|ch| !ch.is_whitespace()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_face_loads_from_the_bundle() {
        let mut fonts = Fonts::new();
        for face in Face::ALL {
            assert!(fonts.measure("Hag", face, 40.0) > 20.0, "{} draws", face.name());
            assert_eq!(Face::parse(face.name()), Some(face));
        }
        // Light and medium are really their own weights, not the regular file.
        assert_ne!(fonts.measure("Wegener", Face::Serif, 60.0), fonts.measure("Wegener", Face::SerifLight, 60.0));
        assert_ne!(fonts.measure("Wegener", Face::Serif, 60.0), fonts.measure("Wegener", Face::SerifItalic, 60.0));
    }

    /// The go/no-go check from the brief: polytonic Greek, macrons and curly
    /// quotes in the serif (word-hour's ὥρα, Ὧραι, hōra), the italic, ↔ and
    /// the maths in Noto Sans Math, and the mono's marks.
    #[test]
    fn the_scripts_the_explainers_need_draw_from_their_own_face() {
        let mut fonts = Fonts::new();
        for (text, face) in [
            ("ὥρα Ὧραι hōra ‘wiggle room’ Wegener’s · –", Face::Serif),
            ("ὥρα Ὧραι hōra ‘wiggle room’", Face::SerifItalic),
            ("ὥρα", Face::SerifLight),
            ("↔ ← → ∫ ∂ ∑ √ ∞ ≈ ≠ ≤ ≥ ⇒ ∴ ∀ ∃ ∧ ∨", Face::Math),
            ("← TEN-DAY WEEKS · WHEWELL 1840", Face::Mono),
            ("PATTERN: every 38th letter ·", Face::MonoMedium),
        ] {
            assert_eq!(fonts.missing(text, face), Vec::<char>::new(), "{text} in {}", face.name());
            // And each visible glyph has ink.
            let shaped = fonts.shape(text, face, 40.0);
            for g in shaped.glyphs.iter().filter(|g| !text[g.start..].starts_with(' ')) {
                assert!(fonts.outline(g).is_some(), "{:?} in {text} has an outline", &text[g.start..]);
            }
        }
        // The serif has no ↔: the check says so (that's why lines draw it in math).
        assert_eq!(fonts.missing("a ↔ b", Face::Serif), vec!['↔']);
    }
}
