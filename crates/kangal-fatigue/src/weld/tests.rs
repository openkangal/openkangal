// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld classes against the factors printed in the rules.

use crate::curve_tests::near;
use crate::line::Line;
use crate::weld::{Acting, HotSpot, Rules, Weld};
use crate::Below;

fn line(w: Weld) -> Line {
    Line::new(&w.curve().unwrap(), Below::AsCurve)
}

/// EN 1993-1-9, 7.1: 0.737 of the class at 5 million cycles, 0.549 of that
/// at 100 million; shear 0.457.
#[test]
fn the_eurocode_curve_has_its_corners() {
    let mut w = Weld::new(80.0);
    let l = line(w);
    near(l.cycles(40.0), 2e6, 1e-9);
    near(l.cycles(80.0), 2e6 / 8.0, 1e-9);
    near(2.0 * l.amplitude(5e6), 0.737 * 80.0, 1e-3);
    assert_eq!(l.cycles(0.5 * 0.73 * 80.0), f64::INFINITY);
    w.varying = true;
    near(2.0 * line(w).amplitude(1e8), 0.549 * 0.737 * 80.0, 1e-3);
    assert_eq!(line(w).cycles(0.5 * 0.40 * 80.0), f64::INFINITY);
    w.acting = Acting::Shear;
    near(2.0 * line(w).amplitude(1e8), 0.457 * 80.0, 1e-3);
}

/// Class 100 of the other rules: 58.5 MPa at ten million cycles.
#[test]
fn the_curve_of_the_institute() {
    let mut w = Weld::new(100.0);
    w.rules = Rules::Institute;
    near(2.0 * line(w).amplitude(1e7), 58.5, 1e-3);
    assert_eq!(w.strength().unwrap().damage_limit, 1.0);
    w.varying = true;
    assert_eq!(w.strength().unwrap().damage_limit, 0.5);
    let half = 0.5 * line(w).amplitude(1e7);
    near(line(w).cycles(half), 1e7 * 32.0, 1e-9);
}

#[test]
fn thickness_and_safety_lower_the_class() {
    let mut w = Weld::new(100.0);
    w.safety = 1.25;
    w.thickness = Some((50.0, 0.2));
    near(2.0 * line(w).amplitude(2e6), 80.0 * 0.5f64.powf(0.2), 1e-9);
    w.thickness = Some((10.0, 0.2));
    near(2.0 * line(w).amplitude(2e6), 80.0, 1e-9);
    w.class = 0.0;
    assert!(w.curve().is_err());
}

/// A stress that is straight (or a parabola) towards the toe is carried on
/// to its value there, as far as the printed weights are round.
#[test]
fn the_stress_is_carried_on_to_the_toe() {
    let t = 12.0;
    let straight = |x: f64| [100.0 - 2.0 * x, 5.0, 0.0, 0.0, 0.0, 3.0];
    for spot in [HotSpot::Linear, HotSpot::Coarse, HotSpot::Edge] {
        let read: Vec<[f64; 6]> = spot.places(t).into_iter().map(straight).collect();
        let s = spot.stress(&read).unwrap();
        near(s[0], 100.0, 1e-3);
        near(s[5], 3.0, 1e-9);
    }
    let bent = |x: f64| [100.0 - 6.0 * x + 0.2 * x * x, 0.0, 0.0, 0.0, 0.0, 0.0];
    let read: Vec<[f64; 6]> = (HotSpot::Quadratic.places(t).into_iter())
        .map(bent)
        .collect();
    near(HotSpot::Quadratic.stress(&read).unwrap()[0], 100.0, 5e-3);
    assert!(HotSpot::Linear.stress(&read).is_err());
}
