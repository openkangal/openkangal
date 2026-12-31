// SPDX-License-Identifier: AGPL-3.0-or-later
//! Choke or Transformer in the window (docs/design/chokes.md).

use crate::command::FieldValue;
use crate::material::Target;
use crate::session::Session;

fn volume(s: &Session, i: usize) -> f64 {
    crate::measure::solid_properties(&s.cx.build.shapes[i].solid)
        .unwrap()
        .volume
}

#[test]
fn a_choke_is_drawn_with_core_and_coil() {
    let mut s = Session::new();
    assert!(s.run("core_layout"));
    assert!(s.preview.is_some());
    let cores = s.list_rows("f_cl_choice").len();
    assert!(cores > 0 && s.list_rows("f_cl_table").len() >= 5);
    // Sizes of its own: 10 x 10 mm in windows of 22 x 8.
    s.set_field("f_cl_own", FieldValue::Bool(true));
    assert_eq!(s.list_rows("f_cl_choice").len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let shapes = &s.cx.build.shapes;
    assert_eq!(shapes.len(), 2);
    let materials = &s.cx.doc.state.materials;
    for shape in shapes {
        assert!(shape.solid.is_closed());
        assert!(materials.own(Target::Body(shape.feature)).is_some());
    }
    // 36 x 32 less two windows, 10 deep, and a little less for the gap.
    let core = volume(&s, 0);
    let whole = 10.0 * (36.0 * 32.0 - 2.0 * 22.0 * 8.0);
    assert!(core < whole && core > 0.97 * whole, "{core} of {whole}");
    assert!(s.run("undo"));
    assert!(s.cx.build.shapes.is_empty());
}

#[test]
fn a_transformer_has_two_coils() {
    let mut s = Session::new();
    assert!(s.run("core_layout"));
    let kind = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    s.set_field("f_cl_kind", kind);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.shapes.len(), 3);
}

#[test]
fn what_no_core_does_is_told_and_draws_nothing() {
    let mut s = Session::new();
    assert!(s.run("core_layout"));
    s.set_field("f_cl_inductance", FieldValue::Number(1e6));
    s.ok();
    assert_eq!(s.error, Some("err_cl_none"));
    assert!(s.cx.build.shapes.is_empty());
}
