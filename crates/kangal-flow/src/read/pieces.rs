// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces of each wall by their place.

use super::near::Near;
use crate::{Mesh, Place};
use glam::DVec3;
use std::collections::BTreeMap;

/// Finds pieces of the walls of a mesh by a place, wall by wall: two sides of a thin plate are not
/// taken for each other.
pub struct WallPieces {
    /// By wall: its pieces, and their numbers in `Mesh::bounds`.
    of: BTreeMap<u32, (Near, Vec<u32>)>,
}

impl std::fmt::Debug for WallPieces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WallPieces of {} walls", self.of.len())
    }
}

impl WallPieces {
    pub fn new(mesh: &Mesh) -> WallPieces {
        let mut own: BTreeMap<u32, (Vec<DVec3>, Vec<u32>)> = BTreeMap::new();
        for (i, b) in mesh.bounds.iter().enumerate() {
            if let Place::Wall(w) = b.place {
                let (points, numbers) = own.entry(w).or_default();
                points.push(mesh.bound_centre(b));
                numbers.push(i as u32);
            }
        }
        WallPieces {
            of: (own.into_iter())
                .map(|(w, (points, numbers))| (w, (Near::new(points), numbers)))
                .collect(),
        }
    }

    /// A mean over the nearest pieces of the wall; 0 for a wall without any.
    pub fn mean(&self, wall: u32, p: DVec3, values: &[f64]) -> f64 {
        let Some((near, numbers)) = self.of.get(&wall) else {
            return 0.0;
        };
        let all = near.weights(p).into_iter();
        all.map(|(k, part)| values[numbers[k as usize] as usize] * part)
            .sum()
    }
}
