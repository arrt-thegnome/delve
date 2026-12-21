//! How long a move takes: five lengths by name, picked by what the move
//! does, and the check that holds a sheet to them (`strict_lengths`).
//!
//! A move's length is the `for` on a shot's cue, and every duration a
//! pattern's settings take. A sheet writes one as a number of seconds or as
//! a name. Loading takes any number; only `delve explainer check` refuses
//! one off the scale, and only when the sheet asks.

use serde_json::Value;

use super::json::{join, Obj};
use super::sheet::{Sheet, Shot};

/// The lengths by name, in seconds: one of a run, a small change, a normal
/// move, one lap or pass, the shot's big move.
pub const LENGTHS: [(&str, f64); 5] = [("tick", 0.2), ("small", 0.5), ("move", 0.8), ("lap", 1.4), ("big", BIG)];
/// The shot's big move; a shot has at most one.
const BIG: f64 = 2.4;

/// The five as every message lists them: "tick (0.2 s), small (0.5 s), …".
fn list() -> String {
    LENGTHS.map(|(name, s)| format!("{name} ({s} s)")).join(", ")
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// On the scale: one of the five, or 0 (there at once).
fn on_scale(seconds: f64) -> bool {
    same(seconds, 0.0) || LENGTHS.iter().any(|(_, s)| same(seconds, *s))
}

/// One move's length, as a pattern's settings give it.
#[derive(Debug, Clone, PartialEq)]
pub struct Length {
    pub secs: f64,
    /// Where it sits, by its path in the sheet (for a default, where it
    /// would go).
    pub field: String,
    /// The sheet set it; else it's the pattern's default.
    pub set: bool,
    /// Why it's off the scale, if the sheet says.
    pub why: Option<String>,
}

impl Length {
    /// The `for`, with its `why`, on `o` itself; None when it has neither.
    pub fn on(o: &Obj, what: &str) -> Result<Option<Length>, String> {
        if !o.has("for") {
            if o.has("why") {
                return Err(format!("{} has a \"why\" but no \"for\"; a why says why a move takes the time it does", o.path()));
            }
            return Ok(None);
        }
        let field = o.here("for");
        let secs = match o.req("for", what)? {
            Value::String(name) => LENGTHS.iter().find(|(n, _)| n == name).map(|l| l.1).ok_or_else(|| format!("{field} is \"{name}\"; a move's length is a number of seconds or one of {}", list()))?,
            _ => o.plus("for", what)?,
        };
        let why = o.opt_str("why", "why this move takes the time it does")?;
        if why.as_deref().is_some_and(|w| w.trim().is_empty()) {
            return Err(format!("{} is empty; say why this move takes the time it does, or leave it out", o.here("why")));
        }
        Ok(Some(Length { secs, field, set: true, why }))
    }

    /// As `on`, or the pattern's default.
    pub fn on_or(o: &Obj, default: f64, what: &str) -> Result<Length, String> {
        Ok(Length::on(o, what)?.unwrap_or_else(|| Length { secs: default, field: o.here("for"), set: false, why: None }))
    }

    /// A setting that is a length and nothing else: `{ "for": … }` under
    /// `key`. A bare name or number is refused with that shape.
    pub fn setting(o: &Obj, key: &str, what: &str) -> Result<Length, String> {
        let v = o.req(key, &format!("{what}, as {{ \"for\": seconds }}"))?;
        let l = Obj::new(v, &o.here(key)).map_err(|e| match v {
            Value::String(_) | Value::Number(_) => format!("{e}; write it as {{ \"for\": {v} }}"),
            _ => e,
        })?;
        l.known(&["for", "why"])?;
        let what = format!("{what}, in seconds");
        l.req("for", &what)?;
        Length::on_or(&l, 0.0, &what)
    }

    /// As `setting`, or the pattern's default.
    pub fn setting_or(o: &Obj, key: &str, default: f64, what: &str) -> Result<Length, String> {
        if o.has(key) {
            Length::setting(o, key, what)
        } else {
            Ok(Length { secs: default, field: o.here(key), set: false, why: None })
        }
    }
}

/// Refuses a name where `key` is seconds but not a move's length (a
/// cross-fade, a pause, a hold to read, a caption's fade, a sound).
pub fn not_a_move(o: &Obj, key: &str) -> Result<(), String> {
    match o.req(key, "a number of seconds") {
        Ok(Value::String(name)) => Err(format!("{} is \"{name}\"; it isn't a move's length, so it takes a number of seconds, not a name", o.here(key))),
        _ => Ok(()),
    }
}

/// Every move's length in a shot: its cues', then its pattern's, each by its
/// path in the shot (`cues.slide.for`).
fn of_shot(i: usize, shot: &Shot) -> Vec<Length> {
    let cues = shot.cues.iter().filter_map(|(name, c)| Some(Length { secs: c.dur?, field: join(&join("cues", name), "for"), set: true, why: c.why.clone() }));
    let path = format!("shots[{i}] \"{}\".", shot.id);
    let settings = shot.pattern.lengths().into_iter().map(|l| Length { field: l.field.strip_prefix(&path).unwrap_or(&l.field).to_string(), ..l.clone() });
    cues.chain(settings).collect()
}

/// Calls `each` with every shot's label ("S1 \"fit\"") and lengths, if the
/// sheet asks for `strict_lengths`.
fn by_shot(sheet: &Sheet, mut each: impl FnMut(String, Vec<Length>)) {
    if sheet.strict_lengths {
        for (i, shot) in sheet.shots.iter().enumerate() {
            each(format!("S{} \"{}\"", i + 1, shot.id), of_shot(i, shot));
        }
    }
}

/// What a sheet with `strict_lengths` gets wrong, in words with its shot: a
/// length off the scale with no `why` (a default too), and more than one big
/// move in a shot.
pub fn problems(sheet: &Sheet) -> Vec<String> {
    let mut out = Vec::new();
    by_shot(sheet, |shot, lengths| {
        for l in lengths.iter().filter(|l| !on_scale(l.secs) && l.why.is_none()) {
            let Length { secs, field, .. } = l;
            out.push(if l.set {
                format!("{shot}: {field} is {secs} s, which isn't one of the five lengths; use {}, or say why beside it (\"why\")", list())
            } else {
                format!("{shot}: {field} is {secs} s, the pattern's default, which isn't one of the five lengths; set it to {{ \"for\": \"move\" }}, or to another of {}, or keep it and say why: {{ \"for\": {secs}, \"why\": \"the reason\" }}", list())
            });
        }
        let big: Vec<&str> = lengths.iter().filter(|l| same(l.secs, BIG)).map(|l| l.field.as_str()).collect();
        if big.len() > 1 {
            out.push(format!("{shot}: {} are each big ({BIG} s); a shot has at most one big move, so make the others shorter: {}", big.join(" and "), list()));
        }
    });
    out
}

/// Each length off the scale that says why, with its reason: allowed, and
/// listed by the check.
pub fn exceptions(sheet: &Sheet) -> Vec<String> {
    let mut out = Vec::new();
    by_shot(sheet, |shot, lengths| {
        for l in lengths.iter().filter(|l| !on_scale(l.secs)) {
            if let Some(why) = &l.why {
                out.push(format!("{shot}: {} is {} s: {why}", l.field, l.secs));
            }
        }
    });
    out
}
