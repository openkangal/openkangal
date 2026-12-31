// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge elements on tetrahedra with straight edges, for fields that are
//! known by their value along edges: the vector potential of magnets and the
//! electric field of waves. What goes along a face is the same on both sides
//! of it; what stands on it may jump, as such fields do between two
//! materials. There is no physics here, only numbers and shapes.
//!
//! On an element with the coordinates `λ`, and with nodes in the order of
//! their numbers in the mesh:
//!
//! 1. one function for each edge `a < b`, `λa ∇λb - λb ∇λa`: its value along
//!    the edge is 1 (H. Whitney; J. C. Nédélec, Numer. Math. 35 (1980) 315);
//! 2. of second order two for each face `a < b < c`,
//!    `λc (λa ∇λb - λb ∇λa)` and `λa (λb ∇λc - λc ∇λb)`: with them the curl is
//!    linear in an element (J. P. Webb, IEEE Trans. Magn. 29 (1993) 1495);
//! 3. with gradients one more for each edge, `∇(λa λb)`: they have no curl,
//!    but the field itself is then linear too.
//!
//! The unknowns are numbered in this order: edges, faces, gradients.
//! Design: `docs/design/waves.md`, "Edge elements".

mod functions;
mod laid;
mod numbers;
#[cfg(test)]
mod tests;
mod triangle;

pub use functions::{edge_functions, EdgeFunctions};
pub use laid::TwoFields;
pub use numbers::{EdgeSpace, Potential};
pub use triangle::{triangle_functions, FlatTriangle, TriangleFunctions, TRIANGLE_EDGES};

/// The most functions of a tetrahedron.
pub const MOST: usize = 20;
/// The most functions of a triangle.
pub const MOST_ON_FACE: usize = 8;

/// Which functions an element has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeOrder {
    /// Six: those of the edges.
    First,
    /// Fourteen: also those of the faces. Enough where only the curl counts.
    Second,
    /// Twenty: also the gradients.
    #[default]
    SecondWithGradients,
}

impl EdgeOrder {
    /// The functions of a tetrahedron.
    pub const fn count(self) -> usize {
        match self {
            EdgeOrder::First => 6,
            EdgeOrder::Second => 14,
            EdgeOrder::SecondWithGradients => MOST,
        }
    }

    /// The functions of a triangle.
    pub const fn on_face(self) -> usize {
        match self {
            EdgeOrder::First => 3,
            EdgeOrder::Second => 5,
            EdgeOrder::SecondWithGradients => MOST_ON_FACE,
        }
    }

    pub(crate) const fn has_faces(self) -> bool {
        !matches!(self, EdgeOrder::First)
    }

    pub(crate) const fn has_gradients(self) -> bool {
        matches!(self, EdgeOrder::SecondWithGradients)
    }
}
