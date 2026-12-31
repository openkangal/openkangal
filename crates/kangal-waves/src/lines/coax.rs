// SPDX-License-Identifier: AGPL-3.0-or-later
//! The coaxial line (D. M. Pozar, Microwave Engineering, 4th ed., sections
//! 2.2 and 3.5).

use super::{in_insulator, square, LineValues};
use crate::{LIGHT, Z0};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coax {
    /// Of the inner conductor, mm.
    pub inner: f64,
    /// Inside the outer conductor, mm.
    pub outer: f64,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// Of both conductors, ohm mm.
    pub resistivity: f64,
}

impl Coax {
    /// `None` when it is no line. `inner` and `outer` are diameters.
    pub fn at(&self, frequency: f64) -> Option<LineValues> {
        let good = self.inner > 0.0
            && self.outer > self.inner
            && self.permittivity >= 1.0
            && self.loss_tangent >= 0.0
            && self.resistivity >= 0.0
            && frequency > 0.0;
        if !good {
            return None;
        }
        let impedance = Z0 / (TAU * self.permittivity.sqrt()) * (self.outer / self.inner).ln();
        let around = 1.0 / (PI * self.inner) + 1.0 / (PI * self.outer);
        Some(LineValues {
            impedance,
            permittivity: self.permittivity,
            in_metal: square(frequency, self.resistivity) * around / (2.0 * impedance),
            in_insulator: in_insulator(frequency, self.permittivity, self.loss_tangent),
        })
    }

    /// From this frequency on, Hz, a second kind of wave goes through; the
    /// mean circumference is one wave length. Good to a few percent.
    pub fn second_wave(&self) -> f64 {
        let across = 4.0 / (self.inner + self.outer);
        across * LIGHT / (TAU * self.permittivity.sqrt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An air line of 7 mm and 3.04 mm: 50 ohm, second wave near 19 GHz.
    #[test]
    fn an_air_line_has_50_ohm() {
        let line = Coax {
            inner: 3.04,
            outer: 7.0,
            permittivity: 1.0,
            loss_tangent: 0.0,
            resistivity: 1.72e-5,
        };
        let v = line.at(1e9).unwrap();
        assert!((v.impedance - 50.0).abs() < 0.05, "{}", v.impedance);
        // R / 2Z: 8.24 mΩ over both circumferences.
        assert!((v.in_metal - 1.24e-5).abs() < 0.02e-5, "{}", v.in_metal);
        assert!((line.second_wave() - 19.0e9).abs() < 0.1e9);
        assert_eq!(Coax { outer: 3.0, ..line }.at(1e9), None);
    }
}
