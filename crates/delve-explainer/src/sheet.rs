//! The cue sheet, v1: one JSON file that fully describes an explainer (frame,
//! palette, shots with their pattern and settings, cues, steps, sounds).
//! The format is written up in `docs/explainer-cues.md`.
//!
//! The rule the web prototype's `warp.ts` lacked: a number of seconds is a
//! **time** only as `at` (in a shot's `cues`, a step's `start` and `settle`,
//! the piece's `end`); everything else in seconds is a **duration** (`for`,
//! `after`). Step mode moves times and never durations, and it knows which
//! is which from the format, not from key names.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde_json::Value;

use super::fonts::Face;
use super::json::{item_path, Obj};
use super::lengths::{not_a_move, Length};
use super::patterns::Pattern;

pub const FORMAT: &str = "delve-explainer";
pub const VERSION: f64 = 1.0;
/// The smallest type a sheet may draw, px: 12 px on a phone at 1080 wide.
pub const MIN_TYPE: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(hex: &str) -> Option<Rgb> {
        let h = hex.strip_prefix('#')?;
        if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some(Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }
}

/// A moment in a shot: when it starts (`at`, a time) and, for a move that
/// takes a while, how long (`for`, a duration) and maybe why that long.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub at: f64,
    pub dur: Option<f64>,
    pub why: Option<String>,
}

/// "This long after that cue": a reference that moves with its cue.
#[derive(Debug, Clone, PartialEq)]
pub struct CueAt {
    pub cue: String,
    pub after: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// The first row's baseline, in px from the top.
    Y(f32),
    /// px below the item before it (its last row's line).
    Gap(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Center,
    Left,
}

/// A caption or label: words that rise a little and fade in once on a cue.
#[derive(Debug, Clone, PartialEq)]
pub struct TextItem {
    pub at: CueAt,
    pub text: String,
    pub size: f32,
    pub face: Face,
    pub color: Rgb,
    pub alpha: f32,
    pub place: Place,
    pub align: Align,
    pub line_height: f32,
    pub rise: f32,
    pub fade: f64,
    pub wrap: bool,
}

/// A line of small type on its own dark strip: the source under a shot, or
/// a picture's own label ("diagram, not a survey") above it.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub at: CueAt,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Shot {
    pub id: String,
    pub pattern: Pattern,
    pub cues: BTreeMap<String, Cue>,
    pub text: Vec<TextItem>,
    pub strip: Option<Note>,
    pub source: Option<Note>,
}

impl Shot {
    pub fn start(&self) -> f64 {
        self.cues["start"].at
    }
    /// A cue's time (every name a pattern reads was checked at load).
    pub fn at(&self, cue: &str) -> f64 {
        self.cues.get(cue).map_or(0.0, |c| c.at)
    }
    pub fn dur(&self, cue: &str) -> f64 {
        self.cues.get(cue).and_then(|c| c.dur).unwrap_or(0.0)
    }
    pub fn time(&self, r: &CueAt) -> f64 {
        self.at(&r.cue) + r.after
    }
}

/// One effect for a step's sound (synthesised in wave 3, as `sound/build`
/// does today): which voice, on which of the step's cues, and its numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub cue: String,
    pub after: f64,
    pub voice: String,
    pub params: BTreeMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub id: String,
    pub shot: usize,
    /// When its first move begins and when its last one (fades included) has
    /// finished, in piece time.
    pub start: f64,
    pub settle: f64,
    /// The cues it holds, as (shot index, cue name).
    pub cues: Vec<(usize, String)>,
    pub page: String,
    pub source: String,
    /// How long autoplay holds it still to read, if the sheet says.
    pub read: Option<f64>,
    /// Loaded and checked now; wave 3's player and export play them.
    #[allow(dead_code, reason = "read by wave 3's player and export")]
    pub sounds: Vec<Sound>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub margin: f32,
    pub text_width: f32,
    pub foot_y: f32,
    pub small: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Post {
    pub vignette: f32,
    pub shoulder: bool,
    pub bloom: Bloom,
}

/// The glow round bright lines: `post.bloom` and its three settings, with
/// the web engine's defaults. A strength of 0 (the default) is off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bloom {
    /// How strongly bright things glow, 0 to 2.
    pub strength: f32,
    /// The linear brightness the soft knee is centred on: the glow starts
    /// at `threshold - knee` (0.35 at the defaults) and is full above
    /// `threshold + knee`.
    pub threshold: f32,
    /// How soft that start is.
    pub knee: f32,
    /// How far the glow spreads, 0 to 1.
    pub radius: f32,
}

