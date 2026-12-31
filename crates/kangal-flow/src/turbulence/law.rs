// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws of the layer at a wall, in wall units: one formula each from the
//! wall through the thin film into the logarithmic part.

use super::real::Real;
use super::KAPPA;

/// Velocity at the distance `y` (Reichardt 1951), less at a wall with sand
/// grains of the height `rough` (Nikuradse's grains, by Grigson's formula).
pub(crate) fn velocity_law(y: f64, rough: f64) -> f64 {
    velocity_of(y, rough)
}

pub(super) fn velocity_of<N: Real>(y: N, rough: N) -> N {
    let smooth = (y * KAPPA + 1.0).ln() / KAPPA
        + (-(-y / 11.0).exp() + 1.0 - y / 11.0 * (-y / 3.0).exp()) * 7.4;
    let less = (rough * 0.3 + 1.0).ln() / KAPPA;
    // A wall cannot be rougher than one the first cell sinks into.
    (smooth - less).max(smooth * 0.1).at_least(1e-12)
}

/// The slope of `velocity_law` at a smooth wall.
fn velocity_slope<N: Real>(y: N) -> N {
    let (slow, fast) = ((-y / 11.0).exp(), (-y / 3.0).exp());
    N::of(1.0) / (y * KAPPA + 1.0) + (slow - fast + y / 3.0 * fast) * 7.4 / 11.0
}

/// The energy of fluctuations made between the wall and the distance `y`: the
/// integral of the turbulent part of the shear, `1 - u'`, times the slope `u'`.
/// Among rough grains there is no film that would keep it down.
#[cfg(test)]
pub(super) fn energy_law(y: f64, rough: f64) -> f64 {
    energy_of(y, rough)
}

pub(super) fn energy_of<N: Real>(y: N, rough: N) -> N {
    const FILM: f64 = 60.0;
    const STEPS: usize = 48;
    // What friction in the film takes: the integral of `u'²`, by Simpson's rule;
    // beyond the film the slope is that of the logarithm.
    let near = y.at_most(FILM);
    let step = near / STEPS as f64;
    let mut film = N::of(0.0);
    for i in 0..=STEPS {
        let weight = match i {
            0 | STEPS => 1.0,
            _ if i % 2 == 1 => 4.0,
            _ => 2.0,
        };
        film = film + velocity_slope(step * i as f64).powi(2) * weight;
    }
    let film = film * step / 3.0;
    let one = N::of(1.0);
    let beyond = (one / near.at_least(1e-30) - one / y.at_least(1e-30)) / (KAPPA * KAPPA);
    let film = (film + beyond) / (rough * 0.3 + 1.0);
    (velocity_of(y, rough) - film).at_least(0.0)
}

/// The friction velocity with which the law gives `speed` at the distance
/// `apart`. `rough`: height of the grains, m; `guess`: that of the last round.
pub(crate) fn friction_velocity(speed: f64, apart: f64, nu: f64, rough: f64, guess: f64) -> f64 {
    let film = nu * speed / apart;
    let mut star = if guess > 0.0 { guess } else { film.sqrt() };
    for _ in 0..30 {
        let y = star * apart / nu;
        if y < 1e-6 {
            return film.sqrt();
        }
        let next = (film * y / velocity_law(y, rough * star / nu)).sqrt();
        let change = (next - star).abs();
        star = next;
        if change <= 1e-6 * star {
            break;
        }
    }
    star
}

/// Difference of temperature to the wall, for this Prandtl number (Kader
/// 1981).
pub(crate) fn temperature_law(y: f64, prandtl: f64) -> f64 {
    let beta = (3.85 * prandtl.cbrt() - 1.3).powi(2) + 2.12 * prandtl.ln();
    let g = 0.01 * (prandtl * y).powi(4) / (1.0 + 5.0 * prandtl.powi(3) * y);
    let film = prandtl * y * (-g).exp();
    let layer = (2.12 * (1.0 + y).ln() + beta) * (-1.0 / g.max(1e-30)).exp();
    (film + layer).max(1e-12)
}
