//! Delve's smallest shared pieces (refactor 2c, Dec 3 2026), used by both
//! the `delve` library and the drawing (`delve-render`), which can't depend
//! on each other's way round (the `delve` program depends on the drawing).
//!
//! - `marks`: the private-use marks put into note text before it's drawn.
//! - `state`: where Delve keeps its state, read in one place.
//! - `label`: how well a page or link is proven (`Label`).
//!
//! The library re-exports them as `delve::marks`, `delve::state` and
//! `delve::graph::Label`; nothing else lives here.

#[cfg(feature = "fonts")]
pub mod fonts;
pub mod label;
pub mod marks;
pub mod state;