impl Default for Bloom {
    fn default() -> Bloom {
        Bloom { strength: 0.0, threshold: 0.85, knee: 0.5, radius: 0.75 }
    }
}

#[derive(Debug, Clone)]
pub struct Sheet {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub palette: BTreeMap<String, Rgb>,
    pub background: Rgb,
    pub layout: Layout,
    pub post: Post,
    pub crossfade: f64,
    pub end: f64,
    pub margin: f64,
    /// The check refuses a move's length off the five (`lengths.rs`).
    pub strict_lengths: bool,
    pub shots: Vec<Shot>,
    pub steps: Vec<Step>,
}

impl Sheet {
    pub fn colour(&self, name: &str) -> Rgb {
        self.palette.get(name).copied().unwrap_or(Rgb(255, 0, 255))
    }

    /// Every string the piece puts on screen, with its face (for the glyph
    /// check); the patterns add their own.
    pub fn strings(&self) -> Vec<(String, Face)> {
        let mut out = Vec::new();
        for shot in &self.shots {
            for item in &shot.text {
                out.push((item.text.clone(), item.face));
            }
            for note in shot.strip.iter().chain(shot.source.iter()) {
                out.push((note.text.clone(), Face::Mono));
            }
            out.extend(shot.pattern.strings());
        }
        out
    }

    pub fn load(path: &Path) -> Result<Sheet, String> {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let text = std::fs::read_to_string(path).map_err(|e| format!("can't read the cue sheet {}: {e}", path.display()))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Sheet::parse(&text, &dir).map_err(|e| format!("{name}: {e}"))
    }

