// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin plates in a stream against the closed forms of one plate and of a
//! steady row, and against a separate program for endless rows, whose
//! numbers a finite row of 15 plates gave too (docs/design/blades-in-the-stream.md).

use crate::near;
use kangal_response::stream::*;
use kangal_response::Complex;
use std::f64::consts::{PI, TAU};

const fn c(re: f64, im: f64) -> Complex {
    Complex::new(re, im)
}

fn same(what: &str, got: Complex, want: Complex, allowed: f64) {
    let off = (got - want).amplitude();
    assert!(off <= allowed, "{what}: {got:?} instead of {want:?}");
}

/// One chord from plate to plate, 45 degrees.
fn row(degrees: f64) -> Row {
    Row {
        distance: 2.0,
        stagger: 0.25 * PI,
        step: degrees.to_radians(),
    }
}

#[test]
fn one_plate_has_its_known_functions() {
    for (k, late, gust) in [
        (0.1, c(0.83192, -0.17230), c(0.82124, -0.16348)),
        (0.5, c(0.59794, -0.15071), c(0.52463, -0.04403)),
        (1.0, c(0.53943, -0.10027), c(0.36865, 0.12594)),
    ] {
        same("Theodorsen", theodorsen(k), late, 1e-5);
        same("Sears", sears(k), gust, 1e-5);
    }
    same("at rest", theodorsen(0.0), Complex::ONE, 0.0);
    // Fast swings meet half of the lift.
    near("fast", theodorsen(10.0).re, 0.5, 5e-3);
}

/// Plates 199 chords apart hardly feel each other; the series for the load is
/// then that of one plate.
#[test]
fn a_wide_row_is_one_plate() {
    for k in [0.1, 0.5, 1.0, 3.0] {
        let wide = Row {
            distance: 398.0,
            stagger: 0.0,
            step: PI,
        };
        let [got, want] = [wide.pushes(k).unwrap(), alone(k)];
        for (g, w) in [
            (got.down, want.down),
            (got.turned, want.turned),
            (got.gust, want.gust),
        ] {
            let size = 1.0 + w.lift.amplitude();
            same("lift", g.lift, w.lift, 5e-4 * size);
            same("moment", g.moment, w.moment, 5e-4 * size);
        }
    }
}

/// Of a steady row without stagger the lift is known: over that of one plate
/// `2 s / (pi c) tanh(pi c / (2 s))`. The least step stands for none.
#[test]
fn a_steady_row_has_its_known_lift() {
    let own = Row {
        distance: 2.0,
        stagger: 0.0,
        step: 0.0,
    };
    let lift = own.pushes(1e-6).unwrap().turned.lift;
    near("the lift", lift.re / TAU, 0.583_877, 0.02);
}

#[test]
fn endless_rows_have_the_forces_of_the_other_program() {
    // Lift of moving down, lift and moment of turning, lift of a gust.
    let known = [
        (
            0.5,
            30.0,
            [
                c(-0.65671, 1.77729),
                c(3.50465, 2.28556),
                c(2.01872, -0.17443),
                c(3.37566, 0.32815),
            ],
        ),
        (
            0.5,
            90.0,
            [
                c(-0.39225, 2.47545),
                c(4.97564, 2.00111),
                c(2.52851, -0.21913),
                c(4.62369, -0.40932),
            ],
        ),
        (
            0.5,
            180.0,
            [
                c(0.10840, 2.65730),
                c(5.74093, 0.97380),
                c(2.66793, -1.07472),
                c(4.58826, -1.31065),
            ],
        ),
        (
            0.5,
            270.0,
            [
                c(0.09418, 1.64028),
                c(3.82748, 0.57080),
                c(1.86457, -1.54564),
                c(2.55570, -0.85526),
            ],
        ),
        (
            0.5,
            330.0,
            [
                c(-0.50161, 1.08896),
                c(2.36694, 1.60389),
                c(1.38430, -0.87867),
                c(1.85637, 0.41090),
            ],
        ),
        (
            0.1,
            30.0,
            [
                c(-0.14341, 0.46427),
                c(4.55503, 1.68358),
                c(2.44810, 0.84682),
                c(4.71829, 1.18112),
            ],
        ),
        (
            0.1,
            90.0,
            [
                c(-0.11122, 0.62711),
                c(6.18897, 1.41207),
                c(2.95597, 0.80790),
                c(6.33782, 0.80954),
            ],
        ),
        (
            0.1,
            180.0,
            [
                c(0.05074, 0.73321),
                c(7.36995, -0.17889),
                c(3.30591, -0.38236),
                c(7.27676, -0.83391),
            ],
        ),
        (
            0.1,
            270.0,
            [
                c(0.19966, 0.53418),
                c(5.49170, -1.75099),
                c(2.53584, -1.54512),
                c(5.17910, -2.23588),
            ],
        ),
    ];
    for (k, step, [down, turned, moment, gust]) in known {
        let p = row(step).pushes(k).unwrap();
        same("moving down", p.down.lift, down, 1e-4);
        same("turning", p.turned.lift, turned, 1e-4);
        same("its moment", p.turned.moment, moment, 1e-4);
        same("in a gust", p.gust.lift, gust, 1e-4);
    }
}

