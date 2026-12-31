// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a build cannot be computed.

use kangal_topology::elastic::ElasticError;
use kangal_voxel::FrameError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum PrintError {
    /// The part has no volume, or lies outside every cube.
    Empty,
    Frame(FrameError),
    /// More cubes than are computed in a sensible time.
    TooFine {
        cubes: usize,
        most: usize,
    },
    /// More places hang than trees are grown for.
    Places(usize),
    /// Cut free, the part falls into so many pieces.
    Loose(usize),
    /// A value that makes no sense, by its name.
    Value(&'static str),
    Elastic(ElasticError),
    /// The temperatures did not settle.
    Heat,
    Stopped,
}

impl From<ElasticError> for PrintError {
    fn from(e: ElasticError) -> PrintError {
        match e {
            ElasticError::Stopped => PrintError::Stopped,
            other => PrintError::Elastic(other),
        }
    }
}

impl From<FrameError> for PrintError {
    fn from(e: FrameError) -> PrintError {
        PrintError::Frame(e)
    }
}

impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrintError::Empty => write!(f, "there is nothing to build"),
            PrintError::Frame(e) => e.fmt(f),
            PrintError::TooFine { cubes, most } => write!(
                f,
                "the cubes are too small: {cubes} of them, at most {most} are computed"
            ),
            PrintError::Places(most) => write!(
                f,
                "more than {most} places hang: let the trees stand further apart"
            ),
            PrintError::Loose(n) => write!(
                f,
                "cut free, the part falls into {n} pieces: its thinnest places need smaller cubes"
            ),
            PrintError::Value(what) => write!(f, "{what} makes no sense"),
            PrintError::Elastic(e) => e.fmt(f),
            PrintError::Heat => write!(f, "the temperatures of a layer did not settle"),
            PrintError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for PrintError {}
