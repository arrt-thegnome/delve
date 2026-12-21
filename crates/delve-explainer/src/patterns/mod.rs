//! The shot patterns, built once and set by the cue sheet: a new piece needs
//! new code only when it brings a new kind of shot. Each pattern reads its
//! settings at load (worded errors for a missing or wrong one) and draws its
//! picture as a pure function of time; the captions, the picture's label
//! strip and the source line are drawn by the kit for every pattern.
//!
//! Motion is one-shot: every move happens once, on its cue, and holds.

pub mod kit;
pub mod chart;
pub mod crowd;
mod end;
mod grid;
pub mod loops;
mod map;
mod ridge;
mod tear;
mod terms;

use std::collections::BTreeMap;

use super::fonts::Face;
use super::json::Obj;
use super::lengths::Length;
use super::sheet::{Assets, Cue, CueAt};
use kit::Ctx;

pub const NAMES: [&str; 10] = ["map-fit", "map-links", "tear", "ridge", "letter-grid", "terms", "loop", "end-card", "crowd", "chart"];

#[derive(Debug, Clone)]
pub enum Pattern {
    /// S1: two coastlines on a globe; one turns onto the other about a pole,
    /// then the continental edge draws on in coral.
    MapFit(map::Fit),
    /// S3: the fitted globe; lines drawn across the join, each with a label.
    MapLinks(map::Links),
    /// S2: a sheet of newsprint (bars, not letters) tears, parts, fits back,
    /// and its lines of print light across the tear.
    Tear(tear::Tear),
    /// S4: a mid-ocean ridge from above, mirrored stripes riding outward.
    Ridge(ridge::Ridge),
    /// S5: a grid of real letters with a skip sequence lighting in turn.
    LetterGrid(grid::Grid),
    /// A feedback loop: labelled nodes on a ring, a coral dot that goes
    /// round once per pass cue and stops (cybernetics S2 to S4).
    Loop(Box<loops::Loop>),
    /// S6: words built term by term, then the line that lands.
    Terms(terms::Terms),
    /// S7: the closing card with the engraved avatar, then the fade out.
    EndCard(end::End),
    /// A few big cores stepping through sums one at a time, over a field of
    /// small ones that all light at once (GPU vs CPU S3).
    Crowd(Box<crowd::Crowd>),
    /// A line that draws itself and bends, or bars that grow and compare
    /// (GPU vs CPU S4, S6, S7).
    Chart(Box<chart::Chart>),
}

/// A cue the pattern needs, checked at load: there, and with a `for` if
/// the move takes a while.
pub fn need(cues: &BTreeMap<String, Cue>, name: &str, with_for: bool, what: &str) -> Result<(), String> {
    match cues.get(name) {
        None => Err(format!("needs a cue \"{name}\" ({what})")),
        Some(c) if with_for && c.dur.is_none() => Err(format!("cue \"{name}\" needs a \"for\" (how long {what} takes)")),
        Some(_) => Ok(()),
    }
}

/// A `{ "cue": name, "after": seconds }` setting.
pub fn cue_ref(o: &Obj, key: &str, cues: &BTreeMap<String, Cue>, what: &str) -> Result<CueAt, String> {
    let r = o.obj(key, &format!("{what}: {{ \"cue\": name, \"after\": seconds }}"))?;
    r.known(&["cue", "after"])?;
    let cue = r.str("cue", what)?;
    if !cues.contains_key(&cue) {
        return Err(format!("{} is \"{cue}\", which isn't one of this shot's cues", r.here("cue")));
    }
    Ok(CueAt { cue, after: r.num_or("after", 0.0, "seconds after the cue (a duration)")? })
}

