// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result.

use kangal_linsolve::SolveError;
use kangal_volmesh::flat::FlatMeshError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum MachineError {
    /// What was drawn or typed cannot be computed; in words.
    Refused(String),
    /// The section could not be meshed; in words.
    Mesh(String),
    /// Two of the outlines lie on each other, by number.
    Overlap([usize; 2]),
    /// The iron did not settle; the part of the sources still left.
    NotSettled(f64),
    Solve(String),
    Stopped,
}

impl MachineError {
    pub(crate) fn refuse<T>(why: impl Into<String>) -> Result<T, MachineError> {
        Err(MachineError::Refused(why.into()))
    }
}

impl fmt::Display for MachineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MachineError::Refused(why) => write!(f, "{why}"),
            MachineError::Mesh(why) => write!(f, "the mesh of the section: {why}"),
            MachineError::Overlap(_) => write!(f, "two bodies overlap in the section"),
            MachineError::NotSettled(left) => write!(
                f,
                "the iron did not settle; {left:.1e} of the sources is left over"
            ),
            MachineError::Solve(why) => write!(f, "solution: {why}"),
            MachineError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for MachineError {}

impl From<FlatMeshError> for MachineError {
    fn from(e: FlatMeshError) -> Self {
        match e {
            FlatMeshError::Failed(why) => MachineError::Mesh(why),
            FlatMeshError::Overlap(pair) => MachineError::Overlap(pair),
        }
    }
}

impl From<SolveError> for MachineError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => MachineError::Stopped,
            SolveError::TooLarge(_) => MachineError::Solve(
                "the equations need too much memory; use larger elements".into(),
            ),
            e => MachineError::Solve(format!("{e:?}")),
        }
    }
}

impl From<kangal_electro::ElectroError> for MachineError {
    fn from(e: kangal_electro::ElectroError) -> Self {
        MachineError::Refused(e.to_string())
    }
}
