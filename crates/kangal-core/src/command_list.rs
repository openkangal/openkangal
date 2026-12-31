// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command list (docs/design/interface-customize.md, "Command list"):
//! every command of the program with where it is, its shortcut and whether it
//! can start now, the ones without a button among them. The tool search
//! (`tool_search.rs`) stays the quick way to one tool; this is the whole
//! table, to look through and to put tools on toolbars from.

use crate::interface::macros::slot_of;
use crate::session::Session;
use crate::tool_search::{location, unavailable_reason};
use crate::workbench::{
    command_info, commands, quick_access, tool_options, workbench, CommandInfo, WorkbenchId,
};
use std::collections::BTreeSet;

/// What the list shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandFilter {
    /// Every word must be in the name, the place, the id or the shortcut.
    pub text: String,
    /// Only the commands of this workbench and those of every workbench.
    pub workbench: Option<WorkbenchId>,
    /// Only commands with no button in sight in the current workbench.
    pub without_button: bool,
    pub favourites: bool,
}

/// One command of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRow {
    pub id: &'static str,
    pub name: String,
    /// `Workbench > group > family`.
    pub location: String,
    /// `None`: in every workbench.
    pub workbench: Option<WorkbenchId>,
    pub shortcut: Option<String>,
    pub enabled: bool,
    /// Why it cannot start now.
    pub reason: Option<String>,
    /// It has a button in a toolbar shown in the current workbench.
    pub button: bool,
    pub favourite: bool,
}

impl Session {
    /// The commands with a button (large, small or of their family) in a
    /// toolbar of the current workbench that is shown, in any tab.
    fn with_button(&self) -> BTreeSet<&'static str> {
        let wb = self.cx.workbench;
        let mut out: BTreeSet<&'static str> = quick_access().commands.iter().copied().collect();
        out.extend(workbench(wb).finish);
        for bar in self.ribbon.docks(wb).iter().flat_map(|d| d.visible()) {
            let large = self.ribbon.pinned_in(wb, &bar);
            let small = self.ribbon.small_in(wb, &bar);
            for item in large.iter().chain(&small) {
                out.extend(item.commands());
            }
        }
        out
    }

    /// Has `id` a button in sight in the current workbench?
    pub fn has_button(&self, id: &str) -> bool {
        self.with_button().contains(id)
    }

    fn command_row(&self, info: &CommandInfo, button: bool) -> CommandRow {
        let id = info.id;
        CommandRow {
            id,
            name: self.command_name(id).to_owned(),
            location: location(self, id),
            workbench: info.workbench,
            shortcut: self.shortcut_label(id),
            enabled: self.enabled(id),
            reason: unavailable_reason(self, id),
            button,
            favourite: self.is_favourite(id),
        }
    }

    /// The commands `filter` lets through, in the order of the menus and
    /// workbenches. Options of a running tool and empty macro slots are no
    /// commands of their own.
    pub fn command_list(&self, filter: &CommandFilter) -> Vec<CommandRow> {
        let text = filter.text.to_lowercase();
        let words: Vec<&str> = text.split_whitespace().collect();
        let buttons = self.with_button();
        let empty_slot = |id| slot_of(id).is_some() && self.interface().macro_of(id).is_none();
        commands()
            .iter()
            .filter(|c| !tool_options().contains(&c.id) && !empty_slot(c.id))
            .filter(|c| {
                let own = filter.workbench.is_none() || c.workbench.is_none();
                own || c.workbench == filter.workbench
            })
            .filter(|c| !filter.favourites || self.is_favourite(c.id))
            .filter(|c| !filter.without_button || !buttons.contains(c.id))
            .filter(|c| {
                if words.is_empty() {
                    return true;
                }
                let keys = self.shortcut_label(c.id).unwrap_or_default();
                let name = self.command_name(c.id);
                let hay = format!("{name} {} {} {keys}", location(self, c.id), c.id);
                let hay = hay.to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .map(|c| self.command_row(c, buttons.contains(c.id)))
            .collect()
    }

    /// The commands used last, the newest first.
    pub fn recent_commands(&self) -> Vec<CommandRow> {
        let buttons = self.with_button();
        let recent = self.interface().recent().iter();
        recent
            .filter_map(|id| command_info(id))
            .map(|c| self.command_row(c, buttons.contains(c.id)))
            .collect()
    }
}
