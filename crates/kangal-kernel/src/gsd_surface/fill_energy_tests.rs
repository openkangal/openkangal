// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fill of least bend against openings cut out of a ball.

use super::*;
use crate::geom::Frame;
use crate::gsd_ops::support_normal;
use crate::gsd_surface::SupportFace;
use crate::surface::Sphere;
use std::f64::consts::TAU;

const R: f64 = 30.0;

/// The centre of the ball is 25.5 under the plane of the corners.
fn ball() -> SupportFace {
    let mut frame = Frame::WORLD;
    frame.origin = DVec3::new(0.0, 0.0, -25.5);
    SupportFace {
        surface: Surface::Sphere(Sphere { frame, radius: R }),
        edges: Vec::new(),
    }
}

fn high(x: f64, y: f64) -> f64 {
    (R * R - x * x - y * y).sqrt() - 25.5
}

fn curve(f: impl Fn(f64) -> DVec3) -> BsplineCurve {
    BsplineCurve::approximate(f, 0.0, 1.0, false, 3, 1e-7)
        .unwrap()
        .curve
}

/// Straight sides in plan between `corners`, on the ball.
fn over(corners: &[DVec2]) -> Chain {
    let n = corners.len();
    let curves = (0..n).map(|k| {
        let (a, b) = (corners[k], corners[(k + 1) % n]);
        curve(|t| {
            let p = a.lerp(b, t);
            p.extend(high(p.x, p.y))
        })
    });
    Chain {
        curves: curves.collect(),
        closed: true,
    }
}

fn outline(chain: Chain, continuity: Continuity) -> Outline {
    let n = chain.curves.len();
    let side = FillSide {
        continuity,
        faces: vec![ball()],
    };
    Outline {
        chain,
        sides: vec![side; n],
        free: vec![false; n],
    }
}

fn five() -> Vec<DVec2> {
    let c = (R * R - 25.5_f64 * 25.5).sqrt();
    (0..5)
        .map(|k| DVec2::from_angle(TAU * f64::from(k) / 5.0) * c)
        .collect()
}

fn middle(sheet: &Solid) -> f64 {
    let (_, _, f, uv) = support_normal(sheet, DVec3::new(0.0, 0.0, 4.5)).unwrap();
    sheet.faces[f].surface.eval(uv).z
}

/// Five sides out of a ball, on one face. The heights of least bend with these
/// sides were worked out apart from this code, as the sum of `r^2k r^5n cos 5nw`
/// that has the height and slope (and bend) of the ball along the sides; with
/// slopes only it stands higher than the ball itself, 4.5.
#[test]
fn five_sides_out_of_a_ball() {
    for (c, high) in [
        (Continuity::Tangent, 4.6839),
        (Continuity::Curvature, 4.4789),
    ] {
        let made = fill_energy(&outline(over(&five()), c), &[], &[]).unwrap();
        assert_eq!(made.sheet.faces.len(), 1);
        let z = middle(&made.sheet);
        assert!((z - high).abs() < 0.02, "{c:?}: {z}");
        for r in &made.sides {
            assert!(r.distance < MERGE_DISTANCE, "{r:?}");
            assert!(r.angle.to_degrees() < 0.2, "{r:?}");
        }
    }
}

/// An opening inside, a point to pass and a side that is only an end.
#[test]
fn openings_points_and_free_sides() {
    let ring: Vec<DVec2> = (0..4)
        .map(|k| DVec2::from_angle(TAU * f64::from(k) / 4.0) * 4.0)
        .collect();
    let hole = outline(over(&ring), Continuity::Point);
    let mut outer = outline(over(&five()), Continuity::Point);
    outer.free[2] = true;
    let p = DVec3::new(9.0, 0.0, 2.0);
    let made = fill_energy(&outer, &[hole], &[p]).unwrap();
    assert_eq!(made.sheet.faces[0].loops.len(), 2);
    assert_eq!(made.sides.len(), 9);
    assert_eq!(made.sides[2], Default::default());
    let (_, d, ..) = support_normal(&made.sheet, p).unwrap();
    assert!(d < 1e-3, "{d}");
    // A point beside the boundary is no point of the fill.
    let beside = DVec3::new(40.0, 0.0, 0.0);
    let refused = fill_energy(&outer, &[], &[beside]);
    assert_eq!(refused.err(), Some(SurfError::FillOutside));
}

/// Sides that run by their length, as those of a sketch do.
#[test]
fn sides_of_any_parameter_are_cut_out() {
    let corners = [(30.0, -20.0), (30.0, 20.0), (-30.0, 20.0), (-30.0, -20.0)];
    let corners = corners.map(|(x, y)| DVec3::new(x, y, 0.0));
    let side = |k: usize| {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let long = a.distance(b);
        BsplineCurve::new(1, vec![0.0, 0.0, long, long], vec![a, b], None).unwrap()
    };
    let chain = Chain {
        curves: (0..4).map(side).collect(),
        closed: true,
    };
    let mut outer = outline(chain, Continuity::Point);
    outer.free[2] = true;
    let p = DVec3::new(15.0, 0.0, 4.0);
    let made = fill_energy(&outer, &[], &[p]).unwrap();
    let (_, d, ..) = support_normal(&made.sheet, p).unwrap();
    assert!(d < 1e-3, "{d}");
}
