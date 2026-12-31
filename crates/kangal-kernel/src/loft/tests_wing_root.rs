// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin wings cut to the round body they stand on: a hexagonal section with a
//! nose strip 0.6 mm wide against a body turned from a spline
//! (docs/design/intersections.md §5).

use super::*;
use crate::boolean::{intersect, subtract};
use crate::bspline::Bspline;
use crate::check::check_solid_deep;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use std::f64::consts::{FRAC_PI_4, PI, TAU};

/// A hexagonal section with blunt ends, its middle plane turned by `tilt`
/// about X: `foot` the distance from the axis at its nose and tail.
fn section(x: f64, chord: f64, thick: f64, foot: [f64; 2], tilt: f64) -> LoftSection {
    let (out, up) = (
        DVec3::new(0.0, tilt.cos(), tilt.sin()),
        DVec3::new(0.0, -tilt.sin(), tilt.cos()),
    );
    let half = 0.5 * thick;
    let points: Vec<DVec3> = [
        (0.0, -0.3),
        (0.0, 0.3),
        (0.3, half),
        (0.7, half),
        (1.0, 0.3),
        (1.0, -0.3),
        (0.7, -half),
        (0.3, -half),
    ]
    .iter()
    .map(|&(t, z)| DVec3::X * (x + chord * t) + out * (foot[0] + (foot[1] - foot[0]) * t) + up * z)
    .collect();
    LoftSection::new(
        (0..8)
            .map(|k| Bspline::line_segment(points[k], points[(k + 1) % 8], 0.0, 1.0).unwrap())
            .collect(),
    )
}

fn wing(tilt: f64) -> Solid {
    let s = [
        section(1635.0, 600.0, 12.0, [90.991, 93.139], tilt),
        section(2027.082, 130.0, 2.6, [335.625; 2], tilt),
    ];
    loft(&s, &LoftSpec::default()).unwrap().solid
}

fn tail(tilt: f64) -> Solid {
    let s = [
        section(2686.8, 283.2, 7.93, [83.44, 71.33], tilt),
        section(2913.35, 118.0, 3.3, [254.86; 2], tilt),
    ];
    loft(&s, &LoftSpec::default()).unwrap().solid
}

/// The body: a spline of 14 points at a radius of 90 to 96, turned about X.
fn body() -> Solid {
    let points: Vec<DVec2> = (0..14)
        .map(|k| {
            let t = f64::from(k) / 13.0;
            DVec2::new(
                1500.0 + 1600.0 * t,
                90.0 + 6.0 * (PI * (0.15 + 0.7 * t)).sin(),
            )
        })
        .collect();
    let (a, b) = (points[0], points[13]);
    let (c, d) = (DVec2::new(b.x, 0.0), DVec2::new(a.x, 0.0));
    let line = |a, b| Curve2::Line { a, b };
    let outline = [
        Curve2::Spline {
            points,
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        },
        line(b, c),
        line(c, d),
        line(d, a),
    ];
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regions = regions(&find_loops(&outline, 1e-9));
    revolve(&plane, &regions, DVec2::ZERO, DVec2::X, TAU)
        .unwrap()
        .0
}

fn cut_to_the_body(name: &str, blade: &Solid, body: &Solid) {
    let of = |s: &Solid| solid_properties(s).unwrap().volume;
    let made = [subtract(blade, body), intersect(blade, body)].map(|r| {
        let r = r.unwrap_or_else(|e| panic!("{name}: {e} {e:?}"));
        let s = r.solid().expect(name);
        assert_eq!(check_solid(s), Ok(()), "{name}");
        assert_eq!(check_solid_deep(s), Ok(()), "{name}");
        assert_eq!(s.lumps.len(), 1, "{name}");
        of(s)
    });
    let sum = made[0] + made[1];
    assert!((sum - of(blade)).abs() <= 1e-6 * sum, "{name}: {made:?}");
}

#[test]
fn a_thin_wing_is_cut_to_a_round_body() {
    let body = body();
    for tilt in [0.0, PI, 0.1] {
        cut_to_the_body(&format!("wing at {tilt}"), &wing(tilt), &body);
    }
}

#[test]
fn a_tail_at_a_slant_is_cut_to_a_round_body() {
    let body = body();
    for tilt in [FRAC_PI_4, 3.0 * FRAC_PI_4] {
        cut_to_the_body(&format!("tail at {tilt}"), &tail(tilt), &body);
    }
}
