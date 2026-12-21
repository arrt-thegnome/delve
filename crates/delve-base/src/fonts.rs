//! Shared embedded font bytes used by both `delve-render` and
//! `delve-explainer`, compiled into the binary once behind the `fonts` feature.

pub const IBM_PLEX_MONO_REGULAR: &[u8] = include_bytes!("../../../share/fonts/IBMPlexMono-Regular.ttf");
pub const IBM_PLEX_MONO_MEDIUM: &[u8] = include_bytes!("../../../share/fonts/IBMPlexMono-Medium.ttf");
