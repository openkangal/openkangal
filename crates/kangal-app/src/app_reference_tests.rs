// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of geometrical sets and reference elements (features.md §16):
//! Plane (Offset) and Point (Coordinates) driven from the ribbon, their boxes
//! filled and their redefinition started from the tree.

use super::tests::{harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::reference::Resolved;
use kangal_core::DVec3;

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

fn double_click(h: &mut Harness<'static, App>, label: &str) {
    let pos = h.get_by_label(label).rect().center();
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(3);
}

fn resolved(h: &Harness<'static, App>, name: &str) -> Resolved {
    let id = id_of(h, name);
    h.state()
        .session
        .cx
        .build
        .resolved(id)
        .unwrap_or_else(|| panic!("{name} did not resolve"))
}

#[test]
fn a_plane_offset_from_the_ribbon_on_a_plane_clicked_in_the_tree_and_redefined_there() {
    let mut h = harness();
    h.run_steps(10);
    press(&mut h, "Geometrical Set");
    // Insert Geometrical Set opens its dialog (name, father); OK makes it.
    h.get_by_label("Insert Geometrical Set");
    press(&mut h, "OK");
    h.get_by_label("Geometrical Set.1");
    press(&mut h, "Plane");
    assert_eq!(h.state().session.active_id(), Some("ref_plane"));
    // The dialog is open at once, its Reference box waiting.
    h.get_by_label("Plane Definition");
    h.get_by_label("xy plane").click();
    h.run_steps(3);
    h.state_mut()
        .session
        .set_field("f_pl_offset", FieldValue::Length(20.0));
    h.run_steps(3);
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    h.get_by_label("Plane.1");
    let Resolved::Plane(p) = resolved(&h, "Plane.1") else {
        panic!()
    };
    assert!(p.origin.abs_diff_eq(DVec3::new(0.0, 0.0, 20.0), 1e-12));
    let set = id_of(&h, "Geometrical Set.1");
    assert_eq!(
        h.state().session.cx.doc.container_of(id_of(&h, "Plane.1")),
        Some(set)
    );
    // A double-click on its tree row redefines it.
    double_click(&mut h, "Plane.1");
    assert_eq!(h.state().session.active_id(), Some("ref_plane"));
    assert_eq!(h.state().session.editing(), Some(id_of(&h, "Plane.1")));
    h.state_mut()
        .session
        .set_field("f_pl_offset", FieldValue::Length(35.0));
    press(&mut h, "OK");
    let Resolved::Plane(p) = resolved(&h, "Plane.1") else {
        panic!()
    };
    assert!(p.origin.abs_diff_eq(DVec3::new(0.0, 0.0, 35.0), 1e-12));
    // The view shows it.
    assert_eq!(h.state().session.visible().elements.len(), 1);
}

#[test]
fn a_point_by_coordinates_from_the_ribbon_then_one_from_a_reference_point_clicked_in_the_tree() {
    let mut h = harness();
    h.run_steps(10);
    press(&mut h, "Point");
    assert_eq!(h.state().session.active_id(), Some("ref_point"));
    h.get_by_label("Point Definition");
    {
        let s = &mut h.state_mut().session;
        s.set_field("f_pt_x", FieldValue::Length(10.0));
        s.set_field("f_pt_y", FieldValue::Length(20.0));
        s.set_field("f_pt_z", FieldValue::Length(30.0));
    }
    h.run_steps(3);
    press(&mut h, "OK");
    h.get_by_label("Point.1");
    assert_eq!(
        resolved(&h, "Point.1"),
        Resolved::Point(DVec3::new(10.0, 20.0, 30.0))
    );
    // Point.1 in PartBody (the In Work Object is the body).
    let body = h.state().session.cx.doc.main_body();
    assert_eq!(
        h.state().session.cx.doc.container_of(id_of(&h, "Point.1")),
        body
    );
    h.state_mut().session.click_empty();
    h.run_steps(3);
    press(&mut h, "Point");
    h.query_all_by_label("Point.1").next().unwrap().click();
    h.run_steps(3);
    h.state_mut()
        .session
        .set_field("f_pt_x", FieldValue::Length(5.0));
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    assert_eq!(
        resolved(&h, "Point.2"),
        Resolved::Point(DVec3::new(15.0, 20.0, 30.0))
    );
}
