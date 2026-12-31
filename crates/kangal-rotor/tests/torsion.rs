// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft lines that twist, against closed forms (J. P. Den Hartog,
//! Mechanical Vibrations; docs/design/shaft-line-twisting.md).

use kangal_rotor::*;
use std::f64::consts::PI;

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

fn disc(inertia: f64) -> LineDisc {
    LineDisc {
        inertia,
        ratio: 1.0,
    }
}

fn link(ends: [usize; 2], stiffness: f64, damping: f64) -> LineLink {
    LineLink {
        ends,
        stiffness,
        damping,
        inertia: 0.0,
        ratio: 1.0,
    }
}

const TWO: [f64; 3] = [3.0, 5.0, 8.0e4];

fn two(damping: f64) -> ShaftLine {
    let [a, b, k] = TWO;
    ShaftLine {
        discs: vec![disc(a), disc(b)],
        links: vec![link([0, 1], k, damping)],
    }
}

fn of_two() -> f64 {
    let [a, b, k] = TWO;
    (k * (a + b) / (a * b)).sqrt()
}

#[test]
fn two_discs_swing_against_each_other() {
    let own = two(0.0).modes(5).unwrap();
    assert_eq!(own.len(), 1, "turning as a whole is no vibration");
    near("the frequency", own[0].omega, of_two(), 1e-12);
    // The still place divides the shaft by the other inertia.
    near("the shape", own[0].shape[1], -TWO[0] / TWO[1], 1e-12);
    assert_eq!(own[0].damping_ratio, 0.0);
    // c / (2 sqrt(k J)), J the two inertias in series.
    let c = 25.0;
    let both = TWO[0] * TWO[1] / (TWO[0] + TWO[1]);
    let ratio = c / (2.0 * (TWO[2] * both).sqrt());
    near(
        "damping",
        two(c).modes(1).unwrap()[0].damping_ratio,
        ratio,
        1e-12,
    );
}

/// `w⁴ - w² (k1/J1 + (k1 + k2)/J2 + k2/J3) + k1 k2 (J1 + J2 + J3)/(J1 J2 J3)
/// = 0`.
#[test]
fn three_discs_have_two_frequencies() {
    let ([a, b, c], [k, l]) = ([2.0, 4.0, 1.5], [3.0e4, 7.0e4]);
    let line = ShaftLine {
        discs: [a, b, c].map(disc).to_vec(),
        links: vec![link([0, 1], k, 0.0), link([1, 2], l, 0.0)],
    };
    let half = 0.5 * (k / a + (k + l) / b + l / c);
    let rest = k * l * (a + b + c) / (a * b * c);
    let root = (half * half - rest).sqrt();
    let own = line.modes(9).unwrap();
    assert_eq!(own.len(), 2);
    near("the first", own[0].omega, (half - root).sqrt(), 1e-10);
    near("the second", own[1].omega, (half + root).sqrt(), 1e-10);
}

/// A geared pair is one shaft when the fast side counts with the square of
/// the ratio: both springs in series.
#[test]
fn a_geared_pair_is_one_shaft_by_the_square_of_the_ratio() {
    let (motor, load, ratio) = (0.8, 0.05, 3.0);
    let (slow, fast) = (9.0e3, 2.0e3);
    let pinion = [0.02, 0.002];
    let mut line = ShaftLine {
        discs: vec![disc(motor)],
        links: Vec::new(),
    };
    let coupled = |inertia, stiffness, ratio| Coupled {
        inertia,
        stiffness,
        damping: 0.0,
        ratio,
    };
    let made = line.couple(
        0,
        &[
            coupled(pinion[0], slow, 1.0),
            coupled(pinion[1], 0.0, ratio),
            coupled(load, fast, ratio),
        ],
    );
    assert_eq!(made.unwrap(), [(1, Some(0)), (1, None), (2, Some(1))]);
    // Three discs as seen from the motor.
    let square = ratio * ratio;
    let same = ShaftLine {
        discs: vec![
            disc(motor),
            disc(pinion[0] + square * pinion[1]),
            disc(square * load),
        ],
        links: vec![link([0, 1], slow, 0.0), link([1, 2], square * fast, 0.0)],
    };
    let (own, seen) = (line.modes(2).unwrap(), same.modes(2).unwrap());
    for (a, b) in own.iter().zip(&seen) {
        near("a frequency", a.omega, b.omega, 1e-10);
    }
    let speed = 0.4 * own[0].omega;
    let push = SwingingTorque {
        disc: 0,
        size: 10.0,
        order: 1.0,
        angle: 0.0,
    };
    let [a, b] = [&line, &same].map(|l| l.twisted(speed, &[push]).unwrap());
    near("torque before the gears", a.torques[0], b.torques[0], 1e-9);
    near(
        "torque behind them",
        a.torques[1],
        b.torques[1] / ratio,
        1e-9,
    );
}

