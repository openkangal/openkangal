// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Insert menu: the groups of the workbench by name.
//!
//! Decision: it has the words and the order of the ribbon and of the
//! workbench menu. The groups in the ribbon now come first, then one sub-menu
//! for each other workbench of this document, and for the groups set aside.
//! In one list the groups of all of them were longer than a screen is high.

use crate::session::Session;
use crate::start_rows::start_entries;
use crate::workbench::{workbench, Toolbar};

/// What the Insert menu lists.
#[derive(Clone, Debug, Default)]
pub struct InsertMenu {
    /// The groups of what is shown now.
    pub here: Vec<Toolbar>,
    /// Sub-menus: the text key of the title, and the groups.
    pub further: Vec<(&'static str, Vec<Toolbar>)>,
}

impl Session {
    /// The Insert menu now. Every group of the workbench is in it once.
    pub fn insert_menu(&self) -> InsertMenu {
        let wb = workbench(self.cx.workbench);
        let shown = self.ribbon_tab();
        let of_tab = |tab: &str| wb.tabs.iter().find(|t| t.name == tab);
        let all = match shown.and_then(of_tab) {
            Some(tab) => tab.toolbars.to_vec(),
            None => wb.groups(),
        };
        let mut seen: Vec<&'static str> = all.iter().map(|g| g.name).collect();
        let (aside, here): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|g| self.ribbon_sets_aside(g));
        let mut further = Vec::new();
        if !aside.is_empty() {
            further.push(("ribbon_more", aside));
        }
        for entry in start_entries().filter(|e| e.workbench == wb.id) {
            let Some(tab) = entry.tab.and_then(of_tab) else {
                continue;
            };
            let new = |g: &&Toolbar| !seen.contains(&g.name);
            let groups: Vec<Toolbar> = tab.toolbars.iter().filter(new).copied().collect();
            seen.extend(groups.iter().map(|g| g.name));
            if !groups.is_empty() {
                further.push((entry.name, groups));
            }
        }
        InsertMenu { here, further }
    }
}
