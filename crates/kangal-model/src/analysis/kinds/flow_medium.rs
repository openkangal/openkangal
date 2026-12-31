// SPDX-License-Identifier: AGPL-3.0-or-later
//! What flows in a study of flow: a fluid of the library, or values of its own.

use serde::{Deserialize, Serialize};

/// What flows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Medium {
    #[default]
    Air,
    Water,
    TurbineOil,
    Kerosene,
    /// Its values as typed.
    Own(OwnFluid),
}

/// A fluid with the same values everywhere, in SI units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnFluid {
    /// kg/m³.
    pub density: f64,
    /// Pa·s.
    pub viscosity: f64,
    /// W/(m·K).
    pub conductivity: f64,
    /// J/(kg·K).
    pub heat_capacity: f64,
    /// 1/K.
    pub expansion: f64,
}

impl OwnFluid {
    /// Hydraulic oil of viscosity class 46 at 40 °C, rounded.
    pub const USUAL: OwnFluid = OwnFluid {
        density: 860.0,
        viscosity: 0.04,
        conductivity: 0.13,
        heat_capacity: 1950.0,
        expansion: 7e-4,
    };

    pub(super) fn is_usable(&self) -> bool {
        let above = [
            self.density,
            self.viscosity,
            self.conductivity,
            self.heat_capacity,
        ];
        above.iter().all(|v| v.is_finite() && *v > 0.0) && self.expansion.is_finite()
    }
}

impl Medium {
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_medium_air",
        "ana_medium_water",
        "ana_medium_oil",
        "ana_medium_kerosene",
        "ana_medium_own",
    ];

    pub fn index(self) -> usize {
        match self {
            Medium::Air => 0,
            Medium::Water => 1,
            Medium::TurbineOil => 2,
            Medium::Kerosene => 3,
            Medium::Own(_) => 4,
        }
    }

    pub fn of_index(i: usize) -> Medium {
        match i {
            0 => Medium::Air,
            1 => Medium::Water,
            2 => Medium::TurbineOil,
            3 => Medium::Kerosene,
            _ => Medium::Own(OwnFluid::USUAL),
        }
    }

    /// Own values are those of a gas when it is that thin.
    pub fn is_gas(self) -> bool {
        match self {
            Medium::Air => true,
            Medium::Own(f) => f.density < 20.0,
            _ => false,
        }
    }

    /// Speed of sound in it, m/s, to begin with.
    pub fn usual_sound(self) -> f64 {
        match self.is_gas() {
            true => 343.0,
            false => 1480.0,
        }
    }

    /// How fast a gas or a salt mixed into it usually spreads by itself, m²/s:
    /// the order of size of gases in air, and of salts in liquids.
    pub fn usual_spread(self) -> f64 {
        if self.is_gas() {
            2e-5
        } else {
            1e-9
        }
    }

    /// Its name in the library of materials.
    pub fn in_library(self) -> Option<&'static str> {
        Some(match self {
            Medium::Air => "Air",
            Medium::Water => "Water",
            Medium::TurbineOil => "Turbine oil, MIL-PRF-23699",
            Medium::Kerosene => "Kerosene, Jet A",
            Medium::Own(_) => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_medium_comes_back_from_its_row() {
        for i in 0..Medium::KEYS.len() {
            assert_eq!(Medium::of_index(i).index(), i);
        }
        for m in (0..4).map(Medium::of_index) {
            let name = m.in_library().unwrap();
            assert!(kangal_matdata::builtin::find(name).is_some(), "{name}");
        }
    }
}
