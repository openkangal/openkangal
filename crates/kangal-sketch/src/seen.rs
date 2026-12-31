// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a face, edge or corner was when it was picked (docs/design/naming.md,
//! "Picks that rest on a number"). A name can end in an order number: which
//! piece of a split face, which face of what a graph gave. Such a number is
//! given anew when the faces change, so the name carries this description too,
//! and the element is found by it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeenKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    /// A free-form or swept face.
    Free,
    Line,
    Circle,
    /// Any other edge.
    Curve,
    Corner,
}

/// Lengths in mm, in the coordinates of the part.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub kind: SeenKind,
    /// The middle of its outline, or of the edge.
    pub at: [f64; 3],
    /// The outward normal of a plane, the axis of a round face, the
    /// direction of a line, the axis of a circle; 0 for the others.
    #[serde(default, skip_serializing_if = "is_none")]
    pub dir: [f64; 3],
    /// Of a round face or a circle; negative for a hollow one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    /// The length of its outline, or of the edge; how far a corner lay from
    /// the nearest other one.
    pub size: f64,
    /// How many elements had the same name but for the number. 1: it was
    /// whole.
    pub of: u32,
    /// How many of them had its kind, direction and radius.
    pub alike: u32,
    /// Of a face: how many its feature had made with its role. A feature that
    /// numbers its faces by their place in a list numbers them anew when that
    /// changes. 0: not known.
    #[serde(default, skip_serializing_if = "is_nought")]
    pub made: u32,
}

fn is_nought(v: &u32) -> bool {
    *v == 0
}

fn is_none(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
