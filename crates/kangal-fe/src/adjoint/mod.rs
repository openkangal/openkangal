// SPDX-License-Identifier: AGPL-3.0-or-later
//! How results of a linear static case change with the shape
//! (docs/design/adjoint.md, "Static").
//!
//! The discrete equations are followed as they are: `K(x) u = f(x)` with the
//! nodes at `x`. For a result `J(u, x)` the adjoint `w` solves `K w = dJ/du`,
//! 0 where the displacement is given, and
//! `dJ/dx = (partial J)/(partial x) + (partial)/(partial x) w·(f - K u)`
//! with `u` and `w` held. [`by_place`] is the last term, [`smooth_stress`]
//! the first two for the largest stress, and [`on_skin`] brings what the
//! nodes say to the faces of the part.

mod acting;
#[cfg(test)]
mod axes_tests;
mod carry;
mod domain;
mod faces;
mod joined;
mod pressed;
mod round;
mod stress;
#[cfg(test)]
mod tests;
mod to_faces;
mod tone;

pub use acting::{Acting, BodyField, FaceLoad, Push, Warming};
pub use carry::{least_volume_kept, left_free, moved_mesh};
pub use domain::{by_warming, forces_of};
pub use joined::along_joints;
pub use pressed::{load_factor, PressedShape};
pub use round::Round;
pub use stress::{smooth_stress, SmoothStress, Within};
pub use to_faces::{on_corners, on_skin, Corner, FaceSides};
pub use tone::frequency;

use crate::conditions::ConditionError;
use kangal_field::Mesh;

/// Which terms [`by_place`] follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terms {
    /// `w · (f - K u)`, the warming among the loads.
    Balance,
    /// `w · f` of the forces alone, without the warming.
    Work,
}

/// A state of a mesh of one material, along axes of its own or not. Where the
/// elements share their change of volume the stiffness must be the same in all
/// directions.
#[derive(Clone, Copy)]
pub struct State<'a> {
    pub mesh: &'a Mesh,
    /// Stress for a unit strain, MPa.
    pub elastic: &'a [[f64; 6]; 6],
    /// The stiffness by element, when the axes of the material go round a
    /// line; it stands in the place of `elastic`.
    pub round: Option<&'a Round>,
    pub acting: &'a Acting,
    /// Three per node, mm.
    pub displacement: &'a [f64],
}

impl State<'_> {
    /// Stress for a unit strain in element `e`.
    fn elastic_of(&self, e: usize) -> &[[f64; 6]; 6] {
        self.round.map_or(self.elastic, |r| &r.stiffness[e])
    }

    fn check(&self, w: &[f64]) -> Result<(), ConditionError> {
        let expected = 3 * self.mesh.nodes.len();
        for got in [self.displacement.len(), w.len()] {
            if got != expected {
                return Err(ConditionError::WrongLength { expected, got });
            }
        }
        if let Some(round) = self.round {
            let expected = self.mesh.blocks.first().map_or(0, |b| b.len());
            let got = round.stiffness.len();
            if got != expected {
                return Err(ConditionError::WrongLength { expected, got });
            }
        }
        self.acting.warming.check(self.mesh)
    }
}

/// How `terms` change when each node moves, with the displacements of `state`
/// and `w` (three per node) held: three numbers per node.
pub fn by_place(
    state: &State,
    w: &[f64],
    terms: Terms,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<[f64; 3]>, ConditionError> {
    state.check(w)?;
    let mut out = vec![[0.0; 3]; state.mesh.nodes.len()];
    domain::add(state, w, terms, &mut out, stopped)?;
    faces::add(state, w, &mut out)?;
    Ok(out)
}
