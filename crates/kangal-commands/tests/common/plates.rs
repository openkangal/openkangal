// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plate with or without a hole, and reading faces and values of a part:
//! the helpers of the tests of measuring, export, textures and drawings.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use glam::DVec2;

pub(crate) fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub(crate) fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// A pad of a `w` x `h` rectangle from the origin, `length` tall.
pub(crate) fn pad_of(s: &mut Session, w: f64, h: f64, length: f64, hole: Option<(DVec2, f64)>) {
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(w, h), 0.0);
    if let Some((center, radius)) = hole {
        assert!(s.run("circle"));
        s.point(center, 0.0);
        s.point(center + v(radius, 0.0), 0.0);
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
}

pub(crate) fn plate() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, None);
    s
}

pub(crate) fn field(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("a dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no field {key}"))
        .value
}

/// The reference part: a plate 80 x 50 x 20 with a hole of diameter 20 in its
/// middle (Pad.1 of PartBody).
pub(crate) fn plate_with_hole() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 80.0, 50.0, 20.0, Some((v(40.0, 25.0), 10.0)));
    s
}

/// The first face of the body whose surface passes `test`.
pub(crate) fn face_where(
    s: &Session,
    test: impl Fn(&kangal_kernel::surface::Surface) -> bool,
) -> crate::naming::SubRef {
    let shape = &s.cx.build.shapes[0];
    let f = (0..shape.solid.faces.len())
        .find(|&f| test(&shape.solid.faces[f].surface))
        .expect("a face");
    crate::naming::SubRef::Face(f)
}

/// The planar face with outward normal `n` through the point `p`.
pub(crate) fn plane_face(s: &Session, n: glam::DVec3, p: glam::DVec3) -> crate::naming::SubRef {
    let shape = &s.cx.build.shapes[0];
    let f = (0..shape.solid.faces.len())
        .find(|&f| {
            shape.solid.faces[f].plane().is_some_and(|pl| {
                pl.normal().dot(n) > 0.999 && pl.normal().dot(p - pl.origin).abs() < 1e-9
            })
        })
        .expect("a planar face");
    crate::naming::SubRef::Face(f)
}

/// The value of reading `key`, which must be exact.
#[track_caller]
pub(crate) fn exact_reading(s: &Session, key: &str) -> f64 {
    match field(s, key) {
        FieldValue::Reading {
            value,
            approx: false,
            ..
        } => value,
        other => panic!("{key}: {other:?}"),
    }
}

pub(crate) fn is_cylinder(s: &kangal_kernel::surface::Surface) -> bool {
    matches!(s, kangal_kernel::surface::Surface::Cylinder(_))
}
