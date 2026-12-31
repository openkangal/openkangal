// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a nonlinear study is refused. What ends one that has begun is an
//! [`super::Ending`]. Design: `docs/design/nonlinear.md`.

use crate::coupling::CouplingError;
use crate::FeError;
use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum NonlinearError {
    /// The material of a body is not usable.
    Material {
        body: String,
        what: &'static str,
    },
    /// Something of the study that does not fit the model, in words.
    Input(&'static str),
    /// A part of the model that a nonlinear study does not have.
    NotYet(&'static str),
    /// The bodies, supports or ties are refused.
    Model(CouplingError),
    /// The engine refused a body.
    Body {
        body: String,
        error: FeError,
    },
    /// A closed room that is none, in words.
    Room {
        room: String,
        why: String,
    },
    /// Nothing holds the model even without load.
    Loose,
    Solve(SolveError),
}

impl From<CouplingError> for NonlinearError {
    fn from(e: CouplingError) -> Self {
        match e {
            CouplingError::Solve(e) => NonlinearError::Solve(e),
            e => NonlinearError::Model(e),
        }
    }
}

impl From<SolveError> for NonlinearError {
    fn from(e: SolveError) -> Self {
        NonlinearError::Solve(e)
    }
}

impl fmt::Display for NonlinearError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use NonlinearError::*;
        match self {
            Material { body, what } => write!(f, "{body}: {what}"),
            Input(what) => write!(f, "{what}"),
            NotYet(what) => write!(f, "a nonlinear study cannot have {what} yet"),
            Model(e) => write!(f, "{e}"),
            Body { body, error } => write!(f, "{body}: {error}"),
            Room { room, why } => write!(f, "{room}: {why}"),
            Loose => write!(f, "a body or a separate piece of one is not held"),
            Solve(e) => write!(f, "the equations could not be solved: {e}"),
        }
    }
}

impl std::error::Error for NonlinearError {}
