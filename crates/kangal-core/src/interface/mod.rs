// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's interface: how the window looks, what the tree lists, how open
//! documents are arranged, how the mouse moves the view, the commands used
//! last, recent files and recorded macros
//! (docs/design/interface-customize.md).
//!
//! One interface for everybody: every value here has the default that gives
//! the window as it always was, and only values that differ are stored. The
//! rows ([`rows::ROWS`]) are declared once; the Customize window, MCP and a
//! settings window draw and change them from that table. Nothing here is
//! part of a document, journalled or undone.
//!
//! The [`Interface`] is held by the active session and handed over with the
//! other shared values (`workspace.rs`). Front ends store
//! [`Session::take_interface_change`] under one preference key.

pub mod documents;
mod macro_trust;
pub mod macros;
pub mod navigation;
pub(crate) mod picture;
pub mod program_window;
pub mod recent;
pub mod rows;
pub mod run;
pub mod theme;
pub mod tree;

use crate::ribbon::RibbonPins;
use crate::session::Session;
use crate::workbench::command_info;
use macros::Macro;
use program_window::WindowDesk;
use recent::RecentFile;
use rows::{Page, Row, RowValue};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many commands the list of recently used ones keeps.
pub const MAX_RECENT: usize = 20;

/// What the tree is asked to do with its branches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeAction {
    CollapseAll,
    /// Open so many levels below the top, close the rest.
    Expand(usize),
    ExpandAll,
}

/// The user's interface.
#[derive(Clone, Debug, Default)]
pub struct Interface {
    /// Row key to value, only where it differs from the default. Keys this
    /// build does not know are kept.
    values: BTreeMap<String, Value>,
    /// Commands used last, the newest first.
    recent: Vec<&'static str>,
    pub(crate) files: Vec<RecentFile>,
    pub(crate) macros: Vec<Macro>,
    /// Texts of macros out of parts the user has agreed to, until the
    /// program ends.
    trusted_macros: BTreeSet<String>,
    /// Where a recording began.
    pub(crate) recording: Option<macros::Started>,
    /// The macro command that waits for the front end: it asks for values.
    pub(crate) macro_call: Option<&'static str>,
    /// The macro window was asked for, on this macro or on none.
    pub(crate) macro_window: Option<Option<&'static str>>,
    /// The plugin window was asked for.
    pub(crate) plugin_window: bool,
    /// A macro of the user is running: another cannot start inside it.
    pub(crate) macro_runs: bool,
    /// The program's own window, and what is asked of it.
    desk: WindowDesk,
    /// The page of the open Customize window.
    pub(crate) window: Option<Page>,
    /// The ribbon before the last return to the standard layout.
    pub(crate) previous: Option<RibbonPins>,
    pub(crate) tree_action: Option<TreeAction>,
    /// What is typed in the tree's filter while it is open.
    pub(crate) tree_filter: Option<String>,
    /// Counts every change of a row: front ends redo what they cached.
    revision: u64,
    pub(crate) changed: bool,
}

impl Interface {
    /// The value of `row` now.
    pub fn value(&self, row: &Row) -> RowValue {
        self.values
            .get(row.key)
            .and_then(|v| row.read(v))
            .unwrap_or_else(|| row.default())
    }

    fn of(&self, key: &str) -> Option<RowValue> {
        rows::row(key).map(|r| self.value(r))
    }

    /// The box `key`; false for a key that is no box.
    pub fn flag(&self, key: &str) -> bool {
        matches!(self.of(key), Some(RowValue::Bool(true)))
    }