    /// The sheet from its text; assets are found from `dir`.
    pub fn parse(text: &str, dir: &Path) -> Result<Sheet, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("isn't valid JSON (line {}, column {}: {e})", e.line(), e.column()))?;
        let top = Obj::new(&v, "")?;
        top.known(&["format", "version", "title", "frame", "palette", "background", "layout", "post", "crossfade", "end", "assets", "shots", "margin", "strict_lengths", "steps"])?;
        let format = top.str("format", "\"delve-explainer\"")?;
        if format != FORMAT {
            return Err(format!("format is \"{format}\"; a cue sheet says \"{FORMAT}\""));
        }
        let version = top.num("version", "the format's version, 1")?;
        if version != VERSION {
            return Err(format!("version is {version}; this Delve reads version {VERSION}"));
        }
        let title = top.str("title", "the piece's name")?;

        let frame = top.obj("frame", "the frame's size in px, { \"width\": 1080, \"height\": 1920 }")?;
        frame.known(&["width", "height"])?;
        let size = |key: &str| -> Result<u32, String> {
            let n = frame.num(key, "px")?;
            if n < 16.0 || n > 8192.0 || n.fract() != 0.0 {
                return Err(format!("{} is {n}; it should be a whole number of px from 16 to 8192", frame.here(key)));
            }
            Ok(n as u32)
        };
        let (width, height) = (size("width")?, size("height")?);

        let pal = top.obj("palette", "the colours by name, each \"#rrggbb\"")?;
        let mut palette = BTreeMap::new();
        for (name, value) in pal.entries() {
            let hex = value.as_str().ok_or_else(|| format!("palette.{name} should be a colour like \"#eee9df\""))?;
            let rgb = Rgb::parse(hex).ok_or_else(|| format!("palette.{name} is \"{hex}\"; a colour is written \"#rrggbb\""))?;
            palette.insert(name.clone(), rgb);
        }
        // The kit and the patterns draw with these by name.
        let missing: Vec<&str> = KIT_COLOURS.iter().copied().filter(|n| !palette.contains_key(*n)).collect();
        if !missing.is_empty() {
            return Err(format!("palette is missing {}; the patterns draw with {}", missing.join(", "), KIT_COLOURS.join(", ")));
        }
        let colour =|name: &str, path: &str| -> Result<Rgb, String> {
            palette.get(name).copied().ok_or_else(|| format!("{path} is \"{name}\", which isn't in the palette ({})", palette.keys().cloned().collect::<Vec<_>>().join(", ")))
        };
        let background = colour(&top.str("background", "the palette colour behind every shot")?, "background")?;

        let layout = match top.opt_obj("layout")? {
            Some(o) => {
                o.known(&["margin", "text_width", "foot_y", "small"])?;
                Layout {
                    margin: o.plus_or("margin", 90.0, "the side margin, px")? as f32,
                    text_width: o.plus_or("text_width", width as f64 - 220.0, "how wide captions wrap, px")? as f32,
                    foot_y: o.plus_or("foot_y", 1430.0, "the source line's baseline, px")? as f32,
                    small: o.plus_or("small", MIN_TYPE as f64, "the smallest type, px")? as f32,
                }
            }
            None => Layout { margin: 90.0, text_width: width as f32 - 220.0, foot_y: 1430.0, small: MIN_TYPE },
        };
        if layout.small < MIN_TYPE {
            return Err(format!("layout.small is {} px; the smallest type is {MIN_TYPE} px (12 px on a phone), so it can't go lower", layout.small));
        }
        let post = match top.opt_obj("post")? {
            Some(o) => {
                o.known(&["vignette", "shoulder", "bloom", "bloom_threshold", "bloom_knee", "bloom_radius"])?;
                // A number from 0 up to `max`, or its default; refused in words.
                let ranged = |key: &str, default: f32, max: f64, what: &str| -> Result<f32, String> {
                    let n = o.plus_or(key, default as f64, &format!("{what}, 0 to {max}"))?;
                    if n > max {
                        return Err(format!("{} is {n}; it's {what}, 0 to {max}", o.here(key)));
                    }
                    Ok(n as f32)
                };
                let vignette = ranged("vignette", 0.0, 1.0, "how much the corners darken")?;
                let d = Bloom::default();
                let bloom = Bloom {
                    strength: ranged("bloom", d.strength, 2.0, "how strongly bright lines glow")?,
                    threshold: ranged("bloom_threshold", d.threshold, 2.0, "the linear brightness its soft knee is centred on")?,
                    knee: ranged("bloom_knee", d.knee, 1.0, "how softly the glow starts")?,
                    radius: ranged("bloom_radius", d.radius, 1.0, "how far the glow spreads")?,
                };
                Post { vignette, shoulder: o.bool_or("shoulder", false, "the web engine's soft highlight roll-off")?, bloom }
            }
            None => Post { vignette: 0.0, shoulder: false, bloom: Bloom::default() },
        };
        let crossfade = top.dur_or("crossfade", 0.0, "how long one shot cross-fades into the next")?;
        let end = top.time("end", "when the piece ends")?;
        let margin = top.dur_or("margin", 0.15, "the still pause step mode leaves after each step")?;
        let strict_lengths = top.bool_or("strict_lengths", false, "whether the check holds every move to the five named lengths")?;

        let mut assets = Assets::new(dir, top.opt_obj("assets")?)?;

        let shot_list = top.arr("shots", "shots")?;
        if shot_list.is_empty() {
            return Err("shots is empty; a piece needs at least one shot".into());
        }
        let mut shots: Vec<Shot> = Vec::new();
        for (i, sv) in shot_list.iter().enumerate() {
            let path = item_path("shots", i, sv);
            let shot = parse_shot(sv, &path, &colour, &layout, &mut assets)?;
            if shots.iter().any(|s| s.id == shot.id) {
                return Err(format!("{path}: two shots are called \"{}\"", shot.id));
            }
            if let Some(prev) = shots.last() {
                if shot.start() <= prev.start() {
                    return Err(format!("{path} starts at {} s, not after {} \"{}\" ({} s): shots run in order", shot.start(), "the shot before", prev.id, prev.start()));
                }
            }
            shots.push(shot);
        }
        let last_start = shots.last().map_or(0.0, Shot::start);
        if end <= last_start {
            return Err(format!("end is at {end} s, not after the last shot's start ({last_start} s)"));
        }

        let step_list = top.arr("steps", "steps")?;
        let mut steps: Vec<Step> = Vec::new();
        for (i, sv) in step_list.iter().enumerate() {
            let path = item_path("steps", i, sv);
            let step = parse_step(sv, &path, &shots)?;
            if steps.iter().any(|s| s.id == step.id) {
                return Err(format!("{path}: two steps are called \"{}\"", step.id));
            }
            steps.push(step);
        }
        let sheet = Sheet { title, width, height, palette, background, layout, post, crossfade, end, margin, strict_lengths, shots, steps };
        check_steps(&sheet)?;
        // Captions wrap by themselves; a line break or tab would be drawn
        // over the line before it.
        if let Some((text, _)) = sheet.strings().into_iter().find(|(t, _)| t.chars().any(char::is_control)) {
            return Err(format!("\"{}\" has a line break or other control character; on-screen text wraps by itself", text.escape_debug()));
        }
        Ok(sheet)
    }
}

