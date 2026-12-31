// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of surfaces S1: an open profile drawn with the Profile tool,
//! the SURFACE tab of the ribbon, Extrude and Revolve from it.

use super::tests::{choose_workbench, click_at, harness, on_xy, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::doc::FeatureId;
use kangal_core::kernel::brep::BodyKind;

fn id_of(h: &Harness<'static, App>, name: &str) -> FeatureId {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn area(h: &Harness<'static, App>, feature: FeatureId) -> f64 {
    let shape = h.state().session.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    kangal_core::kernel::measure::sheet_properties(&shape.solid)
        .unwrap()
        .area
}

/// A sketch on the xy plane with an open bracket profile drawn with the
/// Profile tool: up 30, across 40, down 20; Esc ends it open.
pub(super) fn bracket_profile(h: &mut Harness<'static, App>) {
    press(h, "Sketch");
    press(h, "xy plane");
    h.run_steps(60);
    press(h, "Profile");
    for (x, y) in [(0.0, 0.0), (0.0, 30.0), (40.0, 30.0), (40.0, 10.0)] {
        let at = on_xy(h, x, y);
        click_at(h, at);
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    press(h, "Finish Sketch");
    h.run_steps(30);
}

#[test]
fn an_open_profile_extruded_from_the_surface_tab_of_the_ribbon() {
    let mut h = harness();
    bracket_profile(&mut h);
    let sketch = id_of(&h, "Sketch.1");
    assert_eq!(
        h.state()
            .session
            .cx
            .doc
            .sketch(sketch)
            .unwrap()
            .elements
            .len(),
        3
    );
    // Extrude is in the SURFACE tab: not on the ribbon until it is chosen.
    assert!(h.query_by_label("Extrude").is_none());
    choose_workbench(&mut h, "wb_generative_shape_design");
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
    assert!(h.query_by_label("Pad").is_none(), "SOLID's groups wait");
    press(&mut h, "Extrude");
    h.get_by_label("Extruded Surface Definition");
    // The sketch selected when the Sketcher was left fills the Profile box
    // (selection, then command).
    assert!(h
        .state()
        .session
        .dialog()
        .unwrap()
        .iter()
        .any(|f| f.key == "f_profile"
            && matches!(
                f.value,
                kangal_core::command::FieldValue::Slot {
                    filled: Some(_),
                    ..
                }
            )));
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.error, None);
    let extrude = id_of(&h, "Extrude.1");
    assert!((area(&h, extrude) - 90.0 * 20.0).abs() < 1e-6);
    let set = id_of(&h, "Geometrical Set.1");
    assert_eq!(h.state().session.cx.doc.container_of(extrude), Some(set));
    // Back to SOLID: Pad is on the ribbon again.
    choose_workbench(&mut h, "wb_part_design");
    h.get_by_label("Pad");
}

#[test]
fn a_profile_revolved_from_the_surface_tab_about_a_line_clicked_in_the_tree() {
    let mut h = harness();
    bracket_profile(&mut h);
    choose_workbench(&mut h, "wb_generative_shape_design");
    press(&mut h, "Revolve");
    h.get_by_label("Revolution Surface Definition");
    // No sketch axis: the Axis box waits for a line.
    assert!(h.state().session.prompt().starts_with("Select the axis"));
    // The first line of the profile (x = 0, the bracket's back) as the axis,
    // picked through the session as a click on it in the view would.
    let sketch = id_of(&h, "Sketch.1");
    let first = h.state().session.cx.doc.sketch(sketch).unwrap().elements[0].id;
    h.state_mut()
        .session
        .click_sketch_element(sketch, first, false);
    h.run_steps(3);
    press(&mut h, "OK");
    assert_eq!(h.state().session.error, None);
    let rev = id_of(&h, "Revolute.1");
    // The top line from the axis: a disc of radius 40; the drop: a
    // cylinder of radius 40, 20 high.
    let expected = std::f64::consts::PI * 1600.0 + std::f64::consts::TAU * 40.0 * 20.0;
    assert!((area(&h, rev) - expected).abs() < 1e-6, "{}", area(&h, rev));
}
