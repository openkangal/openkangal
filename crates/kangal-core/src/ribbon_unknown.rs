// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names in the stored ribbon that this build does not have: groups of a
//! workbench left out of a small build, tools of a newer version. They are
//! skipped when the ribbon is drawn and written back with the rest, so that
//! working with a smaller build does not lose them
//! (docs/design/interface-customize.md, "Names this build does not know").

use crate::ribbon::RibbonPins;
use crate::workbench::{family, workbenches};
use serde_json::{Map, Value};

/// The unknown part of a stored ribbon, in the shape of the stored text. Two
/// are always equal: what is not drawn does not make ribbons differ.
#[derive(Clone, Debug, Default)]
pub struct Unknown(Map<String, Value>);

impl PartialEq for Unknown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Unknown {}

/// The strings of a list (or the `toolbar` of its objects) `known` refuses.
fn unknown_of(list: &Value, known: &dyn Fn(&str) -> bool) -> Vec<Value> {
    let name = |v: &Value| {
        let v = v.get("toolbar").unwrap_or(v);
        v.as_str().map(str::to_owned)
    };
    let items = list.as_array().into_iter().flatten();
    items
        .filter(|v| name(v).is_some_and(|n| !known(&n)))
        .cloned()
        .collect()
}

/// The entries of `section`: whole where `known_key` refuses the key, else
/// the names in its lists that `known` refuses.
fn section(
    value: Option<&Value>,
    known_key: &dyn Fn(&str) -> bool,
    known: &dyn Fn(&str, &str, &str) -> bool,
) -> Map<String, Value> {
    let mut out = Map::new();
    for (key, entry) in value.and_then(Value::as_object).into_iter().flatten() {
        if !entry.is_object() {
            continue;
        }
        if !known_key(key) {
            out.insert(key.clone(), entry.clone());
            continue;
        }
        let mut left = Map::new();
        for (name, list) in entry.as_object().into_iter().flatten() {
            let names = unknown_of(list, &|n| known(key, name, n));
            if !names.is_empty() {
                left.insert(name.clone(), Value::Array(names));
            }
        }
        if !left.is_empty() {
            out.insert(key.clone(), Value::Object(left));
        }
    }
    out
}

impl Unknown {
    /// What `value`, a stored ribbon, names that the build does not have;
    /// `pins` already holds the user's own toolbars.
    pub(crate) fn of(value: &Value, pins: &RibbonPins) -> Unknown {
        let wb = |name: &str| workbenches().iter().find(|w| w.name == name);
        let groups = section(
            value.get("groups"),
            &|g| pins.group(g).is_some(),
            &|g, list, id| {
                !matches!(list, "large" | "small" | "menu")
                    || pins.group(g).is_some_and(|g| g.item_of(id).is_some())
            },
        );
        let has =
            |w: &str, bar: &str| wb(w).is_some_and(|w| pins.layout().toolbar(w.id, bar).is_some());
        let hidden = section(
            value.get("hidden"),
            &|w| wb(w).is_some(),
            &|w, list, name| match list {
                "groups" => has(w, name),
                "families" => family(name).is_some(),
                _ => true,
            },
        );
        let layout = section(
            value.get("layout"),
            &|w| wb(w).is_some(),
            &|w, list, name| list == "hidden_docks" || has(w, name),
        );
        let mut current = Map::new();
        let stored = value.get("current").and_then(Value::as_object);
        for (name, id) in stored.into_iter().flatten() {
            if family(name).is_none() && id.is_string() {
                current.insert(name.clone(), id.clone());
            }
        }
        let mut out = Map::new();
        for (key, part) in [
            ("groups", groups),
            ("hidden", hidden),
            ("layout", layout),
            ("current", current),
        ] {
            if !part.is_empty() {
                out.insert(key.into(), Value::Object(part));
            }
        }
        Unknown(out)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Adds it to `value`, the stored form of what is known.
    pub(crate) fn add_to(&self, value: &mut Value) {
        for (key, part) in &self.0 {
            merge(&mut value[key.as_str()], part);
        }
    }
}

/// `more` into `into`: objects key by key, lists one after the other.
fn merge(into: &mut Value, more: &Value) {
    match (into, more) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, v) in b {
                merge(a.entry(key.clone()).or_insert(Value::Null), v);
            }
        }
        (Value::Array(a), Value::Array(b)) => a.extend(b.iter().cloned()),
        (into, more) => *into = more.clone(),
    }
}
