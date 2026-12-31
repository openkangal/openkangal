// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the drawer Manufacturing of the Start menu does
//! (docs/design/manufacturability.md, "In the window"): the check that puts
//! every way of making the part side by side, then the check of each
//! process. All of them open the tab MANUFACTURING of the part shown and
//! their window on it.

use crate::start_rows::start_entry;
use crate::workbench::{command_info, workbench, StartEntry, START_MENU};
use crate::workspace::Workspace;

/// The checks in the order of the drawer; the first is the overview.
const CHECKS: [&str; 6] = [
    "make_check",
    "make_machining",
    "make_printing",
    "make_sheet",
    "make_moulding",
    "make_tube",
];

/// The row whose tab the checks are on.
pub fn manufacturing_entry() -> Option<&'static StartEntry> {
    start_entry("wb_manufacturing")
}

/// The other workbenches of the drawer, below the checks: CNC Programs. None in
/// a program built without them.
pub fn further() -> impl Iterator<Item = &'static StartEntry> {
    let drawer = START_MENU
        .iter()
        .filter(|c| c.name == "start_manufacturing");
    let rows = drawer.flat_map(|c| c.entries).skip(1);
    rows.filter(|e| {
        let tabs = workbench(e.workbench).tabs;
        tabs.iter().any(|t| e.tab == Some(t.name))
    })
}

/// The commands of the drawer; none in a program built without them.
pub fn checks() -> impl Iterator<Item = &'static str> {
    CHECKS.into_iter().filter(|id| command_info(id).is_some())
}

impl Workspace {
    /// The user chose the check `id`: its tab, and its window. False when it
    /// cannot be opened now.
    pub fn start_check(&mut self, id: &str) -> bool {
        let known = checks().any(|c| c == id);
        known && manufacturing_entry().is_some_and(|e| self.start(e)) && self.run(id)
    }
}
