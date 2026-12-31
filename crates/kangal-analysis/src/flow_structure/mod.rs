// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and structure acting on each other (docs/design/flow-structure.md).
//!
//! The flow pushes the bodies it passes, the bodies bend, and the flow finds other walls.
//! [`steady`] seeks the state in which both stand still, [`over_time`] follows both step by
//! step, and [`moving`] follows a flow whose walls are moved as told. `touch.rs` lies between: what
//! the bodies do to the walls, and what the flow does to the nodes of the bodies, by the
//! same weights both ways, so that no force and no work is lost on the way.
//!
//! The bodies bend in proportion to the push, as in a static study: small rotations, elastic.
//! They are in mm, N, MPa, the flow is in SI units.

mod moving;
mod over_time;
mod pulses;
mod pushed;
mod speeds;
mod stands;
mod steady;
mod touch;

pub use moving::{moving, Mover, MoverPoint, Moves, MovingWalls, WallsMoved, Way};
pub use over_time::{over_time, Swung, SwungMoment, SwungPoint};
pub use pulses::{pulses, Beat, Pulses};
pub use pushed::Pushed;
pub use stands::{stands, Looked, Stand, Stood};
pub use steady::{steady, Bent, Round};

use crate::flow::{EndValue, FlowCase, FlowOutcome};
use crate::structure::{Load, Structure};
use crate::{AnalysisError, Meshed};
use glam::DVec3;

/// The bodies with the flow that passes them.
pub struct FlowStructure<'a> {
    /// Its bodies are those of the structure, in the same order; steady.
    pub flow: FlowCase<'a>,
    pub structure: &'a Structure<'a>,
    /// Of each body of the structure.
    pub meshed: Vec<&'a Meshed>,
    /// What else acts on the bodies.
    pub loads: Vec<Load>,
    /// Rounds at most, of flow and structure in turn: in all, or for each step in time.
    pub rounds: usize,
}

impl FlowStructure<'_> {
    fn check(&self) -> Result<(), AnalysisError> {
        let alike = self.flow.bodies.len() == self.structure.bodies.len()
            && self.meshed.len() == self.structure.bodies.len();
        if !alike {
            return Err(AnalysisError::BadInput("not every body has its mesh"));
        }
        if self.rounds == 0 {
            return Err(AnalysisError::BadInput("the rounds"));
        }
        Ok(())
    }
}

/// The flow while the bodies are as stiff as rock, against that when they bend.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Against {
    /// In the order of the ends of the case.
    pub ends: Vec<EndValue>,
    /// On all walls, N.
    pub force: DVec3,
    /// Loss of total pressure from the first opening fluid enters by to the first it leaves
    /// by, Pa, and what passes, m³/s; `None` without such openings.
    pub passes: Option<(f64, f64)>,
}

impl Against {
    fn of(out: &FlowOutcome, passes: Option<(f64, f64)>) -> Against {
        Against {
            ends: out.ends.clone(),
            force: out.force,
            passes,
        }
    }
}

/// How fine the flow around a body that bends has to be at least: so many cells may a wall
/// move in one round before the next try is held back.
const CELLS_A_ROUND: f64 = 4.0;

/// Holds a change of the places back so that none moves farther than `most` at once.
fn held_back(from: &[f64], to: &mut [f64], most: f64) {
    let far = |a: &[f64], b: &[f64]| {
        (a.chunks_exact(3).zip(b.chunks_exact(3)))
            .map(|(a, b)| DVec3::from_slice(a).distance(DVec3::from_slice(b)))
            .fold(0.0, kangal_field::larger)
    };
    let own = far(from, to);
    if own > most {
        let part = most / own;
        to.iter_mut()
            .zip(from)
            .for_each(|(t, f)| *t = f + (*t - f) * part);
    }
}

/// The longest of many ways, three numbers each.
fn longest(all: &[f64]) -> f64 {
    let each = all.chunks_exact(3).map(|u| DVec3::from_slice(u).length());
    kangal_field::largest(each)
}

/// The longest difference between two lists of ways.
fn apart(a: &[f64], b: &[f64]) -> f64 {
    let each: Vec<f64> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    longest(&each)
}
