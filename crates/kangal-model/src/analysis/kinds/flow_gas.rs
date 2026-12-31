// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the density of a gas that is pressed together follows its pressure, and what its open
//! ends do to waves (docs/design/flow-gas.md).

use super::flow::Flowing;
use super::flow_medium::Medium;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowGas {
    pub law: GasLaw,
    /// Over time: open ends let waves out, and hold their pressure by this part of what a wave
    /// across the room would do. Absent: they hold it at once, and throw waves back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GasLaw {
    /// Pressure over density grows evenly with the temperature.
    #[default]
    Thin,
    /// A cubic law, for gas under pressure and near boiling.
    Dense(Critical),
}

/// The point above which no pressure makes a gas a liquid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Critical {
    /// K.
    pub temperature: f64,
    /// Pa.
    pub pressure: f64,
    /// The acentric factor: how far its molecules are from balls.
    pub acentric: f64,
}

impl Critical {
    pub const CARBON_DIOXIDE: Critical = Critical {
        temperature: 304.128_2,
        pressure: 7.377_3e6,
        acentric: 0.223_94,
    };
    /// Of the mixture as if it were one gas (as `kangal_burn::AIR`, with its source).
    pub const AIR: Critical = Critical {
        temperature: 132.530_6,
        pressure: 3.786e6,
        acentric: 0.0335,
    };
    pub const ACENTRIC: [f64; 2] = [-0.5, 1.0];

    fn is_usable(&self) -> bool {
        let above = |v: f64| v > 0.0 && v.is_finite();
        let [least, most] = Critical::ACENTRIC;
        above(self.temperature) && above(self.pressure) && (least..=most).contains(&self.acentric)
    }
}

impl GasLaw {
    pub const KEYS: &'static [&'static str] = &["ana_gas_thin", "ana_gas_dense"];
}

impl FlowGas {
    /// How strongly quiet ends usually hold their pressure.
    pub const USUAL_HOLD: f64 = 0.25;
    /// Denser than this, kg/m³, nothing is taken for a gas.
    const DENSEST: f64 = 400.0;

    pub(super) fn is_usable(&self) -> bool {
        self.quiet.is_none_or(|v| v.is_finite() && v >= 0.0)
            && match self.law {
                GasLaw::Thin => true,
                GasLaw::Dense(c) => c.is_usable(),
            }
    }
}

impl Medium {
    /// The dense law its own rows begin with.
    pub fn usual_critical(self) -> Critical {
        match self {
            Medium::Air => Critical::AIR,
            _ => Critical::CARBON_DIOXIDE,
        }
    }
}

impl Flowing {
    /// Can its density follow its pressure? That of a gas, a dense one too.
    pub fn takes_fast(&self) -> bool {
        self.medium.is_gas() || self.needs_dense()
    }

    /// Is it so dense that only the dense law can hold for it?
    pub fn needs_dense(&self) -> bool {
        matches!(self.medium, Medium::Own(f) if !self.medium.is_gas() && f.density < FlowGas::DENSEST)
    }

    /// Switches it on or off, with a law that can hold.
    pub fn put_fast(&mut self, on: bool) {
        self.fast = on && self.takes_fast();
        if self.fast && self.needs_dense() && self.gas.law == GasLaw::Thin {
            self.gas.law = GasLaw::Dense(self.medium.usual_critical());
        }
    }

    pub(super) fn is_soundly_fast(&self) -> bool {
        let dense = matches!(self.gas.law, GasLaw::Dense(_));
        self.gas.is_usable()
            && (!self.fast || self.medium.is_gas() || (dense && self.needs_dense()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::flow_medium::OwnFluid;
    use super::*;

    #[test]
    fn a_dense_gas_needs_its_law() {
        let mut own = Flowing::USUAL;
        own.medium = Medium::Own(OwnFluid {
            density: 131.0,
            ..OwnFluid::USUAL
        });
        own.fast = true;
        assert!(!own.is_soundly_fast());
        own.put_fast(true);
        assert_eq!(own.gas.law, GasLaw::Dense(Critical::CARBON_DIOXIDE));
        assert!(own.is_soundly_fast());
        // A liquid is no gas.
        own.medium = Medium::Water;
        own.put_fast(true);
        assert!(!own.fast);
    }
}
