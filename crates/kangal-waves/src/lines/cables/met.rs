// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane wave that runs along a wire over metal, its electric field upright: there is no
//! field along the wire, so only its two ends are driven (derived beside the program after
//! A. K. Agrawal, H. J. Price, S. H. Gurbaxani 1980). The wire does not act back on the
//! wave.

use super::Strand;
use crate::vector::J;
use crate::{c64, WaveError, LIGHT, Z0};
use std::f64::consts::TAU;

/// The voltages at the end the wave comes from and at the other one, V, for a wave of
/// 1 V/mm. `ends`: the resistors there, ohm.
pub fn met_along(
    wire: &Strand,
    length: f64,
    ends: [f64; 2],
    frequency: f64,
) -> Result<[c64; 2], WaveError> {
    let good = |v: f64| v > 0.0 && v.is_finite();
    let bad = |what: &str| Err(WaveError::BadValue(what.into()));
    if !(good(wire.radius) && wire.height > wire.radius && wire.height.is_finite()) {
        return bad("a wire that is not over the metal");
    }
    if !(good(length) && ends.iter().all(|r| good(*r)) && good(frequency)) {
        return bad("the length, a resistance or the frequency");
    }
    let impedance = Z0 / TAU * (2.0 * wire.height / wire.radius).ln();
    let turn = TAU * frequency / LIGHT * length;
    let (sin, cos) = turn.sin_cos();
    let [here, there] = ends;
    // The voltage between wire and metal by the wave alone, at each end.
    let first = c64::new(wire.height, 0.0);
    let last = c64::new(cos, -sin) * wire.height;
    // Of the line itself: Vs(0) = -here I(0) + first, Vs(X) = there I(X) + last.
    let slope = J * (sin / impedance);
    let given = last - first * cos - slope * first * there;
    let current = given
        / (-c64::new((here + there) * cos, 0.0) - J * (sin * impedance) - slope * (here * there));
    let start = first - current * here;
    let end = current * cos - slope * start;
    Ok([-current * here, end * there])
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIRE: Strand = Strand {
        radius: 0.4,
        height: 20.0,
        aside: 0.0,
    };

    /// A wave of 1 V/m on 2 m.
    fn ends(own: [f64; 2], frequency: f64) -> [f64; 2] {
        let found = met_along(&WIRE, 2000.0, own, frequency).unwrap();
        found.map(|v| 1e-3 * v.norm())
    }

    #[track_caller]
    fn near(found: [f64; 2], wanted: [f64; 2]) {
        for (a, b) in found.iter().zip(wanted) {
            assert!((a / b - 1.0).abs() < 1e-6, "{found:?}, wanted {wanted:?}");
        }
    }

    #[test]
    fn a_wave_drives_both_ends() {
        near(ends([50.0; 2], 1e5), [4.950_402e-5, 3.432_428e-5]);
        near(ends([50.0; 2], 1e7), [3.254_620e-3, 2.256_635e-3]);
        near(ends([50.0; 2], 3e7), [4.115_161e-3, 2.853_303e-3]);
    }

    /// Closed as the line itself: the wave rides with it and nothing arrives.
    #[test]
    fn a_line_that_fits_hears_nothing_at_its_far_end() {
        let own = Z0 / TAU * 100f64.ln();
        let [here, there] = ends([own; 2], 3e7);
        assert!((here / 1.902_650e-2 - 1.0).abs() < 1e-6, "{here}");
        assert!(there < 1e-14, "{there}");
    }
}
