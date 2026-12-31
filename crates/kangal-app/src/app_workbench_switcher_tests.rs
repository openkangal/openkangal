// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the workbench switcher and the Start menu (ADR-0006): pressed
//! and clicked the way a user does, checked against the session. The switcher
//! is the only place a workbench is chosen; the ribbon has no tab strip.

use super::tests::{click_at, harness, harness_sized, press, ribbon_bottom};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key, Modifiers};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::i18n::{tr, Lang};
use kangal_core::start_rows::start_menu;
use kangal_core::workbench::{workbench, WorkbenchId};

const SWITCHER: &str = "Workbench";

/// Opens the switcher and its drawer Design.
fn open_switcher(h: &mut Harness<'static, App>) {
    h.get_by_role_and_label(egui::Role::Button, SWITCHER)
        .click();
    h.run_steps(3);
    open_drawer(h, "Design");
}

fn open_drawer(h: &mut Harness<'static, App>, name: &str) {
    h.get_by_role_and_label(egui::Role::Button, name).click();
    h.run_steps(5);
}

/// The row `name` (an i18n key) of the open list.
fn row<'a>(h: &'a Harness<'static, App>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(egui::Role::MenuItemRadio, tr(Lang::En, name))
}

/// Is the row of the kind of study `id` in the open drawer?
fn has_row(h: &Harness<'static, App>, id: &str) -> bool {
    h.query_by_role_and_label(egui::Role::MenuItemRadio, tr(Lang::En, id))
        .is_some()
}

/// Where the family `name` stands in the open drawer. The ribbon and the
/// list of the map have these names too: the one meant is under the row of
/// the map in the drawer.
fn family_at(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    let map = row(h, "ana_map").rect();
    let is_under = |r: &egui::Rect| (r.left() - map.left()).abs() < 4.0 && r.top() > map.top();
    let mut named = h
        .get_all_by_role_and_label(egui::Role::Button, name)
        .map(|n| n.rect());
    named.find(is_under).expect("the family")
}

/// Clicks the name of the family that the kind of study `id` is in, unless
/// that family is open already.
fn open_family_of(h: &mut Harness<'static, App>, id: &str) {
    if has_row(h, id) {
        return;
    }
    let kinds = h.state().session.study_kinds();
    let kind = kinds.iter().find(|k| k.icon == id).expect("a kind");
    let name = tr(Lang::En, kind.family.key());
    let at = family_at(h, name).center();
    click_at(h, at);
    h.run_steps(5);
    assert!(has_row(h, id), "{name} holds {id}");
}

fn toggled(node: &egui_kittest::Node<'_>) -> bool {
    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(5);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
}

#[test]
fn the_switcher_has_a_drawer_for_design_analysis_manufacturing_and_electrical() {
    let mut h = harness();
    open_switcher(&mut h);
    // The rows of design in table order; analysis is not among them.
    // Electrical is announced and cannot be opened.
    let soon = h.get_by_label_contains("Electrical");
    assert!(soon.accesskit_node().is_disabled());
    let drawers: Vec<&str> = start_menu().iter().map(|c| c.name).collect();
    assert_eq!(
        drawers,
        [
            "start_workbenches",
            "start_analysis",
            "start_manufacturing",
            "start_electrical"
        ]
    );
    assert!(h
        .query_by_role_and_label(egui::Role::MenuItemRadio, tr(Lang::En, "wb_analysis"))
        .is_none());
    let mut last_top = f32::MIN;
    for entry in start_menu()[0].entries {
        let r = row(&h, entry.name).rect();
        assert!(r.top() > last_top, "{} in table order", entry.name);
        last_top = r.top();
    }
    // Part Design is the one shown: checked, alone. The Sketcher has no
    // row: a sketch starts from the SKETCH group.
    assert!(toggled(&row(&h, "wb_part_design")));
    for name in ["wb_assembly", "wb_generative_shape_design"] {
        assert!(!toggled(&row(&h, name)), "{name}");
    }
    assert!(h
        .query_by_role_and_label(egui::Role::MenuItemRadio, "Sketcher")
        .is_none());
    // The menu bar's Start menu has the same drawers.
    h.key_press(Key::Escape);
    h.run_steps(3);
    press(&mut h, "Start");
    open_drawer(&mut h, "Design");
    for entry in start_menu()[0].entries {
        row(&h, entry.name);
    }
    // Analysis lists the map and every kind of study by its name.
    open_drawer(&mut h, "Analysis");
    row(&h, "ana_map");
    for kind in h.state().session.study_kinds() {
        open_family_of(&mut h, kind.icon);
        row(&h, kind.icon);
    }
    // Manufacturing lists the checks.
    open_drawer(&mut h, "Manufacturing");
    for id in kangal_core::start_manufacturing::checks() {
        row(&h, id);
    }
}