/// Of a torque on the first disc `J2 / (J1 + J2) / |1 - r²|` goes through
/// the shaft; at the peak `1 / (2 z)` takes the place of the last part.
#[test]
fn a_swinging_torque_goes_through_the_shaft() {
    let push = |order| SwingingTorque {
        disc: 0,
        size: 40.0,
        order,
        angle: 0.0,
    };
    let share = TWO[1] / (TWO[0] + TWO[1]);
    for ratio in [0.3, 0.9, 2.0] {
        let speed = ratio * of_two() / 2.0;
        let own = two(0.0).twisted(speed, &[push(2.0)]).unwrap();
        let want = 40.0 * share / (1.0f64 - ratio * ratio).abs();
        near("the torque", own.torques[0], want, 1e-9);
        assert!(own.remainder < 1e-9);
    }
    let damped = two(2.0);
    let z = damped.modes(1).unwrap()[0].damping_ratio;
    let own = damped.twisted(of_two(), &[push(1.0)]).unwrap();
    let want = 40.0 * share * (1.0 + 4.0 * z * z).sqrt() / (2.0 * z);
    near("the peak", own.torques[0], want, 1e-9);
    // Two orders add up; two of one order against each other are nothing.
    let sum = damped.twisted(20.0, &[push(1.0), push(3.0)]).unwrap();
    let each = [1.0, 3.0].map(|o| damped.twisted(20.0, &[push(o)]).unwrap().torques[0]);
    near("two orders", sum.torques[0], each[0] + each[1], 1e-12);
    let against = SwingingTorque {
        angle: PI,
        ..push(1.0)
    };
    let none = damped.twisted(20.0, &[push(1.0), against]).unwrap();
    assert!(none.torques[0] < 1e-9);
}

/// A bare shaft: `n pi / L sqrt(G / rho)`, whatever its diameter.
#[test]
fn a_bare_shaft_twists_as_a_free_rod() {
    let (length, count) = (800.0, 25);
    let rotor = Rotor {
        stations: (0..count)
            .map(|i| length * f64::from(i) / f64::from(count - 1))
            .collect(),
        shaft: (0..count as usize - 1)
            .map(|gap| ShaftPiece {
                gap,
                outer: 40.0,
                inner: 10.0,
                young: 210_000.0,
                poisson: 0.3,
                density: 7.85e-9,
                loss_time: 0.0,
            })
            .collect(),
        ..Rotor::default()
    };
    let line = ShaftLine::of(&rotor).unwrap();
    let wave = (210_000.0f64 / 2.6 / 7.85e-9).sqrt();
    let own = line.modes(3).unwrap();
    for (n, mode) in (1..).zip(&own) {
        let want = f64::from(n) * PI / length * wave;
        near("a frequency", mode.omega, want, 2e-4);
    }
}

#[test]
fn what_is_no_line_is_refused() {
    let gear = |ratio| Coupled {
        inertia: 1.0,
        stiffness: 1e3,
        damping: 0.0,
        ratio,
    };
    let refused = two(0.0).couple(1, &[gear(0.0)]).unwrap_err();
    assert_eq!(refused, RotorError::BadValue("the ratio of a gear"));
    let missing = two(0.0).couple(7, &[gear(1.0)]).unwrap_err();
    assert_eq!(missing, RotorError::NoSuchStation(7));
    let mut loose = two(0.0);
    loose.discs.push(disc(1.0));
    assert_eq!(loose.modes(1).unwrap_err(), RotorError::Gap(1));
    let mut light = two(0.0);
    light.discs[1].inertia = 0.0;
    assert!(light.modes(1).is_err());
}
