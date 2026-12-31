// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wireframe operations on realistic sheets: a revolved bottle, a bent
//! bracket wall, a duct path.

use crate::body::{extrude_sheet, wire};
use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::check::check_wire;
use crate::curve::Circle;
use crate::curve::Curve;
use crate::curve::Line;
use crate::geom::Plane;
use crate::profile::{find_paths, Curve2};
use crate::revolve::revolve_sheet;
use crate::wireframe::*;
use crate::DVec3;
use glam::DVec2;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

fn v2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn v3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn close(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps * (1.0 + b.abs()), "{a} != {b}");
}

fn line2(a: DVec2, b: DVec2) -> Curve2 {
    Curve2::Line { a, b }
}

/// The plane through the z axis whose 2D x is the model x: (r, h).
fn meridian() -> Plane {
    Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    }
}

/// A bottle skin turned about z: body of radius 20 up to 60, a conical
/// shoulder to radius 8 at 75, a neck up to 90.
fn bottle() -> Solid {
    let profile = [
        line2(v2(20.0, 0.0), v2(20.0, 60.0)),
        line2(v2(20.0, 60.0), v2(8.0, 75.0)),
        line2(v2(8.0, 75.0), v2(8.0, 90.0)),
    ];
    let paths = find_paths(&profile, 1e-9).unwrap();
    revolve_sheet(&meridian(), &paths, v2(0.0, 0.0), v2(0.0, 1.0), TAU)
        .unwrap()
        .0
}

/// A bracket wall: a line, a tangent fillet arc of radius 5 and a line,
/// swept 20 up.
fn bent_wall() -> Solid {
    let profile = [
        line2(v2(0.0, 0.0), v2(30.0, 0.0)),
        Curve2::Arc {
            center: v2(30.0, 5.0),
            start: v2(30.0, 0.0),
            end: v2(35.0, 5.0),
        },
        line2(v2(35.0, 5.0), v2(35.0, 25.0)),
    ];
    let paths = find_paths(&profile, 1e-9).unwrap();
    extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 20.0)
        .unwrap()
        .0
}

fn total(pieces: &[Piece]) -> f64 {
    pieces.iter().map(|(c, r)| length(c, r[0], r[1])).sum()
}

fn horizontal(z: f64) -> Target<'static> {
    Target::Plane(Plane {
        origin: v3(0.0, 0.0, z),
        x: DVec3::X,
        y: DVec3::Y,
    })
}

#[test]
fn a_plane_through_the_axis_cuts_the_bottle_along_its_profile_twice() {
    let b = bottle();
    let cut = section(&faces_of(&b), &[Target::Plane(meridian())]).unwrap();
    let side = 60.0 + 12.0f64.hypot(15.0) + 15.0;
    close(total(&cut.curves), 2.0 * side, 1e-6);
    let pieces: Vec<Piece> = cut.curves.clone();
    assert_eq!(check_wire(&wire(&pieces).unwrap()), Ok(()));
    // Every piece lies in the plane and on the bottle.
    for (c, r) in &cut.curves {
        let p = c.eval(0.5 * (r[0] + r[1]));
        assert!(p.y.abs() <= 1e-9, "{p}");
    }
}

#[test]
fn planes_across_the_bottle_cut_circles_of_the_body_and_the_shoulder() {
    let b = bottle();
    let body = section(&faces_of(&b), &[horizontal(30.0)]).unwrap();
    close(total(&body.curves), TAU * 20.0, 1e-9);
    // On the shoulder: radius 20 - 12 * 10 / 15 = 12.
    let shoulder = section(&faces_of(&b), &[horizontal(70.0)]).unwrap();
    close(total(&shoulder.curves), TAU * 12.0, 1e-9);
    // Above the neck nothing.
    assert_eq!(
        section(&faces_of(&b), &[horizontal(95.0)]).unwrap_err(),
        WireError::NoResult
    );
}

#[test]
fn two_unbounded_planes_are_refused_and_coplanar_faces_are_a_surface() {
    assert_eq!(
        section(&[horizontal(0.0)], &[Target::Plane(meridian())]).unwrap_err(),
        WireError::Unbounded
    );
    let wall = bent_wall();
    // The plane of the first wall face: their intersection is that face.
    let first = Target::Plane(Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    });
    let cut = section(&[Target::Face(&wall, 0)], &[first]).unwrap_err();
    assert_eq!(cut, WireError::Coincident);
}

