// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a script. Lists and maps are values like numbers: a copy is
//! independent of what it was copied from (shared inside until one changes).
//! Each knows its size and depth, so that limits cost nothing to check and
//! no walk over a value can run away.

use crate::builtins::check_length;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The largest number of values in one value.
pub(crate) const MAX_SIZE: usize = 1_000_000;
/// How deep lists and maps may lie in each other.
pub(crate) const MAX_DEPTH: u16 = 60;
/// Characters (bytes) that count as one value.
const TEXT_UNIT: usize = 16;

/// Something of the host: a feature, a parameter. Only the host knows what
/// `id` means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Object {
    pub kind: &'static str,
    pub id: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// `()`, no value.
    #[default]
    Nil,
    Bool(bool),
    Number(f64),
    Text(Arc<str>),
    List(Arc<List>),
    Map(Arc<Map>),
    /// `from..to`: whole numbers from `from` up to, not with, `to`.
    Range(i64, i64),
    Object(Object),
}

impl Value {
    pub fn text(text: impl Into<Arc<str>>) -> Value {
        Value::Text(text.into())
    }

    /// A list; an error when it is too large.
    pub fn list(items: Vec<Value>) -> Result<Value, String> {
        Ok(Value::List(Arc::new(List::new(items)?)))
    }

    /// A map; an error when it is too large.
    pub fn map(entries: BTreeMap<Arc<str>, Value>) -> Result<Value, String> {
        Ok(Value::Map(Arc::new(Map::new(entries)?)))
    }

