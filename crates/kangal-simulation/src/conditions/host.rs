// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document around the conditions answers: formulas, references and
//! the shape of faces. Design note: docs/design/analysis-conditions.md.

use super::{Quantity, Reference};
use crate::selection::{EntityRef, SelectionHost, SurfaceShape};

/// An axis system in the axes of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: [f64; 3],
    /// Unit vectors X, Y and Z, square to each other.
    pub axes: [[f64; 3]; 3],
}

impl Frame {
    pub const MODEL: Frame = Frame {
        origin: [0.0; 3],
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    };

    /// A vector given in this system, in the axes of the model.
    pub fn vector(&self, v: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| v[0] * self.axes[0][k] + v[1] * self.axes[1][k] + v[2] * self.axes[2][k])
    }

    /// A place given in this system, in the axes of the model.
    pub fn place(&self, p: [f64; 3]) -> [f64; 3] {
        let v = self.vector(p);
        [0, 1, 2].map(|k| self.origin[k] + v[k])
    }

    /// A place of the model in this system, as [`super::Point::place`] wants it.
    pub fn local(&self, p: [f64; 3]) -> [f64; 3] {
        let d = [0, 1, 2].map(|k| p[k] - self.origin[k]);
        self.axes.map(|a| a[0] * d[0] + a[1] * d[1] + a[2] * d[2])
    }
}

pub trait Host: SelectionHost {
    /// The result of a formula in the base unit of the quantity. The text of
    /// an error is shown to the user.
    fn evaluate(&self, text: &str, quantity: Quantity) -> Result<f64, String>;

    /// The direction of a line, edge, plane normal or axis, in the axes of the
    /// model; nothing when the reference is lost. Its length does not matter.
    fn direction(&self, reference: &Reference) -> Option<[f64; 3]>;

    /// A point of the same element where it lies somewhere: a line, an edge, an
    /// axis, a point. Nothing for a mere direction.
    fn point(&self, reference: &Reference) -> Option<[f64; 3]>;

    /// An axis system; nothing when it is lost.
    fn frame(&self, reference: &Reference) -> Option<Frame>;

    /// The shape of a face, if the host knows it.
    fn shape(&self, face: &EntityRef) -> Option<SurfaceShape>;
}
