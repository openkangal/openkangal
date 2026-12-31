// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a case is computed: whether it swirls, and how fine its cells are.

use crate::flow::closes::{Bending, Closes};
use crate::flow::follow::Follows;
use crate::flow::section::Section;
use crate::structure::BodyFace;
use kangal_flow::Finer;

/// Does the flow swirl?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stirred {
    /// Told by the Reynolds number.
    #[default]
    Told,
    Never,
    Always,
    /// It has no friction at all: walls let it slide by.
    Frictionless,
}

/// How fine the cells are.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    /// mm, away from the walls; absent: from the size of the passages or the
    /// bodies.
    pub size: Option<f64>,
    /// How many times finer than usual, when no size is given.
    pub finer: f64,
    /// How often cells at walls are halved.
    pub at_walls: u32,
    /// The most there may be.
    pub most: usize,
    /// No larger than this at these faces, mm.
    pub on_faces: Vec<(BodyFace, f64)>,
    /// No larger than a size in these places, all in mm.
    pub within: Vec<Finer>,
    /// Flat cells along walls.
    pub flat: Option<FlatCells>,
    /// Cells across a narrow gap; absent: six, with cells halved once more for it.
    pub in_gaps: Option<u32>,
    /// Smaller cells where faces bend.
    pub bends: Option<Bending>,
    /// They follow the solution.
    pub follows: Option<Follows>,
    /// Only a section is computed.
    pub section: Option<Section>,
    /// Gaps in the bodies are closed.
    pub closes: Option<Closes>,
}

/// Flat cells along walls, the lowest at the wall.
#[derive(Clone, Debug, PartialEq)]
pub enum FlatCells {
    /// As typed: so many on these faces, the first so high, mm, and each next one so many times
    /// as high.
    On {
        faces: Vec<BodyFace>,
        first: f64,
        growth: f64,
        count: u32,
    },
    /// On all walls, with the middle of the first about this far from the wall in wall units:
    /// the friction is estimated before.
    Found(f64),
}

impl Default for Cells {
    fn default() -> Self {
        Cells {
            size: None,
            finer: 1.0,
            at_walls: 1,
            most: 1_500_000,
            on_faces: Vec::new(),
            within: Vec::new(),
            flat: None,
            in_gaps: None,
            bends: None,
            follows: None,
            section: None,
            closes: None,
        }
    }
}
