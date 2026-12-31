// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored form of the user's own toolbars, tabs and changed toolbars
//! (docs/design/interface-customize.md, "Toolbars and tabs"). Names this
//! build does not know are read and written back.

use super::{clean_title, is_own, Custom, Edited, OwnTab, OwnToolbar};
use super::{FAVOURITES, MAX_OWN, MAX_TOOLS};
use crate::intern;
use serde_json::{json, Map, Value};

fn strings(value: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let items = value.and_then(Value::as_array);
    for s in items.into_iter().flatten().filter_map(Value::as_str) {
        if !out.iter().any(|o| o == s) {
            out.push(s.to_owned());
        }
    }
    out
}

impl Custom {
    /// `{"toolbars": [{"key": "user_1", "title": "My tools", "workbench":
    /// "wb_sketcher", "tools": ["line"]}], "tabs": [{"key": "user_2",
    /// "title": "Mine", "workbench": "wb_part_design"}], "in_tabs":
    /// {"user_2": ["user_1", "tb_dress_up"]}, "groups": {"tb_modify":
    /// {"added": ["line"], "removed": ["scale"]}}}`; `None` when empty.
    pub fn to_value(&self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let toolbars: Vec<Value> = self
            .toolbars
            .iter()
            .map(|t| {
                json!({"key": t.key, "title": t.title, "workbench": t.workbench, "tools": t.tools})
            })
            .collect();
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| json!({"key": t.key, "title": t.title, "workbench": t.workbench}))
            .collect();
        let in_tabs: Map<String, Value> = self
            .in_tabs
            .iter()
            .map(|t| (t.0.clone(), json!(t.1)))
            .collect();
        let groups: Map<String, Value> = self
            .edited
            .iter()
            .map(|e| {
                let lists = json!({"added": e.added, "removed": e.removed});
                (e.group.clone(), lists)
            })
            .collect();
        Some(json!({"toolbars": toolbars, "tabs": tabs, "in_tabs": in_tabs, "groups": groups}))
    }

    /// Reads the stored form; what has another shape is left out.
    pub fn from_value(value: Option<&Value>) -> Custom {
        let mut c = Custom::default();
        let Some(value) = value.and_then(Value::as_object) else {
            return c;
        };
        let rows = |key: &str| value.get(key).and_then(Value::as_array).into_iter();
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let mut used: Vec<String> = Vec::new();
        let mut new_key = |v: &Value| {
            let key = text(v, "key").filter(|k| is_own(k) && !used.contains(k))?;
            used.push(key.clone());
            Some(key)
        };
        for v in rows("toolbars").flatten().take(MAX_OWN) {
            let Some(key) = new_key(v) else { continue };
            let title = text(v, "title").and_then(|t| clean_title(&t));
            let title = title.unwrap_or_else(|| match key.as_str() {
                FAVOURITES => String::new(),
                _ => key.clone(),
            });
            let mut tools = strings(v.get("tools"));
            tools.truncate(MAX_TOOLS);
            let bar = OwnToolbar::new(&key, title, text(v, "workbench"), tools);
            c.toolbars.push(bar);
        }
        for v in rows("tabs").flatten().take(MAX_OWN) {
            let Some(home) = text(v, "workbench") else {
                continue;
            };
            let Some(key) = new_key(v) else { continue };
            let title = text(v, "title").and_then(|t| clean_title(&t));
            c.tabs.push(OwnTab {
                key: intern::text(&key),
                title: title.unwrap_or(key),
                workbench: home,
            });
        }
        let maps = |key: &str| value.get(key).and_then(Value::as_object).into_iter();
        for (tab, bars) in maps("in_tabs").flatten() {
            let bars = strings(Some(bars));
            if !bars.is_empty() {
                c.in_tabs.push((tab.clone(), bars));
            }
        }
        for (group, lists) in maps("groups").flatten() {
            c.edited.push(Edited {
                group: group.clone(),
                added: strings(lists.get("added")),
                removed: strings(lists.get("removed")),
            });
        }
        c.tidy();
        c
    }
}