    /// What it is, with its article: "a number".
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Nil => "no value",
            Value::Bool(_) => "true or false",
            Value::Number(_) => "a number",
            Value::Text(_) => "a text",
            Value::List(_) => "a list",
            Value::Map(_) => "a map",
            Value::Range(..) => "a range",
            Value::Object(_) => "an object of the model",
        }
    }

    /// How many values it holds, itself counted.
    pub(crate) fn size(&self) -> usize {
        match self {
            Value::Text(t) => 1 + t.len() / TEXT_UNIT,
            Value::List(l) => l.size,
            Value::Map(m) => m.size,
            _ => 1,
        }
    }

    pub(crate) fn depth(&self) -> u16 {
        match self {
            Value::List(l) => l.depth,
            Value::Map(m) => m.depth,
            _ => 0,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The whole number it is.
    pub fn as_whole(&self) -> Option<i64> {
        self.as_number().and_then(whole)
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List(l) => Some(&l.items),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&BTreeMap<Arc<str>, Value>> {
        match self {
            Value::Map(m) => Some(&m.entries),
            _ => None,
        }
    }

    /// As people read it; `name` gives the words for objects of the host.
    /// What is longer than a text may be ends where it got too long.
    pub fn written(&self, name: &dyn Fn(Object) -> String) -> String {
        let mut out = String::new();
        let _ = self.write(&mut out, name, false);
        out
    }

    /// As [`Self::written`]; an error when it is longer than a text may be.
    pub(crate) fn try_written(&self, name: &dyn Fn(Object) -> String) -> Result<String, String> {
        let mut out = String::new();
        self.write(&mut out, name, false)?;
        check_length(out.len())?;
        Ok(out)
    }

    /// `inside`: within a list or a map, where texts stand in quotes.
    fn write(
        &self,
        out: &mut String,
        name: &dyn Fn(Object) -> String,
        inside: bool,
    ) -> Result<(), String> {
        check_length(out.len())?;
        match self {
            Value::Nil => out.push_str("()"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) => out.push_str(&number_text(*n)),
            Value::Text(t) if inside => out.push_str(&quoted(t)),
            Value::Text(t) => out.push_str(t),
            Value::List(l) => {
                out.push('[');
                for (i, v) in l.items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    v.write(out, name, true)?;
                }
                out.push(']');
            }
            Value::Map(m) => {
                out.push_str("#{");
                for (i, (k, v)) in m.entries.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    if is_name(k) {
                        out.push_str(k);
                    } else {
                        out.push_str(&quoted(k));
                    }
                    out.push_str(": ");
                    v.write(out, name, true)?;
                }
                out.push('}');
            }
            Value::Range(a, b) => out.push_str(&format!("{a}..{b}")),
            Value::Object(o) => out.push_str(&name(*o)),
        }
        Ok(())
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Value {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Value {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(t: &str) -> Value {
        Value::Text(t.into())
    }
}

/// `n` as a whole number, when it is one that is held exactly.
pub(crate) fn whole(n: f64) -> Option<i64> {
    /// Beyond this not every whole number has a value of its own.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    (n.fract() == 0.0 && n.abs() <= EXACT).then_some(n as i64)
}

/// A number as a script writes it: the shortest text that reads back as the
/// same number.
pub fn number_text(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    let size = n.abs();
    if n.is_finite() && !(1e-6..1e15).contains(&size) {
        return format!("{n:e}");
    }
    format!("{n}")
}

/// `text` in quotes, as a script writes it.
pub fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Can `text` be written without quotes as the key of a map?
pub(crate) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn too_large() -> String {
    format!("the value is larger than {MAX_SIZE} entries")
}

fn too_deep() -> String {
    format!("lists lie more than {MAX_DEPTH} deep in each other")
}

/// The items of a list with their size and depth.
#[derive(Clone, Debug, PartialEq)]
pub struct List {
    items: Vec<Value>,
    size: usize,
    depth: u16,
}

impl List {
    pub(crate) fn new(items: Vec<Value>) -> Result<List, String> {
        let (size, depth) = measured(items.iter())?;
        Ok(List { items, size, depth })
    }

    pub fn items(&self) -> &[Value] {
        &self.items
    }

    /// Changes the items with `f`, which must say what it takes out and puts
    /// in: the size follows from the two.
    pub(crate) fn change<R>(
        &mut self,
        taken: usize,
        put: Option<&Value>,
        f: impl FnOnce(&mut Vec<Value>) -> R,
    ) -> Result<R, String> {
        let (size, depth) = changed(self.size, self.depth, taken, put)?;
        self.size = size;
        self.depth = depth;
        Ok(f(&mut self.items))
    }

    pub(crate) fn item_mut(&mut self, i: usize) -> Option<&mut Value> {
        self.items.get_mut(i)
    }

    /// An item changed in place: it had `before` values.
    pub(crate) fn resized(&mut self, i: usize, before: usize) -> Result<(), String> {
        let now = self.items.get(i);
        let (size, depth) = changed(self.size, self.depth, before, now)?;
        self.size = size;
        self.depth = depth;
        Ok(())
    }
}

/// The entries of a map with their size and depth.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    entries: BTreeMap<Arc<str>, Value>,
    size: usize,
    depth: u16,
}

impl Map {
    pub(crate) fn new(entries: BTreeMap<Arc<str>, Value>) -> Result<Map, String> {
        let (size, depth) = measured(entries.values())?;
        let keys = entries.keys().map(|k| key_size(k));
        let size = keys.fold(size, usize::saturating_add);
        if size > MAX_SIZE {
            return Err(too_large());
        }
        Ok(Map {
            entries,
            size,
            depth,
        })
    }

    pub fn entries(&self) -> &BTreeMap<Arc<str>, Value> {
        &self.entries
    }

    /// As [`List::change`]; `key` is the size of a key that is new.
    pub(crate) fn change<R>(
        &mut self,
        taken: usize,
        key: usize,
        put: Option<&Value>,
        f: impl FnOnce(&mut BTreeMap<Arc<str>, Value>) -> R,
    ) -> Result<R, String> {
        let (size, depth) = changed(self.size.saturating_add(key), self.depth, taken, put)?;
        self.size = size;
        self.depth = depth;
        Ok(f(&mut self.entries))
    }

    pub(crate) fn entry_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.entries.get_mut(key)
    }

    /// As [`List::resized`].
    pub(crate) fn resized(&mut self, key: &str, before: usize) -> Result<(), String> {
        let now = self.entries.get(key);
        let (size, depth) = changed(self.size, self.depth, before, now)?;
        self.size = size;
        self.depth = depth;
        Ok(())
    }
}

/// What a key of a map counts beside its value.
pub(crate) fn key_size(key: &str) -> usize {
    1 + key.len() / TEXT_UNIT
}

fn measured<'a>(items: impl Iterator<Item = &'a Value>) -> Result<(usize, u16), String> {
    let (mut size, mut depth) = (1usize, 0u16);
    for v in items {
        size = size.saturating_add(v.size());
        depth = depth.max(v.depth());
        if size > MAX_SIZE {
            return Err(too_large());
        }
    }
    let depth = depth + 1;
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    Ok((size, depth))
}

fn changed(
    size: usize,
    depth: u16,
    taken: usize,
    put: Option<&Value>,
) -> Result<(usize, u16), String> {
    let size = size
        .saturating_sub(taken)
        .saturating_add(put.map_or(0, Value::size));
    let depth = depth.max(put.map_or(0, Value::depth) + 1);
    if size > MAX_SIZE {
        return Err(too_large());
    }
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    Ok((size, depth))
}
