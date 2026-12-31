// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands before a row of blades, and what of a row rings in a gas.

use std::f64::consts::{PI, TAU};

/// The amplitude that comes `harmonic` times from vane to vane, of dents
/// `deep exp(-y² / (2 wide²))` a `distance` apart.
pub fn wake_harmonic(deep: f64, wide: f64, distance: f64, harmonic: usize) -> f64 {
    let part = PI * harmonic as f64 * wide / distance;
    2.0 * deep * wide * TAU.sqrt() / distance * (-2.0 * part * part).exp()
}

/// The two steps from blade to blade, rad, at which waves in the gas run
/// along the row: between them what the blades send out leaves. `through`
/// and `along`: the speeds square to the row and along it, against the
/// turning. `None` when the stream comes through as fast as sound.
pub fn ringing(
    omega: f64,
    distance: f64,
    [through, along]: [f64; 2],
    sound: f64,
) -> Option<[f64; 2]> {
    let left = sound * sound - through * through;
    let run = left.max(0.0).sqrt();
    (left > 0.0 && run > along.abs())
        .then(|| [-1.0 / (run + along), 1.0 / (run - along)].map(|v| omega * distance * v))
}
