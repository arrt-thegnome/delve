//! end-card: optional avatar image and author/channel name rise in once;
//! the caption under it ("Sources in the description.") is the shot's text;
//! then the frame fades to black from the `fade` cue to the piece's end.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::kit::{clamp01, fin, Ctx};
use super::{cue_name, need};
use crate::fonts::Face;
use crate::json::Obj;
use crate::sheet::{Assets, Cue};

#[derive(Debug, Clone)]
pub struct End {
    image: Option<Rc<tiny_skia::Pixmap>>,
    on: String,
    size: f32,
    y: f32,
    pub name: String,
    name_y: f32,
}

impl End {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<End, String> {
        o.known(&["image", "on", "size", "y", "name", "name_y"])?;
        need(cues, "fade", false, "the fade to black, which runs to the piece's end")?;
        let on = if o.has("on") { cue_name(o, "on", cues, "the cue the end card rises in on")? } else { need(cues, "c", false, "the end card rising in").map(|_| "c".to_string())? };
        let image = if o.has("image") { Some(assets.image(&o.str("image", "the avatar's picture asset")?)?) } else { None };
        let size = if image.is_some() || o.has("size") { o.plus("size", "the avatar's size, px")? as f32 } else { 0.0 };
        let y = if image.is_some() || o.has("y") { o.num("y", "the avatar's top, px")? as f32 } else { 0.0 };
        let name = if o.has("name") { o.str("name", "the name on the end card")? } else { String::new() };
        let name_y = if !name.is_empty() || o.has("name_y") { o.num("name_y", "the name's baseline, px")? as f32 } else { 0.0 };
        Ok(End { image, on, size, y, name, name_y })
    }

    pub fn draw(&self, cx: &mut Ctx) -> f32 {
        let a = fin(cx.t, cx.at(&self.on), 0.5) as f32;
        if a > 0.0 {
            let mid = cx.w() / 2.0;
            cx.c.save();
            cx.c.alpha(a);
            if let Some(image) = &self.image {
                cx.c.image(image, mid - self.size / 2.0, self.y + (1.0 - a) * 16.0, self.size, self.size);
            }
            if !self.name.is_empty() {
                let (small, bone) = (cx.sheet.layout.small, cx.col("bone", 0.9));
                cx.c.text_centered(cx.fonts, &self.name, Face::MonoMedium, small, mid, self.name_y, bone);
            }
            cx.c.restore();
        }
        let fade = cx.at("fade");
        clamp01((cx.t - fade) / (cx.sheet.end - fade).max(1e-6)) as f32
    }
}
