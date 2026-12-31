// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matter in a region: the fluid, and the solid beside it.

/// A fluid whose density does not change with pressure. What else changes of it stands in
/// [`crate::Changes`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fluid {
    /// kg/m³
    pub density: f64,
    /// Dynamic viscosity, Pa s.
    pub viscosity: f64,
    /// W/(m K)
    pub conductivity: f64,
    /// J/(kg K)
    pub heat_capacity: f64,
    /// Volume expansion, 1/K; only used with gravity.
    pub expansion: f64,
}

impl Fluid {
    /// Dry air at 20 °C and 1 bar.
    pub const AIR: Fluid = Fluid {
        density: 1.204,
        viscosity: 1.82e-5,
        conductivity: 0.0257,
        heat_capacity: 1006.0,
        expansion: 1.0 / 293.15,
    };
    /// Water at 20 °C.
    pub const WATER: Fluid = Fluid {
        density: 998.2,
        viscosity: 1.002e-3,
        conductivity: 0.598,
        heat_capacity: 4184.0,
        expansion: 2.07e-4,
    };

    pub fn prandtl(&self) -> f64 {
        self.viscosity * self.heat_capacity / self.conductivity
    }
}

/// A solid that only conducts heat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    /// kg/m³; only used in time.
    pub density: f64,
    /// W/(m K)
    pub conductivity: f64,
    /// J/(kg K); only used in time.
    pub heat_capacity: f64,
    /// Heat made inside, W/m³.
    pub source: f64,
}