/// The forces of all steps, taken apart into what each blade does on the
/// first: its own swing is damped, its neighbour's feeds or damps. A step
/// below 0 is one of a wave against the turning.
#[test]
fn each_blade_has_its_share() {
    let steps = 24;
    let from = |n: f64| {
        let mut sum = Complex::ZERO;
        for j in 0..steps {
            let step = 360.0 * (j as f64 + 0.5) / steps as f64 - 180.0;
            let own = row(step).pushes(0.5).unwrap().turned.moment;
            sum += own * Complex::turned(-n * step.to_radians());
        }
        sum * (1.0 / steps as f64)
    };
    same("itself", from(0.0), c(2.17009, -0.81995), 1e-4);
    same("the one before", from(-1.0), c(-0.59254, 0.33514), 1e-4);
    same("the next", from(1.0), c(0.07026, -0.02692), 1e-4);
}

/// An aluminium blade of 0.5 kg/m with a chord of 60 mm in air at 100 m/s, SI:
/// 1.15 % of the critical damping when each blade swings against the next.
#[test]
fn a_blade_in_air_has_its_damping() {
    let half = 0.03_f64;
    let strip = Strip {
        width: 1.0,
        half_chord: half,
        distance: 2.0 * half,
        stagger: 0.25 * PI,
        speed: 100.0,
        density: 1.2,
    };
    let omega = 0.5 * 100.0 / half;
    near("k", strip.quickness(omega), 0.5, 1e-12);
    let own = Moves {
        down: Complex::from(1.0 / (0.5_f64.sqrt() * half)),
        turned: Complex::ZERO,
    };
    let of = |degrees: f64| {
        let pushes = strip.pushes(omega, degrees.to_radians()).unwrap();
        -strip.between(&pushes, &own, &own).im / (2.0 * omega * omega)
    };
    near("each against the next", of(180.0), 0.011_48, 1e-3);
    near("with the turning", of(90.0), 0.010_69, 1e-3);
    near("against the turning", of(-90.0), 0.007_086, 1e-3);
}

#[test]
fn what_is_not_known_is_refused() {
    assert!(row(90.0).pushes(0.0).is_err());
    assert!(row(90.0).pushes(2.0 * FASTEST).is_err());
    let narrow = Row {
        distance: 0.2,
        ..row(90.0)
    };
    assert!(narrow.pushes(0.5).is_err());
}

#[test]
fn wakes_have_their_harmonics() {
    let of = |m| wake_harmonic(20.0, 2.0, 30.0, m);
    near("once", of(1), 6.122_913, 1e-6);
    near("twice", of(2), 4.706_048, 1e-6);
    near("three times", of(3), 3.034_964, 1e-6);
}

/// The tenth public cascade: 0.7 times the speed of sound at 55 degrees, a
/// chord of 1 from blade to blade, `w c / W = 1`.
#[test]
fn a_row_in_a_gas_rings_at_its_known_steps() {
    let speed = 0.7;
    let (along, through) = 55.0_f64.to_radians().sin_cos();
    let stream = [speed * through, speed * along];
    let [low, high] = ringing(speed, 1.0, stream, 1.0).unwrap();
    near("against the turning", low.to_degrees(), -26.931, 1e-4);
    near("with it", high.to_degrees(), 117.118, 1e-4);
    assert!(ringing(speed, 1.0, [1.1, 0.0], 1.0).is_none());
}
