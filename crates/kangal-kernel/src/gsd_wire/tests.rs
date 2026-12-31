// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the wireframe tools on realistic parts: a duct's centre
//! line offset and combined, reflect lines on a bottle body, a cam track
//! spiral, a spine through the sections of a bottle neck, extremum points
//! of a housing.

use super::*;
use crate::brep::Solid;
use crate::curve::Line;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cylinder};
use std::f64::consts::{FRAC_PI_2, PI};

const XY: Plane = Plane {
    origin: DVec3::ZERO,
    x: DVec3::X,
    y: DVec3::Y,
};

fn line(a: DVec3, b: DVec3) -> Piece {
    let len = a.distance(b);
    (Curve::Line(Line::through(a, b)), [0.0, len])
}

/// A duct's centre line in the floor plane: 40 along X, a quarter bend of
/// radius 15 to the left, 30 along Y.
fn duct() -> Vec<Piece> {
    let bend = Circle {
        center: DVec3::new(40.0, 15.0, 0.0),
        x: DVec3::new(0.0, -1.0, 0.0),
        y: DVec3::X,
        radius: 15.0,
    };
    vec![
        line(DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0)),
        (Curve::Circle(bend), [0.0, FRAC_PI_2]),
        line(DVec3::new(55.0, 15.0, 0.0), DVec3::new(55.0, 45.0, 0.0)),
    ]
}

fn ends(pieces: &[Piece]) -> Vec<DVec3> {
    pieces
        .iter()
        .flat_map(|(c, [a, b])| [c.eval(*a), c.eval(*b)])
        .collect()
}

fn samples(pieces: &[Piece], n: usize) -> Vec<DVec3> {
    pieces
        .iter()
        .flat_map(|(c, [a, b])| (0..=n).map(move |k| c.eval(a + (b - a) * k as f64 / n as f64)))
        .collect()
}

#[test]
fn the_duct_centre_line_offset_outward_keeps_its_distance() {
    let duct = duct();
    // Pull up, distance 5: `up × T` points left of the run, into the bend.
    let inner = curve_offset_3d(&duct, DVec3::Z, 5.0).unwrap();
    for p in samples(&inner, 16) {
        assert!(p.z.abs() < 1e-6);
    }
    let start = inner[0].0.eval(inner[0].1[0]);
    assert!(start.distance(DVec3::new(0.0, 5.0, 0.0)) < 1e-4, "{start}");
    // On the bend the offset is the radius 10 arc.
    let mid = samples(&inner, 32)
        .into_iter()
        .filter(|p| p.x > 40.5 && p.y < 14.5)
        .map(|p| p.distance(DVec3::new(40.0, 15.0, 0.0)))
        .collect::<Vec<_>>();
    assert!(!mid.is_empty());
    for r in mid {
        assert!((r - 10.0).abs() < 1e-3, "{r}");
    }
    // The other way: radius 20.
    let outer = curve_offset_3d(&duct, DVec3::Z, -5.0).unwrap();
    let last = outer.last().unwrap();
    let end = last.0.eval(last.1[1]);
    assert!(end.distance(DVec3::new(60.0, 45.0, 0.0)) < 1e-4, "{end}");
}

#[test]
fn an_offset_past_the_bend_radius_folds() {
    assert_eq!(
        curve_offset_3d(&duct(), DVec3::Z, 16.0).unwrap_err(),
        GsdWireError::Fold
    );
}

#[test]
fn a_corner_offset_outward_gets_a_round() {
    // A bracket's L: 30 along X then 20 along Y; offset outward (right).
    let l = vec![
        line(DVec3::ZERO, DVec3::new(30.0, 0.0, 0.0)),
        line(DVec3::new(30.0, 0.0, 0.0), DVec3::new(30.0, 20.0, 0.0)),
    ];
    let out = curve_offset_3d(&l, DVec3::Z, -4.0).unwrap();
    assert_eq!(out.len(), 3);
    for p in samples(&out[1..2], 8) {
        assert!((p.distance(DVec3::new(30.0, 0.0, 0.0)) - 4.0).abs() < 1e-6);
    }
    // Inward: the two offsets trimmed where they meet.
    let inn = curve_offset_3d(&l, DVec3::Z, 4.0).unwrap();
    assert_eq!(inn.len(), 2);
    let e = ends(&inn);
    assert!(e[1].distance(DVec3::new(26.0, 4.0, 0.0)) < 1e-4, "{:?}", e);
    assert!(e[2].distance(DVec3::new(26.0, 4.0, 0.0)) < 1e-4);
}

