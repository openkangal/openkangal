// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the twist of a sweep. A profile turned about the center curve
//! through its own middle keeps its area square to the curve, so the volume
//! is the area times the length of the curve (Pappus).

use super::*;
use crate::check::check_solid_deep;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use std::f64::consts::FRAC_PI_2;

fn rectangle(w: f64, h: f64) -> Vec<Region> {
    let p = [
        DVec2::new(-w / 2.0, -h / 2.0),
        DVec2::new(w / 2.0, -h / 2.0),
        DVec2::new(w / 2.0, h / 2.0),
        DVec2::new(-w / 2.0, h / 2.0),
    ];
    let sides: Vec<Curve2> = (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    regions(&find_loops(&sides, 1e-9))
}

fn volume(s: &Swept) -> f64 {
    assert_eq!(check_solid(&s.solid), Ok(()));
    check_solid_deep(&s.solid).expect("deep check");
    solid_properties(&s.solid).expect("measurable").volume
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol * b.abs(), "{a} instead of {b}");
}

fn upright(z0: f64, z1: f64) -> CenterCurve {
    CenterCurve {
        segs: vec![PathSeg::Line {
            a: DVec3::new(0.0, 0.0, z0),
            b: DVec3::new(0.0, 0.0, z1),
        }],
        closed: false,
    }
}

/// How far the profile's x axis has turned at the end of the curve from
/// its place at the start, counter-clockwise about z.
fn turned(s: &Swept) -> f64 {
    let (a, b) = (s.start.vector(DVec3::X), s.end.vector(DVec3::X));
    a.cross(b).z.atan2(a.dot(b))
}

#[test]
fn a_twisted_bar_has_the_volume_of_the_straight_one() {
    let bar = rectangle(20.0, 8.0);
    for degrees in [90.0f64, -45.0, 720.0] {
        let spec = SweepSpec::new(Control::KeepAngle).with_twist(degrees.to_radians());
        let s = sweep(&Plane::XY, &bar, &upright(0.0, 60.0), &spec).unwrap();
        near(volume(&s), 20.0 * 8.0 * 60.0, 1e-6);
        let want = (degrees.to_radians() + PI).rem_euclid(TAU) - PI;
        assert!((turned(&s) - want).abs() < 1e-9, "{}", turned(&s));
    }
}

/// The profile keeps the place it was drawn in, here the middle of the bar:
/// the ends are turned half of the twist each way.
#[test]
fn the_profile_stays_where_it_was_drawn() {
    let spec = SweepSpec::new(Control::KeepAngle).with_twist(FRAC_PI_2);
    let s = sweep(
        &Plane::XY,
        &rectangle(20.0, 8.0),
        &upright(-30.0, 30.0),
        &spec,
    )
    .unwrap();
    near(volume(&s), 20.0 * 8.0 * 60.0, 1e-6);
    let start = s.start.vector(DVec3::X);
    let angle = start.y.atan2(start.x);
    assert!((angle + FRAC_PI_2 / 2.0).abs() < 1e-9, "{angle}");
}

#[test]
fn a_twist_runs_on_around_a_bend() {
    let path = CenterCurve {
        segs: vec![
            PathSeg::Line {
                a: DVec3::ZERO,
                b: DVec3::new(0.0, 0.0, 40.0),
            },
            PathSeg::Arc {
                center: DVec3::new(30.0, 0.0, 40.0),
                axis: DVec3::Y,
                start: DVec3::new(0.0, 0.0, 40.0),
                angle: FRAC_PI_2,
            },
        ],
        closed: false,
    };
    let spec = SweepSpec::new(Control::KeepAngle).with_twist(PI);
    let s = sweep(&Plane::XY, &rectangle(12.0, 12.0), &path, &spec).unwrap();
    near(volume(&s), 144.0 * (40.0 + 30.0 * FRAC_PI_2), 1e-6);
}

#[test]
fn a_closed_curve_takes_whole_turns_only() {
    let ring = CenterCurve {
        segs: vec![PathSeg::Arc {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            start: DVec3::new(40.0, 0.0, 0.0),
            angle: TAU,
        }],
        closed: true,
    };
    let plane = Plane {
        origin: DVec3::new(40.0, 0.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
    };
    let square = rectangle(10.0, 10.0);
    let twist = |angle| SweepSpec::new(Control::KeepAngle).with_twist(angle);
    let s = sweep(&plane, &square, &ring, &twist(TAU)).unwrap();
    near(volume(&s), 100.0 * TAU * 40.0, 1e-6);
    assert_eq!(
        sweep(&plane, &square, &ring, &twist(1.0)).unwrap_err(),
        SweepError::Twisted
    );
}
