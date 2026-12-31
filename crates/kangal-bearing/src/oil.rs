// SPDX-License-Identifier: AGPL-3.0-or-later
//! Oil that thins as it gets warm: `log log (v + 0.7) = A - B log T` through
//! two values of its data sheet.

use crate::error::check;
use crate::BearingError;

/// Oil that comes in at a temperature and takes heat in the film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warming {
    /// Kinematic, at 40 °C and at 100 °C, mm²/s.
    pub thickness: [f64; 2],
    /// °C.
    pub enters: f64,
    /// The part of the heat the oil carries off; the housing takes the rest.
    pub share: f64,
}

/// °C at which data sheets give it.
const GIVEN: [f64; 2] = [40.0, 100.0];
const ZERO: f64 = 273.15;
/// t/mm³ times mm²/s in mPa·s: 860 kg/m³.
const DENSITY: f64 = 0.86;
/// The law holds down to here, mm²/s.
const THINNEST: f64 = 2.0;

impl Warming {
    pub fn check(&self) -> Result<(), BearingError> {
        let [cold, warm] = self.thickness;
        check(
            warm >= THINNEST && cold > warm && cold.is_finite(),
            "the oil: it is thicker at 40 °C than at 100 °C, and 2 mm²/s at least",
        )?;
        check(
            (-60.0..=300.0).contains(&self.enters),
            "the temperature of the oil that comes in",
        )?;
        check(
            self.share > 0.0 && self.share <= 1.0,
            "the part of the heat the oil takes",
        )
    }

    /// The kinematic viscosity at `t` °C, mm²/s.
    pub fn thickness_at(&self, t: f64) -> f64 {
        let twice = |v: f64| (v + 0.7).log10().log10();
        let [a, b] = GIVEN.map(|t| (t + ZERO).log10());
        let [cold, warm] = self.thickness.map(twice);
        let fall = (cold - warm) / (b - a);
        10f64.powf(10f64.powf(cold - fall * ((t + ZERO).log10() - a))) - 0.7
    }

    /// The dynamic one, mPa·s.
    pub(crate) fn viscosity(&self, t: f64) -> Result<f64, BearingError> {
        let own = self.thickness_at(t);
        check(
            own.is_finite() && own >= THINNEST,
            "the oil: it gets thinner than 2 mm²/s in the film, for which its law does not hold",
        )?;
        Ok(DENSITY * own)
    }
}

#[cfg(test)]
mod tests {
    use super::Warming;

    /// 46 mm²/s at 40 °C and 6.8 at 100 °C, at 60 °C by hand.
    #[test]
    fn oil_thins_between_its_two_values() {
        let oil = Warming {
            thickness: [46.0, 6.8],
            enters: 40.0,
            share: 1.0,
        };
        assert!((oil.thickness_at(60.0) - 20.62275).abs() < 1e-4);
        assert!((oil.thickness_at(40.0) - 46.0).abs() < 1e-9);
        assert!((oil.thickness_at(100.0) - 6.8).abs() < 1e-9);
        assert!(oil.viscosity(250.0).is_err());
    }
}
