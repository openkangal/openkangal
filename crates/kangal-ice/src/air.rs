// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cold moist air. The formulas are those of D. N. Anderson, NASA/CR-2004-212875, 3.31 to 3.59
//! and appendix A.

/// The formulas hold for air of so many °C.
pub const COLDEST: f64 = -50.0;
pub const WARMEST: f64 = 50.0;

const KELVIN: f64 = 273.15;
/// J/(kg K), of dry air.
const GAS: f64 = 287.0;
/// J/(kg K), as the source takes it for the numbers of Prandtl and for the exchange of vapour.
const CAPACITY: f64 = 0.24 * CALORIE;
/// J in a kilocalorie.
const CALORIE: f64 = 4186.8;

fn series(all: [f64; 7], t: f64) -> f64 {
    all.iter().rev().fold(0.0, |sum, c| sum * t + c)
}

/// The pressure of vapour over water at `t` °C, Pa.
pub fn over_water(t: f64) -> f64 {
    let all = [
        610.78, 44.365, 1.4289, 2.6506e-2, 3.0312e-4, 2.0341e-6, 6.1368e-9,
    ];
    series(all, t.max(COLDEST))
}

/// Over ice, up to 0 °C.
pub fn over_ice(t: f64) -> f64 {
    let all = [
        610.92, 50.347, 1.8860, 4.1762e-2, 5.8247e-4, 4.8388e-6, 1.8388e-8,
    ];
    series(all, t.max(COLDEST))
}

/// Air in the thin layer at a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// kg/m³, Pa s, W/(m K).
    pub density: f64,
    pub viscosity: f64,
    pub conductivity: f64,
    /// How fast vapour spreads in it, m²/s.
    pub spreads: f64,
}

impl Air {
    /// At `t` °C and `pressure` Pa.
    pub fn at(t: f64, pressure: f64) -> Air {
        let kelvin = t + KELVIN;
        Air {
            density: pressure / (GAS * kelvin),
            viscosity: 1e-5 / (0.12764 + 124.38 / kelvin),
            conductivity: CALORIE / 3.6e6 * (-12.69 + 2.029 * kelvin.sqrt()),
            spreads: 0.211e-4 * (kelvin / KELVIN).powf(1.94) * (101_320.0 / pressure),
        }
    }

    /// The number of Prandtl.
    pub fn prandtl(&self) -> f64 {
        CAPACITY * self.viscosity / self.conductivity
    }

    /// The exchange of vapour, kg/(m² s), that goes with an exchange of heat, W/(m² K).
    pub fn soaks(&self, film: f64) -> f64 {
        let schmidt = self.viscosity / (self.density * self.spreads);
        film / CAPACITY * (self.prandtl() / schmidt).powf(0.67)
    }
}
