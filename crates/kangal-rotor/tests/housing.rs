// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stiff shaft with one disc on a housing that moves too, against the
//! motions of two masses on springs (docs/design/rotor-dynamics.md, "On its
//! housing").

use kangal_response::never;
use kangal_rotor::*;

/// t, N/mm of both bearings together, mm.
const DISC: f64 = 0.05;
const BEARINGS: f64 = 20_000.0;
const HOUSING: f64 = 0.2;
const FEET: f64 = 50_000.0;
const APART: f64 = 100.0;
/// N/mm² of the shaft. A shaft many times stiffer takes the last digits of the bearings.
const YOUNG: f64 = 1e8;
const WIDE: f64 = 50.0;
/// t mm², across and along the axis.
const ROUND: [f64; 2] = [300.0, 500.0];

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

/// The housing goes along `x` and `y` as one piece.
fn housing() -> Housing {
    let both = |v: f64| vec![v, 0.0, 0.0, v];
    let still = || vec![0.0; 2];
    let seat = [vec![1.0, 0.0], vec![0.0, 1.0], still(), still()];
    Housing {
        stiffness: both(FEET),
        damping: both(0.0),
        mass: both(HOUSING),
        seats: vec![seat.clone(), seat],
    }
}

fn rotor(housing: Option<Housing>) -> Rotor {
    let piece = |gap: usize| ShaftPiece {
        gap,
        outer: WIDE,
        inner: 0.0,
        young: YOUNG,
        poisson: 0.3,
        density: 1e-14,
        loss_time: 0.0,
    };
    Rotor {
        stations: vec![-APART, 0.0, APART],
        shaft: vec![piece(0), piece(1)],
        discs: vec![Disc {
            station: 1,
            mass: DISC,
            polar: ROUND[1],
            diametral: ROUND[0],
        }],
        bearings: [0, 2].map(|s| Bearing::even(s, 0.5 * BEARINGS, 0.0)).into(),
        housing,
        without_shear: true,
    }
}

/// What holds the disc on its seats, N/mm: each bearing in a row with its half of the shaft,
/// which bends as a beam held at the disc, `a³ / 3 E I`. The same holds against tilting.
fn held() -> f64 {
    let second = std::f64::consts::PI / 64.0 * WIDE.powi(4);
    2.0 / (2.0 / BEARINGS + APART.powi(3) / (3.0 * YOUNG * second))
}

/// The frequencies of two masses on springs, `m M x² - (m (k + K) + M k) x + k K = 0` with
/// `x = w²`, and of a disc that tilts, `I w² ± P W w - k a² = 0`.
fn swings(speed: f64) -> [f64; 6] {
    let k = held();
    let both = DISC * HOUSING;
    let half = 0.5 * (DISC * (k + FEET) + HOUSING * k) / both;
    let root = (half * half - k * FEET / both).sqrt();
    let [low, high] = [half - root, half + root].map(f64::sqrt);
    let pushed = 0.5 * ROUND[1] * speed / ROUND[0];
    let tilts = (pushed * pushed + k * APART * APART / ROUND[0]).sqrt();
    [low, low, tilts - pushed, high, high, tilts + pushed]
}

#[test]
fn shaft_and_housing_swing_as_two_masses() {
    let whirls = rotor(Some(housing())).whirls(300.0, 6).unwrap();
    // Sideways twice each, and tilting against and with the turning.
    let known = swings(300.0);
    assert_eq!(whirls.len(), known.len());
    for (w, want) in whirls.iter().zip(known) {
        near("a frequency", w.omega, want, 1e-6);
        assert!(w.remainder < 1e-6, "{}", w.remainder);
        assert!(w.growth.abs() < 1e-6 * w.omega);
    }
    // On ground that stands still.
    let alone = rotor(None).whirls(0.0, 2).unwrap();
    near(
        "the shaft alone",
        alone[0].omega,
        (held() / DISC).sqrt(),
        1e-6,
    );
}

/// The ways of the shaft and of the housing under an unbalance `u` at `w`.
fn by_hand(u: f64, w: f64) -> [f64; 2] {
    let k = held();
    let own = k - w * w * DISC;
    let under = k + FEET - w * w * HOUSING;
    let all = own * under - k * k;
    let force = u * w * w;
    [force * under / all, force * k / all]
}

#[test]
fn an_unbalance_pushes_the_housing_through_the_bearings() {
    let own = rotor(Some(housing()));
    let unbalance = [Unbalance {
        station: 1,
        moment: 1e-4,
        angle: 0.3,
    }];
    for w in [200.0, 600.0, 900.0] {
        let [shaft, seat] = by_hand(1e-4, w);
        let carried = 0.5 * held() * (shaft - seat).abs();
        let at = &own.unbalance(&[w], &unbalance, &never).unwrap()[0];
        near("the way", at.orbits[1].major, shaft.abs(), 1e-6);
        near("the bearing", at.bearing_forces[0], carried, 1e-6);
        // At 592 rad/s the housing on its springs takes all of the push and the disc stands still.
        // So near to that the 0.08 % by which 64 steps in a turn shift a frequency are 12 % of the
        // little way that is left, 0.7 % with four times as many.
        if w == 600.0 {
            continue;
        }
        // Followed in time at an even speed it stays in the same circle: worked out apart to 3e-4.
        let passage = Passage {
            speeds: &[[0.0, w], [0.5, w]],
            unbalances: &unbalance,
            blow: None,
            shaken: None,
            watched: &[1],
            kept: 5,
        };
        let run = own.run_up(&passage, &never).unwrap();
        near("the way in time", run.swing, shaft.abs(), 1e-3);
        near("the bearing in time", run.forces[0][0], carried, 1e-3);
    }
}

#[test]
fn a_housing_that_does_not_fit_is_refused() {
    let mut one = housing();
    one.seats.pop();
    assert!(matches!(
        rotor(Some(one)).whirls(0.0, 1),
        Err(RotorError::BadValue(_))
    ));
    assert!(rotor(Some(housing())).criticals_on(1e4, 2).is_err());
}
