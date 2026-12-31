// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fluid that may boil in the circuit: water with its steam, a refrigerant. At a node it
//! is known by its pressure and its heat content; what the network carries about as such a
//! fluid is therefore the state itself.

use kangal_matdata::real::{RealFluid, RealState};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Real {
    /// Its state where it is asked for; of the fluid of a circuit only the name counts.
    pub at: RealState,
}

/// W/(kg/s K): a stream that boils keeps its temperature whatever it takes up.
const WITHOUT_END: f64 = 1e9;

impl Real {
    pub fn new(fluid: RealFluid) -> Real {
        let [least, most] = fluid.pressures();
        Real {
            at: fluid.boiling((least * most).sqrt(), 0.0),
        }
    }

    pub fn fluid(&self) -> RealFluid {
        self.at.fluid
    }

    /// The state at `p` and `t`, which is the own one when they are its own.
    pub(crate) fn seen(&self, p: f64, t: f64) -> RealState {
        match self.at.pressure == p && self.at.temperature == t {
            true => self.at,
            false => self.fluid().at_temperature(p, t),
        }
    }

    pub(crate) fn with(&self, p: f64, enthalpy: f64) -> Real {
        Real {
            at: self.fluid().at_enthalpy(p, enthalpy),
        }
    }

    /// What a kilogram takes up for each kelvin on its way to the temperature `wall`, the
    /// heat of boiling included, J/(kg K).
    pub(crate) fn takes(&self, wall: f64) -> f64 {
        let warmer = wall - self.at.temperature;
        if warmer.abs() < 1e-6 {
            return if self.at.is_wet() {
                WITHOUT_END
            } else {
                self.at.heat
            };
        }
        let there = self.fluid().at_temperature(self.at.pressure, wall);
        ((there.enthalpy - self.at.enthalpy) / warmer).clamp(1.0, WITHOUT_END)
    }

    /// The least and the most heat a kilogram can hold under its pressure, less what it
    /// holds, J/kg.
    pub(crate) fn room(&self) -> [f64; 2] {
        let ends = self.fluid().temperatures();
        ends.map(|t| self.fluid().at_temperature(self.at.pressure, t).enthalpy - self.at.enthalpy)
    }
}
