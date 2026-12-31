// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the free space before the mouth of a pipe, or before a round piston,
//! sets against its motion: mean pressure over velocity, in units of `rho c`.
//! `ka` is the wave number times the radius. Design: `docs/design/sound.md`,
//! "Walls and mouths".

use kangal_linsolve::c64;
use std::f64::consts::{FRAC_PI_2, PI};

/// Of a piston in a large rigid wall: `1 - 2 J1(2ka)/(2ka) + j 2 H1(2ka)/(2ka)`
/// with the functions of Bessel and Struve (P. M. Morse and K. U. Ingard,
/// Theoretical Acoustics, 1968, section 7.4).
pub fn flanged(ka: f64) -> c64 {
    let x = 2.0 * ka;
    c64::new(1.0 - 2.0 * over(x, f64::cos), 2.0 * over(x, f64::sin))
}

/// `J1(x)/x`, which is a half at zero.
pub fn bessel_over(x: f64) -> f64 {
    over(x, f64::cos)
}

/// Poisson's integral `2/pi` of `f(x cos t) sin² t` from 0 to a quarter
/// turn: `J1(x)/x` with the cosine, `H1(x)/x` with the sine. The function goes
/// on evenly beyond both ends with the cosine, so the trapezoidal rule is
/// exact to rounding once there are more points than waves; with the sine it
/// has a kink there, and Simpson's rule on many points does.
fn over(x: f64, f: fn(f64) -> f64) -> f64 {
    let n = 2 * (200 + (2.0 * x.abs()) as usize);
    let h = FRAC_PI_2 / n as f64;
    let sum: f64 = (0..=n)
        .map(|i| {
            let t = i as f64 * h;
            let weight = match i {
                0 => 1.0,
                i if i == n => 1.0,
                i if i % 2 == 1 => 4.0,
                _ => 2.0,
            };
            weight * f(x * t.cos()) * t.sin().powi(2)
        })
        .sum();
    2.0 / PI * sum * h / 3.0
}

/// Of the end of a thin pipe in free space, from its echo: `exp(-(ka)²/2)` of
/// the wave comes back as if from 0.6133 radii before the mouth (H. Levine
/// and J. Schwinger, Phys. Rev. 73 (1948) 383, for `ka` below about one).
pub fn unflanged(ka: f64) -> c64 {
    let size = (-0.5 * ka * ka).exp();
    let echo = c64::from_polar(size, PI - 2.0 * 0.6133 * ka);
    let one = c64::new(1.0, 0.0);
    (one + echo) / (one - echo)
}

#[cfg(test)]
#[path = "piston_tests.rs"]
mod tests;
