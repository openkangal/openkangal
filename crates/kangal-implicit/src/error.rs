// SPDX-License-Identifier: AGPL-3.0-or-later
//! Errors of building, reading and meshing expressions.

use crate::dag::NodeId;
use std::fmt;

/// Why a node could not be built.
#[derive(Clone, Debug, PartialEq)]
pub enum BuildError {
    /// A parameter is out of range (the text names it).
    BadValue(&'static str),
    /// A node id that is not in this graph.
    UnknownNode(NodeId),
    /// The expression lowers to more than the limit of tape instructions
    /// (or of node and coordinate pairs to lower).
    TooLarge { limit: usize },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::BadValue(what) => write!(f, "bad value: {what}"),
            BuildError::UnknownNode(n) => write!(f, "unknown node {}", n.index()),
            BuildError::TooLarge { limit } => write!(
                f,
                "the expression needs more than {limit} tape instructions; \
                 share subexpressions or simplify it"
            ),
        }
    }
}

impl std::error::Error for BuildError {}

/// Why a JSON expression could not be read.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonError {
    /// Not JSON at all.
    Syntax(String),
    /// JSON, but not an expression document (a field is missing or has the
    /// wrong type); the text says which.
    Format(String),
    /// A newer document version than this program reads.
    Version(u64),
    /// An op this program does not know (with its version suffix).
    UnknownOp(String),
    /// A leaf name the caller could not resolve.
    UnknownLeaf(String),
    /// Node `node` refers to a node that is not before it.
    BadReference { node: usize, to: u64 },
    /// The parameters of node `node` were refused.
    Build { node: usize, error: BuildError },
    /// A `{"param": name}` the caller's parameter table does not hold.
    UnknownParam(String),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::Syntax(s) => write!(f, "not JSON: {s}"),
            JsonError::Format(s) => write!(f, "not an implicit expression: {s}"),
            JsonError::Version(v) => write!(f, "expression version {v} is newer than supported"),
            JsonError::UnknownOp(op) => write!(f, "unknown op \"{op}\""),
            JsonError::UnknownLeaf(name) => write!(f, "unknown leaf \"{name}\""),
            JsonError::BadReference { node, to } => {
                write!(f, "node {node} refers to node {to}, which is not before it")
            }
            JsonError::Build { node, error } => write!(f, "node {node}: {error}"),
            JsonError::UnknownParam(name) => write!(f, "unknown parameter \"{name}\""),
        }
    }
}

impl std::error::Error for JsonError {}

/// Why a search or a mesh could not be made.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshError {
    /// A parameter is out of range (the text names it).
    BadValue(&'static str),
    /// More surface cells than the limit; a coarser cell size would fit.
    TooManyCells { limit: usize },
    /// More octree nodes evaluated than the limit (a field whose interval
    /// bound is loose everywhere); a coarser cell size would fit.
    TooManyNodes { limit: usize },
    /// The cancel token was set.
    Cancelled,
    /// A sign change was found next to a cell the search skipped (the
    /// interval evaluation of a leaf was not conservative).
    Inconsistent,
}

impl fmt::Display for MeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshError::BadValue(what) => write!(f, "bad value: {what}"),
            MeshError::TooManyCells { limit } => {
                write!(f, "more than {limit} surface cells; use a larger cell size")
            }
            MeshError::TooManyNodes { limit } => {
                write!(f, "more than {limit} octree nodes; use a larger cell size")
            }
            MeshError::Cancelled => write!(f, "cancelled"),
            MeshError::Inconsistent => {
                write!(f, "a leaf's interval bound missed a surface crossing")
            }
        }
    }
}

impl std::error::Error for MeshError {}
