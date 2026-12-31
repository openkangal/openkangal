// SPDX-License-Identifier: AGPL-3.0-or-later
//! The structure a study works on.

use super::{LoadedError, Sector};
use crate::coupling::Model;
use crate::directions::Laws;
use crate::elements::solids;
use crate::{FeError, Material, Problem};
use kangal_field::Mesh;

/// One part or several joined ones. Loads and enforced displacements do not
/// count: the state is given as displacements.
#[derive(Clone, Copy)]
pub enum Subject<'a> {
    One {
        mesh: &'a Mesh,
        problem: &'a Problem,
    },
    /// Joints that can open must not be there: say how they stand by joints
    /// that hold. Always solved by a factor.
    Joined(&'a Model),
    /// A wave with `h` nodal diameters in a wheel, on one sector: two bodies,
    /// both the sector (`Sector` says what they mean), one for 0 and for half
    /// the number of sectors. Always solved by a factor.
    Wave { sector: Sector<'a>, h: usize },
}

impl<'a> Subject<'a> {
    pub(super) fn materials(&self) -> Vec<Material> {
        match self {
            Subject::One { problem, .. } => vec![problem.material],
            Subject::Joined(m) => m.bodies.iter().map(|b| b.problem.material).collect(),
            Subject::Wave { sector, h } => vec![sector.problem.material; sector.copies(*h)],
        }
    }

    /// The elastic laws of the bodies.
    pub(super) fn laws(&self) -> Result<Vec<Laws<'a>>, FeError> {
        match *self {
            Subject::One { mesh, problem } => Ok(vec![problem.laws(mesh)?]),
            Subject::Joined(m) => m.bodies.iter().map(|b| b.problem.laws(&b.mesh)).collect(),
            Subject::Wave { sector, h } => {
                let own = sector.problem.laws(sector.mesh)?;
                Ok(vec![own; sector.copies(h)])
            }
        }
    }

    pub(super) fn meshes(&self) -> Vec<&'a Mesh> {
        match self {
            Subject::One { mesh, .. } => vec![mesh],
            Subject::Joined(m) => m.bodies.iter().map(|b| &b.mesh).collect(),
            Subject::Wave { sector, h } => vec![sector.mesh; sector.copies(*h)],
        }
    }

    /// The motion `u` of the nodes with that of the points they lead.
    pub(super) fn with_points(&self, u: &[f64]) -> Result<Vec<f64>, LoadedError> {
        match self {
            Subject::Joined(model) => Ok(model.with_points(u)?),
            _ => Ok(u.to_vec()),
        }
    }

    pub(super) fn check(&self) -> Result<(), LoadedError> {
        let meshes = self.meshes();
        if meshes.is_empty() {
            return Err(LoadedError::BadInput("there is no body"));
        }
        for mesh in meshes {
            solids(mesh)?;
        }
        match self {
            Subject::Joined(m) if !m.contacts.is_empty() => {
                Err(LoadedError::BadInput("a joint that can open"))
            }
            Subject::Wave { sector, h } => sector.check(*h),
            _ => Ok(()),
        }
    }
}
