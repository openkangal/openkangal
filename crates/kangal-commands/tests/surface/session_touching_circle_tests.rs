// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circles that touch elements (docs/design/surface-options.md §12), driven
//! on the edges of a bracket and of a bent plate.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::steps::*;
use kangal_kernel::curve::{Circle, Curve};
use std::f64::consts::{FRAC_PI_2, TAU};

/// The edges of a bracket's wall: up 30, across 40, down 20 on the xy plane.
fn bracket(s: &mut Session) -> FeatureId {
    let profile = run_of_lines(&[v(0.0, 0.0), v(0.0, 30.0), v(40.0, 30.0), v(40.0, 10.0)]);
    wall(s, "xy plane", &profile, 20.0)
}

fn circle(s: &Session, feature: FeatureId) -> (Circle, [f64; 2]) {
    match &wire(s, feature).edges[0] {
        e if matches!(e.curve, Curve::Circle(_)) => {
            let Curve::Circle(c) = &e.curve else {
                unreachable!()
            };
            (*c, [e.t0, e.t1])
        }
        e => panic!("{:?}", e.curve),
    }
}

#[test]
fn a_circle_touches_the_edges_of_a_bracket() {
    let mut s = Session::new();
    let wall = bracket(&mut s);
    let at = [p3(0.0, 15.0, 0.0), p3(20.0, 30.0, 0.0), p3(40.0, 20.0, 0.0)];
    // Two edges and a radius: the one in the corner comes first.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(3));
    refused(&mut s, "err_gsd_missing");
    click_edge(&mut s, wall, at[0]);
    click_edge(&mut s, wall, at[1]);
    s.set_field("f_gsd_radius", FieldValue::Length(8.0));
    assert!(s.preview.is_some(), "previewed");
    let round = ok(&mut s);
    let (c, _) = circle(&s, round);
    near(c.radius, 8.0);
    assert!(c.center.distance(p3(8.0, 22.0, 0.0)) < 1e-8, "{}", c.center);
    // As an arc: a quarter, and with the other part three quarters.
    s.activate(round);
    s.set_field("f_gsd_whole", FieldValue::Bool(false));
    ok(&mut s);
    near(wire_length(&s, round), 8.0 * FRAC_PI_2);
    s.activate(round);
    s.set_field("f_circle_other_part", FieldValue::Bool(true));
    ok(&mut s);
    near(wire_length(&s, round), 8.0 * 3.0 * FRAC_PI_2);
    // Three edges: the circle of diameter 40 hangs from the upper one.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(4));
    for p in at {
        click_edge(&mut s, wall, p);
    }
    let hung = ok(&mut s);
    let (c, _) = circle(&s, hung);
    near(c.radius, 20.0);
    assert!(
        c.center.distance(p3(20.0, 10.0, 0.0)) < 1e-8,
        "{}",
        c.center
    );
    let opened = round_trip(&mut s, hung);
    near(wire_length(&opened, hung), TAU * 20.0);
}

#[test]
fn points_and_a_centre_make_touching_circles_too() {
    let mut s = Session::new();
    let wall = bracket(&mut s);
    let a = point_at(&mut s, p3(10.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(30.0, 0.0, 0.0));
    // Two points and a radius need a support; the solution steps through both.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(3));
    s.click(a, false);
    s.click(b, false);
    s.set_field("f_gsd_radius", FieldValue::Length(12.5));
    refused(&mut s, "err_circle_plane");
    into_box(&mut s, "f_circle_support");
    let plane = id_of(&s, "xy plane");
    s.click(plane, false);
    let low = ok(&mut s);
    let first = circle(&s, low).0.center;
    near(first.y.abs(), 7.5);
    s.activate(low);
    s.set_field("f_circle_solution", whole_number(2));
    ok(&mut s);
    near(circle(&s, low).0.center.y, -first.y);
    // Through both points and tangent to the edge at y = 30.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(4));
    s.click(a, false);
    s.click(b, false);
    click_edge(&mut s, wall, p3(20.0, 30.0, 0.0));
    let through = ok(&mut s);
    // 100 + y² = (30 - y)²: y = 40 / 3.
    near(circle(&s, through).0.radius, 30.0 - 40.0 / 3.0);
    // About a point, touching the edge; it follows the point.
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(5));
    s.click(a, false);
    click_edge(&mut s, wall, p3(20.0, 30.0, 0.0));
    let about = ok(&mut s);
    near(circle(&s, about).0.radius, 30.0);
    s.activate(a);
    s.set_field("f_pt_y", FieldValue::Length(12.0));
    ok(&mut s);
    near(circle(&s, about).0.radius, 18.0);
    // A radius too small for the two points.
    s.activate(low);
    s.set_field("f_gsd_radius", FieldValue::Length(5.0));
    refused(&mut s, "err_circle_no_touch");
}

#[test]
fn a_circle_goes_through_two_points_with_a_diameter() {
    let mut s = Session::new();
    let ends = [p3(-6.0, 0.0, 0.0), p3(6.0, 0.0, 0.0)].map(|p| point_at(&mut s, p));
    let plane = id_of(&s, "xy plane");
    assert!(s.run("gsd_circle"));
    s.set_field("f_gsd_circle_type", choice(3));
    for p in ends {
        s.click(p, false);
    }
    s.click(plane, false);
    s.set_field("f_circle_diameter", FieldValue::Length(20.0));
    let circle = ok(&mut s);
    near(wire_length(&s, circle), 20.0 * std::f64::consts::PI);
    let edge = &wire(&s, circle).edges[0];
    for x in [-6.0, 6.0] {
        let p = p3(x, 0.0, 0.0);
        let t = edge.curve.project_in(p, edge.t0, edge.t1);
        near(edge.curve.eval(t).distance(p), 0.0);
    }
}