fn parse_cue_at(o: &Obj, cues: &BTreeMap<String, Cue>, what: &str) -> Result<CueAt, String> {
    let cue = o.str("cue", &format!("the name of this shot's cue {what}"))?;
    if !cues.contains_key(&cue) {
        return Err(format!("{} is \"{cue}\", which isn't one of this shot's cues ({})", o.here("cue"), cues.keys().cloned().collect::<Vec<_>>().join(", ")));
    }
    let after = o.num_or("after", 0.0, "seconds after the cue (a duration)")?;
    Ok(CueAt { cue, after })
}

fn parse_shot(sv: &Value, path: &str, colour: &dyn Fn(&str, &str) -> Result<Rgb, String>, layout: &Layout, assets: &mut Assets) -> Result<Shot, String> {
    let o = Obj::new(sv, path)?;
    o.known(&["id", "pattern", "cues", "settings", "text", "strip", "source"])?;
    let id = o.str("id", "the shot's name")?;
    let cues_o = o.obj("cues", "the shot's cues by name, each { \"at\": seconds } and maybe \"for\"")?;
    let mut cues = BTreeMap::new();
    for (name, _) in cues_o.entries() {
        {
            let c = cues_o.obj(name, "a cue")?;
            c.known(&["at", "for", "why"])?;
            let at = c.plus("at", "when it happens, in seconds into the piece (a time)")?;
            let length = Length::on(&c, "how long it takes, in seconds (a duration)")?;
            cues.insert(name.clone(), Cue { at, dur: length.as_ref().map(|l| l.secs), why: length.and_then(|l| l.why) });
        }
    }
    if !cues.contains_key("start") {
        return Err(format!("{path}.cues has no \"start\" (when the shot begins: {{ \"at\": seconds }})"));
    }
    let pattern_name = o.str("pattern", "which shot pattern draws it")?;
    let settings = match sv.get("settings") {
        Some(v) => v.clone(),
        None => Value::Object(Default::default()),
    };
    let settings_path = format!("{path}.settings");
    let pattern = Pattern::parse(&pattern_name, &Obj::new(&settings, &settings_path)?, &cues, assets).map_err(|e| format!("{path} ({pattern_name}): {e}"))?;
    for (setting, size) in pattern.type_sizes() {
        if size < layout.small {
            return Err(format!("{settings_path}.{setting} is {size} px, below the smallest type ({} px)", layout.small));
        }
    }

    let mut text = Vec::new();
    if let Some(items) = o.opt_arr("text", "captions and labels")? {
        for (i, iv) in items.iter().enumerate() {
            let ip = format!("{path}.text[{i}]");
            let t = Obj::new(iv, &ip)?;
            t.known(&["cue", "after", "text", "size", "face", "color", "alpha", "y", "gap", "align", "line_height", "rise", "fade", "wrap"])?;
            let at = parse_cue_at(&t, &cues, "it lands on")?;
            let face_name = t.opt_str("face", "a face")?.unwrap_or_else(|| "serif".into());
            let face = Face::parse(&face_name).ok_or_else(|| format!("{ip}.face is \"{face_name}\"; the faces are {}", Face::ALL.map(Face::name).join(", ")))?;
            let color = colour(&t.opt_str("color", "a palette colour")?.unwrap_or_else(|| "bone".into()), &format!("{ip}.color"))?;
            let place = match (t.has("y"), t.has("gap")) {
                (true, false) => Place::Y(t.num("y", "the first row's baseline, px")? as f32),
                (false, true) => Place::Gap(t.num("gap", "px below the item before")? as f32),
                _ => return Err(format!("{ip} needs one of \"y\" (its baseline, px) or \"gap\" (px below the item before), not both or neither")),
            };
            if i == 0 && matches!(place, Place::Gap(_)) {
                return Err(format!("{ip} has a \"gap\" but no item before it: give it a \"y\""));
            }
            let align = match t.opt_str("align", "center or left")?.as_deref() {
                None | Some("center") => Align::Center,
                Some("left") => Align::Left,
                Some(other) => return Err(format!("{ip}.align is \"{other}\"; it's center or left")),
            };
            let size = t.plus_or("size", 58.0, "px")? as f32;
            if size < layout.small {
                return Err(format!("{ip}.size is {size} px, below the smallest type ({} px)", layout.small));
            }
            not_a_move(&t, "fade")?;
            text.push(TextItem {
                at,
                text: t.str("text", "the words")?,
                size,
                face,
                color,
                alpha: t.plus_or("alpha", 1.0, "0 to 1")?.min(1.0) as f32,
                place,
                align,
                line_height: t.plus_or("line_height", 1.22, "rows apart, times the size")? as f32,
                rise: t.num_or("rise", 18.0, "px it rises as it fades in")? as f32,
                fade: t.plus_or("fade", 0.45, "seconds its fade takes (a duration)")?,
                wrap: t.bool_or("wrap", true, "whether it wraps to the text width")?,
            });
        }
    }
    let note = |key: &str| -> Result<Option<Note>, String> {
        match o.opt_obj(key)? {
            Some(n) => {
                n.known(&["cue", "after", "text"])?;
                Ok(Some(Note { at: parse_cue_at(&n, &cues, "it appears on")?, text: n.str("text", "the words")? }))
            }
            None => Ok(None),
        }
    };
    let strip = note("strip")?;
    let source = note("source")?;
    Ok(Shot { id, pattern, cues, text, strip, source })
}

