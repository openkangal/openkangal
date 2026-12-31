// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a result tool refuses.

use std::fmt;

/// A named reason; no tool returns a doubtful number instead.
#[derive(Clone, Debug, PartialEq)]
pub enum PostError {
    /// The mesh cannot be read (element type, node numbers, coordinates).
    Mesh(String),
    /// The field does not have one value set per node, element or element node.
    FieldSize {
        field: String,
        expected: usize,
        got: usize,
    },
    /// No field of this name on the mesh.
    UnknownField(String),
    /// The field holds an infinite or undefined number.
    NotFinite { field: String },
    /// This number cannot be read from this field.
    Measure { field: String, reason: &'static str },
    /// The point is not in the solid, nor within the allowed distance.
    Outside { point: [f64; 3] },
    /// The line leaves the solid at this length from its start.
    LeavesSolid { length: f64 },
    /// Two results cannot be joined.
    Mismatch { field: String, reason: &'static str },
    /// An input of the tool itself is wrong.
    Input(&'static str),
}

impl fmt::Display for PostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PostError::Mesh(reason) => write!(f, "The mesh cannot be read: {reason}."),
            PostError::FieldSize {
                field,
                expected,
                got,
            } => write!(
                f,
                "\"{field}\" has {got} numbers, the mesh needs {expected}."
            ),
            PostError::UnknownField(name) => write!(f, "There is no result named \"{name}\"."),
            PostError::NotFinite { field } => {
                write!(f, "\"{field}\" holds a number that is not finite.")
            }
            PostError::Measure { field, reason } | PostError::Mismatch { field, reason } => {
                write!(f, "\"{field}\": {reason}.")
            }
            PostError::Outside { point: [x, y, z] } => {
                write!(f, "The point ({x}, {y}, {z}) is not in the solid.")
            }
            PostError::LeavesSolid { length } => {
                write!(f, "The line leaves the solid {length} from its start.")
            }
            PostError::Input(reason) => write!(f, "{reason}."),
        }
    }
}

impl std::error::Error for PostError {}
