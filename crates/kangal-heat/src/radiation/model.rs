// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the user says of a space whose faces radiate to each other.

use crate::curve::{Amount, Coefficient};
use crate::model::Face;

/// Faces that see each other, of one or several bodies. Other faces of the
/// bodies stand in the way but take no part.
#[derive(Clone, Debug, PartialEq)]
pub struct Enclosure {
    pub name: String,
    pub faces: Vec<Radiator>,
    /// The temperature, K, of what is seen where no face of the enclosure
    /// is; it swallows all that reaches it. `None`: the faces close the
    /// space, which is refused when much of their view leaves it.
    pub surroundings: Option<Amount>,
    /// Planes at which a model of half or a quarter of the thing ends.
    pub mirrors: Vec<Mirror>,
    /// The faces are grouped into at most this many patches, each with one
    /// value of the heat that arrives; `None`: 1000.
    pub patches: Option<usize>,
}

/// Faces with one surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Radiator {
    pub faces: Vec<Face>,
    /// Above 0, up to 1.
    pub emissivity: Coefficient,
}

/// A plane of symmetry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    pub point: [f64; 3],
    /// To the side the model is on; of length one.
    pub normal: [f64; 3],
}
