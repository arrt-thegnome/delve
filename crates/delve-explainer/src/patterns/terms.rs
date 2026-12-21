//! terms (S6): type only. Words land one at a time, each on its own cue
//! ("Independent." "Rigid." "Predicts." "A mechanism."), and dim a little
//! once the payoff lands so the coral line leads. The payoff and the small
//! line under it are ordinary captions (the shot's `text`).

use std::collections::BTreeMap;

use super::kit::{caption, fin, Ctx};
use super::cue_name;
use crate::fonts::Face;
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Align, Cue, CueAt, Place, Rgb, TextItem};

#[derive(Debug, Clone)]
pub struct Terms {
    y: f32,
    step: f32,
    size: f32,
    pub terms: Vec<(String, String)>,
    pub dim: Option<(CueAt, f32, Length)>,
}

impl Terms {
    /// The terms' size, px (checked against the smallest type at load).
    pub fn type_size(&self) -> f32 {
        self.size
    }

    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Terms, String> {
        o.known(&["y", "step", "size", "terms", "dim"])?;
        let mut terms = Vec::new();
        for (i, tv) in o.arr("terms", "the words, each { \"cue\", \"text\" }")?.iter().enumerate() {
            let t = Obj::new(tv, &format!("{}[{i}]", o.here("terms")))?;
            t.known(&["cue", "text"])?;
            terms.push((cue_name(&t, "cue", cues, "the cue it lands on")?, t.str("text", "the word")?));
        }
        let dim = match o.opt_obj("dim")? {
            Some(d) => {
                d.known(&["cue", "after", "by", "for", "why"])?;
                let at = CueAt { cue: cue_name(&d, "cue", cues, "the cue the terms dim on")?, after: d.num_or("after", 0.0, "seconds after the cue (a duration)")? };
                Some((at, d.plus("by", "how much they dim, 0 to 1")?.min(1.0) as f32, Length::on_or(&d, 0.5, "how long the dim takes (a duration)")?))
            }
            None => None,
        };
        Ok(Terms { y: o.num("y", "the first term's baseline, px")? as f32, step: o.num("step", "px between terms")? as f32, size: o.plus("size", "px")? as f32, terms, dim })
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let dim = match &self.dim {
            Some((at, by, d)) => 1.0 - by * fin(cx.t, cx.shot.time(at), d.secs) as f32,
            None => 1.0,
        };
        let bone: Rgb = cx.sheet.colour("bone");
        for (k, (cue, text)) in self.terms.iter().enumerate() {
            let item = TextItem {
                at: CueAt { cue: cue.clone(), after: 0.0 },
                text: text.clone(),
                size: self.size,
                face: Face::Serif,
                color: bone,
                alpha: dim,
                place: Place::Y(0.0),
                align: Align::Center,
                line_height: 1.22,
                rise: 18.0,
                fade: 0.45,
                wrap: true,
            };
            let t0 = cx.at(cue);
            caption(cx, t0, &item, self.y + k as f32 * self.step);
        }
    }
}
