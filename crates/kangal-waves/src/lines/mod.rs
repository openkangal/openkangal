// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines by formula: what a wave on them sees, how fast it goes and what it
//! loses. Lengths in mm, per length per mm.

pub mod cables;
mod coax;
mod coplanar;
mod microstrip;
mod pair;
mod stripline;
mod wires;

pub use coax::Coax;
pub use coplanar::Coplanar;
pub use microstrip::Microstrip;
pub use pair::{Pair, PairValues};
pub use stripline::Stripline;
pub use wires::Wires;

use crate::{LIGHT, Z0};
use std::f64::consts::PI;

/// What a line is for a wave on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineValues {
    /// ohm.
    pub impedance: f64,
    /// The permittivity of an even filling with the same speed.
    pub permittivity: f64,
    /// Lost in metal and in the insulator, Np/mm.
    pub in_metal: f64,
    pub in_insulator: f64,
}

/// dB in a Np.
pub const NEPER: f64 = 8.685_889_638_065_035;

impl LineValues {
    /// mm/s.
    pub fn speed(&self) -> f64 {
        LIGHT / self.permittivity.sqrt()
    }

    /// H/mm.
    pub fn inductance(&self) -> f64 {
        self.impedance / self.speed()
    }

    /// F/mm.
    pub fn capacitance(&self) -> f64 {
        1.0 / (self.impedance * self.speed())
    }

    /// mm, at a frequency in Hz.
    pub fn wave_length(&self, frequency: f64) -> f64 {
        self.speed() / frequency
    }

    /// dB/mm.
    pub fn loss(&self) -> f64 {
        NEPER * (self.in_metal + self.in_insulator)
    }
}

/// `π` times the arithmetic-geometric mean: `K(k) = π / (2 agm(1, k'))`
/// (M. Abramowitz, I. A. Stegun, Handbook of Mathematical Functions, 17.6).
/// `other`: `√(1 - k²)`.
pub(crate) fn elliptic(other: f64) -> f64 {
    let (mut a, mut b) = (1.0f64, other);
    for _ in 0..40 {
        (a, b) = (0.5 * (a + b), (a * b).sqrt());
        if (a - b).abs() <= 1e-15 * a {
            break;
        }
    }
    0.5 * PI / a
}

/// The width with which `impedance_of(width)`, which falls with it, is
/// `wanted`; `None` when no width between the limits does it.
pub(crate) fn width_for(
    wanted: f64,
    [mut lo, mut hi]: [f64; 2],
    impedance_of: impl Fn(f64) -> f64,
) -> Option<f64> {
    if !(impedance_of(lo) >= wanted && impedance_of(hi) <= wanted) {
        return None;
    }
    for _ in 0..200 {
        let m = (lo * hi).sqrt();
        if impedance_of(m) > wanted {
            lo = m;
        } else {
            hi = m;
        }
    }
    Some((lo * hi).sqrt())
}

/// What an insulator all around loses, Np/mm.
fn in_insulator(frequency: f64, permittivity: f64, loss_tangent: f64) -> f64 {
    PI * frequency * permittivity.sqrt() / LIGHT * loss_tangent
}

/// The resistance of a square of metal, ohm; `resistivity` in ohm mm.
fn square(frequency: f64, resistivity: f64) -> f64 {
    (PI * frequency * Z0 / LIGHT * resistivity).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `K(0) = π/2`, `K(1/√2) = 1.8540746773` (Abramowitz, table 17.1).
    #[test]
    fn the_elliptic_integral_is_that_of_the_tables() {
        assert!((elliptic(1.0) - 0.5 * PI).abs() < 1e-15);
        assert!((elliptic(0.5f64.sqrt()) - 1.854_074_677_3).abs() < 1e-10);
    }

    #[test]
    fn a_line_has_an_inductance_and_a_capacitance() {
        let line = LineValues {
            impedance: 50.0,
            permittivity: 2.25,
            in_metal: 0.0,
            in_insulator: 0.0,
        };
        // 100 pF/m and 250 nH/m of a common cable.
        assert!((line.capacitance() - 1.0007e-13).abs() < 1e-16);
        let z = (line.inductance() / line.capacitance()).sqrt();
        assert!((z - 50.0).abs() < 1e-10);
        // The same from the general formula of an insulator.
        let a = in_insulator(1e9, 2.25, 1e-3);
        assert!((a - PI * 1e-3 / line.wave_length(1e9)).abs() < 1e-15);
    }
}
