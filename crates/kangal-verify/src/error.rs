// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a reference problem gave no result.

use kangal_analysis::fatigue::FatigueError;
use kangal_analysis::{AnalysisError, MeshError};
use kangal_crack::CrackError;
use kangal_fe::FeError;
use kangal_flow::FlowError;
use std::fmt;

#[derive(Debug)]
pub enum VerifyError {
    /// The kernel did not make the solid the problem describes.
    Geometry(String),
    Mesh(MeshError),
    Analysis(AnalysisError),
    Fe(FeError),
    Fatigue(FatigueError),
    /// What another engine said.
    Engine(String),
    Flow(FlowError),
    /// No node of the mesh is where the problem reads its result.
    NothingToMeasure(&'static str),
    /// The problem is listed without a solver; this is what it needs.
    Open(&'static str),
    /// A solver gave another number of values than the problem has checks.
    Values {
        expected: usize,
        got: usize,
    },
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Geometry(e) => write!(f, "geometry: {e}"),
            VerifyError::Mesh(e) => write!(f, "mesh: {e}"),
            VerifyError::Analysis(e) => write!(f, "analysis: {e}"),
            VerifyError::Fe(e) => write!(f, "finite elements: {e:?}"),
            VerifyError::Fatigue(e) => write!(f, "fatigue: {e}"),
            VerifyError::Engine(e) => f.write_str(e),
            VerifyError::Flow(e) => write!(f, "flow: {e}"),
            VerifyError::NothingToMeasure(what) => write!(f, "no node of the mesh is on {what}"),
            VerifyError::Open(needs) => write!(f, "not solved yet, needs {needs}"),
            VerifyError::Values { expected, got } => {
                write!(f, "{got} values for {expected} checks")
            }
        }
    }
}

impl std::error::Error for VerifyError {}

impl From<MeshError> for VerifyError {
    fn from(e: MeshError) -> Self {
        VerifyError::Mesh(e)
    }
}

impl From<AnalysisError> for VerifyError {
    fn from(e: AnalysisError) -> Self {
        VerifyError::Analysis(e)
    }
}

impl From<CrackError> for VerifyError {
    fn from(e: CrackError) -> Self {
        VerifyError::Analysis(e.into())
    }
}

impl From<FeError> for VerifyError {
    fn from(e: FeError) -> Self {
        VerifyError::Fe(e)
    }
}

impl From<FatigueError> for VerifyError {
    fn from(e: FatigueError) -> Self {
        VerifyError::Fatigue(e)
    }
}

impl From<FlowError> for VerifyError {
    fn from(e: FlowError) -> Self {
        VerifyError::Flow(e)
    }
}
