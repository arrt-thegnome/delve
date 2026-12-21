//! letter-grid (S5): a grid of real letters (from a text, set in real type),
//! written in rows as wide as the skip so a skip sequence reads straight
//! down. The hit (found by a build script, never typed in by hand: the grid
//! asset) lights letter by letter, then says what it is.

use std::collections::BTreeMap;

use super::kit::{fin, Ctx};
use super::need;
use crate::canvas::{circle, Pen};
use crate::fonts::Face;
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Assets, Cue};

#[derive(Debug, Clone)]
pub struct Grid {
    word: String,
    skip: u32,
    rows: Vec<Vec<char>>,
    hit: Vec<(usize, usize)>,
    y: f32,
    cell: (f32, f32),
    size: f32,
    pub hit_every: Length,
}

/// 1st, 2nd, 3rd, 4th, 11th, 12th, 13th, 21st, 38th.
pub fn ordinal(n: u32) -> String {
    let teen = (11..=13).contains(&(n % 100));
    let suffix = if teen {
        "th"
    } else {
        match n % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    format!("{n}{suffix}")
}

impl Grid {
    /// The letters' size, px (checked against the smallest type at load).
    pub fn type_size(&self) -> f32 {
        self.size
    }

    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Grid, String> {
        o.known(&["grid", "y", "cell", "size", "hit_every"])?;
        need(cues, "grid", false, "the grid appearing")?;
        need(cues, "hit", false, "the first letter of the hit lighting")?;
        let name = o.str("grid", "the grid asset's name")?;
        let v = assets.json(&name)?;
        let a = Obj::new(&v, &format!("asset \"{name}\""))?;
        let rows: Vec<Vec<char>> = a.arr("rows", "the grid's rows of letters")?.iter().map(|r| r.as_str().unwrap_or("").chars().collect()).collect();
        if rows.is_empty() || rows.iter().any(|r| r.len() != rows[0].len() || r.is_empty()) {
            return Err(format!("asset \"{name}\": rows should be text rows, all the same length"));
        }
        let mut hit = Vec::new();
        for (i, h) in a.arr("hit", "the hit's letters as [row, column]")?.iter().enumerate() {
            let p = h.as_array().map(|p| p.iter().filter_map(serde_json::Value::as_u64).collect::<Vec<_>>()).unwrap_or_default();
            if p.len() != 2 || p[0] as usize >= rows.len() || p[1] as usize >= rows[0].len() {
                return Err(format!("asset \"{name}\": hit[{i}] should be [row, column] inside the grid"));
            }
            hit.push((p[0] as usize, p[1] as usize));
        }
        let word = a.str("word", "the word the hit spells")?;
        let spelled: String = hit.iter().map(|&(r, c)| rows[r][c]).collect();
        if spelled != word {
            return Err(format!("asset \"{name}\": the hit spells \"{spelled}\", not \"{word}\""));
        }
        let cell = o.obj("cell", "a cell's size: { \"w\", \"h\" } in px")?;
        cell.known(&["w", "h"])?;
        Ok(Grid {
            word,
            skip: a.plus("skip", "the skip")? as u32,
            rows,
            hit,
            y: o.num("y", "the grid's top, px")? as f32,
            cell: (cell.plus("w", "px")? as f32, cell.plus("h", "px")? as f32),
            size: o.plus("size", "the letters' size, px")? as f32,
            hit_every: Length::setting(o, "hit_every", "the time between one letter lighting and the next")?,
        })
    }

    fn found(&self) -> String {
        format!("{}: every {} letter", self.word, ordinal(self.skip))
    }

    pub fn strings(&self) -> Vec<(String, Face)> {
        let mut out: Vec<(String, Face)> = self.rows.iter().map(|r| (r.iter().collect::<String>(), Face::MonoMedium)).collect();
        out.push((self.found(), Face::MonoMedium));
        out
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let (cw, ch) = self.cell;
        let gx = cx.w() / 2.0 - (self.rows[0].len() as f32 * cw) / 2.0;
        let g = fin(t, cx.at("grid"), 0.5) as f32;
        let hit0 = cx.at("hit");
        if g > 0.0 {
            cx.c.save();
            cx.c.alpha(g);
            for (r, row) in self.rows.iter().enumerate() {
                for (k, letter) in row.iter().enumerate() {
                    let h = self.hit.iter().position(|&(hr, hc)| hr == r && hc == k);
                    let lit = h.map_or(0.0, |h| fin(t, hit0 + h as f64 * self.hit_every.secs, 0.15) as f32);
                    let (x, y) = (gx + (k as f32 + 0.5) * cw, self.y + (r as f32 + 0.5) * ch);
                    if lit > 0.0 {
                        if let Some(p) = circle(x, y - 1.0, 25.0) {
                            let c = cx.col("coral", lit);
                            cx.c.stroke(&p, c, &Pen::new(3.0));
                        }
                    }
                    let c = if lit > 0.0 { cx.col("coral", 0.5 + 0.5 * lit) } else { cx.col("bone", 0.55) };
                    cx.c.text_centered(cx.fonts, &letter.to_string(), Face::MonoMedium, self.size, x, y + 14.0, c);
                }
            }
            cx.c.restore();
        }
        // What the hit is, under the grid, once it has lit.
        let last = hit0 + (self.hit.len() as f64 - 1.0) * self.hit_every.secs;
        let ha = fin(t, last + 0.1, 0.4) as f32;
        if ha > 0.0 {
            cx.c.save();
            cx.c.alpha(ha);
            let (small, coral) = (cx.sheet.layout.small, cx.col("coral", 1.0));
            let y = self.y + self.rows.len() as f32 * ch + 44.0;
            let mid = cx.w() / 2.0;
            cx.c.text_centered(cx.fonts, &self.found(), Face::MonoMedium, small, mid, y, coral);
            cx.c.restore();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn ordinals_read_as_the_web_kit_writes_them() {
        let got: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 38, 111].into_iter().map(super::ordinal).collect();
        assert_eq!(got, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "38th", "111th"]);
    }
}
