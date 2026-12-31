// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `toolbar_layout` with the built-in modules installed.

use crate::ribbon::RibbonPins;
use crate::session::Session;
use crate::toolbar_layout::*;
use crate::workbench::navigation;
use crate::workbench::{view_bar, workbench, WorkbenchId};
use serde_json::{json, Value};

const SK: WorkbenchId = WorkbenchId::Sketcher;
const PD: WorkbenchId = WorkbenchId::PartDesign;

fn names(slots: &[Slot]) -> Vec<&'static str> {
    slots.iter().map(|s| s.toolbar).collect()
}

fn wb_groups(wb: WorkbenchId) -> Vec<&'static str> {
    workbench(wb).groups().iter().map(|g| g.name).collect()
}

const BOTTOM: [&str; 4] = ["tb_select", "tb_selection_filter", "tb_data", "tb_view"];
/// What the session draws there: DATA waits for a vault.
const DRAWN: [&str; 3] = ["tb_select", "tb_selection_filter", "tb_view"];

#[test]
fn the_view_toolbar_holds_the_navigation_commands_as_icons() {
    let all: Vec<&str> = navigation()
        .iter()
        .flat_map(|g| g.commands.iter().copied())
        .collect();
    assert_eq!(view_bar().commands, all.as_slice());
    assert_eq!(view_bar().palette, view_bar().commands);
}

#[test]
fn by_default_the_groups_are_in_the_ribbon_and_select_filter_view_at_the_bottom() {
    let layout = ToolbarLayout::default();
    for wb in [SK, PD] {
        assert_eq!(names(&layout.dock(wb, Dock::Ribbon)), wb_groups(wb));
        assert_eq!(names(&layout.dock(wb, Dock::Bottom)), BOTTOM);
        for dock in [Dock::Left, Dock::Right, Dock::Floating] {
            assert!(layout.dock(wb, dock).is_empty());
            assert!(layout.dock_shown(wb, dock));
        }
        assert!(layout.is_default(wb));
    }
    assert_eq!(
        layout.place(SK, "tb_selection_filter"),
        Some((Dock::Bottom, 1))
    );
    assert_eq!(layout.place(SK, "tb_modify"), Some((Dock::Ribbon, 1)));
    assert_eq!(layout.place(SK, "tb_sketcher"), None, "a Part Design group");
    // The session draws the same.
    let s = Session::new();
    let ribbon: Vec<&str> = s.ribbon_layout().iter().map(|t| t.name).collect();
    // The first tab (SOLID) shows; the other tabs' groups wait.
    let tab = workbench(PD).tabs[0];
    assert_eq!(tab.name, "tab_solid");
    let solid: Vec<&str> = tab.toolbars.iter().map(|g| g.name).collect();
    for other in ["tb_surfaces", "tb_cmp_layup", "tb_make_checks"] {
        assert!(wb_groups(PD).contains(&other) && !solid.contains(&other));
    }
    assert_eq!(ribbon, solid);
    let bottom: Vec<&str> = s
        .dock_toolbars(Dock::Bottom)
        .iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(bottom, DRAWN);
}

