//! `Asks::answered_by` (9.5c merge review, Gemini): a key that answers its
//! own ask counts even when nothing was written; any other key only called
//! the ask off.

use super::Asks;
use winit::keyboard::{Key, NamedKey};

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

#[test]
fn delete_answers_a_refused_put_back_and_an_arrow_only_calls_it_off() {
    let before = Asks { run: Some("1795900000".into()), ..Asks::default() };
    let after = Asks::default();
    assert!(after.answered_by(&before, &named(NamedKey::Delete), false), "⇧Delete answered (the put back was refused)");
    assert!(!after.answered_by(&before, &named(NamedKey::ArrowDown), false), "↓ called it off");
}

#[test]
fn shift_g_escape_and_enter_answer_the_paid_question_and_typing_doesnt() {
    let before = Asks { garden: true, ..Asks::default() };
    let after = Asks::default();
    for key in [Key::Character("G".into()), named(NamedKey::Escape), named(NamedKey::Enter)] {
        assert!(after.answered_by(&before, &key, false), "{key:?}");
    }
    assert!(!after.answered_by(&before, &named(NamedKey::ArrowUp), false));
}

#[test]
fn ctrl_s_answers_the_save_asks_and_a_typed_s_doesnt() {
    for before in [Asks { save: true, ..Asks::default() }, Asks { conflict: true, ..Asks::default() }] {
        let after = Asks::default();
        assert!(after.answered_by(&before, &Key::Character("s".into()), true), "{before:?}");
        assert!(!after.answered_by(&before, &Key::Character("s".into()), false), "a typed s isn't Ctrl+S");
    }
}

#[test]
fn nothing_was_answered_while_the_ask_still_waits() {
    let before = Asks { del_marks: None, armed: None, ..Asks::default() };
    assert!(!before.answered_by(&before, &named(NamedKey::Delete), false));
}
