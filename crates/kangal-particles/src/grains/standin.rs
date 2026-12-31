// SPDX-License-Identifier: AGPL-3.0-or-later
//! One larger grain for many small ones (docs/design/bulk-grains-in-depth.md):
//! D. Kazidenov, F. Khamitov, Y. Amanbek (2022) after C. Bierwisch et al.
//! (2009). With the same density, stiffness, bounce and friction, a grain
//! `times` as large stands for `times`³ of them, and stress, density and speed
//! stay those of the true pile when what holds grains together grows along.

use super::{Damp, Rub, Warm};

/// Beverloo's k: a ring of this many grains along the rim lets nothing out.
const RIM: f64 = 1.4;

pub fn rub(own: Rub, times: f64) -> Rub {
    Rub {
        sticky: own.sticky * times,
        ..own
    }
}

/// The volume of the water follows from the mass by itself.
pub fn damp(own: Damp, times: f64) -> Damp {
    Damp {
        tension: own.tension * times,
        viscosity: own.viscosity * times,
        ..own
    }
}

/// So much heat goes to the gas as from all the true ones; between grains the
/// contact grows by itself.
pub fn warm(own: Warm, times: f64) -> Warm {
    let gas = own.gas.map(|g| super::Gas {
        exchange: g.exchange * times,
        ..g
    });
    Warm { gas, ..own }
}

/// What larger grains let out of a round hole, as a part of what the true
/// ones of size `d` do: W. A. Beverloo et al., Chem. Eng. Sci. 15 (1961).
/// `None` when one of the two stops altogether.
pub fn outflow(hole: f64, d: f64, times: f64) -> Option<f64> {
    let open = |d: f64| hole - RIM * d;
    (open(d * times) > 0.0).then(|| (open(d * times) / open(d)).powf(2.5))
}

/// So much wider a hole has to be for the true outflow, m.
pub fn wider(d: f64, times: f64) -> f64 {
    RIM * d * (times - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larger_grains_let_less_out() {
        for (times, want) in [(2.0, 0.85823), (3.0, 0.72925), (4.0, 0.61267)] {
            let own = outflow(0.05, 0.002, times).unwrap();
            assert!((own - want).abs() < 1e-5, "{own} for {want}");
        }
        assert!((0.05 + wider(0.002, 4.0) - 0.0584).abs() < 1e-12);
        assert!(outflow(0.05, 0.002, 20.0).is_none());
    }
}
