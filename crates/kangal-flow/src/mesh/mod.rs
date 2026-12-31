// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cells as the solver sees them: volumes with any number of flat faces.
//! Nothing here says how the cells were made.

mod blocks;
mod brought;
mod check;
mod flat;
mod sector;

pub use blocks::blocks;
pub use brought::{Beyond, Brought, BroughtFace, Unfit};
pub use flat::Flat;

use crate::Place;
use glam::{DMat3, DVec3};

/// Cells of fluid, and of solid when its heat is computed too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// m³. The cells of the fluid come first.
    pub volume: Vec<f64>,
    pub centre: Vec<DVec3>,
    /// Number of cells with fluid.
    pub fluid: usize,
    /// Between two cells of fluid.
    pub faces: Vec<Face>,
    /// Where the fluid ends.
    pub bounds: Vec<Bound>,
    /// Between two cells of solid.
    pub solid_faces: Vec<Face>,
    /// Where the solid ends.
    pub solid_bounds: Vec<Bound>,
    /// Where fluid and solid touch: a place in `bounds` and the one in
    /// `solid_bounds` that is its other side.
    pub contacts: Vec<(u32, u32)>,
    /// For a part of a wheel that repeats around the axis.
    pub sector: Option<Sector>,
    /// The flat cells along the walls.
    pub flat: Flat,
}

/// How the two sides of a sector meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sector {
    /// The faces between cells from this one on lead across the sides. They, and
    /// the way from their second cell, are given where the first cell is.
    pub first: usize,
    /// Turns what stands beside the second cell to where the first cell sees it.
    pub turn: DMat3,
    /// A point of the axis it turns about.
    pub about: DVec3,
}

/// A flat face between two cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub from: u32,
    pub to: u32,
    /// Square to the face, towards `to`, as long as the area.
    pub area: DVec3,
    /// From the centre of `from` to the centre of the face.
    pub start: DVec3,
    /// From the centre of `to` to the centre of the face. Where the flow
    /// repeats this is on the far side.
    pub end: DVec3,
}

impl Face {
    /// From one centre to the other.
    pub fn step(&self) -> DVec3 {
        self.start - self.end
    }
}

/// A flat piece of the boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    pub cell: u32,
    pub place: Place,
    /// Square to the piece, out of the cell, as long as the area.
    pub area: DVec3,
    /// From the centre of the cell to the centre of the piece.
    pub offset: DVec3,
}

impl Mesh {
    pub fn cells(&self) -> usize {
        self.volume.len()
    }

    /// The centre of a piece of the boundary of the fluid.
    pub fn bound_centre(&self, b: &Bound) -> DVec3 {
        self.centre[b.cell as usize] + b.offset
    }

    /// The places the fluid touches, each once, in order.
    pub fn places(&self) -> Vec<Place> {
        let mut out: Vec<Place> = self.bounds.iter().map(|b| b.place).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
#[path = "../mesh_tests.rs"]
mod tests;
