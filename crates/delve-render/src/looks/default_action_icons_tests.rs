//! Tests for the menu and palette's action icons (`default_action_icons.rs`).

use super::super::default_icons::KindIcon;
use super::*;
use crate::theme::Theme;

/// The 12 kind badges' shapes, by name: an exhaustive match, so a new kind
/// has to be named here.
fn kind_shape(k: KindIcon) -> &'static str {
    match k {
        KindIcon::OpenQuestion => "question mark",
        KindIcon::Answered => "check in a circle",
        KindIcon::Claim => "speech bubble",
        KindIcon::Position => "flag",
        KindIcon::Hunch => "bulb",
        KindIcon::Work => "open book",
        KindIcon::Thing => "cube",
        KindIcon::Group => "two people",
        KindIcon::Person => "person",
        KindIcon::Note => "document",
        KindIcon::Topic => "folder",
        KindIcon::Library => "hub mark",
    }
}

const KINDS: [KindIcon; 12] = [
    KindIcon::OpenQuestion,
    KindIcon::Answered,
    KindIcon::Claim,
    KindIcon::Position,
    KindIcon::Hunch,
    KindIcon::Work,
    KindIcon::Thing,
    KindIcon::Group,
    KindIcon::Person,
    KindIcon::Note,
    KindIcon::Topic,
    KindIcon::Library,
];

/// What each action icon draws, in the kind badges' words: none of them is
/// a kind's shape, and the two enums share no variant.
#[test]
fn no_action_icon_is_a_kind_badges_shape() {
    let shapes: Vec<&str> = KINDS.iter().map(|k| kind_shape(*k)).collect();
    assert_eq!(shapes.len(), 12);
    let kinds: Vec<String> = KINDS.iter().map(|k| format!("{k:?}")).collect();
    for icon in ActionIcon::ALL {
        let name = format!("{icon:?}");
        assert!(!kinds.contains(&name), "{name} is also a kind badge");
        assert!(!shapes.iter().any(|s| s.replace(' ', "") == name.to_lowercase()), "{name} is a kind's shape");
    }
}

#[test]
fn all_lists_every_icon_once() {
    for (i, a) in ActionIcon::ALL.iter().enumerate() {
        assert!(!ActionIcon::ALL[i + 1..].contains(a), "{a:?} twice");
    }
}

/// Every icon draws inside its square, in the ink it's given, at 18 px
/// and at 1.6x.
#[test]
fn every_icon_draws_inside_its_square_in_its_ink() {
    let t = Theme::default();
    // A colour no theme role has, so only the ink passed in can match.
    const INK: crate::theme::Rgb = [12, 200, 90];
    let ink = INK;
    for s in [1.0, 1.6] {
        let c = Ctx::new(t.clone(), s);
        let r = Rect::new(100.0, 50.0, MENU_ICON_SIDE, MENU_ICON_SIDE);
        for icon in ActionIcon::ALL {
            let q = action_icon(&c, r, icon, ink);
            assert!(!q.is_empty(), "{icon:?} draws");
            let (x0, y0, x1, y1) = ((r.x - 2.0) * s, (r.y - 2.0) * s, (r.right() + 2.0) * s, (r.bottom() + 2.0) * s);
            for quad in &q {
                let [x, y, w, h] = quad.rect;
                assert!(x >= x0 && y >= y0 && x + w <= x1 && y + h <= y1, "{icon:?} at {s}x: {:?} outside its square", quad.rect);
                assert!((0..3).all(|i| (quad.tint[i] - ink[i] as f32 / 255.0).abs() < 0.004), "{icon:?}: in its ink");
            }
        }
    }
}
