// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why the mesh of a slice cannot be used.

use std::fmt;

/// Triangles and nodes count from zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlatFault {
    NoTriangles,
    /// There is not one body for each triangle.
    Bodies,
    UnknownNode {
        triangle: usize,
    },
    BadCoordinate {
        node: usize,
    },
    /// A node that belongs to no triangle.
    Alone {
        node: usize,
    },
    /// Flat, folded over, or its corners go round clockwise.
    NotPositive {
        triangle: usize,
    },
    /// A named line that does not run along sides of triangles.
    BadSide {
        name: String,
    },
    /// A round body reaches over its axis.
    OverAxis {
        node: usize,
    },
}

impl fmt::Display for FlatFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlatFault::NoTriangles => write!(f, "the mesh has no triangles"),
            FlatFault::Bodies => write!(f, "the mesh does not say which body each triangle is of"),
            FlatFault::UnknownNode { triangle } => {
                write!(f, "triangle {triangle} uses a node that does not exist")
            }
            FlatFault::BadCoordinate { node } => {
                write!(f, "node {node} has a coordinate that is not a number")
            }
            FlatFault::Alone { node } => write!(f, "node {node} belongs to no triangle"),
            FlatFault::NotPositive { triangle } => {
                write!(f, "triangle {triangle} is flat or turned over")
            }
            FlatFault::BadSide { name } => {
                write!(f, "the line {name} does not run along the mesh")
            }
            FlatFault::OverAxis { node } => write!(
                f,
                "node {node} lies beyond the axis; draw half the section, on one side of it"
            ),
        }
    }
}

impl std::error::Error for FlatFault {}
