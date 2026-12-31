// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deformed bodies: a grip tube bent and twisted, a trimmed plate tapered.

use super::*;
use crate::body::extrude_sheet;
use crate::brep::BodyKind;
use crate::bspline::BsplineCurve;
use crate::curve::Circle;
use crate::geom::Plane;
use crate::gsd_surface::{extrude_curves, revolve_curves};
use crate::measure::sheet_properties;
use crate::profile::{find_paths, Curve2};
use glam::DVec2;
use std::f64::consts::{FRAC_PI_2, TAU};

/// A round tube of radius 10 about z, 60 high.
fn tube() -> Solid {
    let circle = [Curve2::Circle {
        center: DVec2::ZERO,
        radius: 10.0,
    }];
    let paths = find_paths(&circle, 1e-6).unwrap();
    extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 60.0)
        .unwrap()
        .0
}

fn up(length: f64) -> Axis {
    Axis::new(DVec3::ZERO, DVec3::Z * length, DVec3::X).unwrap()
}

fn area(s: &Solid) -> f64 {
    sheet_properties(s).unwrap().area
}

#[test]
fn a_tube_bent_a_quarter_is_a_piece_of_a_torus() {
    let s = deformed(
        &tube(),
        &Deformation::Bend {
            axis: up(60.0),
            angle: FRAC_PI_2,
        },
    )
    .unwrap();
    assert_eq!(s.kind(), Some(BodyKind::Sheet));
    assert_eq!(s.faces.len(), tube().faces.len());
    // Pappus: the centre line keeps its length.
    let expected = TAU * 10.0 * 60.0;
    assert!((area(&s) - expected).abs() < 1e-2, "{}", area(&s));
    let radius = 60.0 / FRAC_PI_2;
    let far = s.vertices.iter().map(|p| p.x).fold(0.0, f64::max);
    assert!((far - radius).abs() < 1e-6, "{far}");
}

#[test]
fn a_twist_keeps_a_round_tube_and_a_taper_makes_it_a_cone() {
    let twist = Deformation::Twist {
        axis: up(60.0),
        angle: 1.0,
    };
    let s = deformed(&tube(), &twist).unwrap();
    assert!((area(&s) - area(&tube())).abs() < 1e-2);
    let taper = Deformation::Taper {
        axis: up(60.0),
        factor: 0.5,
    };
    let s = deformed(&tube(), &taper).unwrap();
    // A frustum from radius 10 to 5.
    let slant = (60.0f64 * 60.0 + 25.0).sqrt();
    let expected = 0.5 * TAU * 15.0 * slant;
    assert!((area(&s) - expected).abs() < 1e-2, "{}", area(&s));
}

#[test]
fn bending_tighter_than_the_tube_is_thick_folds() {
    let how = Deformation::Bend {
        axis: up(60.0),
        angle: 8.0,
    };
    assert_eq!(deformed(&tube(), &how), Err(DeformError::Folds));
}

#[test]
fn a_soft_pull_leaves_what_is_out_of_its_reach() {
    let how = Deformation::Pull {
        center: DVec3::new(10.0, 0.0, 30.0),
        radius: 25.0,
        vector: DVec3::X * 4.0,
    };
    let s = deformed(&tube(), &how).unwrap();
    assert_eq!(s.vertices, tube().vertices);
    let p = how.point(DVec3::new(10.0, 0.0, 30.0));
    let d = (s.faces.iter())
        .map(|f| f.surface.distance(p))
        .fold(f64::INFINITY, f64::min);
    assert!(d < 1e-6, "{d}");
}

/// The points of an oval rim, round once.
fn oval() -> Vec<DVec2> {
    (0..12)
        .map(|k| {
            let a = TAU * f64::from(k) / 12.0;
            DVec2::from_angle(a) * (14.0 + 3.0 * (2.0 * a).cos())
        })
        .collect()
}

fn follows(before: &Edge, after: &Edge, how: &Deformation) {
    assert_eq!(before.is_closed(), after.is_closed());
    for k in 0..=50 {
        let t = before.t0 + (before.t1 - before.t0) * f64::from(k) / 50.0;
        let d = after.eval(t).distance(how.point(before.eval(t)));
        assert!(d < 1e-6, "{d} at {t}");
    }
}