#[test]
fn moving_between_docks_and_within_a_dock() {
    let mut layout = ToolbarLayout::default();
    // To the right edge.
    assert!(layout.move_toolbar(SK, "tb_modify", Dock::Right, 0, [0, 0]));
    assert_eq!(names(&layout.dock(SK, Dock::Right)), ["tb_modify"]);
    assert!(!names(&layout.dock(SK, Dock::Ribbon)).contains(&"tb_modify"));
    assert!(!layout.is_default(SK));
    assert!(layout.is_default(PD), "per workbench");
    // A second one before it, then FILTER into the ribbon at position 1.
    assert!(layout.move_toolbar(SK, "tb_constraint", Dock::Right, 0, [0, 0]));
    assert_eq!(
        names(&layout.dock(SK, Dock::Right)),
        ["tb_constraint", "tb_modify"]
    );
    assert!(layout.move_toolbar(SK, "tb_selection_filter", Dock::Ribbon, 1, [0, 0]));
    assert_eq!(
        names(&layout.dock(SK, Dock::Ribbon)),
        [
            "tb_profile",
            "tb_selection_filter",
            "tb_sketch_tools",
            "tb_tools_2d"
        ]
    );
    assert_eq!(
        names(&layout.dock(SK, Dock::Bottom)),
        ["tb_select", "tb_data", "tb_view"]
    );
    // Within a dock: VIEW first in the bottom bar; an index beyond the
    // end means last.
    assert!(layout.move_toolbar(SK, "tb_view", Dock::Bottom, 0, [0, 0]));
    assert_eq!(
        names(&layout.dock(SK, Dock::Bottom)),
        ["tb_view", "tb_select", "tb_data"]
    );
    assert!(layout.move_toolbar(SK, "tb_view", Dock::Bottom, 99, [0, 0]));
    assert_eq!(
        names(&layout.dock(SK, Dock::Bottom)),
        ["tb_select", "tb_data", "tb_view"]
    );
    // Floating keeps its position; docking it again drops the position.
    assert!(layout.move_toolbar(SK, "tb_tools_2d", Dock::Floating, 0, [300, 40]));
    let f = layout.dock(SK, Dock::Floating);
    assert_eq!((f[0].toolbar, f[0].at), ("tb_tools_2d", [300, 40]));
    assert!(layout.move_toolbar(SK, "tb_tools_2d", Dock::Left, 0, [5, 5]));
    assert_eq!(layout.dock(SK, Dock::Left)[0].at, [0, 0]);
    // Unknown names change nothing.
    let before = layout.clone();
    assert!(!layout.move_toolbar(SK, "tb_gone", Dock::Left, 0, [0, 0]));
    assert!(!layout.move_toolbar(SK, "tb_sketcher", Dock::Left, 0, [0, 0]));
    assert_eq!(layout, before);
    // Every toolbar is in exactly one place, whatever was moved.
    let all = names(&layout.arrangement(SK));
    let mut sorted = all.clone();
    sorted.sort_unstable();
    let mut expected: Vec<&str> = toolbars_of(SK).iter().map(|t| t.name).collect();
    expected.sort_unstable();
    assert_eq!(sorted, expected);
    // Moving back to the default places forgets the layout.
    let mut back = ToolbarLayout::default();
    back.move_toolbar(SK, "tb_modify", Dock::Right, 0, [0, 0]);
    back.move_toolbar(SK, "tb_modify", Dock::Ribbon, 1, [0, 0]);
    assert_eq!(back, ToolbarLayout::default());
}

#[test]
fn hiding_and_showing_toolbars_and_docks() {
    let mut s = Session::new();
    s.cx.workbench = SK;
    // A toolbar: hidden with the same state as the Tools menu.
    assert!(s.set_toolbar_shown("tb_selection_filter", false));
    assert_eq!(
        s.dock_toolbars(Dock::Bottom)
            .iter()
            .map(|t| t.name)
            .collect::<Vec<_>>(),
        ["tb_select", "tb_view"]
    );
    let bottom = s
        .toolbar_docks()
        .into_iter()
        .find(|d| d.dock == Dock::Bottom);
    let filter = bottom.unwrap().toolbars[1];
    assert_eq!(
        (filter.toolbar.name, filter.shown),
        ("tb_selection_filter", false)
    );
    // Its commands still run.
    assert!(s.enabled("filter_point"));
    assert!(s.set_toolbar_shown("tb_view", false));
    assert!(s.set_toolbar_shown("tb_view", true));
    assert!(s.set_toolbar_shown("tb_selection_filter", true));
    assert!(!s.set_toolbar_shown("tb_nothing", false));
    // A dock: the ribbon cannot be hidden.
    assert!(s.set_dock_shown(Dock::Bottom, false));
    assert!(s.dock_toolbars(Dock::Bottom).is_empty());
    assert!(!s.set_dock_shown(Dock::Ribbon, false));
    assert!(!s.ribbon_layout().is_empty());
    // Moving a toolbar into a hidden dock shows the dock (and a hidden
    // toolbar).
    assert!(s.set_toolbar_shown("tb_select", false));
    assert!(s.move_toolbar("tb_select", Dock::Bottom, 0, [0, 0]));
    assert_eq!(s.dock_toolbars(Dock::Bottom)[0].name, "tb_select");
    // Per workbench.
    s.cx.workbench = PD;
    assert_eq!(s.dock_toolbars(Dock::Bottom).len(), 3);
}

#[test]
fn reset_layout_restores_places_docks_and_hidden_toolbars_and_keeps_pins() {
    let mut s = Session::new();
    s.cx.workbench = SK;
    let create = crate::ribbon::ribbon_group("tb_profile").unwrap();
    assert!(s.set_ribbon_pin(create, "line", false));
    s.move_toolbar("tb_modify", Dock::Right, 0, [0, 0]);
    s.move_toolbar("tb_view", Dock::Floating, 0, [10, 10]);
    s.set_dock_shown(Dock::Left, false);
    s.set_toolbar_shown("tb_constraint", false);
    s.set_ribbon_family("fam_trim", false);
    s.cx.workbench = PD;
    s.move_toolbar("tb_bodies", Dock::Left, 0, [0, 0]);
    s.cx.workbench = SK;
    s.reset_toolbar_layout();
    assert!(s.ribbon.layout().is_default(SK));
    assert!(
        !s.ribbon.layout().is_default(PD),
        "only the current workbench"
    );
    assert!(s.ribbon_entries().iter().all(|e| e.shown));
    assert!(!s.ribbon.is_pinned(create, "line"), "pins are kept");
    // Reset ribbon resets everything, layouts too.
    s.reset_ribbon();
    assert_eq!(s.ribbon, RibbonPins::default());
}

