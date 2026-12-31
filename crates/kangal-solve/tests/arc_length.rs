// SPDX-License-Identifier: AGPL-3.0-or-later
//! The length of a circular arc along the curve (docs/design/sketch-inference.md
//! §3): radius times the counter-clockwise sweep, held over the half turn.

use kangal_solve::{Affine, Equation, Kind, Options, Point, System};
use std::f64::consts::{PI, TAU};

fn sweep(sys: &System, c: Point, s: Point, e: Point) -> f64 {
    let v = |p: Point| {
        (
            sys.value(p.0) - sys.value(c.0),
            sys.value(p.1) - sys.value(c.1),
        )
    };
    let (a, b) = (v(s), v(e));
    let t = (b.1.atan2(b.0) - a.1.atan2(a.0)).rem_euclid(TAU);
    if t == 0.0 {
        TAU
    } else {
        t
    }
}

/// An arc with a fixed centre and start, radius held by a distance: the
/// arc length moves its end round the circle, past a half turn too.
#[test]
fn an_arc_length_sets_the_sweep_at_a_given_radius() {
    for (length, start_end) in [
        (10.0, (8.0, 6.0)),
        (30.0, (0.0, 10.0)),
        (50.0, (-6.0, -8.0)),
    ] {
        let mut sys = System::new();
        let c = (sys.fixed(0.0), sys.fixed(0.0));
        let s = (sys.fixed(10.0), sys.fixed(0.0));
        let e = (sys.param(start_end.0), sys.param(start_end.1));
        sys.add(Equation::new(
            Kind::Distance {
                p: c,
                q: e,
                d: Affine::value(10.0),
            },
            1,
        ));
        sys.add(Equation::new(
            Kind::ArcLength {
                center: c,
                start: s,
                end: e,
                d: Affine::value(length),
            },
            2,
        ));
        let report = sys.solve(&Options::default());
        assert!(report.converged(), "{length}");
        assert_eq!(report.dof(), 0);
        let a = sweep(&sys, c, s, e);
        assert!((10.0 * a - length).abs() < 1e-8, "{length}: {a}");
        assert!(a < 2.0 * PI);
    }
}

/// The radius is taken at the start: a quarter turn of 10 pi needs a
/// start 20 from the centre.
#[test]
fn an_arc_length_with_a_free_radius_scales_the_arc() {
    let mut sys = System::new();
    let c = (sys.fixed(0.0), sys.fixed(0.0));
    let s = (sys.param(10.0), sys.fixed(0.0));
    let e = (sys.fixed(0.0), sys.param(10.0));
    sys.add(Equation::new(
        Kind::Distance {
            p: c,
            q: e,
            d: Affine::value(10.0),
        },
        1,
    ));
    sys.add(Equation::new(
        Kind::ArcLength {
            center: c,
            start: s,
            end: e,
            d: Affine::value(PI * 10.0),
        },
        2,
    ));
    let report = sys.solve(&Options::default());
    assert!(report.converged());
    // A quarter turn of radius 20 is 10 pi long.
    let x = sys.value(s.0);
    assert!((x - 20.0).abs() < 1e-8, "{x}");
}
