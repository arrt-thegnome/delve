//! `delve link`'s tie and influence words, checked for `parse` (moved out
//! of `mod.rs` at the 7.7a merge, Dec 10 2026, to keep it under the line cap).

use crate::graph;
use crate::write::Role;

/// `link --funds|--steers OTHER [--when SPAN]`, checked: one OTHER for
/// both words, no `--child-of`, `--parent-of` or `--jump-to` beside them
/// (the tie says which way: ID acts, so OTHER is its child), not with
/// `--influence`, and `--when` only with one of them. Sets `link`.
/// `--served GROUP [--when SPAN] [--as ROLE]` and `--authored OTHER` (step
/// 7.5b) stand alone: ID is the person, below the group it served (OTHER
/// is its parent) and above what it authored (OTHER is its child).
pub(super) fn tie_option(words: &[(String, String)], (when, role): (Option<String>, Option<String>), link: &mut Option<(Role, String)>, influence: bool) -> Result<crate::write::Tie, String> {
    let Some((_, other)) = words.first() else {
        return Err(if role.is_some() { "--as goes with --served (the role in words)" } else { "--when goes with --funds, --steers, --served, --taught, --worked-with or --related (a year or span)" }.into());
    };
    let has = |flag: &str| words.iter().any(|(w, _)| w == flag);
    // A crux (step 7.6a): OTHER is a question under ID, the question it splits.
    if has("--crux") {
        if words.len() > 1 {
            return Err("--crux stands alone: one link, one word (not with a tie or contact word)".into());
        }
        if link.is_some() || influence {
            return Err("--crux says which way the link runs (OTHER is a crux under ID, its question); give it without --child-of, --parent-of, --jump-to or --influence".into());
        }
        if when.is_some() || role.is_some() {
            return Err("--crux takes no --when or --as (a crux is a question, not a tie)".into());
        }
        *link = Some((Role::Parent, other.clone()));
        return Ok(crate::write::Tie { crux: Some(true), ..Default::default() });
    }
    // A contact link (step 7.5e): a jump between two people, ID's line.
    if let Some(contact) = words.iter().find_map(|(w, _)| graph::Contact::parse(w.trim_start_matches('-'))) {
        let word = contact.word();
        if words.len() > 1 {
            return Err(format!("--{word} stands alone: one link, one contact word (not with another --taught, --worked-with or --related, or a tie word)"));
        }
        if link.is_some() || influence {
            return Err(format!("--{word} is a jump between two people; give it without --child-of, --parent-of, --jump-to or --influence"));
        }
        if role.is_some() {
            return Err("--as goes with --served (the role in words)".into());
        }
        *link = Some((Role::Jump, other.clone()));
        return Ok(crate::write::Tie { contact: Some(contact), when, ..Default::default() });
    }
    if has("--served") || has("--authored") {
        let word = if has("--served") { "--served" } else { "--authored" };
        if words.len() > 1 {
            return Err(format!("{word} stands alone: one link, one kind of tie (not with --funds, --steers or another --served or --authored)"));
        }
        if link.is_some() || influence {
            return Err(format!("{word} says which way the link runs (a person sits below the groups they served, above what they authored); give it without --child-of, --parent-of, --jump-to or --influence"));
        }
        if role.is_some() && word == "--authored" {
            return Err("--as goes with --served (the role in words)".into());
        }
        if when.is_some() && word == "--authored" {
            return Err("--authored takes no --when (a work has its own when:)".into());
        }
        *link = Some((if word == "--served" { Role::Child } else { Role::Parent }, other.clone()));
        return Ok(crate::write::Tie { served: word == "--served", authored: word == "--authored", when, role, ..Default::default() });
    }
    if role.is_some() {
        return Err("--as goes with --served (the role in words)".into());
    }
    if words.iter().any(|(_, o)| o != other) {
        return Err("--funds and --steers name the same group: one tie, one line".into());
    }
    if link.is_some() {
        return Err("--funds and --steers say which way the link runs (ID acts, OTHER is its child); give them without --child-of, --parent-of or --jump-to".into());
    }
    if influence {
        return Err("a tie can't also be an influence: give --funds or --steers, or --influence".into());
    }
    if words.len() != words.iter().map(|(w, _)| w).collect::<std::collections::BTreeSet<_>>().len() {
        return Err("give --funds and --steers once each".into());
    }
    *link = Some((Role::Parent, other.clone()));
    Ok(crate::write::Tie { funds: has("--funds"), steers: has("--steers"), when, ..Default::default() })
}

/// `link --influence`'s words, checked: `--known` is required (new links
/// are written complete), `--via` takes only the six carriers, one of
/// `--pushed` or `--pulled`, and not on a jump.
pub(super) fn influence_words(known: Option<&str>, via: &[String], push: &[String], role: Option<Role>) -> Result<crate::write::Influence, String> {
    if role == Some(Role::Jump) {
        return Err("--influence goes with --child-of or --parent-of, not --jump-to".into());
    }
    let known = known.ok_or("--influence needs --known own-words, exposure or inference (how the influence is known)")?;
    let known = graph::Known::parse(known).ok_or(format!("--known '{known}' isn't own-words, exposure or inference"))?;
    let via = via.iter().map(|c| crate::write::carrier_word(c)).collect::<Result<Vec<_>, _>>().map_err(|e| format!("--via: {e}"))?;
    let push = match push {
        [] => None,
        [one] => graph::Push::parse(one.trim_start_matches('-')),
        _ => return Err("give one of --pushed or --pulled".into()),
    };
    Ok(crate::write::Influence { known, via, push })
}
