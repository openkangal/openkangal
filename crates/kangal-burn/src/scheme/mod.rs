// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burning by the many steps it takes, read from the text files in which such schemes are
//! handed on (docs/design/reaction-schemes.md): gases with their heats, steps with their
//! rates. Inside all is in SI units and mol.

mod chain;
mod drives;
mod heats;
mod rates;
mod read;
mod soot;
mod vessel;

pub use chain::{in_a_row, Entering, Vessels, MOST_ROUNDS};
pub use drives::{bent, made_and_taken, Turned};
pub use heats::Species;
pub use rates::{Arrhenius, Back, FallOff, Step, Third, Troe};
pub use read::SchemeError;
pub use soot::{soot_along, Soot, SOOT_DENSITY};
pub use vessel::{Inflow, Keeps, Lot, Moment, Run};

use crate::gas::Gas;
use crate::{BurnError, Mixture};

/// So many gases are followed at most.
pub const MOST_GASES: usize = 400;

/// Gases and the steps in which they turn into each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    /// The elements and their masses, kg/mol.
    pub elements: Vec<(String, f64)>,
    pub gases: Vec<Species>,
    pub steps: Vec<Step>,
    /// What of the text was passed over, in words.
    pub remarks: Vec<String>,
}

impl Scheme {
    /// Reads `text`; `heats` is that of a second file with the heats of the gases, or empty.
    pub fn read(text: &str, heats: &str) -> Result<Scheme, SchemeError> {
        read::read(text, heats)
    }

    /// The place of the gas of this name.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.gases
            .iter()
            .position(|g| g.name.eq_ignore_ascii_case(name))
    }

    /// The temperatures all heats hold for, K.
    pub fn band(&self) -> [f64; 2] {
        let low = self.gases.iter().map(|g| g.lowest);
        let high = self.gases.iter().map(|g| g.highest);
        [
            low.fold(0.0, kangal_field::larger),
            high.fold(f64::MAX, f64::min),
        ]
    }

    /// A kilogram of `mixture` at `t`. Argon counts as nitrogen where the scheme does not
    /// have it.
    pub fn lot(&self, mixture: &Mixture, t: f64) -> Result<Lot, BurnError> {
        let mut mol = vec![0.0; self.gases.len()];
        for (g, n) in mixture.parts() {
            let own = self.find(g.name());
            let own = own.or_else(|| self.find("N2").filter(|_| g == Gas::Argon));
            mol[own.ok_or(BurnError::NotInScheme(g.name()))?] += n;
        }
        Ok(self.kilogram(mol, t))
    }

    /// The same from what of `mixture` the scheme knows: where a vessel that burns begins.
    pub fn guess(&self, mixture: &Mixture, t: f64) -> Lot {
        let mut mol = vec![0.0; self.gases.len()];
        for (g, n) in mixture.parts() {
            if let Some(i) = self.find(g.name()) {
                mol[i] += n;
            }
        }
        self.kilogram(mol, t)
    }

    fn kilogram(&self, mut mol: Vec<f64>, temperature: f64) -> Lot {
        let mass: f64 = (mol.iter().zip(&self.gases)).map(|(n, g)| n * g.mass).sum();
        mol.iter_mut().for_each(|n| *n /= mass);
        Lot { mol, temperature }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
