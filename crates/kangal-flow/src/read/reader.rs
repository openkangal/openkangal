// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values between the middles of the cells.

use super::near::Near;
use crate::Mesh;
use glam::DVec3;

/// Finds the fluid cells around any place.
pub struct Reader<'a> {
    mesh: &'a Mesh,
    near: Near,
}

/// The cells a value at one place is the mean of, the nearest first, with their
/// weights, which add up to one.
#[derive(Clone, Debug, PartialEq)]
pub struct Around(pub(crate) Vec<(u32, f64)>);

impl Reader<'_> {
    pub fn new(mesh: &Mesh) -> Reader<'_> {
        Reader {
            near: Near::new(mesh.centre[..mesh.fluid].to_vec()),
            mesh,
        }
    }

    /// The nearest fluid cell: its middle and about how long its sides are.
    pub fn cell(&self, p: DVec3) -> Option<(DVec3, f64)> {
        let i = self.near.nearest(p)? as usize;
        Some((
            self.mesh.centre[i],
            self.mesh.flat.long(i, self.mesh.volume[i]),
        ))
    }

    pub fn around(&self, p: DVec3) -> Around {
        Around(self.near.weights(p))
    }
}

impl Around {
    /// The mean of a value by cell.
    pub fn number(&self, of: &[f64]) -> f64 {
        self.0.iter().map(|(i, w)| w * of[*i as usize]).sum()
    }

    pub fn vector(&self, of: &[DVec3]) -> DVec3 {
        self.0.iter().map(|(i, w)| of[*i as usize] * *w).sum()
    }
}