#[test]
fn two_sheets_crossing_meet_along_trimmed_lines() {
    let wall = bent_wall();
    // A duct side: a plane sheet across the wall's first face at x = 10,
    // only 12 high: the cut is trimmed by both sheets.
    let profile = [line2(v2(10.0, -10.0), v2(10.0, 10.0))];
    let paths = find_paths(&profile, 1e-9).unwrap();
    let duct = extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 12.0)
        .unwrap()
        .0;
    let cut = section(&faces_of(&wall), &faces_of(&duct)).unwrap();
    assert_eq!(cut.curves.len(), 1);
    close(total(&cut.curves), 12.0, 1e-9);
    let (c, r) = &cut.curves[0];
    let (a, b) = (c.eval(r[0]), c.eval(r[1]));
    assert!((a.x - 10.0).abs() < 1e-9 && a.y.abs() < 1e-9, "{a}");
    close(a.z.min(b.z), 0.0, 1e-9);
    close(a.z.max(b.z), 12.0, 1e-9);
}

#[test]
fn a_line_through_the_bottle_crosses_it_at_two_points() {
    let b = bottle();
    let line = Curve::Line(Line::through(v3(-50.0, 0.0, 30.0), v3(50.0, 0.0, 30.0)));
    let hits = curve_section(&[(line, [0.0, 100.0])], &faces_of(&b)).unwrap();
    assert!(hits.curves.is_empty());
    let mut xs: Vec<f64> = hits.points.iter().map(|p| p.x).collect();
    xs.sort_by(f64::total_cmp);
    assert_eq!(xs.len(), 2, "{:?}", hits.points);
    close(xs[0], -20.0, 1e-9);
    close(xs[1], 20.0, 1e-9);
}

#[test]
fn points_project_onto_the_bottle_normal_and_along_a_direction() {
    let b = bottle();
    let t = faces_of(&b);
    let q = project_point(v3(50.0, 0.0, 30.0), &t, None)
        .unwrap()
        .unwrap();
    assert!(q.distance(v3(20.0, 0.0, 30.0)) <= 1e-9, "{q}");
    let q = project_point(v3(50.0, 0.0, 30.0), &t, Some(-DVec3::X))
        .unwrap()
        .unwrap();
    assert!(q.distance(v3(20.0, 0.0, 30.0)) <= 1e-9, "{q}");
    // Above the bottle, straight up: nothing below or above to fall on.
    assert_eq!(
        project_point(v3(50.0, 0.0, 120.0), &t, Some(DVec3::Z)).unwrap(),
        None
    );
}

#[test]
fn a_duct_path_projected_onto_the_bottle_lies_on_its_body() {
    let b = bottle();
    let t = faces_of(&b);
    // A skew path beside the bottle, projected onto the body normal to it.
    let path = Curve::Line(Line::through(v3(40.0, -30.0, 10.0), v3(40.0, 30.0, 50.0)));
    let len = v3(40.0, -30.0, 10.0).distance(v3(40.0, 30.0, 50.0));
    let out = project_curve(&(path, [0.0, len]), &t, None).unwrap();
    assert_eq!(out.len(), 1);
    let (c, r) = &out[0];
    for k in 0..=200 {
        let p = c.eval(r[0] + (r[1] - r[0]) * k as f64 / 200.0);
        let radius = p.x.hypot(p.y);
        assert!((radius - 20.0).abs() <= 2.0 * FIT_TOL, "{p} at {radius}");
        assert!(
            p.x > 0.0 && (10.0 - 1e-6..=50.0 + 1e-6).contains(&p.z),
            "{p}"
        );
    }
    assert_eq!(check_wire(&wire(&out).unwrap()), Ok(()));
}

