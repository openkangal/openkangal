// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines tangent to two circles against their closed forms.

use super::{tangents, Touched};
use glam::DVec3;
use kangal_kernel::curve::Circle;
use std::f64::consts::{PI, TAU};

fn arc(x: f64, y: f64, radius: f64, t0: f64, t1: f64) -> Touched {
    let circle = Circle {
        center: DVec3::new(x, y, 0.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius,
    };
    Touched::Arc { circle, t0, t1 }
}

fn round(x: f64, y: f64, radius: f64) -> Touched {
    arc(x, y, radius, 0.0, TAU)
}

/// Two pulleys: the belt's straight parts are sqrt(d^2 - (r1 - r2)^2) long,
/// those of a crossed belt sqrt(d^2 - (r1 + r2)^2), each square to both
/// radii.
#[test]
fn an_open_and_a_crossed_belt() {
    let (c1, c2) = (DVec3::ZERO, DVec3::new(50.0, 0.0, 0.0));
    let found = tangents(&round(0.0, 0.0, 20.0), &round(50.0, 0.0, 8.0)).unwrap();
    assert_eq!(found.len(), 4);
    let open = (2500.0_f64 - 144.0).sqrt();
    let crossed = (2500.0_f64 - 784.0).sqrt();
    for ((a, b), length) in found.iter().zip([open, open, crossed, crossed]) {
        let d = *b - *a;
        assert!((d.length() - length).abs() < 1e-12 * length, "{d}");
        assert!(d.dot(*a - c1).abs() < 1e-10 && d.dot(*b - c2).abs() < 1e-10);
        assert!((a.distance(c1) - 20.0).abs() < 1e-12);
        assert!((b.distance(c2) - 8.0).abs() < 1e-12);
    }
}

/// From a point outside: two lines, sqrt(d^2 - r^2) long, either way round.
#[test]
fn a_point_and_a_circle() {
    let p = Touched::Point(DVec3::new(13.0, 0.0, 0.0));
    let there = tangents(&round(0.0, 0.0, 5.0), &p).unwrap();
    let back = tangents(&p, &round(0.0, 0.0, 5.0)).unwrap();
    assert_eq!((there.len(), back.len()), (2, 2));
    for (a, b) in there.iter().chain(&back) {
        assert!((a.distance(*b) - 12.0).abs() < 1e-12);
    }
}

/// Only the lines that touch the arcs where they are count.
#[test]
fn arcs_keep_the_lines_that_reach_them() {
    let upper = arc(0.0, 0.0, 10.0, 0.0, PI);
    let found = tangents(&upper, &round(40.0, 0.0, 10.0)).unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|(a, _)| a.y >= 0.0));
}

#[test]
fn what_has_no_common_tangent_is_refused() {
    let none = Some("err_line_tangent_none");
    let inside = tangents(&round(0.0, 0.0, 20.0), &round(3.0, 0.0, 5.0));
    assert_eq!(inside.err(), none);
    let one_centre = tangents(&round(0.0, 0.0, 20.0), &round(0.0, 0.0, 5.0));
    assert_eq!(one_centre.err(), none);
    let above = Touched::Point(DVec3::new(30.0, 0.0, 1.0));
    let off = tangents(&round(0.0, 0.0, 5.0), &above);
    assert_eq!(off.err(), Some("err_line_tangent_plane"));
}
