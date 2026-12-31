// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `start_rows` with the built-in modules installed.

use crate::start_rows::*;
use crate::workbench::workbench;
use crate::workbench::WorkbenchId;
use crate::workbench::{workbenches, START_MENU};
use crate::workspace::Workspace;

/// Every tab of every workbench of several tabs can be chosen from the Start
/// menu, and choosing it shows that tab's groups.
#[test]
fn every_tab_has_a_row_that_shows_it() {
    let mut names = Vec::new();
    for e in start_entries() {
        assert!(!names.contains(&e.name), "{} twice", e.name);
        names.push(e.name);
    }
    for wb in workbenches().iter().filter(|wb| wb.tabs.len() > 1) {
        for tab in wb.tabs {
            assert!(
                start_entries().any(|e| e.workbench == wb.id && e.tab == Some(tab.name)),
                "{}: tab {} has no row",
                wb.name,
                tab.name
            );
        }
    }
    // The rows of START_MENU come first in their category, unchanged; the
    // added tabs belong to design, never to analysis.
    assert_eq!(start_menu().len(), START_MENU.len());
    for (all, fixed) in start_menu().iter().zip(START_MENU) {
        assert_eq!(all.name, fixed.name);
        assert_eq!(&all.entries[..fixed.entries.len()], fixed.entries);
    }
    let analysis = start_menu()
        .iter()
        .find(|c| c.name == "start_analysis")
        .unwrap();
    assert!(analysis
        .entries
        .iter()
        .all(|e| e.workbench == WorkbenchId::Analysis));
    assert!(start_menu()[0]
        .entries
        .iter()
        .all(|e| e.workbench != WorkbenchId::Analysis));
    for tab in ["tab_freeform", "tab_sheet_metal"] {
        let mut ws = Workspace::new();
        let row = start_entry(tab).unwrap_or_else(|| panic!("no row {tab}"));
        assert_eq!(row.workbench, WorkbenchId::PartDesign);
        assert!(!ws.start_row(row).current);
        assert!(ws.start(row), "{tab}");
        assert_eq!(ws.ribbon_tab(), Some(tab));
        assert_eq!(ws.start_shown().map(|e| e.name), Some(tab));
        assert!(ws.start_row(row).current);
        // The ribbon shows the tab's own groups.
        let own = workbench(WorkbenchId::PartDesign)
            .tabs
            .iter()
            .find(|t| t.name == tab)
            .unwrap();
        let shown: Vec<_> = ws.ribbon_layout().iter().map(|g| g.name).collect();
        let theirs = own
            .toolbars
            .iter()
            .filter(|g| g.name != "tb_sketcher")
            .map(|g| g.name)
            .collect::<Vec<_>>();
        assert!(!theirs.is_empty());
        for g in theirs {
            assert!(shown.contains(&g), "{tab}: {g} not in {shown:?}");
        }
        // And back to Part Design's SOLID tab.
        assert!(ws.start(start_entry("wb_part_design").unwrap()));
        assert_eq!(ws.ribbon_tab(), Some("tab_solid"));
        assert_eq!(ws.start_shown().map(|e| e.name), Some("wb_part_design"));
    }
}
