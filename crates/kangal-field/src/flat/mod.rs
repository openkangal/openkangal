// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a slice: a cut through a long body, or half the section of a
//! body that is round about an axis. The engines of strength and heat compute
//! on it. Design: `docs/design/slices.md`.
//!
//! A slice lies in the plane of `x` and `y`. Of a round body `x` is the
//! distance from the axis and `y` the place along it, so its mesh lies at
//! `x >= 0`.

mod fault;
pub mod generate;
mod mesh;
#[cfg(test)]
mod tests;
mod triangle;

pub use fault::FlatFault;
pub use mesh::FlatMesh;
pub use triangle::{side_place, SidePoint, Triangle, TrianglePoint, SIDE_NODES};

pub type P2 = [f64; 2];

/// How far a slice reaches across its plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Extent {
    /// The thickness of each body.
    Thick(Vec<f64>),
    /// All the way round the axis.
    Round,
}

impl Extent {
    /// The volume that belongs to a unit of area at `x` in `body`, or the area
    /// that belongs to a unit of length.
    pub fn depth(&self, body: usize, x: f64) -> f64 {
        match self {
            Extent::Thick(all) => all[body],
            Extent::Round => std::f64::consts::TAU * x,
        }
    }

    pub fn is_round(&self) -> bool {
        *self == Extent::Round
    }
}
