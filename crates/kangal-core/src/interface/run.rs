// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands about the interface itself (docs/design/interface-customize.md).
//! They work beside a running command, which stays; they are available in
//! every workbench and document and are not steps of a macro.

use super::macros::slot_of;
use super::rows::Page;
use super::theme::{background_of, chosen_by};
use super::TreeAction;
use crate::session::Session;
use serde_json::json;

/// The arrangement each window command sets.
const ARRANGE: [(&str, &str); 3] = [
    ("window_tile_horizontal", "horizontal"),
    ("window_tile_vertical", "vertical"),
    ("window_cascade", "cascade"),
];

const TREE: [(&str, TreeAction); 4] = [
    ("tree_collapse_all", TreeAction::CollapseAll),
    ("tree_expand_first", TreeAction::Expand(1)),
    ("tree_expand_second", TreeAction::Expand(2)),
    ("tree_expand_all", TreeAction::ExpandAll),
];

fn arrangement(id: &str) -> Option<&'static str> {
    ARRANGE.iter().find(|a| a.0 == id).map(|a| a.1)
}

fn tree_action(id: &str) -> Option<TreeAction> {
    TREE.iter().find(|t| t.0 == id).map(|t| t.1)
}

/// Is `id` a command of this module?
pub fn is_interface_command(id: &str) -> bool {
    matches!(
        id,
        "customize"
            | "command_list"
            | "repeat_last"
            | "standard_layout"
            | "tree_check_names"
            | "tree_filter"
            | "macro_record"
            | "macro_window"
            | "plugin_window"
    ) || arrangement(id).is_some()
        || chosen_by(id).is_some()
        || background_of(id).is_some()
        || tree_action(id).is_some()
        || slot_of(id).is_some()
}

impl Session {
    /// Can `id`, a command of this module, run now?
    pub(crate) fn interface_enabled(&self, id: &str) -> bool {
        if slot_of(id).is_some() {
            return self.has_document()
                && !self.interface.macro_runs
                && self.interface.macro_of(id).is_some();
        }
        if arrangement(id).is_some() {
            return self.open_documents > 1;
        }
        if chosen_by(id).is_some() || background_of(id).is_some() {
            return true;
        }
        match id {
            "customize" | "command_list" | "standard_layout" | "macro_window" | "plugin_window" => {
                true
            }
            "repeat_last" => self.last_command().is_some(),
            _ => self.has_document(),
        }
    }

    /// i18n key of why `id`, a command of this module, cannot run now.
    pub(crate) fn interface_reason(id: &str) -> Option<&'static str> {
        if !is_interface_command(id) {
            return None;
        }
        Some(match id {
            _ if slot_of(id).is_some() => "if_why_macro",
            _ if arrangement(id).is_some() => "if_why_documents",
            "repeat_last" => "if_why_repeat",
            _ => "reason_no_document",
        })
    }

    /// The command `repeat_last` runs: the one used last.
    pub fn last_command(&self) -> Option<&'static str> {
        let last = self.interface.recent().first().copied();
        last.filter(|id| self.enabled(id))
    }

    /// The command `id` stands for: the one used last for `repeat_last`.
    pub(crate) fn repeated<'a>(&self, id: &'a str) -> &'a str {
        match id {
            "repeat_last" => self.last_command().unwrap_or(id),
            _ => id,
        }
    }

    /// Whether `id` is on: the arrangement chosen, a recording running.
    /// `None` for a command that is no toggle of this module.
    pub(crate) fn interface_checked(&self, id: &str) -> Option<bool> {
        if id == "macro_record" {
            return Some(self.recording_macro());
        }
        if id == "tree_filter" {
            return Some(self.interface.tree_filter.is_some());
        }
        if let Some(theme) = chosen_by(id) {
            return Some(self.interface.choice("theme") == theme);
        }
        if let Some(background) = background_of(id) {
            return Some(self.cx.options.background == background);
        }
        arrangement(id).map(|a| self.interface.choice("arrange") == a)
    }

    /// Runs `id` when it is a command of this module that is enabled: whether
    /// it did something; `None` for any other command.
    pub(crate) fn run_interface(&mut self, id: &str) -> Option<bool> {
        if !is_interface_command(id) {
            return None;
        }
        if let Some(how) = arrangement(id) {
            // Chosen again: one document at a time.
            let on = self.interface.choice("arrange") == how;
            let how = if on { "single" } else { how };
            return Some(self.interface.set("arrange", &json!(how)));
        }
        if let Some(theme) = chosen_by(id) {
            return Some(self.interface.set("theme", &json!(theme)));
        }
        if let Some(background) = background_of(id) {
            self.choose_background(background);
            return Some(true);
        }
        if let Some(action) = tree_action(id) {
            self.interface.tree_action = Some(action);
            return Some(true);
        }
        if slot_of(id).is_some() {
            let text = self.macro_to_run(id)?;
            self.interface.macro_runs = true;
            let done = self.run_macro(&text).is_ok_and(|r| r.is_ok());
            self.interface.macro_runs = false;
            return Some(done);
        }
        match id {
            "customize" => self.interface.window = Some(Page::Toolbars),
            "command_list" => self.interface.window = Some(Page::Commands),
            "standard_layout" => self.standard_layout(),
            "tree_check_names" => self.check_names(),
            "tree_filter" => self.toggle_tree_filter(),
            "macro_record" => self.toggle_recording(),
            "macro_window" => self.interface.open_macro_window(None),
            "plugin_window" => self.interface.plugin_window = true,
            _ => return Some(false),
        }
        Some(true)
    }
}
