// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parallel Curve over several faces, with corners and through a point
//! (docs/design/surface-options.md).

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;

/// A wall 20 high along y = 0 to x = 30, then along x = 30: two faces. A
/// line across the first one, 10 from the bend, runs down it.
fn wall_and_line(s: &mut Session) -> (FeatureId, FeatureId) {
    let bend = run_of_lines(&[v(0.0, 0.0), v(30.0, 0.0), v(30.0, 25.0)]);
    let wall = wall(s, "xy plane", &bend, 20.0);
    let ends = [p3(20.0, 0.0, 0.0), p3(20.0, 0.0, 20.0)].map(|p| point_at(s, p));
    assert!(s.run("gsd_polyline"));
    for p in ends {
        s.click(p, false);
    }
    (wall, ok(s))
}

#[test]
fn a_parallel_runs_over_the_faces_of_a_bent_wall() {
    let mut s = Session::new();
    let (wall, line) = wall_and_line(&mut s);
    assert!(s.run("gsd_parallel"));
    s.click(line, false);
    // The whole surface, from the tree.
    s.click(wall, false);
    s.set_field("f_gsd_parallel_mode", choice(1));
    s.set_field("f_gsd_offset", FieldValue::Length(16.0));
    s.set_field("f_gsd_parallel_both", FieldValue::Bool(true));
    let both = ok(&mut s);
    // 16 along the wall: 10 to the bend and 6 beyond it; back to x = 4.
    let long = wire_length(&s, both);
    println!("two parallels, together {long}");
    assert!((long - 40.0).abs() < 1e-3);
    let mut round = 0;
    for e in &wire(&s, both).edges {
        let p = e.curve.eval(0.5 * (e.t0 + e.t1));
        if p.distance(p3(30.0, 6.0, p.z)) < 1e-4 {
            round += 1;
        } else {
            assert!(p.distance(p3(4.0, 0.0, p.z)) < 1e-4, "{p}");
        }
    }
    assert_eq!(round, 1);
    round_trip(&mut s, both);
    // Through a point round the bend: the same distance.
    let point = point_at(&mut s, p3(30.0, 6.0, 9.0));
    assert!(s.run("gsd_parallel"));
    s.click(line, false);
    s.click(wall, false);
    s.set_field("f_gsd_parallel_mode", choice(1));
    into_box(&mut s, "f_parallel_through");
    s.click(point, false);
    let through = ok(&mut s);
    for e in &wire(&s, through).edges {
        for t in [e.t0, e.t1] {
            let p = e.curve.eval(t);
            println!("through the point: {p}");
            assert!(p.distance(p3(30.0, 6.0, p.z)) < 1e-4);
        }
    }
    round_trip(&mut s, through);
}

#[test]
fn a_parallel_of_a_square_keeps_its_corners() {
    let mut s = Session::new();
    let corners = [
        v(0.0, 0.0),
        v(20.0, 0.0),
        v(20.0, 20.0),
        v(0.0, 20.0),
        v(0.0, 0.0),
    ];
    let square = sketch_on(&mut s, "xy plane", &run_of_lines(&corners));
    let plane = id_of(&s, "xy plane");
    let point = point_at(&mut s, p3(10.0, -5.0, 0.0));
    assert!(s.run("gsd_parallel"));
    s.click(square, false);
    s.click(plane, false);
    into_box(&mut s, "f_parallel_through");
    s.click(point, false);
    s.set_field("f_parallel_corners", choice(1));
    let sharp = ok(&mut s);
    near(wire_length(&s, sharp), 120.0);
    round_trip(&mut s, sharp);
    s.activate(sharp);
    s.set_field("f_parallel_corners", choice(0));
    let round = ok(&mut s);
    near(wire_length(&s, round), 80.0 + 10.0 * std::f64::consts::PI);
    // On the curve itself there is no distance.
    let on = point_at(&mut s, p3(10.0, 0.0, 0.0));
    assert!(s.run("gsd_parallel"));
    s.click(square, false);
    s.click(plane, false);
    into_box(&mut s, "f_parallel_through");
    s.click(on, false);
    refused(&mut s, "err_gsd_parallel_through");
}
