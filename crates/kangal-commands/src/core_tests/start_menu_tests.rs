// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `start_menu` with the built-in modules installed.

use crate::start_menu::*;
use crate::workbench::{start_entry, workbench};
use crate::workbench::{StartEntry, WorkbenchId};
use crate::workspace::Workspace;

fn entry(name: &str) -> &'static StartEntry {
    start_entry(name).unwrap_or_else(|| panic!("no row {name}"))
}

#[test]
fn rows_of_a_part_check_the_tab_shown_and_say_why_others_are_off() {
    let mut ws = Workspace::new();
    let row = |ws: &Workspace, name| ws.start_row(entry(name));
    assert!(row(&ws, "wb_part_design").current);
    assert!(!row(&ws, "wb_generative_shape_design").current);
    assert!(row(&ws, "wb_generative_shape_design").enabled);
    assert_eq!(
        row(&ws, "wb_assembly"),
        StartRow {
            current: false,
            enabled: true,
            note: Some("start_new_product")
        }
    );
    // Surface Design is Part Design's SURFACE tab.
    assert!(ws.start(entry("wb_generative_shape_design")));
    assert_eq!(ws.ribbon_tab(), Some("tab_surface"));
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert!(row(&ws, "wb_generative_shape_design").current);
    assert!(!row(&ws, "wb_part_design").current);
    assert_eq!(
        ws.start_current().map(|e| e.name),
        Some("wb_generative_shape_design")
    );
    assert!(ws.start(entry("wb_part_design")));
    assert_eq!(ws.ribbon_tab(), Some("tab_solid"));
    assert_eq!(ws.start_current().map(|e| e.name), Some("wb_part_design"));
    assert_eq!(ws.documents().len(), 1);
}

#[test]
fn leaving_the_sketcher_finishes_the_sketch_and_shows_the_tab_chosen() {
    let mut ws = Workspace::new();
    ws.run("sketch");
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    assert_eq!(ws.start_current(), None);
    let pd = ws.start_row(entry("wb_generative_shape_design"));
    assert_eq!(pd.note, Some("start_leaves_sketch"));
    assert!(pd.enabled);
    let features = ws.cx.doc.state.features.len();
    assert!(ws.start(entry("wb_generative_shape_design")));
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(ws.ribbon_tab(), Some("tab_surface"));
    assert_eq!(ws.cx.active_sketch, None);
    assert_eq!(ws.cx.doc.state.features.len(), features, "the sketch stays");
}

#[test]
fn assembly_design_in_a_part_opens_a_product_and_part_design_in_it_a_part() {
    let mut ws = Workspace::new();
    assert!(ws.start(entry("wb_assembly")));
    assert_eq!(ws.documents().len(), 2);
    assert!(ws.is_product());
    assert_eq!(ws.cx.workbench, WorkbenchId::Assembly);
    assert!(ws.start_row(entry("wb_assembly")).current);
    // Choosing it again changes nothing.
    assert!(ws.start(entry("wb_assembly")));
    assert_eq!(ws.documents().len(), 2);
    assert_eq!(
        ws.start_row(entry("wb_part_design")).note,
        Some("start_new_part")
    );
    assert!(ws.start(entry("wb_generative_shape_design")));
    assert_eq!(ws.documents().len(), 3);
    assert!(!ws.is_product());
    assert_eq!(ws.ribbon_tab(), Some("tab_surface"));
}

#[test]
fn with_no_document_a_row_opens_one() {
    let mut ws = Workspace::empty();
    assert!(!ws.start_row(entry("wb_part_design")).current);
    assert_eq!(
        ws.start_row(entry("wb_part_design")).note,
        Some("start_new_part")
    );
    assert!(ws.start(entry("wb_part_design")));
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
}

#[test]
fn tabs_are_kept_per_workbench_and_stepped_round() {
    let mut ws = Workspace::new();
    let tabs: Vec<&str> = workbench(WorkbenchId::PartDesign)
        .tabs
        .iter()
        .map(|t| t.name)
        .collect();
    let last = tabs[tabs.len() - 1];
    assert_eq!((tabs[0], last), ("tab_solid", "tab_machining"));
    assert_eq!(ws.ribbon_tab(), Some("tab_solid"));
    for tab in tabs[1..].iter().chain(&tabs[..1]) {
        assert!(ws.step_ribbon_tab(true));
        assert_eq!(ws.ribbon_tab(), Some(*tab));
    }
    assert!(ws.step_ribbon_tab(false));
    assert_eq!(ws.ribbon_tab(), Some(last), "round to the last");
    // The Sketcher has one tab: nothing to step; Part Design keeps its
    // tab while the sketch is open.
    ws.run("sketch");
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    assert_eq!(ws.cx.workbench, WorkbenchId::Sketcher);
    assert!(!ws.step_ribbon_tab(true));
    assert_eq!(ws.ribbon_tab(), None);
    ws.run("exit_sketch");
    assert_eq!(ws.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(ws.ribbon_tab(), Some(last));
}
