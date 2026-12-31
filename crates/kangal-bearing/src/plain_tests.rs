// SPDX-License-Identifier: AGPL-3.0-or-later
//! The short plain bearing against the closed formulas of Chen and Gunter
//! (Introduction to Dynamics of Rotor-Bearing Systems, 2007, chapter 6).

use super::*;

const BUSH: Plain = Plain {
    diameter: 50.0,
    width: 25.0,
    gap: 0.05,
    viscosity: 20.0,
};
const SPEED: f64 = 300.0;

fn near(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() < within * want.abs(), "{got} for {want}");
}

/// The load at which the shaft stands off by `e`.
fn load(e: f64) -> f64 {
    let whole = 20e-9 * SPEED * 25.0 * 25.0_f64.powi(3) / (4.0 * 0.05 * 0.05);
    let open = 1.0 - e * e;
    whole * e / (open * open) * (16.0 * e * e + PI * PI * open).sqrt()
}

#[test]
fn the_shaft_stands_where_the_film_carries_it() {
    for e in [0.1, 0.4, 0.8] {
        let s = BUSH.at(load(e), SPEED).unwrap();
        near(s.reach, e, 1e-9);
        near(s.thinnest, 0.05 * (1.0 - e), 1e-9);
        let tan = PI * (1.0 - e * e).sqrt() / (4.0 * e);
        near(s.behind.tan(), tan, 1e-9);
        assert!(s.heat > 0.0 && s.warmer > 0.0);
    }
    // Hardly loaded, it brakes as a shaft in the middle: Petroff.
    let free = BUSH.at(1e-3, SPEED).unwrap();
    let petroff = 2.0 * PI * 20e-9 * SPEED * 25.0_f64.powi(3) * 25.0 / 0.05;
    near(free.moment, petroff, 1e-6);
}

#[test]
fn stiffness_and_damping_are_the_closed_ones() {
    for e in [0.1_f64, 0.4, 0.8] {
        let (e2, p2) = (e * e, PI * PI);
        let q = (p2 + (16.0 - p2) * e2).powf(1.5);
        let root = e * (1.0 - e2).sqrt() * q;
        let two = p2 * (1.0 + 2.0 * e2) * (1.0 - e2) + 32.0 * e2 * (1.0 + e2);
        let stiffness = [
            [4.0 * two / ((1.0 - e2) * q), PI * two / root],
            [
                -PI * (p2 * (1.0 - e2).powi(2) - 16.0 * e2 * e2) / root,
                4.0 * (16.0 * e2 + p2 * (2.0 - e2)) / q,
            ],
        ];
        let cross = 8.0 * (p2 * (1.0 + 2.0 * e2) - 16.0 * e2) / q;
        let damping = [
            [
                2.0 * PI * (48.0 * e2 + p2 * (1.0 - e2).powi(2)) / root,
                cross,
            ],
            [
                cross,
                2.0 * PI * (1.0 - e2).sqrt() * (p2 * (1.0 + 2.0 * e2) - 16.0 * e2) / (e * q),
            ],
        ];
        let w = load(e);
        let got = BUSH.at(w, SPEED).unwrap().answer;
        for i in 0..2 {
            for j in 0..2 {
                near(got.stiffness[i][j], stiffness[i][j] * w / 0.05, 1e-6);
                near(got.damping[i][j], damping[i][j] * w / (0.05 * SPEED), 1e-6);
            }
        }
    }
}

#[test]
fn a_shaft_at_rest_has_no_film() {
    assert!(BUSH.at(100.0, 0.0).is_err());
    assert!(BUSH.at(0.0, SPEED).is_err());
}

/// So heavy a load presses the film away: refused, and no endless numbers.
#[test]
fn a_load_no_film_carries_is_refused() {
    assert_eq!(BUSH.at(1e300, SPEED), Err(BearingError::NoBalance));
}