#[test]
fn a_curve_along_the_pull_is_refused() {
    let riser = vec![line(DVec3::ZERO, DVec3::new(0.0, 0.0, 10.0))];
    assert_eq!(
        curve_offset_3d(&riser, DVec3::Z, 2.0).unwrap_err(),
        GsdWireError::AlongPull
    );
}

#[test]
fn a_combined_duct_rises_with_its_side_view() {
    // Top view: the duct. Side view (along Y): a ramp z = x / 4.
    let ramp = vec![line(
        DVec3::new(-10.0, 0.0, -2.5),
        DVec3::new(70.0, 0.0, 17.5),
    )];
    let made = combine(&duct(), DVec3::Z, &ramp, DVec3::Y).unwrap();
    let pts = samples(&made, 16);
    assert!(pts.len() > 10);
    for p in pts {
        assert!((p.z - p.x / 4.0).abs() < 1e-3, "{p}");
    }
    assert_eq!(
        combine(&duct(), DVec3::Z, &ramp, DVec3::Z).unwrap_err(),
        GsdWireError::Parallel
    );
}

/// A bottle body: a cylinder of radius 30, height 120, axis Z.
fn bottle() -> Solid {
    make_cylinder(&Frame::WORLD, 30.0, 120.0).unwrap()
}

