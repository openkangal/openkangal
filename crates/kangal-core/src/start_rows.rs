// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every row of the Start menu and of the workbench switcher: the rows of
//! [`START_MENU`], then one for each ribbon tab no row there names. The
//! switcher is the only place a tab is chosen (the ribbon has no tab strip),
//! so a module that adds a tab to a workbench (FREEFORM, SHEET METAL) is
//! reachable at once, without a hand-written row: the row is named by the
//! tab's key (its text and its icon key). Front ends draw the rows from
//! [`start_menu`] and report a choice with `Workspace::start`; MCP names them
//! the same way.

use crate::session::Session;
use crate::workbench::{workbenches, StartCategory, StartEntry, START_MENU};
use std::sync::OnceLock;

/// The Start menu with the rows of the tabs [`START_MENU`] does not name,
/// added to its first category in the order of the workbenches and their
/// tabs.
pub fn start_menu() -> &'static [StartCategory] {
    static MENU: OnceLock<&'static [StartCategory]> = OnceLock::new();
    MENU.get_or_init(|| {
        let mut extra: Vec<StartEntry> = Vec::new();
        let named = |wb, tab: &str, extra: &[StartEntry]| {
            START_MENU
                .iter()
                .flat_map(|c| c.entries.iter())
                .chain(extra)
                .any(|e| (e.workbench == wb && e.tab == Some(tab)) || e.name == tab)
        };
        for wb in workbenches().iter().filter(|wb| wb.tabs.len() > 1) {
            for tab in wb.tabs {
                if !named(wb.id, tab.name, &extra) {
                    extra.push(StartEntry {
                        name: tab.name,
                        workbench: wb.id,
                        tab: Some(tab.name),
                    });
                }
            }
        }
        if extra.is_empty() {
            return START_MENU;
        }
        let mut menu: Vec<StartCategory> = START_MENU.to_vec();
        match menu.first_mut() {
            Some(first) => {
                let mut rows = first.entries.to_vec();
                rows.extend(extra);
                first.entries = Box::leak(rows.into_boxed_slice());
            }
            None => menu.push(StartCategory {
                name: "start_workbenches",
                entries: Box::leak(extra.into_boxed_slice()),
            }),
        }
        Box::leak(menu.into_boxed_slice())
    })
}

/// Every row of [`start_menu`], in order.
pub fn start_entries() -> impl Iterator<Item = &'static StartEntry> {
    start_menu().iter().flat_map(|c| c.entries.iter())
}

/// The row named `name` (a Start menu key such as `wb_part_design`, or the
/// key of a tab that has a row of its own, such as `tab_freeform`).
pub fn start_entry(name: &str) -> Option<&'static StartEntry> {
    start_entries().find(|e| e.name == name)
}

impl Session {
    /// The row of [`start_menu`] shown now (the switcher's name and icon):
    /// a row of the tab shown before a row of the whole workbench; `None`
    /// in the Sketcher or with no document.
    pub fn start_shown(&self) -> Option<&'static StartEntry> {
        let current = || start_entries().filter(|e| self.start_row(e).current);
        current()
            .find(|e| e.tab.is_some())
            .or_else(|| current().next())
    }
}
