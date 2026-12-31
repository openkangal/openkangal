// SPDX-License-Identifier: AGPL-3.0-or-later
//! Melts and other thick liquids by formula (docs/design/dies.md): what a die
//! loses, how outlets of one room share the flow, what a screw carries and a
//! drawn thread pulls, and how thin a sheet gets that is blown into a mould.
//! Millimetres, newtons, megapascals and seconds; viscosities in MPa·s.
//!
//! The liquid follows its shear by a law of [`Shear`], in these units. It
//! sticks to the walls, runs slowly and remembers nothing of its stretching;
//! what it loses where a channel begins is not in the formulas.

mod bore;
mod curve;
mod root;
mod screw;
mod section;
mod share;
mod sheet;
mod thread;

pub use bore::{Bore, Loss};
pub use curve::{fit, true_rates, Fit};
pub use kangal_flow::Shear;
pub use screw::Screw;
pub use share::{share, Channel, Shares};
pub use sheet::{Balloon, Laid, Mould};
pub use thread::{Thread, SWINGS};

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DieError {
    /// A value that cannot be, by its name.
    Value(&'static str),
    /// The rounds of a section or a pressure did not come to rest.
    Unsettled(&'static str),
}

impl fmt::Display for DieError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DieError::Value(what) => write!(f, "{what} cannot be used"),
            DieError::Unsettled(what) => write!(f, "{what} was not found"),
        }
    }
}

impl std::error::Error for DieError {}

fn positive(v: f64, what: &'static str) -> Result<f64, DieError> {
    match v > 0.0 && v.is_finite() {
        true => Ok(v),
        false => Err(DieError::Value(what)),
    }
}
