//! Delve's drawing, apart from the window (refactor 2c, Dec 3 2026).
//!
//! - `gpu`: the wgpu pipeline and its shader (`shader.wgsl`).
//! - `shared_gpu`: the card without a window, for shots and tests.
//! - `text`: shaping and rasterising words (cosmic-text).
//! - `theme`, `themes`: the palette and the theme files.
//! - `looks`: the styles that draw each part (Silicon rig).
//! - `plex`: where the map's pieces go.
//! - `motion`: the one-shot motions and the idle breath.
//! - `editor`: the long-note editor's text and its kept copies.
//!
//! The window's scene (`src/scene/*` in the `delve` program) lays things out
//! and calls in here; nothing here names the scene. It uses only the
//! headless `delve` library, never the window, sound or explainer crates.

pub mod editor;
pub mod garden;
pub mod gpu;
pub mod looks;
pub mod motion;
pub mod page_cols;
pub mod plex;
#[doc(hidden)]
pub mod shared_gpu;
pub mod text;
pub mod text_select;
pub mod theme;
pub mod themes;
// Silicon's parts sit behind the looks seam; the old path still reaches them.
pub use looks::silicon;
