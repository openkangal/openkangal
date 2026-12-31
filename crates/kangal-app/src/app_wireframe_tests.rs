// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of wireframe S1b: reference points made from the SURFACE tab's
//! Reference group, a Polyline through them picked in the tree.

use super::tests::{choose_workbench, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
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

/// Four duct path points by coordinates, each from the Point button of the
/// SURFACE tab.
pub(super) fn duct_points(h: &mut Harness<'static, App>) {
    h.run_steps(10);
    choose_workbench(h, "wb_generative_shape_design");
    for (x, y, z) in [
        (0.0, 0.0, 0.0),
        (40.0, 0.0, 0.0),
        (40.0, 40.0, 0.0),
        (40.0, 40.0, 30.0),
    ] {
        h.state_mut().session.click_empty();
        h.run_steps(3);
        press(h, "Point");
        assert_eq!(h.state().session.active_id(), Some("ref_point"));
        {
            let s = &mut h.state_mut().session;
            s.set_field("f_pt_x", FieldValue::Length(x));
            s.set_field("f_pt_y", FieldValue::Length(y));
            s.set_field("f_pt_z", FieldValue::Length(z));
        }
        h.run_steps(3);
        press(h, "OK");
    }
    h.state_mut().session.click_empty();
    h.run_steps(3);
}

#[test]
fn a_duct_path_polyline_from_the_surface_tab_through_points_clicked_in_the_tree() {
    let mut h = harness();
    duct_points(&mut h);
    assert_eq!(h.state().session.ribbon_tab(), Some("tab_surface"));
    // The Sketch group is shared with SOLID: it shows in SURFACE too.
    h.get_by_label("Sketch");
    press(&mut h, "Polyline");
    assert_eq!(h.state().session.active_id(), Some("gsd_polyline"));
    h.get_by_label("Polyline Definition");
    for p in ["Point.1", "Point.2", "Point.3", "Point.4"] {
        press(&mut h, p);
    }
    h.state_mut()
        .session
        .set_field("f_gsd_radius", FieldValue::Length(5.0));
    h.run_steps(3);
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    assert_eq!(s.error, None);
    h.get_by_label("Polyline.1");
    let polyline = id_of(&h, "Polyline.1");
    let shape = h
        .state()
        .session
        .cx
        .build
        .shape(polyline)
        .expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    assert_eq!(shape.solid.edges.len(), 5);
    let (length, _) = kangal_core::measure::wire_length(&shape.solid);
    let expected = 110.0 - 20.0 + 5.0 * std::f64::consts::PI;
    assert!((length - expected).abs() < 1e-6, "{length}");
}
