// SPDX-License-Identifier: AGPL-3.0-or-later
//! Touching circles against closed forms, and their tangency on curves that
//! have none.

use super::*;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::{Curve, Line};
use std::f64::consts::TAU;
use std::sync::Arc;

fn line(a: [f64; 2], b: [f64; 2]) -> Touched {
    let at = |p: [f64; 2]| DVec3::new(p[0], p[1], 4.0);
    let (a, b) = (at(a), at(b));
    Touched::Curve(vec![(
        Curve::Line(Line::through(a, b)),
        [0.0, a.distance(b)],
    )])
}

fn ring(x: f64, y: f64, radius: f64) -> Touched {
    let c = Circle {
        center: DVec3::new(x, y, 4.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius,
    };
    Touched::Curve(vec![(Curve::Circle(c), [0.0, TAU])])
}

fn point(x: f64, y: f64) -> Touched {
    Touched::Point(DVec3::new(x, y, 4.0))
}

/// Every circle touches every element: it goes through the point there, and
/// a curve runs square to the radius.
fn checked(found: &[Touching], elements: &[&Touched]) {
    for f in found {
        for (p, e) in f.at.iter().zip(elements) {
            assert!((p.distance(f.circle.center) - f.circle.radius).abs() < 1e-8);
            match e {
                Touched::Point(q) => assert!(p.distance(*q) < 1e-9),
                Touched::Curve(pieces) => {
                    let way = (*p - f.circle.center).normalize();
                    let on = pieces.iter().any(|(c, r)| {
                        let t = c.project(*p);
                        (r[0] - 1e-6..=r[1] + 1e-6).contains(&t)
                            && c.eval(t).distance(*p) < 1e-8
                            && c.d1(t).normalize().dot(way).abs() < 1e-7
                    });
                    assert!(on, "not touched at {p}");
                }
            }
        }
    }
}

#[test]
fn the_circle_inside_a_triangle_comes_first() {
    let [a, b, c] = [
        line([0.0, 0.0], [30.0, 0.0]),
        line([30.0, 0.0], [0.0, 40.0]),
        line([0.0, 40.0], [0.0, 0.0]),
    ];
    let found = touching_three([&a, &b, &c], None).unwrap();
    checked(&found, &[&a, &b, &c]);
    // The sides end at the corners: only the inner circle, (3 + 4 - 5) / 2.
    assert_eq!(found.len(), 1);
    assert!((found[0].circle.radius - 10.0).abs() < 1e-9);
    assert!(found[0].circle.center.distance(DVec3::new(10.0, 10.0, 4.0)) < 1e-9);
}

#[test]
fn long_lines_give_the_outer_circles_too() {
    // The same triangle, its sides drawn on past the corners.
    let [a, b, c] = [
        line([-200.0, 0.0], [200.0, 0.0]),
        line([150.0, -160.0], [-150.0, 240.0]),
        line([0.0, 200.0], [0.0, -200.0]),
    ];
    let found = touching_three([&a, &b, &c], None).unwrap();
    checked(&found, &[&a, &b, &c]);
    let radii: Vec<f64> = found.iter().map(|f| f.circle.radius).collect();
    // The area over half the perimeter less none or one of the sides.
    assert_eq!(radii.len(), 4, "{radii:?}");
    for (r, e) in radii.iter().zip([10.0, 20.0, 30.0, 60.0]) {
        assert!((r - e).abs() < 1e-8, "{radii:?}");
    }
}

#[test]
fn three_circles_have_eight_touching_circles() {
    let [a, b, c] = [
        ring(0.0, 0.0, 10.0),
        ring(60.0, 5.0, 14.0),
        ring(25.0, 50.0, 8.0),
    ];
    let found = touching_three([&a, &b, &c], None).unwrap();
    checked(&found, &[&a, &b, &c]);
    assert_eq!(found.len(), 8);
}

#[test]
fn a_circle_through_points_touches_a_curve() {
    // Through (0, 0) and (20, 0), tangent to y = 25: centre (10, y) with
    // 100 + y² = (25 - y)².
    let (a, b) = (point(0.0, 0.0), point(20.0, 0.0));
    let l = line([-50.0, 25.0], [80.0, 25.0]);
    let found = touching_three([&a, &l, &b], None).unwrap();
    checked(&found, &[&a, &l, &b]);
    assert_eq!(found.len(), 1);
    assert!((found[0].circle.radius - 14.5).abs() < 1e-9);
    // Tangent to two curves, through a point.
    let r = ring(70.0, 0.0, 12.0);
    let found = touching_three([&l, &r, &a], None).unwrap();
    checked(&found, &[&l, &r, &a]);
    assert!(found.len() >= 2, "{}", found.len());
}

#[test]
fn a_radius_and_two_elements() {
    // Two circles: every circle of radius 30 outside, inside or one of each.
    let (a, b) = (ring(0.0, 0.0, 10.0), ring(50.0, 0.0, 15.0));
    let found = touching_two([&a, &b], None, 40.0).unwrap();
    checked(&found, &[&a, &b]);
    assert_eq!(found.len(), 8);
    // Two points need a support; a radius under half their distance fails.
    let (p, q) = (point(0.0, 0.0), point(24.0, 0.0));
    assert_eq!(
        touching_two([&p, &q], None, 13.0).unwrap_err(),
        GsdWireError::NotPlanar
    );
    let two = touching_two([&p, &q], Some(Plane::XY), 13.0).unwrap();
    checked(&two, &[&p, &q]);
    assert_eq!(two.len(), 2);
    assert!((two[0].circle.center.y.abs() - 5.0).abs() < 1e-9);
    assert_eq!(
        touching_two([&p, &q], Some(Plane::XY), 12.0).unwrap().len(),
        1
    );
    assert_eq!(
        touching_two([&p, &q], Some(Plane::XY), 11.0).unwrap_err(),
        GsdWireError::NoResult
    );
}

#[test]
fn splines_are_touched_as_well() {
    let bow = |pts: &[[f64; 2]]| {
        let pts: Vec<DVec3> = pts.iter().map(|p| DVec3::new(p[0], p[1], 4.0)).collect();
        let c = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
        let r = c.domain();
        Touched::Curve(vec![(Curve::Bspline(Arc::new(c)), r)])
    };
    let a = bow(&[[0.0, 0.0], [20.0, 6.0], [45.0, 3.0], [70.0, 10.0]]);
    let b = bow(&[[0.0, 60.0], [25.0, 48.0], [50.0, 55.0], [75.0, 50.0]]);
    let l = line([80.0, -20.0], [78.0, 90.0]);
    let found = touching_three([&a, &b, &l], None).unwrap();
    checked(&found, &[&a, &b, &l]);
    let found = touching_two([&a, &l], None, 9.0).unwrap();
    checked(&found, &[&a, &l]);
}

#[test]
fn from_a_centre_the_nearest_circle_comes_first() {
    let c = DVec3::new(30.0, 0.0, 4.0);
    let r = ring(0.0, 0.0, 10.0);
    let found = touching_from(c, &r, None).unwrap();
    checked(&found, &[&r]);
    let radii: Vec<f64> = found.iter().map(|f| f.circle.radius).collect();
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!((radii[0] - 20.0).abs() < 1e-9 && (radii[1] - 40.0).abs() < 1e-9);
    // A curve not in the support's plane is refused.
    let tilted = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    assert_eq!(
        touching_from(c, &r, Some(tilted)).unwrap_err(),
        GsdWireError::NotPlanar
    );
}