fn parse_step(sv: &Value, path: &str, shots: &[Shot]) -> Result<Step, String> {
    let o = Obj::new(sv, path)?;
    o.known(&["id", "shot", "start", "settle", "cues", "page", "source", "read", "sounds"])?;
    let id = o.str("id", "the step's name")?;
    let shot_id = o.str("shot", "the shot it's in")?;
    let shot = shots.iter().position(|s| s.id == shot_id).ok_or_else(|| format!("{path}.shot is \"{shot_id}\", which isn't a shot"))?;
    let start = o.time("start", "when its first move begins")?;
    let settle = o.time("settle", "when its last move has finished")?;
    if settle < start {
        return Err(format!("{path} settles ({settle} s) before it starts ({start} s)"));
    }
    let mut cues = Vec::new();
    for (i, cv) in o.arr("cues", "\"shot.cue\" names")?.iter().enumerate() {
        let name = cv.as_str().ok_or_else(|| format!("{path}.cues[{i}] should be a cue name like \"fit.caption\""))?;
        let (s, c) = name.split_once('.').ok_or_else(|| format!("{path}.cues[{i}] is \"{name}\"; a cue is named \"shot.cue\""))?;
        let si = shots.iter().position(|x| x.id == s).ok_or_else(|| format!("{path}.cues[{i}] is \"{name}\", but there's no shot \"{s}\""))?;
        if !shots[si].cues.contains_key(c) {
            return Err(format!("{path}.cues[{i}] is \"{name}\", but shot \"{s}\" has no cue \"{c}\""));
        }
        if si != shot {
            return Err(format!("{path}.cues[{i}] is \"{name}\", in shot \"{s}\"; a step holds cues of its own shot (\"{shot_id}\")"));
        }
        cues.push((si, c.to_string()));
    }
    let page = o.str("page", "the library page it rests on (its id)")?;
    if page.is_empty() || !page.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("{path}.page is \"{page}\"; a library page id is lower-case words joined by -"));
    }
    let source = o.opt_str("source", "the source line")?.unwrap_or_default();
    let read = if o.has("read") { Some(o.dur("read", "how long autoplay holds it to read")?) } else { None };
    let mut sounds = Vec::new();
    if let Some(list) = o.opt_arr("sounds", "sound effects")? {
        for (i, s) in list.iter().enumerate() {
            let sp = format!("{path}.sounds[{i}]");
            let so = Obj::new(s, &sp)?;
            let cue = so.str("cue", "the step's cue it plays on")?;
            if !cues.iter().any(|(si, c)| format!("{}.{c}", shots[*si].id) == cue) {
                return Err(format!("{sp}.cue is \"{cue}\", which isn't one of this step's cues"));
            }
            let voice = so.str("voice", "which synthesised sound")?;
            let after = so.num_or("after", 0.0, "seconds after the cue (a duration)")?;
            not_a_move(&so, "for")?;
            let mut params = BTreeMap::new();
            if let Some(map) = s.as_object() {
                for (k, v) in map {
                    if matches!(k.as_str(), "cue" | "voice" | "after" | "_") {
                        continue;
                    }
                    let n = v.as_f64().ok_or_else(|| format!("{sp}.{k} should be a number"))?;
                    params.insert(k.clone(), n);
                }
            }
            sounds.push(Sound { cue, after, voice, params });
        }
    }
    Ok(Step { id, shot, start, settle, cues, page, source, read, sounds })
}

