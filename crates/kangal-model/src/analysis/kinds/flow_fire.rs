// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gaseous fuel that burns in a flow of air (docs/design/burning.md).

use super::{FlowHeat, Flowing, Medium};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowFuel {
    /// Natural gas is mostly this.
    #[default]
    Methane,
    Propane,
    Hydrogen,
    /// As vapour.
    Kerosene,
}

impl FlowFuel {
    pub const ALL: [FlowFuel; 4] = [
        FlowFuel::Methane,
        FlowFuel::Propane,
        FlowFuel::Hydrogen,
        FlowFuel::Kerosene,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_fuel_methane",
        "ana_fuel_propane",
        "ana_fuel_hydrogen",
        "ana_fuel_kerosene",
    ];

    /// Are rates known by which it burns so?
    pub fn burns_by(self, by: BurnsBy) -> bool {
        match by {
            BurnsBy::Mixing => true,
            BurnsBy::OneStep => matches!(self, FlowFuel::Methane | FlowFuel::Propane),
            BurnsBy::TwoSteps => self == FlowFuel::Methane,
        }
    }
}

/// How fast the gases burn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BurnsBy {
    /// As soon as they are mixed.
    #[default]
    Mixing,
    /// No faster than they react, told by one step or by two.
    OneStep,
    TwoSteps,
}

impl BurnsBy {
    pub const ALL: [BurnsBy; 3] = [BurnsBy::Mixing, BurnsBy::OneStep, BurnsBy::TwoSteps];
    pub const KEYS: &'static [&'static str] = &[
        "ana_burns_by_mixing",
        "ana_flame_one_step",
        "ana_flame_two_steps",
    ];
}

/// The fuel, and how it burns. What enters says how much of it is the stream of fuel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowFire {
    pub fuel: FlowFuel,
    pub by: BurnsBy,
    /// Nitrogen in the stream of fuel, as a part of its mass.
    pub idle: f64,
    /// Oxygen in the air by amount.
    pub oxygen: f64,
    /// How much light the walls take up; absent: the gas gives off none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shine: Option<f64>,
}

impl FlowFire {
    pub const USUAL: FlowFire = FlowFire {
        fuel: FlowFuel::Methane,
        by: BurnsBy::Mixing,
        idle: 0.0,
        oxygen: 0.21,
        shine: Some(0.8),
    };
    pub const IDLE: [f64; 2] = [0.0, 0.95];
    pub const OXYGEN: [f64; 2] = [0.05, 1.0];
    pub const SHINE: [f64; 2] = [0.01, 1.0];

    fn is_usable(&self) -> bool {
        let within = |v: f64, [least, most]: [f64; 2]| (least..=most).contains(&v);
        self.fuel.burns_by(self.by)
            && within(self.idle, FlowFire::IDLE)
            && within(self.oxygen, FlowFire::OXYGEN)
            && self.shine.is_none_or(|s| within(s, FlowFire::SHINE))
    }
}

impl Flowing {
    /// Lets a fuel burn in it, and leaves aside what is not computed with that.
    pub fn light(&mut self) {
        self.burns = Some(FlowFire::USUAL);
        self.medium = Medium::Air;
        self.fast = false;
        self.in_solid = false;
        self.time = None;
        self.carries = None;
        self.gases = None;
        self.age = false;
        self.people = None;
        if self.heat == FlowHeat::None {
            self.heat = FlowHeat::Carried;
        }
    }

    pub(super) fn burns_soundly(&self) -> bool {
        self.burns.is_none_or(|b| {
            b.is_usable()
                && self.medium == Medium::Air
                && !self.fast
                && !self.in_solid
                && self.time.is_none()
                && self.carries.is_none()
                && self.heat != FlowHeat::None
        })
    }
}
