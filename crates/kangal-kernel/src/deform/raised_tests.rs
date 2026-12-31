// SPDX-License-Identifier: AGPL-3.0-or-later
//! Raised areas on a plate and on a ball.

use super::*;
use crate::body::surface_patch;
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::surface::{Sphere, Surface};
use std::f64::consts::TAU;

fn ring(radius: f64, z: f64) -> Vec<Piece> {
    let c = Curve::Circle(Circle {
        center: DVec3::Z * z,
        x: DVec3::X,
        y: DVec3::Y,
        radius,
    });
    vec![(c, [0.0, TAU])]
}

fn plate() -> Solid {
    surface_patch(&Surface::Plane(Plane::XY), [-50.0, 50.0], [-50.0, 50.0]).unwrap()
}

/// The height of the sheet over a place of the plate.
fn over(s: &Solid, x: f64, y: f64) -> f64 {
    let at = DVec3::new(x, y, 0.0);
    let mut best = f64::NAN;
    for t in crate::tess::tessellate_with(s, 360).tris {
        let [a, b, c] = t.p;
        let (u, v, w) = (b - a, c - a, at - a);
        let d = u.x * v.y - u.y * v.x;
        if d.abs() < 1e-12 {
            continue;
        }
        let (i, j) = ((w.x * v.y - w.y * v.x) / d, (u.x * w.y - u.y * w.x) / d);
        if i >= -1e-9 && j >= -1e-9 && i + j <= 1.0 + 1e-9 {
            best = (a + u * i + v * j).z;
        }
    }
    best
}

/// Raised by 3 over an edge 6 wide: half the height at half the edge.
#[test]
fn on_a_plate() {
    for height in [3.0, -3.0] {
        let made = raised(&plate(), &ring(30.0, 0.0), height, 6.0).unwrap();
        // The plate, two halves of the edge, the middle.
        assert_eq!(made.faces.len(), 4);
        for (r, share) in [(40.0, 0.0), (27.0, 0.5), (10.0, 1.0)] {
            let z = over(&made, r, 0.3);
            assert!((z - share * height).abs() < 0.02, "{r}: {z}");
        }
    }
}

#[test]
fn an_edge_wider_than_the_area_is_refused_with_the_room_there_is() {
    match raised(&plate(), &ring(10.0, 0.0), 3.0, 12.0) {
        Err(RaiseError::Room { width }) => assert!((9.0..=10.0).contains(&width), "{width}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_corner_and_an_outline_beside_the_plate_are_refused() {
    let p = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]].map(|[x, y]| DVec3::new(x, y, 0.0));
    let sides: Vec<Piece> = (0..3)
        .map(|k| {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
        })
        .collect();
    assert!(matches!(
        raised(&plate(), &sides, 1.0, 1.0),
        Err(RaiseError::Corner { .. })
    ));
    assert!(matches!(
        raised(&plate(), &ring(30.0, 5.0), 1.0, 1.0),
        Err(RaiseError::Off { .. })
    ));
}

/// The middle of a ball stays a ball, larger by the height.
#[test]
fn on_a_ball() {
    let ball = Surface::Sphere(Sphere {
        frame: Frame::WORLD,
        radius: 50.0,
    });
    // A patch round the X axis, clear of the poles.
    let sheet = surface_patch(&ball, [-1.0, 1.0], [-1.0, 1.0]).unwrap();
    let c = Curve::Circle(Circle {
        center: DVec3::X * 40.0,
        x: DVec3::Y,
        y: DVec3::Z,
        radius: 30.0,
    });
    let made = raised(&sheet, &[(c, [0.0, TAU])], 2.0, 8.0).unwrap();
    let last = &made.faces[made.faces.len() - 1];
    let p = last.surface.closest(DVec3::X * 60.0).1;
    assert!((p.length() - 52.0).abs() < 1e-6, "{p}");
}