/// The palette names the kit and the patterns draw with; every sheet has them.
pub const KIT_COLOURS: [&str; 6] = ["ink", "ink2", "bone", "ash", "graphite", "coral"];

/// Every cue belongs to exactly one step, each in its window, steps in order.
fn check_steps(sheet: &Sheet) -> Result<(), String> {
    if sheet.steps.is_empty() {
        return Err("steps is empty; a piece needs at least one step".into());
    }
    let mut owner: HashMap<(usize, &str), &str> = HashMap::new();
    for step in &sheet.steps {
        for (si, c) in &step.cues {
            if let Some(other) = owner.insert((*si, c.as_str()), step.id.as_str()) {
                return Err(format!("cue \"{}.{c}\" is in two steps, \"{other}\" and \"{}\"", sheet.shots[*si].id, step.id));
            }
        }
    }
    for (si, shot) in sheet.shots.iter().enumerate() {
        for name in shot.cues.keys() {
            if !owner.contains_key(&(si, name.as_str())) {
                return Err(format!("cue \"{}.{name}\" is in no step; every cue belongs to exactly one step (a step's \"cues\")", shot.id));
            }
        }
    }
    for (j, step) in sheet.steps.iter().enumerate() {
        if j > 0 {
            let prev = &sheet.steps[j - 1];
            if step.start < prev.start {
                return Err(format!("steps[{j}] \"{}\" starts ({} s) before \"{}\" ({} s): steps run in order", step.id, step.start, prev.id, prev.start));
            }
            if step.shot < prev.shot {
                return Err(format!("steps[{j}] \"{}\" goes back to an earlier shot", step.id));
            }
        }
        let next = sheet.steps.get(j + 1).map_or(f64::INFINITY, |s| s.start);
        for (si, c) in &step.cues {
            let at = sheet.shots[*si].cues[c].at;
            if at < step.start - 1e-9 || at >= next - 1e-9 {
                let until = if next.is_finite() { format!("{next} s, the next step's start") } else { "the end".into() };
                return Err(format!("steps[{j}] \"{}\": cue \"{}.{c}\" at {at} s is outside the step's window ({} s up to {until})", step.id, sheet.shots[*si].id, step.start));
            }
        }
    }
    Ok(())
}

/// The sheet's files (pictures and data), by name, found next to the sheet.
/// Two shots naming the same file share one copy.
pub struct Assets {
    files: BTreeMap<String, PathBuf>,
    json: HashMap<String, Rc<Value>>,
    images: HashMap<String, Rc<tiny_skia::Pixmap>>,
}

impl Assets {
    fn new(dir: &Path, o: Option<Obj>) -> Result<Assets, String> {
        let mut files = BTreeMap::new();
        if let Some(o) = o {
            for (name, v) in o.entries() {
                let rel = v.as_str().ok_or_else(|| format!("assets.{name} should be a file's path, relative to the sheet"))?;
                files.insert(name.clone(), dir.join(rel));
            }
        }
        Ok(Assets { files, json: HashMap::new(), images: HashMap::new() })
    }

    fn path(&self, name: &str) -> Result<&PathBuf, String> {
        self.files.get(name).ok_or_else(|| format!("asset \"{name}\" isn't in the sheet's assets ({})", self.files.keys().cloned().collect::<Vec<_>>().join(", ")))
    }

    pub fn json(&mut self, name: &str) -> Result<Rc<Value>, String> {
        if let Some(v) = self.json.get(name) {
            return Ok(v.clone());
        }
        let path = self.path(name)?.clone();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("asset \"{name}\": can't read {}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("asset \"{name}\" ({}) isn't valid JSON: {e}", path.display()))?;
        let v = Rc::new(v);
        self.json.insert(name.into(), v.clone());
        Ok(v)
    }

    pub fn image(&mut self, name: &str) -> Result<Rc<tiny_skia::Pixmap>, String> {
        if let Some(p) = self.images.get(name) {
            return Ok(p.clone());
        }
        let path = self.path(name)?.clone();
        let img = image::open(&path).map_err(|e| format!("asset \"{name}\": can't read the picture {}: {e}", path.display()))?.to_rgba8();
        let pix = super::canvas::pixmap_from_rgba(img.width(), img.height(), img.as_raw()).ok_or_else(|| format!("asset \"{name}\" is an empty picture"))?;
        let pix = Rc::new(pix);
        self.images.insert(name.into(), pix.clone());
        Ok(pix)
    }
}
