// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lofts that take the curvature of their supports, and fills through several
//! points.

use super::tests_depth::{angle, arc, off, open, round, section, wall};
use super::*;
use crate::body::surface_patch;
use crate::check::check_sheet;
use crate::gsd_ops::{normal_curvature, support_normal, Continuity};
use crate::surface::Sphere;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The normal curvature of a sheet at `p` in the direction `along`.
fn curvature(s: &Solid, p: DVec3, along: DVec3, n: DVec3) -> f64 {
    let (_, _, f, uv) = support_normal(s, p).unwrap();
    normal_curvature(&s.faces[f].surface, uv, n, along).unwrap()
}

fn ring(z: f64, r: f64) -> SectionInput {
    let o = DVec3::new(0.0, 0.0, z);
    section(round(vec![arc(o, DVec3::X, DVec3::Y, r, 0.0, TAU)]))
}

/// From a tube to the crown of a ball: at the tube no bend across the rim, at
/// the ball its own.
#[test]
fn a_loft_leaves_a_tube_and_reaches_a_ball_with_their_curvatures() {
    let tube = wall(12.0, -10.0, 0.0);
    let ball = Surface::Sphere(Sphere {
        frame: crate::geom::Frame {
            origin: DVec3::new(0.0, 0.0, 40.0),
            ..tests_depth::frame()
        },
        radius: 10.0,
    });
    // The ball's row at the height 46: radius 8.
    let sections = [ring(0.0, 12.0), ring(22.0, 13.0), ring(46.0, 8.0)];
    let crown = surface_patch(&ball, [0.0, TAU], [0.3, 1.2]).unwrap();
    let opts = MultiOptions {
        start_support: Some(tube.faces[0].surface.clone()),
        end_support: Some(ball),
        ..MultiOptions::default()
    };
    let made = |curved| multi_sections_curved(&sections, Coupling::Ratio, &opts, curved).unwrap();
    let (plain, curved) = (made([false; 2]), made([true; 2]));
    let worst = |s: &Solid| {
        let mut worst = [0.0f64; 2];
        for k in 0..32 {
            let a = TAU * (f64::from(k) + 0.3) / 32.0;
            let out = DVec3::new(a.cos(), a.sin(), 0.0);
            let low = out * 12.0;
            assert!(angle(s, &tube, low).to_degrees() < 0.05);
            worst[0] = worst[0].max(curvature(s, low, DVec3::Z, -out).abs());
            let n = -(out * 0.8 + DVec3::Z * 0.6);
            let up = DVec3::Z * 0.8 - out * 0.6;
            let high = out * 8.0 + DVec3::Z * 46.0;
            let x = angle(s, &crown, high).to_degrees();
            assert!(x < 0.05, "{x} degrees at {a}");
            worst[1] = worst[1].max((curvature(s, high, up, n) - 0.1).abs());
        }
        worst
    };
    let (before, after) = (worst(&plain), worst(&curved));
    println!("on curvature off by {before:?}, then {after:?}");
    assert_eq!(check_sheet(&curved), Ok(()));
    assert!(before.iter().all(|&k| k > 5e-3), "{before:?}");
    assert!(after.iter().all(|&k| k < 5e-4), "{after:?}");
    for s in [ring(22.0, 13.0), ring(46.0, 8.0)] {
        let c = &s.chain.curves[0];
        let [a, b] = c.domain();
        for k in 0..20 {
            let p = c.eval(a + (b - a) * f64::from(k) / 20.0);
            assert!(off(&curved, p) < 1e-5, "{}", off(&curved, p));
        }
    }
}

/// A guide that bends otherwise than the support keeps its way.
#[test]
fn a_curved_end_stays_on_its_guide() {
    let tube = wall(12.0, -10.0, 0.0);
    let points = [
        DVec3::new(12.0, 0.0, 0.0),
        DVec3::new(10.0, 0.0, 25.0),
        DVec3::new(11.0, 0.0, 50.0),
    ];
    let leave = crate::bspline::Interpolation {
        start_tangent: Some(DVec3::Z),
        ..Default::default()
    };
    let guide = BsplineCurve::interpolate(&points, &leave).unwrap();
    let opts = MultiOptions {
        start_support: Some(tube.faces[0].surface.clone()),
        guides: vec![open(vec![guide.clone()])],
        ..MultiOptions::default()
    };
    let sections = [ring(0.0, 12.0), ring(50.0, 11.0)];
    let s = multi_sections_curved(&sections, Coupling::Ratio, &opts, [true, false]).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let [a, b] = guide.domain();
    for k in 0..=40 {
        let p = guide.eval(a + (b - a) * f64::from(k) / 40.0);
        assert!(off(&s, p) < 5e-4, "{}", off(&s, p));
    }
    // Away from the guide the rim bends as the tube.
    for a in [FRAC_PI_2, 2.0, 4.0] {
        let out = DVec3::new(a.cos(), a.sin(), 0.0);
        let k = curvature(&s, out * 12.0, DVec3::Z, -out);
        assert!(k.abs() < 5e-4, "{k}");
    }
}

#[test]
fn a_fill_goes_through_several_points() {
    let tube = wall(20.0, -30.0, 10.0);
    let points = [
        DVec3::new(4.0, -3.0, 22.0),
        DVec3::new(-7.0, 2.0, 18.0),
        DVec3::new(-1.0, 8.0, 21.0),
        DVec3::new(9.0, 6.0, 19.0),
    ];
    let at = DVec3::new(0.0, 0.0, 10.0);
    let rim = round(vec![arc(at, DVec3::X, DVec3::Y, 20.0, 0.0, TAU)]);
    let side = FillSide {
        continuity: Continuity::Tangent,
        faces: vec![SupportFace::of(&tube, 0)],
    };
    let made = fill_through(&rim, &[side], &points, false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    for p in points {
        assert!(off(&made.sheet, p) < 1e-6, "{}", off(&made.sheet, p));
    }
    assert!(made.sides[0].angle.to_degrees() < 0.05);
    // A frame of four sides without supports.
    let corners = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(30.0, 0.0, 2.0),
        DVec3::new(30.0, 25.0, 0.0),
        DVec3::new(0.0, 25.0, 3.0),
    ];
    let line = |k: usize| tests_depth::line(corners[k], corners[(k + 1) % 4]);
    let frame = round((0..4).map(line).collect());
    let points = [DVec3::new(10.0, 10.0, 5.0), DVec3::new(20.0, 14.0, -1.0)];
    let free = vec![FillSide::default(); 4];
    let free: Vec<FillSide> = (free.into_iter())
        .map(|s| FillSide {
            continuity: Continuity::Point,
            ..s
        })
        .collect();
    let made = fill_through(&frame, &free, &points, false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    for p in points {
        assert!(off(&made.sheet, p) < 1e-6, "{}", off(&made.sheet, p));
    }
    // One place cannot be at two heights.
    let twice = [points[0], points[0]];
    assert!(fill_through(&frame, &free, &twice, false).is_err());
}
