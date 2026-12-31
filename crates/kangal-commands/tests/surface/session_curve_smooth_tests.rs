// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve Smooth (docs/design/curve-smooth.md) on the outline of a handle.

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::steps::*;

#[test]
fn a_sketch_of_lines_and_arcs_becomes_smooth() {
    let mut s = Session::new();
    // A straight, an arc that runs on from it, and a corner up.
    let mut outline = run_of_lines(&[v(0.0, 0.0), v(40.0, 0.0)]);
    outline.push(SketchEntity::Arc {
        center: v(40.0, 15.0),
        start: v(40.0, 0.0),
        end: v(55.0, 15.0),
    });
    outline.extend(run_of_lines(&[v(55.0, 15.0), v(80.0, 30.0)]));
    let sketch = sketch_on(&mut s, "xy plane", &outline);
    assert!(s.run("gsd_curve_smooth"));
    s.click(sketch, false);
    s.set_field("f_smooth_deviation", FieldValue::Length(0.2));
    let smooth = ok(&mut s);
    // Two places of three stretches: five pieces.
    let edges = &wire(&s, smooth).edges;
    assert_eq!(edges.len(), 5);
    let mut jumps = Vec::new();
    for w in edges.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let at = |e: &kangal_kernel::brep::Edge, t: f64| {
            let (d, dd) = (e.curve.d1(t), e.curve.d2(t));
            let u = d.normalize();
            (u, (dd - u * dd.dot(u)) / d.length_squared())
        };
        let ((u, k), (v, l)) = (at(a, a.t1), at(b, b.t0));
        assert!(u.angle_between(v) < 1e-5);
        jumps.push(k.distance(l));
    }
    println!("jumps of curvature left: {jumps:?}");
    assert!(jumps.iter().all(|j| *j < 1e-5));
    round_trip(&mut s, smooth);
    // The corner alone.
    s.activate(smooth);
    s.set_field("f_smooth_corners_only", FieldValue::Bool(true));
    let corner = ok(&mut s);
    assert_eq!(wire(&s, corner).edges.len(), 4);
    // Smooth already, with the jumps taken out again.
    s.activate(smooth);
    s.set_field("f_smooth_corners_only", FieldValue::Bool(false));
    assert_eq!(ok(&mut s), smooth);
    assert!(s.run("gsd_curve_smooth"));
    s.click(smooth, false);
    refused(&mut s, "err_smooth_nothing");
}

/// Points along a straight, each off it a little: the curve through them turns
/// over at every point, the evened one hardly. A file keeps the choice.
#[test]
fn a_shaken_curve_is_evened_out() {
    let mut s = Session::new();
    let points: Vec<_> = (0..12)
        .map(|k| {
            let shake = if k % 2 == 0 { 0.03 } else { -0.03 };
            point_at(&mut s, p3(10.0 * k as f64, shake, 0.0))
        })
        .collect();
    assert!(s.run("gsd_spline"));
    for p in points {
        s.click(p, false);
    }
    let wave = ok(&mut s);
    assert!(s.run("gsd_curve_smooth"));
    s.click(wave, false);
    let Some(FieldValue::Choice { options, .. }) = s.dialog_row("f_smooth_way").map(|f| f.value)
    else {
        panic!("no choice of what to do");
    };
    let even = FieldValue::Choice {
        options,
        selected: 1,
    };
    s.set_field("f_smooth_way", even);
    s.set_field("f_smooth_deviation", FieldValue::Length(0.2));
    let read = |s: &Session, key: &str| s.dialog_row(key).map(|f| f.value);
    let Some(FieldValue::Reading { value, .. }) = read(&s, "f_smooth_largest") else {
        panic!("no departure told");
    };
    assert!(value > 0.01 && value <= 0.2 + 1e-9, "{value}");
    assert!(matches!(
        read(&s, "f_smooth_places"),
        Some(FieldValue::Count(1..))
    ));
    assert!(!s.overlay().coloured.is_empty());
    s.set_field("f_smooth_combs", FieldValue::Bool(false));
    assert!(s.overlay().coloured.is_empty());
    let made = ok(&mut s);
    let turns = |s: &Session, id| {
        let e = &wire(s, id).edges[0];
        kangal_kernel::curve_marks::curve_marks(&e.curve, e.t0, e.t1)
            .turns
            .len()
    };
    assert_eq!(wire(&s, made).edges.len(), 1);
    assert!(turns(&s, wave) >= 9, "{}", turns(&s, wave));
    assert!(turns(&s, made) <= 3, "{}", turns(&s, made));
    round_trip(&mut s, made);
}
