// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machine Layout in the window (docs/design/machines.md).

use crate::command::FieldValue;
use crate::doc::FeatureKind;
use crate::material::Target;
use crate::session::Session;

#[test]
fn a_layout_is_drawn_as_four_ordinary_bodies() {
    let mut s = Session::new();
    assert!(s.run("machine_layout"));
    s.set_field("f_ml_torque", FieldValue::Number(2.0));
    s.set_field("f_ml_voltage", FieldValue::Number(48.0));
    assert!(s.preview.is_some());
    assert!(s.list_rows("f_ml_table").len() > 6);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shapes = &s.cx.build.shapes;
    assert_eq!(shapes.len(), 4);
    let materials = &s.cx.doc.state.materials;
    for shape in shapes {
        assert!(shape.solid.is_closed());
        assert!(materials.own(Target::Body(shape.feature)).is_some());
    }
    let features = &s.cx.doc.state.features;
    let pads = features
        .iter()
        .filter(|f| matches!(f.kind, FeatureKind::Pad(_)));
    assert_eq!(pads.count(), 4);
    // All of it is one step back.
    assert!(s.run("undo"));
    assert!(s.cx.build.shapes.is_empty());
}

#[test]
fn wishes_that_cannot_be_are_told_and_draw_nothing() {
    let mut s = Session::new();
    assert!(s.run("machine_layout"));
    s.set_field("f_ml_torque", FieldValue::Number(200.0));
    s.set_field("f_ml_outside", FieldValue::Length(40.0));
    s.set_field("f_ml_longest", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, Some("err_ml_none"));
    assert!(s.cx.build.shapes.is_empty());
}
