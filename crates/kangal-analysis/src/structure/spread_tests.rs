// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mending on places of a pin, against the closed sums.

use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};

const RADIUS: f64 = 20.0;
const LONG: f64 = 60.0;
const LEAN: f64 = 0.3;

/// `5 (1 + z/60) <cos(angle - 0.3)>`, changed by `off`.
fn pin(off: impl Fn(f64, f64) -> f64) -> Vec<Asked> {
    let (round, along) = (48, 20);
    let mut out = Vec::new();
    for i in 0..round {
        for j in 0..along {
            let angle = TAU * (f64::from(i) + 0.5) / f64::from(round);
            let z = LONG * (f64::from(j) + 0.5) / f64::from(along);
            let normal = DVec3::new(angle.cos(), angle.sin(), 0.0);
            let pressure = 5.0 * (1.0 + z / LONG) * (angle - LEAN).cos().max(0.0);
            out.push(Asked {
                at: RADIUS * normal + z * DVec3::Z,
                normal,
                area: TAU * RADIUS / f64::from(round) * LONG / f64::from(along),
                pressure: pressure * off(angle, z),
            });
        }
    }
    out
}

/// The sums of the pressure without `off`, by hand.
fn wanted() -> Sums {
    let push = -5.0 * RADIUS * LONG * FRAC_PI_2;
    let toward = DVec3::new(LEAN.cos(), LEAN.sin(), 0.0);
    // The force grows along the pin from 1 to 2 parts: 3/2, and 5/6 of the
    // length as its arm.
    Sums {
        force: 1.5 * push * toward,
        about: DVec3::ZERO,
        moment: (5.0 / 6.0 * LONG * push) * DVec3::Z.cross(toward),
    }
}

#[test]
fn a_pin_comes_to_its_force_and_moment() {
    let wanted = wanted();
    let near = |a: DVec3, b: DVec3, by: f64| assert!((a - b).length() < by, "{a} {b}");
    near(
        wanted.force,
        DVec3::new(-13_505.7514, -4_177.8185, 0.0),
        1e-3,
    );
    near(
        wanted.moment,
        DVec3::new(139_260.6165, -450_191.7144, 0.0),
        1e-3,
    );
    let all = pin(|angle, z| 1.0 + 0.03 * (3.0 * angle).sin() - 0.02 * z / LONG);
    let (own, missing) = mend(&all, &wanted);
    assert!(!missing, "nothing is asked for about the axis");
    let now = sums_of(&all, DVec3::ZERO, &own);
    near(now.force, wanted.force, 1e-6);
    near(now.moment, wanted.moment, 1e-4);
    let most = all.iter().map(|a| own.part(a.at, a.normal).abs());
    assert!(most.fold(0.0, f64::max) < MOST_MENDED);
    // A moment about its axis no pressure on it gives.
    let turned = Sums {
        moment: wanted.moment + 1e4 * DVec3::Z,
        ..wanted
    };
    assert!(mend(&all, &turned).1);
}