/// A cue name given in settings.
pub fn cue_name(o: &Obj, key: &str, cues: &BTreeMap<String, Cue>, what: &str) -> Result<String, String> {
    let cue = o.str(key, what)?;
    if !cues.contains_key(&cue) {
        return Err(format!("{} is \"{cue}\", which isn't one of this shot's cues ({})", o.here(key), cues.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    Ok(cue)
}

impl Pattern {
    pub fn parse(name: &str, o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Pattern, String> {
        Ok(match name {
            "map-fit" => Pattern::MapFit(map::Fit::parse(o, cues, assets)?),
            "map-links" => Pattern::MapLinks(map::Links::parse(o, cues, assets)?),
            "tear" => Pattern::Tear(tear::Tear::parse(o, cues)?),
            "ridge" => Pattern::Ridge(ridge::Ridge::parse(o, cues)?),
            "letter-grid" => Pattern::LetterGrid(grid::Grid::parse(o, cues, assets)?),
            "loop" => Pattern::Loop(Box::new(loops::Loop::parse(o, cues)?)),
            "terms" => Pattern::Terms(terms::Terms::parse(o, cues)?),
            "end-card" => Pattern::EndCard(end::End::parse(o, cues, assets)?),
            "crowd" => Pattern::Crowd(Box::new(crowd::Crowd::parse(o, cues)?)),
            "chart" => Pattern::Chart(Box::new(chart::Chart::parse(o, cues, assets)?)),
            other => return Err(format!("\"{other}\" isn't a pattern Delve has ({})", NAMES.join(", "))),
        })
    }

    /// Draws the picture; returns how far the frame has faded to black.
    pub fn draw(&self, cx: &mut Ctx) -> f32 {
        match self {
            Pattern::MapFit(p) => p.draw(cx),
            Pattern::MapLinks(p) => p.draw(cx),
            Pattern::Tear(p) => p.draw(cx),
            Pattern::Ridge(p) => p.draw(cx),
            Pattern::LetterGrid(p) => p.draw(cx),
            Pattern::Loop(p) => p.draw(cx),
            Pattern::Terms(p) => p.draw(cx),
            Pattern::EndCard(p) => return p.draw(cx),
            Pattern::Crowd(p) => p.draw(cx),
            Pattern::Chart(p) => p.draw(cx),
        }
        0.0
    }

    /// The type sizes its settings set, as (setting, px): each is checked
    /// against the sheet's smallest type at load. Patterns that draw at
    /// `layout.small` have none.
    pub fn type_sizes(&self) -> Vec<(&'static str, f32)> {
        match self {
            Pattern::MapLinks(p) => vec![("rows.size", p.type_size())],
            Pattern::LetterGrid(p) => vec![("size", p.type_size())],
            Pattern::Loop(p) => vec![("size", p.type_size())],
            Pattern::Terms(p) => vec![("size", p.type_size())],
            Pattern::Crowd(p) => p.type_sizes(),
            Pattern::Chart(p) => p.type_sizes(),
            Pattern::MapFit(_) | Pattern::Tear(_) | Pattern::Ridge(_) | Pattern::EndCard(_) => Vec::new(),
        }
    }

    /// Every move's length its settings give (a default too), for the check
    /// (`lengths.rs`); a cue's `for` is the cue's. Every pattern is named,
    /// so a new one has to say which lengths it has.
    pub fn lengths(&self) -> Vec<&Length> {
        match self {
            Pattern::MapFit(p) => vec![&p.appear],
            Pattern::MapLinks(p) => vec![&p.draw],
            Pattern::Tear(p) => vec![&p.row_every],
            Pattern::Ridge(p) => vec![&p.appear_for],
            Pattern::LetterGrid(p) => vec![&p.hit_every],
            Pattern::Loop(p) => p.lengths(),
            Pattern::Terms(p) => p.dim.iter().map(|(_, _, d)| d).collect(),
            Pattern::EndCard(_) => Vec::new(),
            Pattern::Crowd(p) => p.lengths(),
            Pattern::Chart(p) => p.lengths(),
        }
    }

    /// The pattern's own on-screen strings, with their faces.
    pub fn strings(&self) -> Vec<(String, Face)> {
        match self {
            Pattern::MapLinks(p) => p.strings(),
            Pattern::Ridge(p) => vec![(p.crest_label.clone(), Face::MonoMedium)],
            Pattern::LetterGrid(p) => p.strings(),
            Pattern::Loop(p) => p.strings(),
            Pattern::Terms(p) => p.terms.iter().map(|(_, t)| (t.clone(), Face::Serif)).collect(),
            Pattern::EndCard(p) => {
                if p.name.is_empty() {
                    Vec::new()
                } else {
                    vec![(p.name.clone(), Face::MonoMedium)]
                }
            }
            Pattern::Crowd(p) => p.strings(),
            Pattern::Chart(p) => p.strings(),
            Pattern::MapFit(_) | Pattern::Tear(_) => Vec::new(),
        }
    }
}
