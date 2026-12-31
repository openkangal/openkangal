// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of single faces, against their closed forms.

use super::{outlines, Outline, OutlinePath};
use crate::brep::Solid;
use crate::curve::{Circle, Curve};
use crate::geom::Frame;
use crate::primitive::{make_cylinder, make_sphere, make_torus};
use crate::surface::Surface;
use glam::DVec3;

/// The outlines of every curved face of `s`.
fn all(s: &Solid, toward: DVec3) -> Vec<Outline> {
    (0..s.faces.len())
        .filter(|&f| !matches!(s.faces[f].surface, Surface::Plane(_)))
        .flat_map(|f| outlines(s, f, toward, 0.01).unwrap())
        .collect()
}

fn circle(o: &Outline) -> &Circle {
    match &o.path {
        OutlinePath::Curve(Curve::Circle(c)) => c,
        other => panic!("not a circle: {other:?}"),
    }
}

#[test]
fn a_cylinder_has_two_lines_whichever_way_it_is_looked_at() {
    let c = make_cylinder(&Frame::WORLD, 5.0, 10.0).unwrap();
    for toward in [
        DVec3::Y,
        DVec3::new(1.0, 2.0, 0.7),
        DVec3::new(-3.0, 0.1, -4.0),
    ] {
        let found = all(&c, toward);
        assert_eq!(found.len(), 2);
        for o in &found {
            let (a, b) = (o.path.eval(o.t0), o.path.eval(o.t1));
            assert!((a.distance(b) - 10.0).abs() < 1e-9);
            // The normal there (radial) is square to the eye.
            let radial = DVec3::new(a.x, a.y, 0.0);
            assert!((radial.length() - 5.0).abs() < 1e-9);
            assert!(radial.dot(toward).abs() < 1e-8);
            assert!(o.points().is_none());
        }
    }
    // Along its axis its wall is seen end on: no line.
    assert!(all(&c, DVec3::Z).is_empty());
    assert!(outlines(&c, 0, DVec3::ZERO, 0.01).is_err());
    assert!(outlines(&c, 99, DVec3::X, 0.01).is_err());
}

#[test]
fn a_sphere_has_the_great_circle_square_to_the_eye() {
    let toward = DVec3::new(1.0, 1.0, 1.0);
    let found = all(&make_sphere(&Frame::WORLD, 7.0).unwrap(), toward);
    assert_eq!(found.len(), 1);
    assert!(found[0].closed);
    let c = circle(&found[0]);
    assert!((c.radius - 7.0).abs() < 1e-12 && c.center.length() < 1e-12);
    assert!(c.x.cross(c.y).cross(toward).length() < 1e-9);
}

#[test]
fn a_ring_along_and_across_its_axis_has_exact_circles() {
    let t = make_torus(&Frame::WORLD, 20.0, 5.0).unwrap();
    let along = all(&t, DVec3::Z);
    let radii: Vec<f64> = along.iter().map(|o| circle(o).radius).collect();
    assert_eq!(radii, [25.0, 15.0]);
    assert!(along.iter().all(|o| o.closed));

    let across = all(&t, DVec3::Y);
    assert_eq!(across.len(), 4);
    let tube: Vec<DVec3> = across[..2].iter().map(|o| circle(o).center).collect();
    assert!(tube[0].distance(-20.0 * DVec3::X) < 1e-9, "{tube:?}");
    assert!(tube[1].distance(20.0 * DVec3::X) < 1e-9, "{tube:?}");
    assert!(across[..2]
        .iter()
        .all(|o| (circle(o).radius - 5.0).abs() < 1e-12));
    for (o, z) in across[2..].iter().zip([-5.0, 5.0]) {
        assert!((circle(o).radius - 20.0).abs() < 1e-12);
        assert!((circle(o).center.z - z).abs() < 1e-12);
    }
}

#[test]
fn a_ring_from_aslant_has_points_on_its_contour_in_a_kept_order() {
    let toward = DVec3::new(0.0, 1.0, 1.0).normalize();
    let t = make_torus(&Frame::WORLD, 20.0, 5.0).unwrap();
    let found = all(&t, toward);
    assert!(!found.is_empty());
    for o in &found {
        for p in o.points().expect("no closed form") {
            // The foot on the circle in the middle of the tube.
            let foot = DVec3::new(p.x, p.y, 0.0).normalize() * 20.0;
            assert!((p.distance(foot) - 5.0).abs() < 1e-9);
            assert!((p - foot).dot(toward).abs() < 1e-6, "{p}");
        }
    }
    // The same ring with its frame turned about its axis.
    let turned = Frame {
        x: DVec3::new(0.6, 0.8, 0.0),
        y: DVec3::new(-0.8, 0.6, 0.0),
        ..Frame::WORLD
    };
    let again = all(&make_torus(&turned, 20.0, 5.0).unwrap(), toward);
    assert_eq!(found.len(), again.len());
    let reach = |o: &Outline| {
        let far = |m: f64, p: &DVec3| m.max(p.truncate().length());
        o.points().unwrap().iter().fold(0.0, far)
    };
    for (a, b) in found.iter().zip(&again) {
        assert!((reach(a) - reach(b)).abs() < 0.05);
    }
}