#[test]
fn the_layout_round_trips_through_the_preferences() {
    let mut pins = RibbonPins::default();
    pins.layout
        .move_toolbar(SK, "tb_modify", Dock::Right, 0, [0, 0]);
    pins.layout
        .move_toolbar(SK, "tb_constraint", Dock::Floating, 0, [310, -4]);
    pins.layout
        .move_toolbar(SK, "tb_view", Dock::Left, 0, [0, 0]);
    pins.layout.set_dock_shown(SK, Dock::Bottom, false);
    pins.layout.set_dock_shown(PD, Dock::Floating, false);
    let text = pins.to_json();
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(
        value["layout"]["wb_sketcher"],
        json!({
            "ribbon": ["tb_profile", "tb_sketch_tools", "tb_tools_2d"],
            "bottom": ["tb_select", "tb_selection_filter", "tb_data"],
            "left": ["tb_view"],
            "right": ["tb_modify"],
            "floating": [{"toolbar": "tb_constraint", "x": 310, "y": -4}],
            "hidden_docks": ["bottom"],
        })
    );
    assert_eq!(
        value["layout"]["wb_part_design"]["hidden_docks"],
        json!(["floating"])
    );
    assert_eq!(RibbonPins::from_json(&text), pins);
    // The default stores nothing; a text without one has the default layout.
    let empty: Value = serde_json::from_str(&RibbonPins::default().to_json()).unwrap();
    assert_eq!(empty["layout"], json!({}));
    let bare = r#"{"version": 1, "groups": {}, "current": {}, "hidden": {}}"#;
    assert_eq!(RibbonPins::from_json(bare), RibbonPins::default());
}

#[test]
fn stored_layouts_ignore_unknown_names_and_place_missing_toolbars_by_default() {
    // Unknown workbenches, toolbars, docks; duplicates; wrong shapes.
    let odd = r#"{"version": 1, "layout": {
        "wb_gone": {"left": ["tb_profile"]},
        "wb_part_design": 7,
        "wb_sketcher": {"ribbon": ["tb_gone", 3, "tb_profile", "tb_profile"],
            "middle": ["tb_modify"], "left": "x",
            "floating": [{"toolbar": "tb_constraint"}, {"x": 4}, 5],
            "hidden_docks": ["ribbon", "nowhere", "right"]}}}"#;
    let read = RibbonPins::from_json(odd);
    let layout = read.layout();
    assert!(layout.is_default(PD));
    assert_eq!(layout.dock(SK, Dock::Floating)[0].toolbar, "tb_constraint");
    assert_eq!(layout.dock(SK, Dock::Floating)[0].at, [0, 0]);
    assert!(
        layout.dock_shown(SK, Dock::Ribbon),
        "the ribbon cannot be hidden"
    );
    assert!(!layout.dock_shown(SK, Dock::Right));
    // Every toolbar the file did not name is at its default place: the
    // ribbon groups after CREATE in table order, the bottom bar as ever.
    assert_eq!(
        names(&layout.dock(SK, Dock::Ribbon)),
        ["tb_profile", "tb_modify", "tb_sketch_tools", "tb_tools_2d"]
    );
    assert_eq!(names(&layout.dock(SK, Dock::Bottom)), BOTTOM);
    // A toolbar added by a later version (simulated: the stored layout
    // lacks FILTER) appears at its default place, after SELECT.
    let stored = r#"{"version": 1, "layout": {"wb_sketcher": {
        "ribbon": ["tb_tools_2d", "tb_profile", "tb_modify", "tb_constraint", "tb_sketch_tools"],
        "bottom": ["tb_view", "tb_select"]}}}"#;
    let read = RibbonPins::from_json(stored);
    assert_eq!(
        names(&read.layout().dock(SK, Dock::Bottom)),
        ["tb_view", "tb_select", "tb_selection_filter", "tb_data"]
    );
    // One named first in its dock, nothing before it by default: first.
    let stored = r#"{"version": 1, "layout": {"wb_sketcher": {
        "right": ["tb_modify"], "bottom": ["tb_view"]}}}"#;
    let read = RibbonPins::from_json(stored);
    assert_eq!(names(&read.layout().dock(SK, Dock::Bottom)), BOTTOM);
    assert_eq!(
        names(&read.layout().dock(SK, Dock::Ribbon)),
        [
            "tb_profile",
            "tb_constraint",
            "tb_sketch_tools",
            "tb_tools_2d"
        ]
    );
}
