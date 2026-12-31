// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which commands of the ribbon no study of an analysis has a use for
//! (docs/design/study-kinds.md, "The window"): their buttons are greyed and
//! say which case is missing.

use super::{load_forms, Analysis, Filled, Load, Restraint, Study};

const RESTRAINTS: &[Restraint] = &[
    Restraint::Clamp,
    Restraint::SurfaceSlider,
    Restraint::Directions {
        axes: super::SupportAxes::Part,
        values: [None; 3],
    },
    Restraint::Elastic {
        across: 0.0,
        along: 0.0,
    },
    Restraint::AsInStudy,
];

const OF_ROTOR: &[Restraint] = &[
    Restraint::ShaftBearing {
        stiffness: 0.0,
        damping: 0.0,
        faster: None,
        uneven: None,
    },
    Restraint::Wheel,
];

const HEAT_LOADS: &[Load] = &[
    Load::FixedTemperature(0.0),
    Load::Convection {
        film: 0.0,
        around: 0.0,
        film_over_time: false,
    },
    Load::HeatFlow(0.0),
    Load::Radiation {
        emissivity: 0.0,
        around: 0.0,
        sees: super::Sees::Surroundings,
    },
    Load::HeatSource(0.0),
    Load::FrictionHeat(0.0),
    Load::HeatSymmetry,
    Load::MovingHeat(super::Moving::USUAL),
    Load::Voltage(0.0),
    Load::Current {
        amps: 0.0,
        one_voltage: true,
    },
];

const OF_STRUCTURE: &[Load] = &[
    Load::Pressure(0.0),
    Load::DistributedForce([0.0; 3]),
    Load::Remote {
        force: [0.0; 3],
        moment: [0.0; 3],
        at: None,
        axes: super::PointAxes::Part,
        follows: false,
    },
    Load::Bearing([0.0; 3]),
    Load::Liquid {
        density: 0.0,
        level: 0.0,
        up: [0.0; 3],
    },
    Load::Acceleration([0.0; 3]),
    Load::Rotation {
        speed: 0.0,
        spin_up: 0.0,
        point: [0.0; 3],
        direction: [0.0; 3],
    },
    Load::Temperature(0.0),
];

const OF_FLOW: &[Load] = &[
    Load::Inlet {
        amount: super::Amount::Speed(0.0),
        temperature: 0.0,
        share: 0.0,
        stir: None,
        swirl: 0.0,
    },
    Load::OpenEnd {
        pressure: 0.0,
        temperature: 0.0,
        share: 0.0,
        loss: 0.0,
        even: false,
    },
    Load::MovingWall {
        slides: [0.0; 3],
        turns: 0.0,
        roughness: 0.0,
        slips: false,
    },
    Load::Zone(super::FlowZone::USUAL),
];

impl Analysis {
    /// Why command `id` has nothing to work on in any study: a text key.
    pub fn no_use_for(&self, id: &str) -> Option<&'static str> {
        if let Some(load) = HEAT_LOADS.iter().find(|l| l.command() == id) {
            let taken = self.studies.iter().any(|s| s.takes_load(load));
            let lacks = match load.is_of_heating() {
                true => "err_ana_no_heating",
                false => "err_ana_no_heat",
            };
            return (!taken).then_some(lacks);
        }
        if let Some(load) = OF_FLOW.iter().find(|l| l.command() == id) {
            let taken = self.studies.iter().any(|s| s.takes_load(load));
            return (!taken).then_some("err_ana_no_flow");
        }
        if let Some(form) = load_forms().find(|f| f.command == id) {
            let load = Load::Form(Filled::usual(form));
            let taken = self.studies.iter().any(|s| s.takes_load(&load));
            return (!taken).then_some(form.no_study);
        }
        if let Some(own) = OF_ROTOR.iter().find(|r| r.command() == id) {
            let taken = self.studies.iter().any(|s| s.takes_restraint(own));
            return (!taken).then_some("err_ana_no_rotor");
        }
        let restraint = RESTRAINTS.iter().find(|r| r.command() == id)?;
        let taken = self.studies.iter().any(|s| s.takes_restraint(restraint));
        (!taken).then_some("err_ana_no_held")
    }
}

impl Study {
    /// Can what command `id` makes stand in this study? `None` for a command
    /// that makes no load and no restraint.
    pub fn works_with(&self, id: &str) -> Option<bool> {
        let loads = HEAT_LOADS.iter().chain(OF_FLOW).chain(OF_STRUCTURE);
        if let Some(load) = loads.into_iter().find(|l| l.command() == id) {
            return Some(self.takes_load(load));
        }
        if let Some(form) = load_forms().find(|f| f.command == id) {
            return Some(self.takes_load(&Load::Form(Filled::usual(form))));
        }
        let restraint = (RESTRAINTS.iter().chain(OF_ROTOR)).find(|r| r.command() == id)?;
        Some(self.takes_restraint(restraint))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_study_knows_the_commands_whose_loads_it_takes() {
        let a = Analysis::with_static_case();
        let of_static = &a.studies[0];
        for (id, wanted) in [
            ("ana_pressure", Some(true)),
            ("ana_temperature", Some(true)),
            ("ana_clamp", Some(true)),
            ("ana_convection", Some(false)),
            ("ana_inlet", Some(false)),
            ("ana_shaft_bearing", Some(false)),
            ("ana_electrode_voltage", Some(false)),
            ("ana_compute", None),
        ] {
            assert_eq!(of_static.works_with(id), wanted, "{id}");
        }
    }
}
