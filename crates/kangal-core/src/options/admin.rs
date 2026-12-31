// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values an administrator gives to every user of a computer
//! (docs/design/options.md, "Three layers"). They stand between the
//! built-in defaults and the user's own; a locked one cannot be changed.
//!
//! ```json
//! {"options": {"length_unit": "in", "update": "manual"}, "locked": ["update"]}
//! ```

use serde_json::{Map, Value};

/// The administrator's layer; empty on most computers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Admin {
    /// By the names of the preferences.
    pub values: Map<String, Value>,
    pub locked: Vec<String>,
}

impl Admin {
    /// Reads the administrator's file; `None` when it is none.
    pub fn from_json(text: &str) -> Option<Admin> {
        let v: Value = serde_json::from_str(crate::format::without_bom(text)).ok()?;
        let values = match v.get("options") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let locked = v
            .get("locked")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|n| Some(n.as_str()?.into())).collect())
            .unwrap_or_default();
        Some(Admin { values, locked })
    }

    pub fn is_locked(&self, stored: &str) -> bool {
        self.locked.iter().any(|n| n == stored)
    }
}
