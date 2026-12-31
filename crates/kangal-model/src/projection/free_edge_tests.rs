// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the projection of spline and ellipse edges.

use super::*;
use crate::curve_offset::TOLERANCE;
use glam::DVec3;
use kangal_kernel::curve::Ellipse;
use kangal_kernel::geom::Frame;
use kangal_kernel::profile::spline_through;
use kangal_kernel::spline::PlanarSpline;

/// A plane turned by `tilt` about its X axis, off the origin.
fn plane(tilt: f64) -> Plane {
    Plane {
        origin: DVec3::new(3.0, -2.0, 5.0),
        x: DVec3::X,
        y: DVec3::new(0.0, tilt.cos(), tilt.sin()),
    }
}

fn blob() -> Vec<DVec2> {
    vec![
        DVec2::new(30.0, 0.0),
        DVec2::new(12.0, 20.0),
        DVec2::new(-20.0, 16.0),
        DVec2::new(-22.0, -14.0),
        DVec2::new(10.0, -22.0),
    ]
}

fn world() -> Frame {
    Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

/// The farthest the projection of `curve` lies from `made`.
fn stray(plane: &Plane, curve: &Curve, [t0, t1]: [f64; 2], made: &SketchEntity) -> f64 {
    (0..=200)
        .map(|k| curve.eval(t0 + (t1 - t0) * k as f64 / 200.0))
        .map(|p| crate::geom2::distance(made, plane.project(p)))
        .fold(0.0, f64::max)
}

#[test]
fn a_closed_spline_edge_seen_square_on_gives_the_spline_drawn() {
    let spline = PlanarSpline::new(world(), spline_through(&blob(), true, None, None).unwrap());
    let range = spline.curve.domain();
    let curve = Curve::Spline(spline);
    let made = project(&plane(0.0), &curve, range, true).unwrap();
    let SketchEntity::Spline { points, closed, .. } = &made else {
        panic!("{made:?}");
    };
    assert!(closed);
    assert_eq!(points.len(), 5);
    for (p, q) in points.iter().zip(blob()) {
        assert!(p.distance(q - DVec2::new(3.0, -2.0)) < 1e-9, "{p} {q}");
    }
    assert!(stray(&plane(0.0), &curve, range, &made) < 1e-9);
}

#[test]
fn tilted_and_partial_spline_edges_stay_within_the_fit_tolerance() {
    for closed in [true, false] {
        let spline = PlanarSpline::new(
            world(),
            spline_through(&blob(), closed, None, None).unwrap(),
        );
        let [a, b] = spline.curve.domain();
        let curve = Curve::Spline(spline);
        for tilt in [0.0, 0.7] {
            let plane = plane(tilt);
            for (range, whole) in [
                ([a, b], closed),
                ([a + 0.2 * (b - a), a + 0.7 * (b - a)], false),
            ] {
                let made = project(&plane, &curve, range, whole).unwrap();
                assert_eq!(made.is_closed_curve(), whole);
                let off = stray(&plane, &curve, range, &made);
                assert!(off < 3.0 * TOLERANCE, "{closed} {tilt} {range:?}: {off}");
            }
        }
        // Seen edge-on it is a line over all of it.
        let edge_on = plane(std::f64::consts::FRAC_PI_2);
        let made = project(&edge_on, &curve, [a, b], closed).unwrap();
        assert!(matches!(made, SketchEntity::Line { .. }), "{made:?}");
        assert!(stray(&edge_on, &curve, [a, b], &made) < 1e-3);
    }
}

#[test]
fn an_ellipse_edge_projects_to_an_ellipse() {
    let curve = Curve::Ellipse(Ellipse {
        center: DVec3::new(4.0, 1.0, 9.0),
        x: DVec3::X,
        y: DVec3::Y,
        a: 12.0,
        b: 7.0,
    });
    for tilt in [0.0, 0.7] {
        for (range, closed) in [([0.0, std::f64::consts::TAU], true), ([0.4, 2.5], false)] {
            let made = project(&plane(tilt), &curve, range, closed).unwrap();
            assert!(matches!(&made, SketchEntity::Ellipse { arc, .. } if arc.is_none() == closed));
            assert!(stray(&plane(tilt), &curve, range, &made) < 1e-8);
        }
    }
}
