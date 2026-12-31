// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the grains of a flow do beside flying: how many there are, whether the flow feels
//! them, what they eat off the walls, and what drops of a liquid become
//! (docs/design/flow-sprays.md).

use crate::analysis::forms::FieldForm;
use crate::units::Quantity;
use serde::{Deserialize, Serialize};

/// What they do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrainActs {
    /// kg of them for each kg of fluid that enters; a Spray Nozzle tells its own amount.
    pub amount: f64,
    /// The flow feels them: they slow, drag, warm and cool it.
    pub pushes: bool,
    /// Heat a solid grain holds, J/(kg·K).
    pub capacity: f64,
    /// They eat the walls away.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<GrainWear>,
    /// They are drops.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drops: Option<GrainDrops>,
}

/// What a wall struck by hard grains is like.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrainWear {
    /// After Vickers, GPa.
    pub hardness: f64,
    /// Of the pair of materials; 1: the wear for each unit of it.
    pub constant: f64,
}

/// What drops do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrainDrops {
    pub liquid: DropLiquid,
    pub dries: bool,
    pub breaks: bool,
    /// Two that meet below this Weber number are one after. Absent: they do not meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joins: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum DropLiquid {
    #[default]
    Water,
    /// Its values as typed.
    Own(OwnLiquid),
}

/// A liquid of one kind, near the temperature its drops come to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnLiquid {
    /// Pa·s.
    pub viscosity: f64,
    /// Surface tension, N/m.
    pub tension: f64,
    /// J/(kg·K).
    pub heat_capacity: f64,
    /// Heat of evaporation, J/kg.
    pub latent: f64,
    /// Where it boils at one atmosphere, °C.
    pub boils_at: f64,
    /// Of its vapour, g/mol.
    pub molar_mass: f64,
    /// Of its vapour, J/(kg·K).
    pub vapour_capacity: f64,
    /// How fast its vapour spreads in the gas, m²/s.
    pub spreads: f64,
}

fn above(all: &[f64]) -> bool {
    all.iter().all(|v| v.is_finite() && *v > 0.0)
}

impl OwnLiquid {
    /// Ethanol, rounded: a liquid to begin from.
    pub const USUAL: OwnLiquid = OwnLiquid {
        viscosity: 1.1e-3,
        tension: 0.022,
        heat_capacity: 2440.0,
        latent: 9e5,
        boils_at: 78.3,
        molar_mass: 46.07,
        vapour_capacity: 1600.0,
        spreads: 1.2e-5,
    };

    pub fn is_usable(&self) -> bool {
        self.boils_at.is_finite()
            && self.boils_at > -200.0
            && self.boils_at < 1000.0
            && above(&[
                self.viscosity,
                self.tension,
                self.heat_capacity,
                self.latent,
                self.molar_mass,
                self.vapour_capacity,
                self.spreads,
            ])
    }
}

impl DropLiquid {
    pub const KEYS: &'static [&'static str] = &["ana_medium_water", "ana_medium_own"];

    pub fn index(self) -> usize {
        match self {
            DropLiquid::Water => 0,
            DropLiquid::Own(_) => 1,
        }
    }

    pub fn of_index(i: usize) -> DropLiquid {
        match i {
            0 => DropLiquid::Water,
            _ => DropLiquid::Own(OwnLiquid::USUAL),
        }
    }
}

impl GrainWear {
    /// A plain steel.
    pub const USUAL: GrainWear = GrainWear {
        hardness: 1.53,
        constant: 1.0,
    };
}

impl GrainDrops {
    pub const USUAL: GrainDrops = GrainDrops {
        liquid: DropLiquid::Water,
        dries: false,
        breaks: false,
        joins: None,
    };
    /// Of water at 25 °C, kg/m³.
    pub const DENSITY: f64 = 997.0;
    /// The Weber number usually taken for joining; no open source confirms it.
    pub const JOINS: f64 = 12.0;
}

impl GrainActs {
    /// Sand: a tenth of the fluid by weight, that the flow feels.
    pub const USUAL: GrainActs = GrainActs {
        amount: 0.1,
        pushes: true,
        capacity: 800.0,
        wear: None,
        drops: None,
    };

    pub(super) fn is_usable(&self) -> bool {
        let liquid = |d: &GrainDrops| match d.liquid {
            DropLiquid::Water => true,
            DropLiquid::Own(l) => l.is_usable(),
        };
        above(&[self.amount, self.capacity])
            && self.wear.is_none_or(|w| above(&[w.hardness, w.constant]))
            && self
                .drops
                .is_none_or(|d| liquid(&d) && d.joins.is_none_or(|w| above(&[w])))
    }
}

/// How deep the grains of a flow eat a wall in 1000 hours.
pub static GRAIN_WORN: FieldForm = FieldForm {
    id: "flow_grain_worn",
    name: "ana_flow_worn",
    quantity: Quantity::Length,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};
/// How thick the film is that drops leave on a wall.
pub static DROP_FILM: FieldForm = FieldForm {
    id: "flow_drop_film",
    name: "ana_flow_drop_film",
    quantity: Quantity::Length,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_makes_no_sense_is_not_taken() {
        let mut a = GrainActs::USUAL;
        assert!(a.is_usable());
        a.wear = Some(GrainWear {
            hardness: 0.0,
            ..GrainWear::USUAL
        });
        assert!(!a.is_usable());
        a.wear = Some(GrainWear::USUAL);
        a.drops = Some(GrainDrops {
            liquid: DropLiquid::of_index(1),
            joins: Some(GrainDrops::JOINS),
            ..GrainDrops::USUAL
        });
        assert!(a.is_usable());
        a.amount = f64::NAN;
        assert!(!a.is_usable());
        for i in 0..DropLiquid::KEYS.len() {
            assert_eq!(DropLiquid::of_index(i).index(), i);
        }
    }
}
