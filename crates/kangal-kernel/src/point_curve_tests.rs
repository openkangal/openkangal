// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::curve::Curve;
use crate::point_curve::{point_curve, PointCurve, PointCurveError, Way};
use crate::wireframe::Piece;
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The lift of a cam over a base circle: a dwell, a rise and a fall.
fn cam() -> Vec<DVec3> {
    (0..72)
        .map(|k| {
            let a = TAU * k as f64 / 72.0;
            let lift = 6.0 * (a - TAU / 2.0).cos().max(0.0).powi(2);
            DVec3::new(a.cos(), a.sin(), 0.0) * (20.0 + lift)
        })
        .collect()
}

fn off(pieces: &[Piece], p: DVec3) -> f64 {
    let near = pieces.iter().map(|(c, [a, b])| match c {
        Curve::Bspline(s) => s.eval(s.closest_in(p, *a, *b)).distance(p),
        c => (0..=1000)
            .map(|k| c.eval(a + (b - a) * k as f64 / 1000.0).distance(p))
            .fold(f64::INFINITY, f64::min),
    });
    near.fold(f64::INFINITY, f64::min)
}

fn joined(pieces: &[Piece]) -> bool {
    pieces
        .windows(2)
        .all(|w| w[0].0.eval(w[0].1[1]).distance(w[1].0.eval(w[1].1[0])) < 1e-9)
}

#[test]
fn a_closed_cam_is_one_periodic_curve() {
    let how = PointCurve {
        closed: true,
        ..Default::default()
    };
    let made = point_curve(&cam(), &how).unwrap();
    assert_eq!(made.pieces.len(), 1);
    assert!(cam().iter().all(|p| off(&made.pieces, *p) < 1e-6));
    // The first point named again at the end changes nothing.
    let mut again = cam();
    again.push(again[0]);
    let same = point_curve(&again, &how).unwrap();
    assert_eq!(same.pieces, made.pieces);
}

#[test]
fn corners_cut_the_curve_by_number_by_a_repeat_and_by_angle() {
    // Two arcs that meet at a right angle in point 10.
    let mut points: Vec<DVec3> = (0..=10)
        .map(|k| {
            let a = FRAC_PI_2 * k as f64 / 10.0;
            DVec3::new(10.0 * a.sin(), 10.0 - 10.0 * a.cos(), 0.0)
        })
        .collect();
    points.extend((1..=10).map(|k| DVec3::new(10.0 + k as f64, 10.0, 0.0)));
    let by_number = PointCurve {
        corners: vec![10],
        ..Default::default()
    };
    let made = point_curve(&points, &by_number).unwrap();
    assert_eq!(made.pieces.len(), 2);
    assert!(joined(&made.pieces));
    let by_angle = PointCurve {
        corner_angle: Some(0.5),
        ..Default::default()
    };
    assert_eq!(point_curve(&points, &by_angle).unwrap().pieces, made.pieces);
    points.insert(10, points[10]);
    let twice = point_curve(&points, &PointCurve::default()).unwrap();
    assert_eq!(twice.pieces, made.pieces);
}

#[test]
fn a_closed_curve_with_one_corner_starts_and_ends_there() {
    // A drop: its tip is point 5 of the list.
    let mut drop: Vec<DVec3> = (0..=40)
        .map(|k| {
            let a = TAU * k as f64 / 40.0;
            DVec3::new(30.0 * (1.0 - a.cos()), 8.0 * a.sin() * (a / 2.0).sin(), 0.0)
        })
        .collect();
    drop.pop();
    drop.rotate_right(5);
    let how = PointCurve {
        closed: true,
        corners: vec![5],
        ..Default::default()
    };
    let made = point_curve(&drop, &how).unwrap();
    assert_eq!(made.pieces.len(), 2, "one run, halved to have two ends");
    let (first, last) = (&made.pieces[0], &made.pieces[1]);
    assert!(first.0.eval(first.1[0]).distance(drop[5]) < 1e-9);
    assert!(last.0.eval(last.1[1]).distance(drop[5]) < 1e-9);
    assert!(joined(&made.pieces));
}

#[test]
fn directions_are_taken_the_way_the_points_run() {
    let points = [
        DVec3::ZERO,
        DVec3::new(10.0, 2.0, 1.0),
        DVec3::new(20.0, 0.0, 3.0),
    ];
    let how = PointCurve {
        ends: [Some(-DVec3::X), Some(DVec3::X)],
        ..Default::default()
    };
    let made = point_curve(&points, &how).unwrap();
    let (c, [a, b]) = &made.pieces[0];
    for t in [*a, *b] {
        assert!(c.d1(t).angle_between(DVec3::X) < 1e-9);
    }
}

#[test]
fn lines_and_smoothing_and_what_is_refused() {
    let lines = PointCurve {
        way: Way::Lines,
        closed: true,
        ..Default::default()
    };
    assert_eq!(point_curve(&cam(), &lines).unwrap().pieces.len(), 72);
    let smooth = PointCurve {
        way: Way::Smoothed(0.05),
        closed: true,
        ..Default::default()
    };
    let made = point_curve(&cam(), &smooth).unwrap();
    assert!(made.deviation <= 0.05);
    assert!(cam().iter().all(|p| off(&made.pieces, *p) <= 0.05 + 1e-9));
    let zero = PointCurve {
        way: Way::Smoothed(0.0),
        ..Default::default()
    };
    let refused = |points: &[DVec3], how: &PointCurve| point_curve(points, how).err();
    assert_eq!(refused(&cam(), &zero), Some(PointCurveError::Tolerance));
    let one = [DVec3::ONE, DVec3::ONE];
    let few = PointCurveError::TooFew {
        found: 1,
        needed: 2,
    };
    assert_eq!(refused(&one, &PointCurve::default()), Some(few));
    let corner = PointCurve {
        corners: vec![72],
        ..Default::default()
    };
    assert_eq!(
        refused(&cam(), &corner),
        Some(PointCurveError::NoSuchCorner(72))
    );
}
