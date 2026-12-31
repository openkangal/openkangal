// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bindings as text: in the preferences, and as a file a person takes to
//! another computer (docs/design/shortcuts.md, "Storage"). Both are the same
//! JSON with the user's overrides only.

use super::{Shortcut, Shortcuts, SHORTCUTS_VERSION};
use crate::workbench::{command_info, commands};
use serde_json::{json, Map, Value};

/// Why a shortcut of a file is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The program keeps one of its keys (an i18n key says for what).
    Reserved(&'static str),
    /// This command has it, or one that cannot stand beside it.
    Taken(&'static str),
    /// This version does not know the command or cannot read the keys: the
    /// entry is kept and written back.
    Unknown,
}

/// A shortcut of a file that is not used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// The id as the file has it.
    pub command: String,
    pub shortcut: String,
    pub why: Why,
}

/// A command that would have other shortcuts than now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub command: &'static str,
    pub before: Vec<Shortcut>,
    pub after: Vec<Shortcut>,
}

/// A file that was read and not yet taken: its bindings take the place of all
/// the user has now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loading {
    pub name: String,
    pub bindings: Shortcuts,
    pub changes: Vec<Change>,
    pub left: Vec<Left>,
}

impl Loading {
    /// `None` when `text` is no file of shortcuts.
    pub fn read(name: &str, text: &str, now: &Shortcuts) -> Option<Loading> {
        let map = object(text)?;
        if !map.get("bindings").is_some_and(Value::is_object) {
            return None;
        }
        let (bindings, left) = Shortcuts::read(map);
        Some(Loading {
            name: name.to_owned(),
            changes: now.changes_to(&bindings),
            bindings,
            left,
        })
    }
}

fn object(text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str(crate::format::without_bom(text)) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

fn words(value: &Value) -> String {
    match value.as_array() {
        Some(all) => {
            let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            all.iter().map(text).collect::<Vec<_>>().join(", ")
        }
        None => value.to_string(),
    }
}

impl Shortcuts {
    /// The preferences text: `{"version": 1, "bindings": {id: [text, ...]}}`,
    /// overrides only. A file is the same text.
    pub fn to_json(&self) -> String {
        let mut bindings = self.kept.clone();
        for (id, list) in &self.overrides {
            let texts: Vec<String> = list.iter().map(Shortcut::to_string).collect();
            bindings.insert(id.clone(), json!(texts));
        }
        let mut map = self.extra.clone();
        map.insert("version".into(), json!(SHORTCUTS_VERSION));
        map.insert("bindings".into(), Value::Object(bindings));
        format!("{:#}", Value::Object(map))
    }

    /// Reads stored shortcuts; anything unreadable is the defaults. An entry
    /// with a key this version does not know is kept as it is and not used.
    pub fn from_json(text: &str) -> Self {
        object(text).map_or_else(Self::default, |map| Self::read(map).0)
    }

    /// The commands that have other shortcuts in `next`.
    fn changes_to(&self, next: &Shortcuts) -> Vec<Change> {
        let change = |id: &'static str| Change {
            command: id,
            before: self.of(id),
            after: next.of(id),
        };
        let all = commands().iter().map(|c| change(c.id));
        all.filter(|c| c.before != c.after).collect()
    }

    /// The bindings of `map`, and what of it is not used.
    fn read(mut map: Map<String, Value>) -> (Self, Vec<Left>) {
        map.remove("version");
        let bindings = match map.remove("bindings") {
            Some(Value::Object(b)) => b,
            _ => Map::new(),
        };
        let mut out = Shortcuts {
            extra: map,
            ..Self::default()
        };
        let mut left = Vec::new();
        for (id, value) in bindings {
            let parsed = value.as_array().and_then(|a| {
                a.iter()
                    .map(|v| v.as_str().and_then(Shortcut::parse))
                    .collect::<Option<Vec<_>>>()
            });
            let known = command_info(&id).is_some();
            if !known || parsed.is_none() {
                left.push(Left {
                    command: id.clone(),
                    shortcut: words(&value),
                    why: Why::Unknown,
                });
            }
            match parsed {
                Some(mut list) => {
                    // A reserved combination in a file is never used.
                    list.retain(|s| {
                        let why = s.reserved().filter(|_| known);
                        left.extend(why.map(|why| Left {
                            command: id.clone(),
                            shortcut: s.to_string(),
                            why: Why::Reserved(why),
                        }));
                        why.is_none()
                    });
                    out.overrides.insert(id, list);
                }
                None => {
                    out.kept.insert(id, value);
                }
            }
        }
        // Keys that cannot stand beside each other in a file: the first
        // command (table order) keeps its own.
        let mut seen: Vec<(Shortcut, &'static str)> = Vec::new();
        for c in commands() {
            if !out.overrides.contains_key(c.id) && out.kept.contains_key(c.id) {
                continue;
            }
            let mut list = out.of(c.id);
            let before = list.len();
            list.retain(|s| {
                let taken = seen.iter().find(|(other, _)| other.clashes(s)).copied();
                match taken {
                    Some((_, by)) => left.push(Left {
                        command: c.id.to_owned(),
                        shortcut: s.to_string(),
                        why: Why::Taken(by),
                    }),
                    None => seen.push((*s, c.id)),
                }
                taken.is_none()
            });
            if list.len() != before {
                out.set(c.id, list);
            }
        }
        (out, left)
    }
}
