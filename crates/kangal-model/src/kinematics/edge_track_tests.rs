// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slot's outline and an ellipse as curves by their length.

use super::*;
use kangal_kernel::curve::{Circle, Ellipse, Line};
use std::f64::consts::{PI, TAU};

fn line(a: DVec3, b: DVec3) -> Run {
    let dir = (b - a).normalize();
    Run {
        curve: Curve::Line(Line { origin: a, dir }),
        from: 0.0,
        to: a.distance(b),
    }
}

fn arc(center: DVec3, from: f64, to: f64) -> Run {
    let (x, y, radius) = (DVec3::X, DVec3::Y, 10.0);
    Run {
        curve: Curve::Circle(Circle {
            center,
            x,
            y,
            radius,
        }),
        from,
        to,
    }
}

/// The outline of a slot 100 long and 20 wide, its pieces in no order and some
/// turned round.
#[test]
fn smooth_edges_are_one_curve() {
    let (o, e) = (DVec3::ZERO, DVec3::X * 100.0);
    let y = DVec3::Y * 10.0;
    let rest = vec![
        arc(o, 0.5 * PI, 1.5 * PI).back(),
        line(o + y, e + y),
        arc(e, -0.5 * PI, 0.5 * PI),
    ];
    let t = EdgeTrack::of(line(o - y, e - y), rest, Transform::default()).unwrap();
    assert!(t.closed());
    assert!((t.length() - (200.0 + 20.0 * PI)).abs() < 1e-9);
    let at = |s: f64| DVec3::from_array(t.at(s).point);
    assert!(at(30.0).distance(DVec3::new(30.0, -10.0, 0.0)) < 1e-9);
    assert!(at(100.0 + 5.0 * PI).distance(DVec3::new(110.0, 0.0, 0.0)) < 1e-9);
    // Round and round, and the other way.
    let once = t.length();
    assert!(at(30.0 + 3.0 * once).distance(at(30.0)) < 1e-9);
    assert!(at(30.0 - once).distance(at(30.0)) < 1e-9);
    // Of unit length but for the rounding of its square root and its division.
    let Lie::Flat(normal) = t.lie() else {
        panic!("a slot is flat");
    };
    assert!(normal.distance(DVec3::Z) <= 4.0 * f64::EPSILON, "{normal}");
    // A corner ends it.
    let open = EdgeTrack::of(line(o, e), vec![line(e, e + y)], Transform::default());
    let open = open.unwrap();
    assert!(!open.closed() && (open.length() - 100.0).abs() < 1e-12);
    assert_eq!(open.lie(), Lie::Straight);
    // It goes on straight past its ends.
    assert!((open.at(-5.0).point[0] + 5.0).abs() < 1e-12);
    assert!((open.at(107.0).point[0] - 107.0).abs() < 1e-12);
}

/// The way round an ellipse of 40 and 30 is 221.034922 long; the tangent and
/// the bend are those of the place.
#[test]
fn an_ellipse_is_run_by_its_length() {
    let own = Ellipse {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        a: 40.0,
        b: 30.0,
    };
    let run = Run {
        curve: Curve::Ellipse(own),
        from: 0.0,
        to: TAU,
    };
    let to = Transform::translation(DVec3::Z * 3.0);
    let t = EdgeTrack::of(run, Vec::new(), to).unwrap();
    assert!(t.closed());
    assert!((t.length() - 221.034_921_6).abs() < 1e-7, "{}", t.length());
    let quarter = t.at(0.25 * t.length());
    let p = DVec3::from_array(quarter.point);
    assert!(p.distance(DVec3::new(0.0, 30.0, 3.0)) < 1e-8, "{p}");
    // The bend at the short axis is b / a^2.
    let bend = DVec3::from_array(quarter.bend);
    assert!(bend.distance(DVec3::NEG_Y * 30.0 / 1600.0) < 1e-9, "{bend}");
    for k in 0..50 {
        let (s, h) = (4.4 * f64::from(k), 1e-4);
        let [a, b] = [s - h, s + h].map(|s| t.at(s));
        let v = DVec3::from_array;
        let along = (v(b.point) - v(a.point)) / (2.0 * h);
        assert!(along.distance(v(t.at(s).tangent)) < 1e-6);
        let turns = (v(b.tangent) - v(a.tangent)) / (2.0 * h);
        assert!(turns.distance(v(t.at(s).bend)) < 1e-6);
    }
}
