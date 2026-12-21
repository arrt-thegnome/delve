//! Lazy styling, rasterization, and bitmap caching for `BodyEdit`.

use cosmic_text::{Color, Cursor, Edit};

use super::delta::{self, RemoteCursor};
use super::find;
use super::markdown::{self, EditorThemeColors, StyleKey};
use super::BodyEdit;
use crate::text::{Bitmap, TextEngine};
use crate::theme::{Palette, Rgb, Theme};

#[derive(Debug, Clone, PartialEq, Eq)]
struct DrawKey {
    revision: u64,
    cursor: Cursor,
    selection: Option<(Cursor, Cursor)>,
    remote_cursors: Vec<RemoteCursor>,
    find_open: bool,
    find_query: String,
    find_active: Option<usize>,
    find_count: usize,
    theme_name: &'static str,
    palette: Palette,
    colors: EditorThemeColors,
    read_face: String,
    data_face: String,
    laid_out_bits: (u32, u32),
    w: u32,
    h: u32,
    at_px: (i32, i32),
}

pub(super) struct DrawCache {
    key: DrawKey,
    generation: u64,
    bitmap: Bitmap,
}

impl BodyEdit {
    /// Number of `draw` / `draw_cached` calls served from the cached bitmap.
    pub fn cache_hits(&self) -> u64 {
        self.cache_hits
    }

    /// Lazily updates per-line Markdown/wikilink/label `AttrsList` spans when
    /// text revision, theme, or faces changed.
    fn style_for(&mut self, engine: &mut TextEngine, theme: &Theme) {
        let key = StyleKey {
            revision: self.revision,
            theme_name: theme.name,
            palette: theme.palette,
            colors: EditorThemeColors::from(theme),
            read_face: engine.notes_name(),
            data_face: engine.data_name(),
        };
        if self.style_key.as_ref() == Some(&key) {
            return;
        }
        let changed = self.editor.with_buffer_mut(|buffer| {
            markdown::style_buffer(buffer, &key.read_face, &key.data_face, theme)
        });
        if changed {
            let (fonts, _) = engine.parts();
            self.editor.set_redraw(true);
            self.editor.shape_as_needed(fonts, false);
            if self.editor.cursor_position().is_none() {
                let cursor = self.editor.cursor();
                self.editor.with_buffer_mut(|buffer| buffer.shape_until_cursor(fonts, cursor, false));
            }
        }
        self.style_key = Some(key);
    }

    /// The text, its selection, find highlights and a caret, as a `w` by `h`
    /// picture with the text's corner at `at` (its top is negative when scrolled).
    pub fn draw(&mut self, engine: &mut TextEngine, w: u32, h: u32, at: (f32, f32), theme: &Theme) -> Bitmap {
        self.draw_cached(engine, w, h, at, theme, None).expect("no last_gen always yields bitmap").1
    }

    /// Like [`Self::draw`], returning `None` when `last_gen` already matches
    /// the up-to-date cached bitmap so callers can skip GPU re-uploads.
    pub fn draw_cached(
        &mut self,
        engine: &mut TextEngine,
        w: u32,
        h: u32,
        at: (f32, f32),
        theme: &Theme,
        last_gen: Option<u64>,
    ) -> Option<(u64, Bitmap)> {
        self.sync_find();
        let (w, h) = (w.max(1), h.max(1));
        let (left, top) = (at.0.round() as i32, at.1.round() as i32);
        let cursor = self.editor.cursor();
        let selection = self.editor.selection_bounds();
        let key = DrawKey {
            revision: self.revision,
            cursor,
            selection,
            remote_cursors: self.remote_cursors.clone(),
            find_open: self.find.open,
            find_query: self.find.query.clone(),
            find_active: self.find.active,
            find_count: self.find.matches.len(),
            theme_name: theme.name,
            palette: theme.palette,
            colors: EditorThemeColors::from(theme),
            read_face: engine.notes_name(),
            data_face: engine.data_name(),
            laid_out_bits: (self.laid_out.0.to_bits(), self.laid_out.1.to_bits()),
            w,
            h,
            at_px: (left, top),
        };
        if let Some(cache) = &self.draw_cache {
            if cache.key == key {
                self.cache_hits = self.cache_hits.wrapping_add(1);
                return if last_gen == Some(cache.generation) { None } else { Some((cache.generation, cache.bitmap.clone())) };
            }
        }
        self.style_for(engine, theme);
        let mut bitmap = Bitmap::filled(w, h, [0, 0, 0, 0]);
        let colour = |c: Rgb| Color::rgb(c[0], c[1], c[2]);
        let (fonts, cache) = engine.parts();
        let has_find = self.find.open && !self.find.matches.is_empty();
        if has_find || !self.remote_cursors.is_empty() {
            self.editor.with_buffer_mut(|buffer| buffer.shape_until_scroll(fonts, false));
            self.editor.with_buffer(|buffer| {
                if has_find {
                    find::draw_find_highlights(buffer, &self.find, left, top, theme, &mut bitmap);
                }
                if !self.remote_cursors.is_empty() {
                    delta::draw_remote_selections(buffer, &self.remote_cursors, left, top, &mut bitmap);
                }
            });
        }
        let none = Color::rgba(0, 0, 0, 0);
        self.editor.draw(fonts, cache, colour(theme.fg), none, colour(theme.bg_light), colour(theme.fg_bright), |x, y, rw, rh, c| {
            let (r, g, b, a) = c.as_rgba_tuple();
            for dy in 0..rh as i32 {
                for dx in 0..rw as i32 {
                    bitmap.blend(left + x + dx, top + y + dy, [r, g, b], a);
                }
            }
        });
        let scale = (self.laid_out.0 / 15.5).max(1.0);
        let width = (2.0 * scale).round() as i32;
        if let Some((x, y, line)) = self.cursor_at() {
            for dy in 0..line.round() as i32 {
                for dx in 0..width {
                    bitmap.blend(left + x as i32 + dx - 1, top + y as i32 + dy, theme.accent_bright, 255);
                }
            }
        }
        if !self.remote_cursors.is_empty() {
            self.editor.with_buffer(|buffer| {
                delta::draw_remote_carets(buffer, &self.remote_cursors, left, top, width, &mut bitmap);
            });
        }
        self.draw_generation = self.draw_generation.wrapping_add(1).max(1);
        let gen = self.draw_generation;
        self.draw_cache = Some(DrawCache { key, generation: gen, bitmap: bitmap.clone() });
        Some((gen, bitmap))
    }
}
