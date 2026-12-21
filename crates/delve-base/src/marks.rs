//! Marks put into note text before it's drawn: a link that matches is
//! `LINK_OPEN`, its number as `link_mark(n)`, the text, `LINK_CLOSE`; one that
//! matches nothing is `DIM_OPEN` text `DIM_CLOSE`. Private-use characters, so
//! real text never has them. `wiki::marked` writes them and the window's
//! text drawing (`text.rs`) reads them; they live here, in `delve-base`
//! (re-exported as `delve::marks`), so neither the library nor the
//! drawing crate needs the other (brief L, Nov 30 2026; refactor 2c).

pub const LINK_OPEN: char = '\u{E000}';
pub const LINK_CLOSE: char = '\u{E001}';
pub const DIM_OPEN: char = '\u{E002}';
pub const DIM_CLOSE: char = '\u{E003}';
pub const LINK_BASE: u32 = 0xF0000;

/// The character that carries a link's number.
pub fn link_mark(n: usize) -> char {
    char::from_u32(LINK_BASE + (n as u32).min(0xFFFD)).unwrap_or('\u{F0000}')
}
