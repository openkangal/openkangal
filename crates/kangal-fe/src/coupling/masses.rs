// SPDX-License-Identifier: AGPL-3.0-or-later
//! Masses beside those of the elements: of points that follow a face, with
//! their moments of inertia, and spread over nodes. Both are numbers on the
//! diagonal over all freedoms. Design: `docs/design/carried-masses.md`.

use super::assemble::Layout;
use super::error::CouplingError;
use super::model::Model;
use kangal_linsolve::Csr;

/// The added mass at every freedom, in the mass unit that goes with force and
/// length.
#[derive(Clone, Debug, Default)]
pub(crate) struct AddedMass {
    /// Empty when there is none.
    pub at: Vec<f64>,
    /// All of it, once and not for each direction.
    pub total: f64,
}

impl AddedMass {
    pub fn is_empty(&self) -> bool {
        self.at.is_empty()
    }

    /// As a matrix, `factor` times.
    pub fn diagonal(&self, factor: f64) -> Csr {
        let n = self.at.len();
        Csr {
            nrows: n,
            ncols: n,
            indptr: (0..=n).collect(),
            indices: (0..n as u32).collect(),
            vals: self.at.iter().map(|m| factor * m).collect(),
        }
    }
}

/// Of values at all freedoms those that go along X, Y and Z: three per node
/// and three per point, without the rotations of the points.
pub(crate) fn straight(all: &[f64], nodes: usize) -> Vec<f64> {
    let (own, points) = all.split_at((3 * nodes).min(all.len()));
    let mut out = own.to_vec();
    points
        .chunks_exact(6)
        .for_each(|p| out.extend_from_slice(&p[..3]));
    out
}

impl Model {
    /// The masses of its points and those spread over the nodes of its bodies.
    pub(crate) fn added_mass(&self) -> Result<AddedMass, CouplingError> {
        let some = (self.points.iter()).any(|p| p.mass != 0.0 || p.inertia != [0.0; 3])
            || self.bodies.iter().any(|b| !b.lumps.is_empty());
        if !some {
            return Ok(AddedMass::default());
        }
        let layout = Layout::of(self);
        let mut at = vec![0.0; layout.freedoms()];
        let mut total = 0.0;
        let refuse = |name: &str| CouplingError::BadReference(format!("the mass on {name}"));
        let sound = |m: f64| m >= 0.0 && m.is_finite();
        for (b, body) in self.bodies.iter().enumerate() {
            for &(node, mass) in &body.lumps {
                if node as usize >= body.mesh.nodes.len() || !sound(mass) {
                    return Err(refuse(&body.name));
                }
                let first = 3 * (layout.first_node[b] + node as usize);
                at[first..first + 3].iter_mut().for_each(|m| *m += mass);
                total += mass;
            }
        }
        for (i, point) in self.points.iter().enumerate() {
            if !sound(point.mass) || !point.inertia.iter().all(|m| sound(*m)) {
                return Err(refuse(&point.name));
            }
            let first = layout.of_point(i);
            at[first..first + 3].fill(point.mass);
            at[first + 3..first + 6].copy_from_slice(&point.inertia);
            total += point.mass;
        }
        Ok(AddedMass { at, total })
    }
}