    /// The word chosen in the list `key`; empty for a key that is no list.
    pub fn choice(&self, key: &str) -> &'static str {
        match self.of(key) {
            Some(RowValue::Choice(word)) => word,
            _ => "",
        }
    }

    /// The number `key`; 0 for a key that is no number.
    pub fn number(&self, key: &str) -> f64 {
        match self.of(key) {
            Some(RowValue::Number(v)) => v,
            _ => 0.0,
        }
    }

    /// Changes `key`. False, and nothing changed, for an unknown key or a
    /// value of another kind; a number is brought into its range.
    pub fn set(&mut self, key: &str, value: &Value) -> bool {
        let Some(row) = rows::row(key) else {
            return false;
        };
        let Some(value) = row.read(value) else {
            return false;
        };
        if self.value(row) != value {
            if value == row.default() {
                self.values.remove(key);
            } else {
                self.values.insert(key.to_owned(), value.to_value());
            }
            self.revision += 1;
            self.changed = true;
        }
        true
    }

    /// The rows of `page` at their defaults again.
    pub fn reset_page(&mut self, page: Page) {
        for row in rows::ROWS.iter().filter(|r| r.page == page) {
            if self.values.remove(row.key).is_some() {
                self.revision += 1;
                self.changed = true;
            }
        }
    }

    /// Every row at its default.
    pub fn is_default(&self) -> bool {
        rows::ROWS.iter().all(|r| self.value(r) == r.default())
    }

    /// Changes with every change of a row.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The commands used last, the newest first.
    pub fn recent(&self) -> &[&'static str] {
        &self.recent
    }

    pub(crate) fn note_used(&mut self, id: &str) {
        let Some(info) = command_info(id) else { return };
        let own = run::is_interface_command(id) && macros::slot_of(id).is_none();
        if own || info.tool_option {
            return;
        }
        self.recent.retain(|r| *r != info.id);
        self.recent.insert(0, info.id);
        self.recent.truncate(MAX_RECENT);
        self.changed = true;
    }

    /// Asks the tree to open or close its branches.
    pub fn ask_tree(&mut self, action: Option<TreeAction>) {
        self.tree_action = action;
    }

    /// What is typed in the tree's filter; `None` while it is closed.
    pub fn tree_filter(&self) -> Option<&str> {
        self.tree_filter.as_deref()
    }

    /// Opens the tree's filter with `typed` in it, or closes it.
    pub fn set_tree_filter(&mut self, typed: Option<String>) {
        self.tree_filter = typed;
    }

    /// The page of the Customize window, while it is open.
    pub fn window(&self) -> Option<Page> {
        self.window
    }

    /// Shows `page` of the Customize window, or closes it.
    pub fn show_window(&mut self, page: Option<Page>) {
        self.window = page;
    }

    /// The stored form: the changed values, the commands used last, recent
    /// files and macros.
    pub fn to_json(&self) -> String {
        let values: Map<String, Value> = self.values.clone().into_iter().collect();
        json!({
            "version": 1,
            "values": values,
            "recent": self.recent,
            "files": self.files.iter().map(RecentFile::to_value).collect::<Vec<_>>(),
            "macros": self.macros.iter().map(Macro::to_value).collect::<Vec<_>>(),
        })
        .to_string()
    }

    /// Reads the stored form; what cannot be read is left out.
    pub fn from_json(text: &str) -> Interface {
        let mut out = Interface::default();
        let Ok(value) = serde_json::from_str::<Value>(crate::format::without_bom(text)) else {
            return out;
        };
        let values = value.get("values").and_then(Value::as_object);
        for (key, v) in values.into_iter().flatten() {
            let keep = match rows::row(key) {
                Some(row) => row.read(v).filter(|r| *r != row.default()),
                None => {
                    out.values.insert(key.clone(), v.clone());
                    None
                }
            };
            if let Some(v) = keep {
                out.values.insert(key.clone(), v.to_value());
            }
        }
        let list = |key: &str| value.get(key).and_then(Value::as_array).into_iter();
        for id in list("recent").flatten().filter_map(Value::as_str) {
            let info = command_info(id).filter(|i| !out.recent.contains(&i.id));
            out.recent.extend(info.map(|i| i.id));
        }
        out.recent.truncate(MAX_RECENT);
        out.files = list("files")
            .flatten()
            .filter_map(RecentFile::from_value)
            .take(recent::MAX_FILES)
            .collect();
        for m in list("macros").flatten().filter_map(Macro::from_value) {
            if out.macros.iter().all(|o| o.slot != m.slot) {
                out.macros.push(m);
            }
        }
        out.macros.sort_by_key(|m| m.slot);
        // Differs from the 0 of no choice, so front ends follow it.
        out.revision = u64::from(!out.values.is_empty());
        out
    }
}

impl Session {
    pub fn interface(&self) -> &Interface {
        &self.interface
    }

    pub fn interface_mut(&mut self) -> &mut Interface {
        &mut self.interface
    }

    /// Takes the interface loaded from the preferences at start.
    pub fn set_interface(&mut self, interface: Interface) {
        self.interface = interface;
        self.interface.changed = false;
        self.adopt_theme();
    }

    /// The interface to store, once, after it changed.
    pub fn take_interface_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.interface.changed).then(|| self.interface.to_json())
    }

    /// What the tree was asked to do with its branches, once.
    pub fn take_tree_action(&mut self) -> Option<TreeAction> {
        self.interface.tree_action.take()
    }
}
