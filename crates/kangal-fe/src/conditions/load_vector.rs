// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nodal forces of a load, and their resultant. Design:
//! `docs/design/fe-conditions.md`.
//!
//! The shape functions add up to one and reproduce the position, so the
//! sums over the nodes are exactly the resultant of the load itself.

use super::vector::{add, cross, dot, finite, norm, scale, sub, V3};
use super::ConditionError;
use crate::{FeError, Load};
use kangal_field::Mesh;

/// Nodal forces, three per node in the axes of the part, in N.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadVector {
    values: Vec<f64>,
}

impl LoadVector {
    pub fn zero(mesh: &Mesh) -> Self {
        LoadVector {
            values: vec![0.0; 3 * mesh.nodes.len()],
        }
    }

    /// The nodal forces `values`, three per node of `mesh`.
    pub fn of(mesh: &Mesh, values: Vec<f64>) -> Result<Self, ConditionError> {
        if values.len() != 3 * mesh.nodes.len() {
            return Err(ConditionError::WrongLength {
                expected: 3 * mesh.nodes.len(),
                got: values.len(),
            });
        }
        LoadVector { values }.checked("a nodal force")
    }

    pub(crate) fn from_values(values: Vec<f64>) -> Self {
        LoadVector { values }
    }

    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Adds `factor` times `other`, a load on the same mesh.
    pub fn add(&mut self, other: &LoadVector, factor: f64) -> Result<(), ConditionError> {
        if other.values.len() != self.values.len() {
            return Err(ConditionError::WrongLength {
                expected: self.values.len(),
                got: other.values.len(),
            });
        }
        for (a, b) in self.values.iter_mut().zip(&other.values) {
            *a += factor * b;
        }
        Ok(())
    }

    /// Adds `force` at `node`, which must be in the mesh.
    pub(crate) fn push(&mut self, node: u32, force: V3) {
        let at = 3 * node as usize;
        for (a, b) in self.values[at..at + 3].iter_mut().zip(force) {
            *a += b;
        }
    }

    /// The vector, or a refusal when a value of `what` made it not finite.
    pub(crate) fn checked(self, what: &'static str) -> Result<Self, ConditionError> {
        if self.values.iter().all(|x| x.is_finite()) {
            Ok(self)
        } else {
            Err(ConditionError::BadValue(what))
        }
    }

    /// The force and moment about `about` of the whole vector.
    pub fn resultant(&self, mesh: &Mesh, about: [f64; 3]) -> Result<Resultant, ConditionError> {
        if self.values.len() != 3 * mesh.nodes.len() || !finite(about) {
            return Err(FeError::BadReference.into());
        }
        let mut out = Resultant {
            force: [0.0; 3],
            moment: [0.0; 3],
            about,
        };
        for (p, f) in mesh.nodes.iter().zip(self.values.chunks_exact(3)) {
            let f = [f[0], f[1], f[2]];
            out.force = add(out.force, f);
            out.moment = add(out.moment, cross(sub(*p, about), f));
        }
        Ok(out)
    }

    /// The same forces as nodal loads of a [`crate::Problem`].
    pub fn to_loads(&self) -> Vec<Load> {
        (0u32..)
            .zip(self.values.chunks_exact(3))
            .map(|(node, f)| (node, [f[0], f[1], f[2]]))
            .filter(|(_, f)| *f != [0.0; 3])
            .map(|(node, force)| Load::Nodal { node, force })
            .collect()
    }

    /// The sum of the lengths of the nodal forces: the scale of a balance.
    pub fn magnitude(&self) -> f64 {
        self.values
            .chunks_exact(3)
            .map(|f| norm([f[0], f[1], f[2]]))
            .sum()
    }
}

/// A force in N and the moment in N·mm about a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resultant {
    pub force: [f64; 3],
    pub moment: [f64; 3],
    pub about: [f64; 3],
}

impl Resultant {
    /// The same resultant about another point.
    pub fn at(&self, about: [f64; 3]) -> Resultant {
        Resultant {
            force: self.force,
            moment: add(self.moment, cross(sub(self.about, about), self.force)),
            about,
        }
    }

    /// The point nearest to `about` on the line where the force alone acts
    /// (what is left there is a moment along the force): where an arrow
    /// belongs. `None` without a force.
    pub fn line_of_action(&self) -> Option<[f64; 3]> {
        let f2 = dot(self.force, self.force);
        (f2 > 0.0).then(|| add(self.about, scale(cross(self.force, self.moment), 1.0 / f2)))
    }
}