#[test]
fn a_circle_projects_onto_a_plane_exactly() {
    let c = Curve::Circle(Circle {
        center: v3(0.0, 0.0, 30.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 10.0,
    });
    // Normal onto a parallel plane: the same circle, lower.
    let out = project_curve(&(c.clone(), [0.0, TAU]), &[horizontal(0.0)], None).unwrap();
    assert!(matches!(out[0].0, Curve::Circle(k) if k.center.z == 0.0 && k.radius == 10.0));
    // Along an oblique direction onto the plane z = 0: every point moves
    // along the direction onto the plane (an ellipse).
    let d = v3(1.0, 0.0, -1.0);
    let out = project_curve(&(c.clone(), [0.0, TAU]), &[horizontal(0.0)], Some(d)).unwrap();
    let (k, r) = &out[0];
    for i in 0..=36 {
        let t = i as f64 / 36.0 * TAU;
        let expected = c.eval(t) + d.normalize() * (30.0 * 2f64.sqrt());
        let got = k.eval(k.project_in(expected, r[0], r[1]));
        assert!(got.distance(expected) <= 1e-9, "{got} {expected}");
    }
    // A direction in the plane is refused.
    assert!(project_curve(&(c, [0.0, TAU]), &[horizontal(0.0)], Some(DVec3::X)).is_err());
}

#[test]
fn a_polyline_with_corner_radii_is_one_tangent_chain() {
    let pts = [
        v3(0.0, 0.0, 0.0),
        v3(40.0, 0.0, 0.0),
        v3(40.0, 40.0, 0.0),
        v3(40.0, 40.0, 30.0),
    ];
    let pieces = polyline(&pts, &[0.0, 5.0, 5.0, 0.0], false).unwrap();
    assert_eq!(pieces.len(), 5);
    close(total(&pieces), 90.0 + 5.0 * PI, 1e-9);
    let w = wire(&pieces).unwrap();
    assert_eq!(check_wire(&w), Ok(()));
    // Joined end to end, tangent at every join.
    for pair in pieces.windows(2) {
        let (a, ra) = &pair[0];
        let (b, rb) = &pair[1];
        assert!(a.eval(ra[1]).distance(b.eval(rb[0])) <= 1e-9);
        let (ta, tb) = (a.d1(ra[1]).normalize(), b.d1(rb[0]).normalize());
        assert!(ta.distance(tb) <= 1e-9, "{ta} {tb}");
    }
    // Sharp corners: three lines.
    assert_eq!(polyline(&pts, &[], false).unwrap().len(), 3);
    // A closed triangle with rounded corners.
    let tri = [v3(0.0, 0.0, 0.0), v3(60.0, 0.0, 0.0), v3(0.0, 60.0, 0.0)];
    let closed = polyline(&tri, &[4.0, 4.0, 4.0], true).unwrap();
    assert_eq!(closed.len(), 6);
    assert_eq!(check_wire(&wire(&closed).unwrap()), Ok(()));
}

#[test]
fn polyline_refusals_name_the_point() {
    let pts = [
        v3(0.0, 0.0, 0.0),
        v3(40.0, 0.0, 0.0),
        v3(40.0, 40.0, 0.0),
        v3(0.0, 40.0, 0.0),
    ];
    assert_eq!(
        polyline(&pts, &[0.0, 30.0, 30.0, 0.0], false).unwrap_err(),
        WireError::RadiusTooLarge { vertex: 1 }
    );
    let twice = [v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0)];
    assert_eq!(
        polyline(&twice, &[], false).unwrap_err(),
        WireError::PointsCoincide { index: 1 }
    );
    assert_eq!(
        polyline(&pts[..1], &[], false).unwrap_err(),
        WireError::Empty
    );
}

#[test]
fn a_circle_through_three_points() {
    let c = circle_through(v3(10.0, 0.0, 5.0), v3(0.0, 10.0, 5.0), v3(-10.0, 0.0, 5.0)).unwrap();
    assert!(c.center.distance(v3(0.0, 0.0, 5.0)) <= 1e-12);
    close(c.radius, 10.0, 1e-12);
    assert!(circle_through(DVec3::ZERO, DVec3::X, 2.0 * DVec3::X).is_none());
}

#[test]
fn the_free_boundary_of_a_wall_whole_or_from_an_edge() {
    let wall = bent_wall();
    let all = boundary(&wall, None, false).unwrap();
    assert_eq!(all.len(), 8);
    // From the bottom edge of the first face: the connected boundary is
    // all of it; tangent continuity stops at the wall's vertical ends.
    let bottom = all
        .iter()
        .copied()
        .find(|&e| {
            let ed = &wall.edges[e];
            let m = ed.eval(0.5 * (ed.t0 + ed.t1));
            m.z.abs() < 1e-9 && m.y.abs() < 1e-9
        })
        .unwrap();
    assert_eq!(boundary(&wall, Some(bottom), false).unwrap().len(), 8);
    assert_eq!(boundary(&wall, Some(bottom), true).unwrap().len(), 3);
    // An inner edge is not free; a closed skin has no boundary.
    let inner = (0..wall.edges.len()).find(|e| !all.contains(e)).unwrap();
    assert_eq!(
        boundary(&wall, Some(inner), false).unwrap_err(),
        WireError::NotFree { edge: inner }
    );
}

#[test]
fn tangent_faces_follow_the_fillet_and_stop_at_a_sharp_corner() {
    let wall = bent_wall();
    assert_eq!(tangent_faces(&wall, &[0]).len(), 3);
    let sharp = [
        line2(v2(0.0, 0.0), v2(30.0, 0.0)),
        line2(v2(30.0, 0.0), v2(30.0, 20.0)),
    ];
    let paths = find_paths(&sharp, 1e-9).unwrap();
    let l = extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 10.0)
        .unwrap()
        .0;
    assert_eq!(tangent_faces(&l, &[0]), [0]);
}

#[test]
fn lengths_along_circles_and_splines() {
    let c = Curve::Circle(Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 5.0,
    });
    close(length(&c, 0.0, PI / 2.0), 2.5 * PI, 1e-12);
    let (s, _) = BsplineCurve::from_curve(&c, 0.0, PI).unwrap();
    let s = Curve::Bspline(Arc::new(s));
    let dom = s.domain().unwrap();
    close(length(&s, dom[0], dom[1]), 5.0 * PI, 1e-9);
    let half = at_length(&s, dom[0], dom[1], 2.5 * PI);
    assert!(
        s.eval(half).distance(v3(0.0, 5.0, 0.0)) <= 1e-7,
        "{}",
        s.eval(half)
    );
}
