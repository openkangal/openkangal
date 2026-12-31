// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of corners on a curved support: a seam line round a bottle and one
//! up its side.

use super::corner_on::{corners_on, rounded_on};
use super::*;
use crate::curve_on_surface::support::Support;
use crate::surface::Cylinder;

const R: f64 = 30.0;

/// A cylinder about z.
fn bottle() -> Support {
    Support::surface(&Surface::Cylinder(Cylinder {
        frame: crate::geom::Frame::WORLD,
        radius: R,
    }))
}

/// Up the side at the angle 0, and round from there.
fn up(z: [f64; 2]) -> Piece {
    let (a, b) = (DVec3::new(R, 0.0, z[0]), DVec3::new(R, 0.0, z[1]));
    (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
}

fn about(z: f64, range: [f64; 2]) -> Piece {
    let c = Circle {
        center: DVec3::Z * z,
        x: DVec3::X,
        y: DVec3::Y,
        radius: R,
    };
    (Curve::Circle(c), range)
}

/// The run is on the bottle, without a gap or a corner.
fn smooth_on_bottle(run: &[Piece]) {
    for (c, [a, b]) in run {
        for k in 0..=60 {
            let p = c.eval(a + (b - a) * f64::from(k) / 60.0);
            let off = (p.truncate().length() - R).abs();
            assert!(off < 1e-4, "{off} off at {p}");
        }
    }
    for w in run.windows(2) {
        let ((a, [_, s]), (b, [t, _])) = (&w[0], &w[1]);
        let gap = a.eval(*s).distance(b.eval(*t));
        let turn = a.d1(*s).angle_between(b.d1(*t));
        println!("joint: gap {gap:.1e} mm, turn {turn:.1e} rad");
        assert!(gap < 1e-6 && turn < 1e-3);
    }
}

#[test]
fn a_corner_on_a_bottle_touches_both_curves() {
    let on = bottle();
    let (a, b) = (up([0.0, 60.0]), about(60.0, [0.0, 2.0]));
    let made = corners_on(&[a], &[b], 12.0, &on).unwrap();
    assert_eq!(made.len(), 1);
    let one = made.into_iter().next().unwrap();
    // Every place of the arc is as far from its middle as the radius.
    let mut run = one.first;
    run.push(one.arc);
    run.extend(one.second);
    assert_eq!(run.len(), 3);
    smooth_on_bottle(&run);
}

#[test]
fn crossing_curves_on_a_bottle_have_four_corners() {
    let made = corners_on(
        &[up([-50.0, 50.0])],
        &[about(0.0, [-1.5, 1.5])],
        8.0,
        &bottle(),
    );
    assert_eq!(made.unwrap().len(), 4);
}

#[test]
fn a_run_on_a_bottle_is_rounded_at_each_corner() {
    let end = |z: f64| {
        let at = |z: f64| DVec3::new(R * 2f64.cos(), R * 2f64.sin(), z);
        (
            Curve::Line(Line::through(at(60.0), at(z))),
            [0.0, (60.0 - z).abs()],
        )
    };
    let run = [up([0.0, 60.0]), about(60.0, [0.0, 2.0]), end(10.0)];
    let made = rounded_on(&run, &|k| [10.0, 6.0][k], &bottle()).unwrap();
    assert_eq!(made.len(), 5);
    smooth_on_bottle(&made);
    let sharp = rounded_on(&run, &|k| [10.0, 0.0][k], &bottle()).unwrap();
    assert_eq!(sharp.len(), 4);
    let off = [up([0.0, 60.0]), {
        let (a, b) = (DVec3::new(R, 0.0, 60.0), DVec3::new(0.0, 0.0, 60.0));
        (Curve::Line(Line::through(a, b)), [0.0, R])
    }];
    assert_eq!(
        rounded_on(&off, &|_| 5.0, &bottle()).unwrap_err(),
        GsdWireError::BadValue("off_support")
    );
}
