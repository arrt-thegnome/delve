//! Reading a cue sheet's JSON with errors in words: every error names the
//! field by its path (`shots[1] "tear".settings.rows`) and what it should be.

use serde_json::{Map, Value};

use super::lengths::not_a_move;

/// A JSON object being read, with the path that leads to it.
#[derive(Clone)]
pub struct Obj<'a> {
    map: &'a Map<String, Value>,
    path: String,
}

/// What a value is, in words, for "should be a number, not text".
fn kind(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => format!("{b}"),
        Value::Number(n) => format!("the number {n}"),
        Value::String(s) if s.chars().count() > 40 => "text".into(),
        Value::String(s) => format!("\"{s}\""),
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "an object".into(),
    }
}

pub fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

impl<'a> Obj<'a> {
    pub fn new(v: &'a Value, path: &str) -> Result<Obj<'a>, String> {
        match v {
            Value::Object(map) => Ok(Obj { map, path: path.to_string() }),
            other => Err(format!("{} should be an object ({{ … }}), not {}", if path.is_empty() { "the sheet" } else { path }, kind(other))),
        }
    }

    /// The path that leads here.
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn here(&self, key: &str) -> String {
        join(&self.path, key)
    }

    /// The object under `key`.
    pub fn obj(&self, key: &str, what: &str) -> Result<Obj<'a>, String> {
        let v = self.req(key, what)?;
        Obj::new(v, &self.here(key))
    }

    pub fn opt_obj(&self, key: &str) -> Result<Option<Obj<'a>>, String> {
        match self.map.get(key) {
            Some(v) => Obj::new(v, &self.here(key)).map(Some),
            None => Ok(None),
        }
    }

    /// Refuses a field that isn't one of `keys` (a typo would otherwise be
    /// ignored and the setting silently left at its default). `_` is a
    /// comment anywhere.
    pub fn known(&self, keys: &[&str]) -> Result<(), String> {
        for key in self.map.keys() {
            if key != "_" && !keys.contains(&key.as_str()) {
                let place = if self.path.is_empty() { "the sheet".to_string() } else { self.path.clone() };
                return Err(format!("{place} has an unknown field \"{key}\" (its fields are {})", keys.join(", ")));
            }
        }
        Ok(())
    }

    /// Every field but the `_` comment, as (name, value).
    pub fn entries(&self) -> Vec<(&'a String, &'a Value)> {
        self.map.iter().filter(|(k, _)| k.as_str() != "_").collect()
    }

    pub fn has(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    pub fn req(&self, key: &str, what: &str) -> Result<&'a Value, String> {
        self.map.get(key).ok_or_else(|| format!("{} is missing ({what})", self.here(key)))
    }

    pub fn str(&self, key: &str, what: &str) -> Result<String, String> {
        match self.req(key, what)? {
            Value::String(s) => Ok(s.clone()),
            other => Err(format!("{} should be text ({what}), not {}", self.here(key), kind(other))),
        }
    }

    pub fn opt_str(&self, key: &str, what: &str) -> Result<Option<String>, String> {
        if self.has(key) {
            self.str(key, what).map(Some)
        } else {
            Ok(None)
        }
    }

    pub fn num(&self, key: &str, what: &str) -> Result<f64, String> {
        match self.req(key, what)? {
            Value::Number(n) => n.as_f64().ok_or_else(|| format!("{} is out of range", self.here(key))),
            other => Err(format!("{} should be a number ({what}), not {}", self.here(key), kind(other))),
        }
    }

    pub fn num_or(&self, key: &str, default: f64, what: &str) -> Result<f64, String> {
        if self.has(key) {
            self.num(key, what)
        } else {
            Ok(default)
        }
    }

    /// A number at least 0.
    pub fn plus(&self, key: &str, what: &str) -> Result<f64, String> {
        let n = self.num(key, what)?;
        if n < 0.0 || !n.is_finite() {
            return Err(format!("{} is {n}; it can't be below 0 ({what})", self.here(key)));
        }
        Ok(n)
    }

    pub fn plus_or(&self, key: &str, default: f64, what: &str) -> Result<f64, String> {
        if self.has(key) {
            self.plus(key, what)
        } else {
            Ok(default)
        }
    }

    pub fn bool_or(&self, key: &str, default: bool, what: &str) -> Result<bool, String> {
        match self.map.get(key) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(other) => Err(format!("{} should be true or false ({what}), not {}", self.here(key), kind(other))),
        }
    }

    pub fn arr(&self, key: &str, what: &str) -> Result<&'a Vec<Value>, String> {
        match self.req(key, what)? {
            Value::Array(items) => Ok(items),
            other => Err(format!("{} should be a list ([ … ]) of {what}, not {}", self.here(key), kind(other))),
        }
    }

    pub fn opt_arr(&self, key: &str, what: &str) -> Result<Option<&'a Vec<Value>>, String> {
        if self.has(key) {
            self.arr(key, what).map(Some)
        } else {
            Ok(None)
        }
    }

    /// A duration that isn't a move's length (those are
    /// `lengths::Length`): `{ "for": seconds }`. Durations are never moved
    /// by step mode; only times (`at`) are.
    pub fn dur(&self, key: &str, what: &str) -> Result<f64, String> {
        let v = self.req(key, &format!("{what}, as {{ \"for\": seconds }}"))?;
        let o = Obj::new(v, &self.here(key))?;
        o.known(&["for"])?;
        not_a_move(&o, "for")?;
        o.plus("for", &format!("{what}, in seconds"))
    }

    pub fn dur_or(&self, key: &str, default: f64, what: &str) -> Result<f64, String> {
        if self.has(key) {
            self.dur(key, what)
        } else {
            Ok(default)
        }
    }

    /// A time: `{ "at": seconds into the piece }`.
    pub fn time(&self, key: &str, what: &str) -> Result<f64, String> {
        let v = self.req(key, &format!("{what}, as {{ \"at\": seconds }}"))?;
        let o = Obj::new(v, &self.here(key))?;
        o.known(&["at"])?;
        o.plus("at", &format!("{what}, in seconds into the piece"))
    }
}

/// A list item's path: `shots[1]`, with its id when it has one.
pub fn item_path(list: &str, i: usize, v: &Value) -> String {
    match v.get("id").and_then(Value::as_str) {
        Some(id) => format!("{list}[{i}] \"{id}\""),
        None => format!("{list}[{i}]"),
    }
}

/// A pair of numbers, `[lon, lat]`.
pub fn pair(v: &Value, path: &str, what: &str) -> Result<(f64, f64), String> {
    match v.as_array().map(|a| a.iter().map(Value::as_f64).collect::<Vec<_>>()) {
        Some(nums) if nums.len() == 2 && nums.iter().all(Option::is_some) => Ok((nums[0].unwrap_or(0.0), nums[1].unwrap_or(0.0))),
        _ => Err(format!("{path} should be two numbers ({what}), not {}", kind(v))),
    }
}
