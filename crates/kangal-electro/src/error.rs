// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum ElectroError {
    /// A value cannot be used; in words, with the name of what it is of.
    BadValue(String),
    /// The mesh does not fit the model.
    BadMesh(String),
    /// Nothing sets the level of the voltage.
    NoVoltage,
    /// Two conductors touch each other.
    Touching(String, String),
    /// A way for a current that does not close.
    NoWay(String),
    /// The magnetic material did not settle; the change still made, as a part
    /// of the field.
    NotSettled(f64),
    /// The equations need more memory than there is.
    TooLarge,
    Solve(String),
    Stopped,
}

impl fmt::Display for ElectroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElectroError::BadValue(what) => write!(f, "{what} cannot be used"),
            ElectroError::BadMesh(why) => write!(f, "the mesh: {why}"),
            ElectroError::NoVoltage => write!(
                f,
                "nothing sets the level of the voltage: give one conductor a voltage, or let the \
                 room around the bodies be open or grounded"
            ),
            ElectroError::Touching(a, b) => {
                write!(
                    f,
                    "{a} and {b} touch each other but have different voltages"
                )
            }
            ElectroError::NoWay(what) => write!(f, "{what}"),
            ElectroError::NotSettled(change) => write!(
                f,
                "the magnetic material did not settle; the field still changed by {:.2} %",
                100.0 * change
            ),
            ElectroError::TooLarge => {
                write!(f, "the equations need too much memory; use larger elements")
            }
            ElectroError::Solve(why) => write!(f, "solution: {why}"),
            ElectroError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for ElectroError {}

impl From<SolveError> for ElectroError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => ElectroError::Stopped,
            SolveError::TooLarge(_) => ElectroError::TooLarge,
            SolveError::NoConvergence(left) => ElectroError::Solve(format!(
                "the iteration did not converge (an error of {left:.1e} is left)"
            )),
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                ElectroError::Solve("the equations have no single solution".into())
            }
            e => ElectroError::Solve(e.to_string()),
        }
    }
}