fn side(s: &Solid) -> FaceId {
    (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .unwrap()
}

#[test]
fn reflect_lines_on_a_bottle_body_are_its_generators() {
    let b = bottle();
    let f = side(&b);
    // Normal at 60° from X: the generators at ±60°.
    let made = reflect_lines(&[(&b, f)], DVec3::X, 0.5).unwrap();
    assert_eq!(made.len(), 2, "{made:?}");
    for p in samples(&made, 8) {
        assert!((p.x - 15.0).abs() < 1e-3, "{p}");
        assert!(p.z > -1e-6 && p.z < 120.0 + 1e-6);
    }
    let len: f64 = made
        .iter()
        .map(|(c, [a, z])| c.eval(*a).distance(c.eval(*z)))
        .sum();
    assert!((len - 240.0).abs() < 1e-2, "{len}");
    // Nothing looks at 60° along the axis.
    assert!(reflect_lines(&[(&b, f)], DVec3::Z, 0.5).is_err());
}

/// Seen from 60 off the axis of a tube of radius 30 the edge of what is
/// seen lies where the radius is at 60 degrees to the way there: x = 15.
#[test]
fn a_tube_is_seen_from_a_point() {
    let b = bottle();
    let from = DVec3::new(60.0, 0.0, 45.0);
    let made = reflect_lines_from(&[(&b, side(&b))], from, 0.0).unwrap();
    assert_eq!(made.len(), 2, "{made:?}");
    for p in samples(&made, 8) {
        assert!((p.x - 15.0).abs() < 1e-3, "{p}");
    }
}

#[test]
fn a_cam_track_spiral_grows_with_the_angle() {
    let spec = SpiralSpec {
        plane: XY,
        start_radius: 20.0,
        end_radius: 35.0,
        sweep: 1.5 * TAU,
        start_angle: 0.0,
        clockwise: false,
    };
    let (c, [a, b]) = spiral(&spec).unwrap();
    assert!(c.eval(a).distance(DVec3::new(20.0, 0.0, 0.0)) < 1e-4);
    assert!(
        c.eval(b).distance(DVec3::new(-35.0, 0.0, 0.0)) < 1e-4,
        "{}",
        c.eval(b)
    );
    for p in samples(&[(c, [a, b])], 200) {
        assert!(p.z.abs() < 1e-6);
        // Radius between the two ends, rising with the turned angle.
        let r = p.length();
        assert!(r > 20.0 - 1e-3 && r < 35.0 + 1e-3, "{r}");
    }
    let same = SpiralSpec {
        end_radius: 20.0,
        ..spec
    };
    assert!(spiral(&same).is_err());
}

#[test]
fn a_spine_through_the_neck_sections_meets_them_square() {
    // A bottle shoulder to neck: section planes rising and tilting.
    let stations = [
        (DVec3::new(0.0, 0.0, 100.0), DVec3::Z),
        (
            DVec3::new(0.0, 3.0, 115.0),
            DVec3::new(0.0, 0.2, 1.0).normalize(),
        ),
        (
            DVec3::new(0.0, 8.0, 130.0),
            DVec3::new(0.0, 0.4, 1.0).normalize(),
        ),
    ];
    let (c, [a, b]) = spine(&stations).unwrap();
    let mut t = a;
    for (k, (p, n)) in stations.iter().enumerate() {
        let (tt, d) = crate::intersect::poly::golden_min(|s| c.eval(s).distance(*p), t, b, 100);
        assert!(d < 1e-6, "station {k}: {d}");
        let d1 = c.d1(tt);
        assert!(d1.normalize().dot(*n) > 1.0 - 1e-6, "station {k}");
        t = tt;
    }
    assert!(spine(&stations[..1]).is_err());
}

#[test]
fn an_isoparametric_curve_on_the_bottle_runs_round_or_up() {
    let b = bottle();
    let f = side(&b);
    let at = DVec3::new(0.0, 30.0, 40.0);
    let ring = isoparametric(&b, f, at, false).unwrap();
    let up = isoparametric(&b, f, at, true).unwrap();
    // One of them is the circle at z = 40, the other the generator.
    let (circle, gen) = if (samples(&ring, 4)[0].z - 40.0).abs() < 1e-6 {
        (ring, up)
    } else {
        (up, ring)
    };
    for p in samples(&circle, 16) {
        assert!((p.z - 40.0).abs() < 1e-6);
        assert!((p.truncate().length() - 30.0).abs() < 1e-4);
    }
    for p in samples(&gen, 8) {
        assert!(p.distance(DVec3::new(0.0, 30.0, p.z)) < 1e-4, "{p}");
    }
}

/// A housing 60 x 40 x 25 with one corner at the origin.
fn housing() -> Solid {
    make_box(&Frame::WORLD, 60.0, 40.0, 25.0).unwrap()
}

#[test]
fn the_housing_extremum_follows_the_directions() {
    let h = housing();
    let faces: Vec<(&Solid, FaceId)> = (0..h.faces.len()).map(|f| (&h, f)).collect();
    let el = Elements {
        curves: vec![],
        faces,
        points: vec![],
    };
    // Highest, then furthest along X, then along Y: one corner.
    let p = extremum(&el, &[(DVec3::Z, true), (DVec3::X, true), (DVec3::Y, true)]).unwrap();
    assert!(p.distance(DVec3::new(60.0, 40.0, 25.0)) < 1e-6, "{p}");
    let q = extremum(
        &el,
        &[(DVec3::Z, false), (DVec3::X, false), (DVec3::Y, true)],
    )
    .unwrap();
    assert!(q.distance(DVec3::new(0.0, 40.0, 0.0)) < 1e-6, "{q}");
    // Only "highest": the whole lid ties.
    assert_eq!(
        extremum(&el, &[(DVec3::Z, true)]).unwrap_err(),
        GsdWireError::NotUnique
    );
}

#[test]
fn the_duct_extremum_is_its_far_end() {
    let el = Elements {
        curves: duct(),
        faces: vec![],
        points: vec![],
    };
    let p = extremum(&el, &[(DVec3::new(1.0, 1.0, 0.0), true)]).unwrap();
    assert!(p.distance(DVec3::new(55.0, 45.0, 0.0)) < 1e-6, "{p}");
    // Furthest along X: the whole last run ties, the least Y picks its start.
    let q = extremum(&el, &[(DVec3::X, true), (DVec3::Y, false)]).unwrap();
    assert!(q.distance(DVec3::new(55.0, 15.0, 0.0)) < 1e-4, "{q}");
}

#[test]
fn a_cam_profile_polar_extremes() {
    let spec = SpiralSpec {
        plane: XY,
        start_radius: 20.0,
        end_radius: 35.0,
        sweep: PI,
        start_angle: 0.0,
        clockwise: false,
    };
    let s = spiral(&spec).unwrap();
    let far = extremum_polar(&[s.clone()], &XY, Polar::MaxRadius).unwrap();
    assert!(far.distance(DVec3::new(-35.0, 0.0, 0.0)) < 1e-4, "{far}");
    let near = extremum_polar(&[s.clone()], &XY, Polar::MinRadius).unwrap();
    assert!(near.distance(DVec3::new(20.0, 0.0, 0.0)) < 1e-4, "{near}");
    let wide = extremum_polar(&[s], &XY, Polar::MaxAngle).unwrap();
    assert!(wide.distance(DVec3::new(-35.0, 0.0, 0.0)) < 1e-3, "{wide}");
}
