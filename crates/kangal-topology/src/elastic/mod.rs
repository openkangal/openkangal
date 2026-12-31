// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear elasticity on a voxel grid (docs/design/topology-optimisation.md,
//! "The equations").
//!
//! Every voxel is an element with eight nodes. [`Model`] says what holds the
//! body and what loads it, [`Solver`] finds the displacements for given
//! stiffnesses of the voxels and reads stresses and energies from them.
//! [`repeated`] gives the stiffness of a pattern without an end.

mod coarse;
mod cubes;
mod grid;
mod model;
mod modes;
mod multigrid;
mod parity;
mod periodic;
mod real;
mod solve;
mod stencil;
pub mod stiffness;
mod strained;
mod stress;
mod transfer;
mod turning;

#[cfg(test)]
mod elastic_tests;

pub use model::{Force, Hold, Model};
pub(crate) use modes::Modes;
pub use periodic::{repeated, repeated_mix, Even};
pub use solve::{Displacements, Prepared, Solver, Tolerance};
pub use stiffness::Matrix6;
pub use stress::{principal, Stresses};

use std::fmt;

/// Why there is no solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ElasticError {
    /// The numbers of a material make no stiffness.
    Material,
    /// Nothing holds the body.
    NoHold,
    /// The body, or a loose piece of it, can move freely.
    NotHeld,
    /// Nothing loads the body.
    NoForce,
    /// A force acts where there is no material.
    ForceInEmpty,
    /// The iteration came to a halt with this part of the load unbalanced.
    NoConvergence(f64),
    Stopped,
}

impl fmt::Display for ElasticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElasticError::Material => write!(f, "the material has no valid stiffness"),
            ElasticError::NoHold => write!(f, "nothing holds the body"),
            ElasticError::NotHeld => {
                write!(f, "the body, or a loose piece of it, can still move freely")
            }
            ElasticError::NoForce => write!(f, "nothing loads the body"),
            ElasticError::ForceInEmpty => write!(f, "a force acts where there is no material"),
            ElasticError::NoConvergence(left) => write!(
                f,
                "the solution did not settle; {:.1} % of the load is not balanced",
                100.0 * left
            ),
            ElasticError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for ElasticError {}