/// A closed edge runs once round its curve wherever it starts on it.
#[test]
fn a_closed_edge_stays_closed_wherever_it_starts() {
    let rim: Vec<DVec3> = oval().iter().map(|p| p.extend(40.0)).collect();
    let at: Vec<f64> = (0..=12).map(f64::from).collect();
    let rim = BsplineCurve::interpolate_at(&rim, &at, 3, true).unwrap();
    let how = Deformation::Bend {
        axis: up(60.0),
        angle: 0.8,
    };
    for start in [0.0, 4.3, -2.5] {
        let e = Edge {
            curve: Curve::Bspline(Arc::new(rim.clone())),
            t0: start,
            t1: start + 12.0,
            start: 0,
            end: 0,
            seam: false,
            gap: 0.0,
        };
        let c = fit::edge(&e, &|p| how.point(p)).unwrap();
        assert!((c.period().unwrap() - 12.0).abs() < 1e-9);
        let bent = Edge {
            curve: Curve::Bspline(Arc::new(c)),
            ..e.clone()
        };
        follows(&e, &bent, &how);
    }
}

/// Free-form sleeves: one with a seam and closed rims, one whose rims are
/// cut in two because its curve is a space curve.
#[test]
fn free_form_sleeves_are_bent() {
    let rim = Curve2::Spline {
        points: oval(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let paths = find_paths(&[rim], 1e-6).unwrap();
    let (seamed, _) = extrude_sheet(&Plane::XY, &paths, DVec3::Z, 0.0, 60.0).unwrap();
    assert!(seamed.edges.iter().any(|e| e.is_closed()));
    let rim: Vec<DVec3> = oval().iter().map(|p| p.extend(0.02 * p.x * p.x)).collect();
    let at: Vec<f64> = (0..=12).map(f64::from).collect();
    let rim = BsplineCurve::interpolate_at(&rim, &at, 3, true).unwrap();
    let piece = (Curve::Bspline(Arc::new(rim)), [0.0, 12.0]);
    let (halves, src) = extrude_curves(&[piece], DVec3::Z, 0.0, 60.0).unwrap();
    assert_eq!(src, [0, 0]);
    let how = Deformation::Bend {
        axis: up(60.0),
        angle: 0.8,
    };
    for sleeve in [seamed, halves] {
        let s = deformed(&sleeve, &how).unwrap();
        for (before, after) in sleeve.edges.iter().zip(&s.edges) {
            follows(before, after, &how);
        }
    }
}

/// A ring closes both ways; it stays one closed skin.
#[test]
fn a_ring_closed_both_ways_is_twisted_and_sheared() {
    let ring = Circle {
        center: DVec3::X * 30.0,
        x: DVec3::X,
        y: DVec3::Z,
        radius: 6.0,
    };
    let (ring, _) = revolve_curves(
        &[(Curve::Circle(ring), [0.0, TAU])],
        DVec3::ZERO,
        DVec3::Z,
        0.0,
        TAU,
    )
    .unwrap();
    let axis = Axis::new(DVec3::NEG_X * 36.0, DVec3::X * 36.0, DVec3::Z).unwrap();
    for how in [
        Deformation::Twist { axis, angle: 0.7 },
        Deformation::Shear { axis, offset: 12.0 },
    ] {
        let s = deformed(&ring, &how).unwrap();
        assert_eq!(s.faces.len(), ring.faces.len());
        for f in &s.faces {
            let d = f.surface.domain();
            assert!(d.u_period.is_some() && d.v_period.is_some());
        }
    }
}

/// A map whose bend changes at one place: from there on along an arc whose
/// curvature grows. The tube is followed on both sides of it.
#[test]
fn a_map_that_starts_to_bend_is_followed() {
    // Sideways by the cube of the way beyond 20: its third derivative jumps.
    let map = |p: DVec3| p + DVec3::X * 1e-4 * (p.z - 20.0).max(0.0).powi(3);
    let s = deformed_by(&tube(), &map).unwrap();
    assert_eq!(s.faces.len(), tube().faces.len());
    let mut worst: f64 = 0.0;
    for k in 0..=60 {
        for a in 0..24 {
            let turn = TAU * f64::from(a) / 24.0;
            let p = DVec3::new(10.0 * turn.cos(), 10.0 * turn.sin(), f64::from(k));
            let near = |f: &crate::brep::Face| f.surface.distance(map(p));
            worst = worst.max(s.faces.iter().map(near).fold(f64::INFINITY, f64::min));
        }
    }
    println!("off by {worst}");
    assert!(worst < 1e-6, "{worst}");
    let inside_out = |p: DVec3| DVec3::new(p.x, p.y, -p.z);
    assert_eq!(deformed_by(&tube(), &inside_out), Err(DeformError::Folds));
}
