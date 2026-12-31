// SPDX-License-Identifier: AGPL-3.0-or-later
//! The air of a room (docs/design/air-of-rooms.md): the gases that mix into it, how old it
//! is, and who has to feel well in it.

use super::{FlowHeat, Flowing, Medium};
use serde::{Deserialize, Serialize};

/// A gas beside the air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CarriedGas {
    #[default]
    None,
    /// As vapour. It settles on walls colder than its dew point.
    Water,
    CarbonDioxide,
    CarbonMonoxide,
    Methane,
    Propane,
    Hydrogen,
    Helium,
    Ammonia,
    Oxygen,
    Argon,
}

impl CarriedGas {
    pub const ALL: [CarriedGas; 11] = [
        CarriedGas::None,
        CarriedGas::Water,
        CarriedGas::CarbonDioxide,
        CarriedGas::CarbonMonoxide,
        CarriedGas::Methane,
        CarriedGas::Propane,
        CarriedGas::Hydrogen,
        CarriedGas::Helium,
        CarriedGas::Ammonia,
        CarriedGas::Oxygen,
        CarriedGas::Argon,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_air_gas_none",
        "ana_air_gas_water",
        "ana_air_gas_carbon_dioxide",
        "ana_air_gas_carbon_monoxide",
        "ana_fuel_methane",
        "ana_fuel_propane",
        "ana_fuel_hydrogen",
        "ana_air_gas_helium",
        "ana_air_gas_ammonia",
        "ana_air_gas_oxygen",
        "ana_air_gas_argon",
    ];

    /// kg/kmol; none of nothing.
    pub fn molar(self) -> Option<f64> {
        Some(match self {
            CarriedGas::None => return None,
            CarriedGas::Water => 18.015,
            CarriedGas::CarbonDioxide => 44.009,
            CarriedGas::CarbonMonoxide => 28.010,
            CarriedGas::Methane => 16.043,
            CarriedGas::Propane => 44.097,
            CarriedGas::Hydrogen => 2.016,
            CarriedGas::Helium => 4.0026,
            CarriedGas::Ammonia => 17.031,
            CarriedGas::Oxygen => 31.998,
            CarriedGas::Argon => 39.948,
        })
    }

    /// How fast it spreads in air by itself, m²/s, at `kelvin` and `pressure`, Pa: from
    /// measured values at 20 °C and 1 bar (tables of physics), which grow with the
    /// temperature to 1.75 and fall with the pressure (Fuller, Schettler & Giddings 1966).
    pub fn spreads(self, kelvin: f64, pressure: f64) -> Option<f64> {
        let at_20 = match self {
            CarriedGas::None => return None,
            CarriedGas::Water => 24.2e-6,
            CarriedGas::CarbonDioxide => 16.0e-6,
            CarriedGas::CarbonMonoxide => 20.8e-6,
            CarriedGas::Methane => 21.0e-6,
            CarriedGas::Propane => 11.5e-6,
            CarriedGas::Hydrogen => 75.6e-6,
            CarriedGas::Helium => 65.8e-6,
            CarriedGas::Ammonia => 22.7e-6,
            CarriedGas::Oxygen => 20.3e-6,
            CarriedGas::Argon => 18.9e-6,
        };
        Some(at_20 * (kelvin / 293.15).powf(1.75) * 101_325.0 / pressure)
    }
}

/// The gases that mix into the air of a flow. What enters says how much of each.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowGases {
    pub kinds: [CarriedGas; 3],
    /// The mixture is as heavy as it is, and rises or falls so.
    pub weighs: bool,
}

impl FlowGases {
    pub const USUAL: FlowGases = FlowGases {
        kinds: [CarriedGas::Water, CarriedGas::None, CarriedGas::None],
        weighs: true,
    };

    /// Those that are any, each with its place in the list.
    pub fn used(self) -> impl Iterator<Item = (usize, CarriedGas)> {
        let all = self.kinds.into_iter().enumerate();
        all.filter(|g| g.1 != CarriedGas::None)
    }

    /// The place in the list of the vapour of water.
    pub fn water(self) -> Option<usize> {
        self.kinds.iter().position(|g| *g == CarriedGas::Water)
    }

    /// The same with those that are any first.
    fn packed(self) -> FlowGases {
        let mut kinds = [CarriedGas::None; 3];
        for (to, (_, kind)) in kinds.iter_mut().zip(self.used()) {
            *to = kind;
        }
        FlowGases { kinds, ..self }
    }

    /// There is one, none twice, and no gap before one.
    fn is_usable(self) -> bool {
        let twice = |(i, g): (usize, CarriedGas)| self.used().any(|(j, o)| j != i && o == g);
        self.used().next().is_some() && !self.used().any(twice) && self == self.packed()
    }
}

