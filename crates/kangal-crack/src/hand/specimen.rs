// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies with a well known answer, for comparisons (docs/design/cracks.md,
//! "Checked against").

use std::f64::consts::PI;

/// A compact test piece: `force` (N) on its pins, thickness and width from
/// the line of the pins (mm), and the length of the crack from there. After
/// ASTM E399, good to 0.5 % for a crack of 0.2 to 1 times the width.
pub fn compact(force: f64, thickness: f64, width: f64, crack: f64) -> f64 {
    let x = crack / width;
    let course = 0.886 + x * (4.64 + x * (-13.32 + x * (14.72 - 5.6 * x)));
    let factor = (2.0 + x) * course / (1.0 - x).powf(1.5);
    force * factor / (thickness * width.sqrt())
}

/// A round flat crack of `radius` in an endless body pulled square to it
/// (Sneddon 1946).
pub fn penny(stress: f64, radius: f64) -> f64 {
    2.0 * stress * (radius / PI).sqrt()
}

/// A straight crack of half length `half` in an endless plate whose normal
/// stands `angle` (radians) off the pull: K1 and K2.
pub fn slanted(stress: f64, half: f64, angle: f64) -> [f64; 2] {
    let (sin, cos) = angle.sin_cos();
    let whole = stress * (PI * half).sqrt();
    [whole * cos * cos, whole * sin * cos]
}
