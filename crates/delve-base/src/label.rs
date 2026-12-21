//! A page's or link's label. It was `graph::Label` in the library, and
//! still reads as that there (`delve::graph::Label`); it lives here so the
//! drawing can colour label words without the library (refactor 2c).

/// How well a link or thought is proven. Mirrors the research truth rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Label {
    Documented,
    Disputed,
    False,
    /// Nothing said yet: links between notes, topics, the root.
    #[default]
    None,
}

impl Label {
    /// Only the three labels of the truth rules. (Note text also uses
    /// UNSUPPORTED and UNVERIFIED; those colour as disputed in `text.rs` but
    /// aren't accepted here, so a page can't use a fourth label.)
    pub fn parse(text: &str) -> Option<Label> {
        match text.trim().to_ascii_uppercase().as_str() {
            "DOCUMENTED" => Some(Label::Documented),
            "DISPUTED" => Some(Label::Disputed),
            "FALSE" => Some(Label::False),
            "" | "NONE" => Some(Label::None),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Label::Documented => "DOCUMENTED",
            Label::Disputed => "DISPUTED",
            Label::False => "FALSE",
            Label::None => "",
        }
    }
}
