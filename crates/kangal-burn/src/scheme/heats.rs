// SPDX-License-Identifier: AGPL-3.0-or-later
//! The heats of a gas of a scheme: seven numbers below and seven above a temperature, as for
//! the gases of the program ([`crate::Gas`]), but each with a band of its own.

use crate::gas::R;

#[derive(Clone, Debug, PartialEq)]
pub struct Species {
    pub name: String,
    /// By the elements of the scheme.
    pub atoms: Vec<f64>,
    /// kg/mol
    pub mass: f64,
    /// The band the numbers hold for, and where the two sets of them meet, K.
    pub lowest: f64,
    pub meet: f64,
    pub highest: f64,
    pub cold: [f64; 7],
    pub hot: [f64; 7],
}

impl Species {
    fn numbers(&self, t: f64) -> &[f64; 7] {
        match t < self.meet {
            true => &self.cold,
            false => &self.hot,
        }
    }

    /// At constant pressure, J/(mol K).
    pub fn heat_capacity(&self, t: f64) -> f64 {
        let a = self.numbers(t);
        R * (a[0] + t * (a[1] + t * (a[2] + t * (a[3] + t * a[4]))))
    }

    /// With the heat that made it from its elements, J/mol.
    pub fn enthalpy(&self, t: f64) -> f64 {
        let a = self.numbers(t);
        let warm =
            t * (a[0] + t * (a[1] / 2.0 + t * (a[2] / 3.0 + t * (a[3] / 4.0 + t * a[4] / 5.0))));
        R * (a[5] + warm)
    }

    /// Enthalpy less temperature times entropy at 1 atm, over R T.
    pub(super) fn free(&self, t: f64) -> f64 {
        let a = self.numbers(t);
        let enthalpy = a[0]
            + t * (a[1] / 2.0 + t * (a[2] / 3.0 + t * (a[3] / 4.0 + t * a[4] / 5.0)))
            + a[5] / t;
        let entropy = a[0] * t.ln()
            + t * (a[1] + t * (a[2] / 2.0 + t * (a[3] / 3.0 + t * a[4] / 4.0)))
            + a[6];
        enthalpy - entropy
    }
}
