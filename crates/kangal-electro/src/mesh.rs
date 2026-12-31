// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh the fields live on, and what is at its outside.

use crate::ElectroError;
use kangal_field::tet::Tet;
use kangal_field::vec3::{cross, dot, norm, sub, V3};
use kangal_field::{ElementType, TET_EDGES};

/// The number of the round side of the room; 0 to 5 are the flat ones.
pub const ROUND: u8 = 6;

/// Tetrahedra of bodies and the room around them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElectroMesh {
    /// mm.
    pub nodes: Vec<V3>,
    /// Positively oriented.
    pub tets: Vec<[u32; 4]>,
    /// What each element belongs to: 0 the room, then the bodies.
    pub region: Vec<u32>,
    pub outer: Vec<OuterFace>,
}

/// A triangle on the outside, anticlockwise seen from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OuterFace {
    pub nodes: [u32; 3],
    /// Flat side -X, +X, -Y, +Y, -Z, +Z, or [`ROUND`].
    pub side: u8,
}

/// What the field does at a flat side of the room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WallEdge {
    /// It runs along the side: a plane of symmetry with equal charges, or
    /// with currents that run across it.
    #[default]
    Along,
    /// It stands on the side: a grounded wall, or a plane of symmetry with
    /// opposite charges or with currents that run along it.
    Across,
}

/// What the field does at the round side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RoundEdge {
    /// It goes on to infinity.
    #[default]
    Open,
    Along,
    Across,
}

/// The room's outside: a ball or, between two flat sides, a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outside {
    /// mm.
    pub radius: f64,
    /// The axes along which the room is round: all three for a ball, two for
    /// a column.
    pub free: [bool; 3],
    pub walls: [WallEdge; 6],
    pub round: RoundEdge,
}

impl Outside {
    pub fn open(radius: f64) -> Outside {
        Outside {
            radius,
            free: [true; 3],
            walls: [WallEdge::Along; 6],
            round: RoundEdge::Open,
        }
    }

    /// How many directions lead out of the room.
    pub(crate) fn dimensions(&self) -> usize {
        self.free.iter().filter(|f| **f).count()
    }
}

impl ElectroMesh {
    pub(crate) fn check(&self, regions: usize) -> Result<(), ElectroError> {
        let bad = |why: &str| Err(ElectroError::BadMesh(why.into()));
        if self.tets.is_empty() || self.region.len() != self.tets.len() {
            return bad("every element needs a region");
        }
        let count = self.nodes.len() as u32;
        if self.tets.iter().flatten().any(|v| *v >= count)
            || self.outer.iter().flat_map(|f| f.nodes).any(|v| v >= count)
        {
            return bad("an element has a node that is not there");
        }
        if self.region.iter().any(|r| *r as usize >= regions) {
            return bad("an element is in a region without a material");
        }
        if (0..self.tets.len()).any(|t| !(self.volume(t) > 0.0)) {
            return bad("an element has no volume");
        }
        Ok(())
    }

    pub fn corners(&self, t: usize) -> [V3; 4] {
        self.tets[t].map(|v| self.nodes[v as usize])
    }

    pub fn volume(&self, t: usize) -> f64 {
        let p = self.corners(t);
        dot(sub(p[1], p[0]), cross(sub(p[2], p[0]), sub(p[3], p[0]))) / 6.0
    }

    pub fn centre(&self, t: usize) -> V3 {
        let p = self.corners(t);
        [0, 1, 2].map(|k| 0.25 * (p[0][k] + p[1][k] + p[2][k] + p[3][k]))
    }

    /// The mean length of the edges of an element.
    pub fn size(&self, t: usize) -> f64 {
        let p = self.corners(t);
        TET_EDGES
            .iter()
            .map(|(a, b)| norm(sub(p[*a], p[*b])))
            .sum::<f64>()
            / 6.0
    }

    /// An element with its functions of first or second order.
    pub(crate) fn element(&self, t: usize, second: bool) -> Tet {
        let p = self.corners(t);
        let mut x = [[0.0; 3]; 10];
        x[..4].copy_from_slice(&p);
        for (k, (a, b)) in TET_EDGES.iter().enumerate() {
            x[4 + k] = [0, 1, 2].map(|i| 0.5 * (p[*a][i] + p[*b][i]));
        }
        Tet {
            ty: if second {
                ElementType::Tet10
            } else {
                ElementType::Tet4
            },
            x,
        }
    }

    /// The nodes of the elements for which `of` holds.
    pub fn nodes_of(&self, of: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut out = vec![false; self.nodes.len()];
        for (t, v) in self.tets.iter().enumerate() {
            if of(t) {
                v.iter().for_each(|v| out[*v as usize] = true);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_element_knows_its_volume_and_its_region() {
        let mesh = ElectroMesh {
            nodes: vec![
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
            tets: vec![[0, 1, 2, 3], [1, 4, 2, 3]],
            region: vec![0, 0],
            outer: Vec::new(),
        };
        assert!((mesh.volume(0) - 1.0 / 6.0).abs() < 1e-15);
        assert!((mesh.volume(1) - 1.0 / 3.0).abs() < 1e-15);
        assert!(mesh.check(1).is_ok() && mesh.check(0).is_err());
    }
}
