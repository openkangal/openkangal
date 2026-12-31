// SPDX-License-Identifier: AGPL-3.0-or-later
//! What both kinds of flow have in common: speeds, pressures, forces and
//! heat of a gas or liquid (docs/design/flow-case.md).

use super::flow_air::{FlowGases, FlowPeople};
use super::flow_carried::{FlowGrains, FlowOverTime};
use super::flow_cells::{FlowBending, FlowClosing, FlowRefine, FlowSection};
use super::flow_choices::{FlowBegins, FlowCells, FlowEnds, FlowHeat, FlowLayers, Swirls};
use super::flow_eddies::{FlowEddies, FlowModel};
use super::flow_fire::FlowFire;
use super::flow_gas::{FlowGas, GasLaw};
use super::flow_ice::FlowIce;
use super::flow_medium::Medium;
use super::flow_onset::FlowOnset;
use super::flow_shear::FlowShear;
use super::flow_shine::FlowShine;
use super::{StudyKind, Toward};
use serde::{Deserialize, Serialize};

fn is_usual<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// The standard atmosphere: at the sea, and from 11 km on, where it no longer
/// cools.
const SEA_PRESSURE: f64 = 101_325.0;
const SEA_KELVIN: f64 = 288.15;
/// K for each metre.
const COOLS: f64 = 0.0065;
const FALLS: f64 = 5.255_88;
const HIGH: f64 = 11_000.0;
const HIGH_PRESSURE: f64 = 22_632.0;
/// Over so many metres the pressure falls to 1/e of it there.
const HIGH_SCALE: f64 = 6_341.62;

/// What both kinds of flow have in common.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flowing {
    pub medium: Medium,
    /// Of own values: its viscosity follows its shear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shear: Option<FlowShear>,
    /// °C: its values are taken there, and a stream has it.
    pub temperature: f64,
    /// The pressure its density is taken at, Pa absolute.
    pub pressure: f64,
    /// Its density follows its pressure: a gas near the speed of sound or beyond.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fast: bool,
    /// With `fast`: by which law, and what its open ends do.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub gas: FlowGas,
    pub swirls: Swirls,
    /// Where it swirls: by which equations.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub eddies: FlowEddies,
    pub heat: FlowHeat,
    /// With heat: the values of a fluid of the library are those at the temperature it
    /// has in each place, its density too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
    /// With heat: what its friction costs warms it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rubs_warm: bool,
    /// With heat: warm walls shine at each other too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shine: Option<FlowShine>,
    /// With heat: it runs through the bodies too.
    pub in_solid: bool,
    /// The way things fall.
    pub down: Toward,
    pub cells: FlowCells,
    /// mm; 0: told by the size of the openings or the bodies.
    pub cell_size: f64,
    /// How often the cells at walls are halved.
    pub at_walls: u32,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub layers: FlowLayers,
    /// Cells across a narrow gap, more than usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub across: Option<u32>,
    /// Smaller cells where faces bend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bending: Option<FlowBending>,
    /// Steady and without a flame: they get smaller where the flow wants it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refine: Option<FlowRefine>,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub section: FlowSection,
    /// In the hollow of bodies: their gaps are closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closing: Option<FlowClosing>,
    /// Rounds at most.
    pub rounds: u32,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub begins: FlowBegins,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub ends: FlowEnds,
    /// Shorter steps from round to round, for a flow that blows up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub short_steps: bool,
    /// Absent: the steady flow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<FlowOverTime>,
    /// It carries a substance that spreads by itself so fast, m²/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carries: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grains: Option<FlowGrains>,
    /// Around bodies: it carries a cloud of cold drops that leaves ice on them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ice: Option<FlowIce>,
    /// A fuel burns in it; only of air in the hollow of bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burns: Option<FlowFire>,
    /// Gases that mix into it; only of air.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gases: Option<FlowGases>,
    /// How long ago what is in each place came in; only in a room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub age: bool,
    /// Who has to feel well in it; only in a room, with heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<FlowPeople>,
}

impl Flowing {
    pub const USUAL: Flowing = Flowing {
        medium: Medium::Air,
        shear: None,
        temperature: 20.0,
        pressure: 101_325.0,
        fast: false,
        gas: FlowGas {
            law: GasLaw::Thin,
            quiet: None,
        },
        swirls: Swirls::Told,
        eddies: FlowEddies {
            model: FlowModel::Usual,
            bends: false,
            corners: false,
            warm_layers: false,
            compared: false,
            onset: FlowOnset::AtOnce,
        },
        heat: FlowHeat::None,
        follows: false,
        rubs_warm: false,
        shine: None,
        in_solid: false,
        down: Toward::NegZ,
        cells: FlowCells::Usual,
        cell_size: 0.0,
        at_walls: 1,
        layers: FlowLayers::Mesh,
        across: None,
        bending: None,
        refine: None,
        section: FlowSection::Whole,
        closing: None,
        rounds: 1500,
        begins: FlowBegins::Rest,
        ends: FlowEnds::Stands,
        short_steps: false,
        time: None,
        carries: None,
        grains: None,
        ice: None,
        burns: None,
        gases: None,
        age: false,
        people: None,
    };
    pub const AT_WALLS: [u32; 2] = [0, 4];
    pub const ROUNDS: [u32; 2] = [10, 20_000];
    pub const ACROSS: [u32; 2] = [2, 40];

