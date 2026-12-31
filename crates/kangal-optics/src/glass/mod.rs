// SPDX-License-Identifier: AGPL-3.0-or-later
//! What light passes through: how strongly it is bent at each wavelength and
//! temperature, and how much of it is lost on the way.

mod dispersion;
mod list;
#[cfg(test)]
mod tests;

pub use dispersion::{Dispersion, Heat};
pub use list::{glass, glasses, Glass};

use crate::error::OpticsError;

/// The wavelengths dispersion is told by, nm: the helium line d, and the
/// hydrogen lines F and C (E. Hecht, Optics, 3.5.1).
pub const LINE_D: f64 = 587.5618;
pub const LINE_F: f64 = 486.1327;
pub const LINE_C: f64 = 656.2725;

/// Something clear, as light meets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Medium {
    /// For messages.
    pub name: String,
    pub dispersion: Dispersion,
    pub heat: Heat,
    /// The wavelengths the dispersion was measured over, nm.
    pub span: [f64; 2],
    /// The part of the light lost in each mm, as the exponent of e.
    pub loss: f64,
    /// Its temperature, °C.
    pub celsius: f64,
    /// Added to the index of every colour: a melt that is not as listed.
    pub off: f64,
}

/// The temperature the indices are given for, °C.
pub const ROOM: f64 = 20.0;

impl Medium {
    pub fn air() -> Medium {
        Medium::constant("air", 1.0)
    }

    /// One index for every colour.
    pub fn constant(name: &str, index: f64) -> Medium {
        Medium {
            name: name.to_owned(),
            dispersion: Dispersion::Constant(index),
            heat: Heat::Unknown,
            span: [0.0, f64::INFINITY],
            loss: 0.0,
            celsius: ROOM,
            off: 0.0,
        }
    }

    /// From the index at the line d and the Abbe number, as a catalogue or a
    /// moulder's table gives them.
    pub fn of_numbers(name: &str, index: f64, abbe: f64) -> Medium {
        Medium {
            dispersion: Dispersion::Numbers { index, abbe },
            span: [350.0, 1100.0],
            ..Medium::constant(name, index)
        }
    }

    pub fn is_air(&self) -> bool {
        self.dispersion == Dispersion::Constant(1.0)
    }

    /// The same at another temperature, °C.
    pub fn at(mut self, celsius: f64) -> Medium {
        self.celsius = celsius;
        self
    }

    /// Its index for light of the wavelength `nm`.
    pub fn index(&self, nm: f64) -> Result<f64, OpticsError> {
        let [low, high] = self.span;
        let cold = self.dispersion.index(nm);
        match cold {
            Some(n) if (low..=high).contains(&nm) => {
                Ok(n + self.off + self.heat.change(nm, n, self.celsius - ROOM))
            }
            _ => Err(OpticsError::Colour {
                glass: self.name.clone(),
                nm,
            }),
        }
    }

    /// How much the index changes for each degree near its temperature.
    pub fn index_by_heat(&self, nm: f64) -> Result<f64, OpticsError> {
        let one = |away: f64| self.clone().at(self.celsius + away).index(nm);
        Ok(0.5 * (one(1.0)? - one(-1.0)?))
    }

    /// The Abbe number: small for a glass that spreads colours widely.
    pub fn abbe(&self) -> Result<f64, OpticsError> {
        let [d, f, c] = [LINE_D, LINE_F, LINE_C].map(|nm| self.index(nm));
        Ok((d? - 1.0) / (f? - c?))
    }

    /// The part of the light left after `long` mm.
    pub fn left_after(&self, long: f64) -> f64 {
        (-self.loss * long).exp()
    }
}

impl From<&Glass> for Medium {
    fn from(g: &Glass) -> Medium {
        Medium {
            name: g.name.to_owned(),
            dispersion: g.dispersion,
            heat: g.heat,
            span: g.span,
            loss: g.loss,
            celsius: ROOM,
            off: 0.0,
        }
    }
}