/// Which numbers tell how many a draught troubles; two sets are in print.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowDraught {
    #[default]
    Usual,
    Older,
}

impl FlowDraught {
    pub const ALL: [FlowDraught; 2] = [FlowDraught::Usual, FlowDraught::Older];
    pub const KEYS: &'static [&'static str] = &["ana_draught_usual", "ana_draught_older"];
}

/// The people in a room.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowPeople {
    /// What a body makes of heat, met (58.15 W/m²), and what of it goes into outward work.
    pub met: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub work: f64,
    /// Of the clothes, clo (0.155 m² K/W).
    pub clo: f64,
    /// Relative, 0 to 1. Where vapour mixes into the air it is that instead.
    pub humidity: f64,
    #[serde(default, skip_serializing_if = "is_usual_draught")]
    pub draught: FlowDraught,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_usual_draught(v: &FlowDraught) -> bool {
    *v == FlowDraught::Usual
}

impl FlowPeople {
    /// Office work in light winter clothes.
    pub const USUAL: FlowPeople = FlowPeople {
        met: 1.2,
        work: 0.0,
        clo: 1.0,
        humidity: 0.5,
        draught: FlowDraught::Usual,
    };
    pub const MET: [f64; 2] = [0.8, 4.0];
    pub const CLO: [f64; 2] = [0.0, 2.0];

    fn is_usable(&self) -> bool {
        let within = |v: f64, [least, most]: [f64; 2]| (least..=most).contains(&v);
        within(self.met, FlowPeople::MET)
            && within(self.clo, FlowPeople::CLO)
            && within(self.humidity, [0.0, 1.0])
            && self.work >= 0.0
            && self.work < self.met
    }
}

impl Flowing {
    /// Is it air that gases can mix into, and that people can breathe?
    pub fn is_room_air(&self) -> bool {
        self.medium == Medium::Air && !self.fast && self.burns.is_none()
    }

    /// Is anything asked of its air?
    pub fn asks_air(&self) -> bool {
        self.gases.is_some() || self.age || self.people.is_some()
    }

    /// Leaves aside what its air cannot be asked for any more.
    pub fn settle_air(&mut self) {
        let known = self.is_room_air();
        let slow = !self.fast && self.burns.is_none();
        self.gases = self.gases.filter(|_| known).map(FlowGases::packed);
        self.people = (self.people).filter(|_| known && self.heat != FlowHeat::None);
        self.age &= slow;
    }

    pub(super) fn airs_soundly(&self) -> bool {
        let slow = !self.fast && self.burns.is_none();
        self.gases
            .is_none_or(|g| g.is_usable() && self.is_room_air())
            && (self.people)
                .is_none_or(|p| p.is_usable() && self.is_room_air() && self.heat != FlowHeat::None)
            && (!self.age || slow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gas_is_named_once() {
        let mut g = FlowGases::USUAL;
        assert!(g.is_usable() && g.water() == Some(0));
        g.kinds[2] = CarriedGas::Water;
        assert!(!g.is_usable());
        g.kinds = [CarriedGas::None, CarriedGas::Water, CarriedGas::None];
        assert!(!g.is_usable() && g.packed().is_usable());
        g.kinds = [CarriedGas::None; 3];
        assert!(!g.is_usable());
    }

    /// Carbon dioxide at 0 °C: tables give 13.8 mm²/s.
    #[test]
    fn a_gas_spreads_slower_in_cold_air() {
        let own = CarriedGas::CarbonDioxide
            .spreads(273.15, 101_325.0)
            .unwrap();
        assert!((own / 13.8e-6 - 1.0).abs() < 0.04, "{own}");
        assert_eq!(CarriedGas::KEYS.len(), CarriedGas::ALL.len());
        assert!(CarriedGas::ALL
            .iter()
            .all(|g| g.molar().is_some() == (*g != CarriedGas::None)));
    }

    #[test]
    fn what_the_air_cannot_be_asked_for_goes() {
        let mut own = Flowing {
            gases: Some(FlowGases::USUAL),
            people: Some(FlowPeople::USUAL),
            heat: FlowHeat::Rising,
            age: true,
            ..Flowing::USUAL
        };
        assert!(own.airs_soundly());
        own.heat = FlowHeat::None;
        assert!(!own.airs_soundly());
        own.settle_air();
        assert!(own.people.is_none() && own.gases.is_some() && own.age);
        own.medium = Medium::Water;
        own.settle_air();
        assert!(own.gases.is_none() && own.age && own.airs_soundly());
        own.light();
        assert!(!own.age && own.airs_soundly());
    }
}
