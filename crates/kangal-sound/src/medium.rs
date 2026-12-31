// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the sound runs through: density and speed of sound, for air and for
//! water by their temperature. Design: `docs/design/sound.md`.

use crate::SoundError;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medium {
    pub density: f64,
    pub speed: f64,
    /// The part of the energy lost over a turn, divided by 2 pi. Air and
    /// water themselves lose next to nothing over the size of a part.
    pub loss: f64,
}

/// The gas constant of dry air, J/(kg K).
const AIR: f64 = 287.05;
/// The ratio of its heat capacities.
const KAPPA: f64 = 1.4;
/// 0 °C in K.
const ZERO: f64 = 273.15;
/// One atmosphere, Pa.
pub const ATMOSPHERE: f64 = 101_325.0;

impl Medium {
    pub fn new(density: f64, speed: f64) -> Medium {
        Medium {
            density,
            speed,
            loss: 0.0,
        }
    }

    /// Dry air at `celsius` and a `pressure` in Pa, as an ideal gas; kg/m³
    /// and m/s.
    pub fn air(celsius: f64, pressure: f64) -> Medium {
        let kelvin = celsius + ZERO;
        Medium::new(pressure / (AIR * kelvin), (KAPPA * AIR * kelvin).sqrt())
    }

    /// Pure water at one atmosphere, 0 to 95 °C; kg/m³ and m/s. Speed: W.
    /// Marczak, J. Acoust. Soc. Am. 102 (1997) 2776. Density: G. S. Kell, J.
    /// Chem. Eng. Data 20 (1975) 97; its values are those from which F. E.
    /// Jones and G. L. Harris, J. Res. Natl. Inst. Stand. Technol. 97 (1992)
    /// 335, made their formula, within 0.005 kg/m³.
    pub fn water(celsius: f64) -> Medium {
        let t = celsius;
        let series = |c: &[f64]| c.iter().rev().fold(0.0, |sum, c| sum * t + c);
        let speed = series(&[
            1.402385e3,
            5.038813,
            -5.799136e-2,
            3.287156e-4,
            -1.398845e-6,
            2.787860e-9,
        ]);
        let density = series(&[
            999.83952,
            16.945176,
            -7.9870401e-3,
            -46.170461e-6,
            105.56302e-9,
            -280.54253e-12,
        ]) / (1.0 + 16.879850e-3 * t);
        Medium::new(density, speed)
    }

    /// The same medium in t/mm³ and mm/s, given in kg/m³ and m/s: the units
    /// that go with mm, N and MPa.
    pub fn in_mm(self) -> Medium {
        Medium {
            density: 1e-12 * self.density,
            speed: 1e3 * self.speed,
            ..self
        }
    }

    /// Pressure over velocity in a plane wave.
    pub fn impedance(&self) -> f64 {
        self.density * self.speed
    }

    pub(crate) fn check(&self) -> Result<(), SoundError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        for (value, what) in [
            (self.density, "the density of the medium"),
            (self.speed, "the speed of sound"),
        ] {
            if !good(value) {
                return Err(SoundError::BadValue(what.into()));
            }
        }
        if !(0.0..1.0).contains(&self.loss) {
            return Err(SoundError::BadValue("the loss of the medium".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "medium_tests.rs"]
mod tests;
