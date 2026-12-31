// SPDX-License-Identifier: AGPL-3.0-or-later
//! Responses against closed forms and published tables
//! (docs/design/response-by-modes.md).

mod harmonic;
mod random;
mod round;
mod spectrum;
mod stream;
mod transient;
mod unlike;

use kangal_response::*;

/// Fails unless `got` is `want` up to the part `off` of it.
#[track_caller]
pub fn near(what: &str, got: f64, want: f64, off: f64) {
    println!(
        "on {what}: {got:.8e}, wanted {want:.8e}, off {:.2e}",
        got / want - 1.0
    );
    assert!(
        (got - want).abs() <= off * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

pub fn modes(frequencies: &[f64], ratio: f64) -> Modes {
    Modes::new(frequencies, &Damping::of_ratio(ratio)).unwrap()
}

/// A force of `forces` on the modes that follows `curve`.
pub fn pushed(forces: &[f64], curve: Curve) -> Excitation {
    Excitation {
        forces: forces.to_vec(),
        drive: Drive::Force,
        curve,
        phase: 0.0,
    }
}

/// One mass of 1 on a base with this acceleration.
pub fn shaken(curve: Curve) -> Excitation {
    Excitation {
        drive: Drive::Base(Quantity::Acceleration),
        ..pushed(&[-1.0], curve)
    }
}

/// The patterns of one mass: its mode, no rest, and carried along by 1.
pub const ONE: [f64; 3] = [1.0, 0.0, 1.0];