#[test]
fn a_check_in_the_menu_opens_its_tab_and_its_window() {
    let mut h = harness();
    open_switcher(&mut h);
    open_drawer(&mut h, "Manufacturing");
    row(&h, "make_machining").click();
    h.run_steps(5);
    let s = &h.state().session;
    assert_eq!(s.ribbon_tab(), Some("tab_manufacturing"));
    assert_eq!(s.active_id(), Some("make_machining"));
    let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER);
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Manufacturing")
    );
}

/// Every kind is in reach on a small screen, whichever family is open.
#[test]
fn the_analyses_fit_on_a_small_screen() {
    let size = egui::vec2(1024.0, 600.0);
    let mut h = harness_sized(MemoryFiles::default(), size);
    open_switcher(&mut h);
    open_drawer(&mut h, "Analysis");
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let kinds = h.state().session.study_kinds();
    let last = tr(Lang::En, kinds.last().expect("a kind").family.key());
    for kind in &kinds {
        open_family_of(&mut h, kind.icon);
        let at = row(&h, kind.icon).rect();
        assert!(screen.contains_rect(at), "{} at {at:?}", kind.name);
        // The names of the families stay in reach below the open one.
        let at = family_at(&h, last);
        assert!(screen.contains_rect(at), "{last} at {at:?}");
    }
}

#[test]
fn a_kind_of_study_in_the_menu_begins_an_analysis_of_the_part_shown() {
    let mut h = harness();
    let part = h.state().session.cx.doc.meta.id.clone();
    open_switcher(&mut h);
    open_drawer(&mut h, "Analysis");
    open_family_of(&mut h, "ana_case_frequency");
    row(&h, "ana_case_frequency").click();
    h.run_steps(5);
    let s = &h.state().session;
    assert_eq!(s.cx.workbench, WorkbenchId::Analysis);
    assert!(s.shows_study_map() && s.active_id().is_none());
    let a = s.cx.doc.analysis().unwrap();
    assert_eq!(a.document.as_ref().unwrap().id, part);
    assert_eq!(a.studies.len(), 1, "only what was asked for");
    assert_eq!(a.studies[0].kind.command(), "ana_case_frequency");
    // In an open analysis the next one is added beside it.
    open_switcher(&mut h);
    open_drawer(&mut h, "Analysis");
    assert!(toggled(&row(&h, "ana_map")));
    open_family_of(&mut h, "ana_case_heat");
    row(&h, "ana_case_heat").click();
    h.run_steps(5);
    let s = &h.state().session;
    assert_eq!(s.study_map().cards.len(), 2);
    assert_eq!(s.documents().len(), 2);
}

#[test]
fn choosing_a_row_switches_through_the_session_and_names_the_switcher() {
    let mut h = harness();
    open_switcher(&mut h);
    row(&h, "wb_generative_shape_design").click();
    h.run_steps(3);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
    // The list closed; the switcher names the workbench shown, and the
    // ribbon holds its groups (Extrude is a surface tool). No tab strip.
    assert!(h.query_by_role(egui::Role::MenuItemRadio).is_none());
    assert!(h.query_by_role(egui::Role::Tab).is_none());
    let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER);
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Surface Design")
    );
    assert!(h.query_by_label("Extrude").is_some());
    // Its row is the checked one now; Part Design's is not.
    open_switcher(&mut h);
    assert!(toggled(&row(&h, "wb_generative_shape_design")));
    assert!(!toggled(&row(&h, "wb_part_design")));
    row(&h, "wb_part_design").click();
    h.run_steps(3);
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_solid"));
    // From the menu bar's Start menu too.
    press(&mut h, "Start");
    open_drawer(&mut h, "Design");
    row(&h, "wb_generative_shape_design").click();
    h.run_steps(3);
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
}

#[test]
fn a_row_that_cannot_be_chosen_is_disabled_and_says_why() {
    let mut h = harness();
    open_switcher(&mut h);
    // Assembly Design in a part opens a new product, and says so.
    let assembly = row(&h, "wb_assembly");
    assert!(!assembly.accesskit_node().is_disabled());
    assembly.hover();
    h.run_steps(60);
    h.get_by_label(tr(Lang::En, "start_new_product"));
    row(&h, "wb_assembly").click();
    h.run_steps(5);
    assert!(h.state().session.is_product());
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Assembly);
    assert_eq!(h.state().session.documents().len(), 2);
    let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER);
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Assembly Design")
    );
}

#[test]
fn leaving_the_sketcher_from_the_switcher_finishes_the_sketch() {
    let mut h = harness();
    let before = h.state().session.cx.doc.state.features.len();
    in_sketcher(&mut h);
    // The switcher names the Sketcher; no row is checked.
    let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER);
    assert_eq!(
        switcher.accesskit_node().value().as_deref(),
        Some("Sketcher")
    );
    open_switcher(&mut h);
    for entry in start_menu()[0].entries {
        assert!(!toggled(&row(&h, entry.name)), "{}", entry.name);
    }
    row(&h, "wb_generative_shape_design").hover();
    h.run_steps(60);
    h.get_by_label(tr(Lang::En, "start_leaves_sketch"));
    row(&h, "wb_generative_shape_design").click();
    h.run_steps(5);
    let s = &h.state().session;
    assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(s.cx.active_sketch, None);
    assert_eq!(s.ribbon_tab(), Some("tab_surface"));
    assert_eq!(
        s.cx.doc.state.features.len(),
        before + 1,
        "the sketch stays"
    );
    assert!(h.query_by_label("Finish Sketch").is_none());
}

