// SPDX-License-Identifier: AGPL-3.0-or-later
//! How strongly hot smoke gives off and takes up light, as one mean over all colours.
//!
//! The means of steam, carbon dioxide and carbon monoxide are the fits of the
//! International Workshop on Measurement and Computation of Turbulent Flames ("Radiation
//! models", tnfworkshop.org), made for 300 K to 2500 K. They are weighted with what the
//! gas itself gives off: right for thin layers, too much for what thick ones take up.

use crate::{Gas, Mixture};

/// Pa in an atmosphere.
const ATM: f64 = 101_325.0;
/// The range of the fits, K.
const HOLDS: [f64; 2] = [300.0, 2500.0];

/// In powers of 1000 K / T, 1/(m atm).
const STEAM: [f64; 6] = [-0.23093, -1.12390, 9.41530, -2.99880, 0.51382, -1.86840e-5];
const CARBON_DIOXIDE: [f64; 6] = [18.741, -121.310, 273.500, -194.050, 56.310, -5.8169];
/// In powers of T, below and above 750 K.
const CARBON_MONOXIDE: [[f64; 5]; 2] = [
    [4.7869, -0.06953, 2.95775e-4, -4.25732e-7, 2.02894e-10],
    [10.09, -0.01183, 4.7753e-6, -5.87209e-10, -2.5334e-14],
];

fn powers(factors: &[f64], x: f64) -> f64 {
    factors.iter().rev().fold(0.0, |sum, f| sum * x + f)
}

/// The part of a beam that `mixture` takes up over a short way, over that way, 1/m.
pub fn absorption(mixture: &Mixture, t: f64, pressure: f64) -> f64 {
    let t = t.clamp(HOLDS[0], HOLDS[1]);
    let of = |g: Gas, one: f64| mixture.share(g) * one.max(0.0);
    let sum = of(Gas::Steam, powers(&STEAM, 1000.0 / t))
        + of(Gas::CarbonDioxide, powers(&CARBON_DIOXIDE, 1000.0 / t))
        + of(
            Gas::CarbonMonoxide,
            powers(&CARBON_MONOXIDE[usize::from(t > 750.0)], t),
        );
    sum * pressure / ATM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_smoke_shines_and_air_does_not() {
        let smoke = Mixture::of(&[
            (Gas::CarbonDioxide, 0.095),
            (Gas::Steam, 0.19),
            (Gas::Nitrogen, 0.715),
        ]);
        // At 1000 K the powers are the plain sums of the factors.
        let by_hand = 0.095 * 27.3741 + 0.19 * 5.57547;
        assert!((absorption(&smoke, 1000.0, ATM) - by_hand).abs() < 1e-3);
        assert_eq!(absorption(&Mixture::air(), 1500.0, ATM), 0.0);
        // Twice the gas in the same room.
        let ratio = absorption(&smoke, 1800.0, 2.0 * ATM) / absorption(&smoke, 1800.0, ATM);
        assert!((ratio - 2.0).abs() < 1e-12);
        // Hotter smoke is clearer.
        assert!(absorption(&smoke, 2000.0, ATM) < absorption(&smoke, 1200.0, ATM));
    }

    #[test]
    fn the_fits_of_carbon_monoxide_meet() {
        let [a, b] = CARBON_MONOXIDE.map(|f| powers(&f, 750.0));
        assert!((a / b - 1.0).abs() < 0.05, "{a} {b}");
    }
}
