// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a user can check an optimised part with by hand: the least
//! structures of Michell, "The limits of economy of material in
//! frame-structures" (1904). No part of the same volume can be stiffer, so
//! the compliance of a part lies above these; for thin members by little.

/// The compliance, N mm, of the best two bars that carry `force` at the
/// distance `reach` from a wall, along the wall: both at 45 degrees.
/// `(2 F L)² / (E V)`.
pub fn two_bars(force: f64, reach: f64, young: f64, volume: f64) -> f64 {
    (2.0 * force * reach).powi(2) / (young * volume)
}

/// The compliance, N mm, of the best net that carries `force` at the
/// distance `reach` from the middle of a held disc of `radius`, across the
/// line to it: `(2 F L ln(L / r))² / (E V)`.
pub fn round_a_disc(force: f64, reach: f64, radius: f64, young: f64, volume: f64) -> f64 {
    (2.0 * force * reach * (reach / radius).ln()).powi(2) / (young * volume)
}