#[test]
fn ctrl_page_down_and_up_step_between_part_design_and_surface_design() {
    let mut h = harness();
    // The tabs of Part Design in their order; the first again at the end.
    let tabs: Vec<&str> = workbench(WorkbenchId::PartDesign)
        .tabs
        .iter()
        .map(|t| t.name)
        .collect();
    assert!(tabs.contains(&"tab_surface") && tabs.contains(&"tab_manufacturing"));
    assert_eq!(h.state().session.ribbon_tab(), Some(tabs[0]));
    let mut step = |key, tab: &str| {
        h.key_press_modifiers(Modifiers::COMMAND, key);
        h.run_steps(3);
        assert_eq!(h.state().session.ribbon_tab(), Some(tab));
        // The groups of the tab are in the ribbon (Extrude is a surface
        // tool).
        if tab == "tab_surface" {
            assert!(h.query_by_label("Extrude").is_some());
        }
    };
    for tab in tabs[1..].iter().chain(&tabs[..1]) {
        step(Key::PageDown, tab);
    }
    let surface = tabs.iter().position(|t| *t == "tab_surface").unwrap();
    for tab in tabs[surface..].iter().rev() {
        step(Key::PageUp, tab);
    }
    // Without Ctrl the keys do not step.
    h.key_press(Key::PageDown);
    h.run_steps(3);
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
    // The Sketcher has one tab: the keys do nothing there, and Part Design
    // shows SURFACE again after the sketch.
    in_sketcher(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::PageDown);
    h.run_steps(3);
    assert_eq!(h.state().session.cx.workbench, WorkbenchId::Sketcher);
    press(&mut h, "Finish Sketch");
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
}

/// Without a tab strip the ribbon is as high in Part Design as in the
/// Sketcher, and at every width from 1280 to 520 the switcher stays in the
/// window and a choice in it switches.
#[test]
fn the_ribbon_has_no_tab_strip_at_any_width() {
    let mut h = harness();
    let part = h.state().docking.frame.ribbon.unwrap().height();
    in_sketcher(&mut h);
    let sketch = h.state().docking.frame.ribbon.unwrap().height();
    assert!((part - sketch).abs() < 1.0, "{part} vs {sketch}");
    for width in [1280.0, 1024.0, 800.0, 640.0, 520.0] {
        let size = egui::vec2(width, 600.0);
        let mut h = harness_sized(MemoryFiles::default(), size);
        h.run_steps(5);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER).rect();
        assert!(window.contains_rect(switcher), "{width}: {switcher:?}");
        assert!(switcher.bottom() <= ribbon_bottom(&h) + 0.5, "{width}");
        assert!(h.query_by_role(egui::Role::Tab).is_none(), "{width}");
        open_switcher(&mut h);
        row(&h, "wb_generative_shape_design").click();
        h.run_steps(3);
        assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
    }
}

/// The FREEFORM and SHEET METAL tabs have rows of their own (they never showed,
/// as nothing chose them): a click shows the tab and its tools, the switcher
/// names it, and Part Design's row brings SOLID back.
#[test]
fn every_tab_of_part_design_is_a_row_that_shows_its_tools() {
    let mut h = harness();
    for (tab, tool) in [
        ("tab_freeform", "ff_control_points"),
        ("tab_sheet_metal", "sm_wall"),
        ("tab_gen_texture", "gt_tpms_fill"),
        (kangal_core::artisan_workbench::TAB, "ab_slider"),
    ] {
        assert!(h.query_by_label(tr(Lang::En, tool)).is_none(), "{tool}");
        open_switcher(&mut h);
        assert!(!toggled(&row(&h, tab)), "{tab}");
        row(&h, tab).click();
        h.run_steps(3);
        assert_eq!(h.state().session.cx.workbench, WorkbenchId::PartDesign);
        assert_eq!(h.state().session.ribbon_tab(), Some(tab));
        assert!(h.query_by_label(tr(Lang::En, tool)).is_some(), "{tool}");
        let switcher = h.get_by_role_and_label(egui::Role::Button, SWITCHER);
        assert_eq!(
            switcher.accesskit_node().value().as_deref(),
            Some(tr(Lang::En, tab))
        );
        open_switcher(&mut h);
        assert!(toggled(&row(&h, tab)));
        assert!(!toggled(&row(&h, "wb_part_design")));
        row(&h, "wb_part_design").click();
        h.run_steps(3);
        assert_eq!(h.state().session.ribbon_tab(), Some("tab_solid"));
    }
}