    /// How high above the sea the standard atmosphere has this pressure, m; below
    /// the sea negative.
    pub fn above_sea(&self) -> f64 {
        let part = self.pressure / SEA_PRESSURE;
        match self.pressure >= HIGH_PRESSURE {
            true => (1.0 - part.powf(1.0 / FALLS)) * SEA_KELVIN / COOLS,
            false => HIGH + HIGH_SCALE * (HIGH_PRESSURE / self.pressure).ln(),
        }
    }

    /// Takes the pressure and the temperature of the standard atmosphere so many
    /// metres above the sea, up to 20 km (ISO 2533).
    pub fn put_above_sea(&mut self, metres: f64) {
        let warm = (SEA_KELVIN - COOLS * metres).max(SEA_KELVIN - COOLS * HIGH);
        self.temperature = warm - 273.15;
        self.pressure = match metres <= HIGH {
            true => SEA_PRESSURE * (warm / SEA_KELVIN).powf(FALLS),
            false => HIGH_PRESSURE * (-(metres - HIGH) / HIGH_SCALE).exp(),
        };
    }

    pub(super) fn is_usable(&self) -> bool {
        let fluid = match self.medium {
            Medium::Own(f) => f.is_usable(),
            _ => true,
        };
        let within = |v: u32, [least, most]: [u32; 2]| (least..=most).contains(&v);
        fluid
            && self.shear.is_none_or(|s| s.is_usable())
            && self.temperature.is_finite()
            && self.temperature > -273.15
            && self.pressure.is_finite()
            && self.pressure > 0.0
            && self.cell_size.is_finite()
            && self.cell_size >= 0.0
            && within(self.at_walls, Flowing::AT_WALLS)
            && within(self.rounds, Flowing::ROUNDS)
            && self.is_soundly_fast()
            && self.time.is_none_or(|t| t.is_usable())
            && self.carries.is_none_or(|v| v.is_finite() && v > 0.0)
            && self.grains.is_none_or(|g| g.is_usable())
            && self.ice.is_none_or(|i| i.is_usable())
            && self.eddies.is_usable()
            && self.shine.is_none_or(|s| s.is_usable())
            && self.across.is_none_or(|v| within(v, Flowing::ACROSS))
            && self.bending.is_none_or(|b| b.is_usable())
            && self.refine.is_none_or(|r| r.is_usable())
            && self.section.is_usable()
            && self.closing.is_none_or(|c| c.is_usable())
            && self.burns_soundly()
            && self.airs_soundly()
    }

    /// The law of its viscosity over the shear: only of own values.
    pub fn sheared(&self) -> Option<FlowShear> {
        (self.shear).filter(|_| matches!(self.medium, Medium::Own(_)) && !self.fast)
    }

    /// Can its values follow its temperature, and its friction warm it? A gas that is
    /// pressed together or burns has laws of its own for both.
    pub fn takes_warmth(&self) -> bool {
        self.heat != FlowHeat::None && !self.fast && self.burns.is_none()
    }

    /// Do they, and are they known?
    pub fn follows_warmth(&self) -> bool {
        self.follows && self.takes_warmth() && self.medium.in_library().is_some()
    }

    /// Can its cells follow it? Only those of a steady flow without a flame.
    pub fn takes_refining(&self) -> bool {
        self.time.is_none() && self.burns.is_none()
    }

    /// Does heat run through the bodies in it?
    pub fn warms_solid(&self) -> bool {
        self.in_solid && self.heat != FlowHeat::None
    }
}

impl StudyKind {
    /// What a flow has in common with others; none for the other kinds.
    pub fn flowing(mut self) -> Option<Flowing> {
        self.flowing_mut().copied()
    }

    pub fn flowing_mut(&mut self) -> Option<&mut Flowing> {
        match self {
            StudyKind::FlowThrough(p) => Some(&mut p.flow),
            StudyKind::FlowAround(a) => Some(&mut a.flow),
            _ => None,
        }
    }

    /// The same kind with heat between its flow and the bodies, where it can
    /// have it: what it gives others once it is set so.
    pub(super) fn with_warm_walls(mut self) -> StudyKind {
        if let StudyKind::Form(f) = self {
            return StudyKind::Form(f.giving_film());
        }
        if let Some(f) = self.flowing_mut() {
            f.heat = FlowHeat::Carried;
            f.in_solid = true;
        }
        self
    }

    /// Do the materials of the bodies count in it?
    pub fn reads_material(self) -> bool {
        self.flowing().is_none_or(|f| f.warms_solid())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_of_a_height() {
        let mut own = Flowing::USUAL;
        for (metres, kelvin, pressure, density) in [
            (1500.0, 278.40, 84_556.0, 1.058_07),
            (3000.0, 268.65, 70_109.0, 0.909_12),
            (11_000.0, 216.65, 22_632.0, 0.363_92),
        ] {
            own.put_above_sea(metres);
            assert!((own.temperature + 273.15 - kelvin).abs() < 0.01);
            assert!(
                (own.pressure / pressure - 1.0).abs() < 1e-4,
                "{}",
                own.pressure
            );
            let own_density = own.pressure / (287.0529 * (own.temperature + 273.15));
            assert!((own_density / density - 1.0).abs() < 1e-4, "{own_density}");
            assert!(
                (own.above_sea() - metres).abs() < 0.2,
                "{}",
                own.above_sea()
            );
        }
        own.put_above_sea(15_000.0);
        assert!((own.above_sea() - 15_000.0).abs() < 1e-6);
    }
}
