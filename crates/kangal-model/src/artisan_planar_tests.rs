// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed curves of every kind of part, in slanted planes, as profiles.

use super::*;
use crate::artisan_geometry::Shape;
use crate::artisan_nodes::common_profile;
use kangal_artisan::Geometry;
use kangal_kernel::profile::{find_loops, regions};

/// Slanted, away from the origin.
fn slanted() -> Plane {
    let x = DVec3::new(1.0, 2.0, 0.5).normalize();
    let y = x.cross(DVec3::new(0.3, -0.2, 1.0)).normalize();
    let origin = DVec3::new(30.0, -4.0, 7.0);
    Plane { origin, x, y }
}

fn lifted(c: &Curve2) -> Piece {
    crate::wireframe::lift(&slanted(), c).unwrap()
}

fn through(points: &[[f64; 2]]) -> Curve2 {
    Curve2::Spline {
        points: points.iter().map(|p| DVec2::from(*p)).collect(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: SplineShape::default(),
    }
}

fn line(a: [f64; 2], b: [f64; 2]) -> Curve2 {
    let (a, b) = (DVec2::from(a), DVec2::from(b));
    Curve2::Line { a, b }
}

/// The area of the one region of `p`, by its outline.
fn area(p: &Profile) -> f64 {
    let regions = regions(&find_loops(&p.curves, 1e-6));
    assert_eq!(regions.len(), 1, "{:?}", p.curves);
    assert_eq!(regions[0].outer.src.len(), p.curves.len());
    let curves = p.curves.iter().map(Curve2::polyline);
    // Every curve with the middle of the outline: whichever way it runs.
    let all: Vec<Vec<DVec2>> = curves.collect();
    let count = all.iter().map(Vec::len).sum::<usize>() as f64;
    let middle = all.iter().flatten().sum::<DVec2>() / count;
    let fan = |c: &Vec<DVec2>| {
        let parts = c.windows(2);
        let twice: f64 = parts.map(|w| (w[0] - middle).perp_dot(w[1] - middle)).sum();
        0.5 * twice.abs()
    };
    all.iter().map(fan).sum()
}

fn as_curves(pieces: &[Piece]) -> Vec<Geometry> {
    let shape = |p: &Piece| Shape::of_pieces(std::slice::from_ref(p)).unwrap();
    pieces.iter().map(|p| Geometry::new(shape(p))).collect()
}

/// The reported curve: a spline through points, closed by a line. The line
/// has no plane of its own.
#[test]
fn a_spline_and_a_line_are_one_profile() {
    let points = [
        [0.0, 0.0],
        [20.0, 40.0],
        [10.0, 100.0],
        [-10.0, 40.0],
        [-2.0, 0.0],
    ];
    let pieces = [through(&points), line([-2.0, 0.0], [0.0, 0.0])].map(|c| lifted(&c));
    let p = common_profile(&as_curves(&pieces)).unwrap();
    let of_all = profile_of_pieces(&pieces).unwrap();
    let whole = area(&p);
    assert!(whole > 1000.0, "{whole}");
    assert!((area(&of_all) / whole - 1.0).abs() < 1e-3);
}

#[test]
fn ellipses_arcs_and_lines_are_one_profile() {
    let half = Curve2::Ellipse {
        center: DVec2::ZERO,
        major: DVec2::X * 10.0,
        minor: 5.0,
        arc: Some([DVec2::X * 10.0, DVec2::X * -10.0]),
    };
    let arc = Curve2::Arc {
        center: DVec2::ZERO,
        start: DVec2::X * -10.0,
        end: DVec2::X * 10.0,
    };
    let p = profile_of_pieces(&[lifted(&half), lifted(&arc)]).unwrap();
    let exact = std::f64::consts::PI * (10.0 * 5.0 + 100.0) / 2.0;
    assert!((area(&p) / exact - 1.0).abs() < 1e-2, "{}", area(&p));
}

/// Four lines given one by one.
#[test]
fn single_lines_make_a_profile_together() {
    let at = [[0.0, 0.0], [30.0, 0.0], [30.0, 10.0], [0.0, 10.0]];
    let sides: Vec<Piece> = (0..4)
        .map(|i| lifted(&line(at[i], at[(i + 1) % 4])))
        .collect();
    let p = common_profile(&as_curves(&sides)).unwrap();
    assert!((area(&p) - 300.0).abs() < 1e-6);
    // One line alone spans no plane, and a square out of its plane is none.
    assert!(common_profile(&as_curves(&sides[..1])).is_err());
    let away = lifted(&line([5.0, 5.0], [9.0, 9.0]));
    let up = slanted().normal() * 3.0;
    let (from, to) = (away.0.eval(away.1[0]) + up, away.0.eval(away.1[1]));
    let across = kangal_kernel::curve::Line::through(from, to);
    let mut all = sides;
    all.push((Curve::Line(across), [0.0, from.distance(to)]));
    assert!(common_profile(&as_curves(&all)).is_err());
}
