// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points Repetition at a fixed spacing (docs/design/curve-laws.md).

use crate::command::FieldValue;
use crate::params::ParamRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;

#[test]
fn points_every_so_many_millimetres() {
    let mut s = Session::new();
    // 50 along x, then 25 along y.
    let path = run_of_lines(&[v(0.0, 0.0), v(50.0, 0.0), v(50.0, 25.0)]);
    let path = sketch_on(&mut s, "xy plane", &path);
    assert!(s.run("gsd_repetition"));
    s.click(path, false);
    s.set_field("f_rep_by", choice(1));
    s.set_field("f_rep_spacing", FieldValue::Length(80.0));
    refused(&mut s, "err_rep_spacing_long");
    s.set_field("f_rep_spacing", FieldValue::Length(20.0));
    s.set_field("f_rep_ends", FieldValue::Bool(true));
    let points = ok(&mut s);
    let at = |s: &Session| s.cx.build.shape(points).unwrap().solid.vertices.clone();
    let want = [
        p3(0.0, 0.0, 0.0),
        p3(20.0, 0.0, 0.0),
        p3(40.0, 0.0, 0.0),
        p3(50.0, 10.0, 0.0),
    ];
    let got = at(&s);
    assert_eq!(got.len(), want.len());
    for (a, b) in got.iter().zip(want) {
        assert!(a.distance(b) < 1e-6, "{a} for {b}");
    }
    let mut opened = round_trip(&mut s, points);
    // The spacing is a parameter: 25 fits three times, and the end counts.
    let spacing = ParamRef::feature(points, "Spacing");
    opened.set_parameter_value(&spacing, 25.0).unwrap();
    assert_eq!(at(&opened).len(), 4);
}

#[test]
fn round_a_circle_the_first_place_is_not_repeated() {
    let mut s = Session::new();
    let circle = SketchEntity::Circle {
        center: v(0.0, 0.0),
        radius: 50.0 / std::f64::consts::PI,
    };
    let sketch = sketch_on(&mut s, "xy plane", &[circle]);
    assert!(s.run("gsd_repetition"));
    s.click(sketch, false);
    s.set_field("f_rep_by", choice(1));
    // 100 round, a point every 25.
    s.set_field("f_rep_spacing", FieldValue::Length(25.0));
    let ring = ok(&mut s);
    assert_eq!(s.cx.build.shape(ring).unwrap().solid.vertices.len(), 4);
}
