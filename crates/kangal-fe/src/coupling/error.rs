// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a problem with connections is refused; every reason names the
//! connection, body or freedom. Design: `docs/design/mesh-connections.md`.

use crate::conditions::{ConditionError, Unsettled};
use crate::FeError;
use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum CouplingError {
    /// The equation cannot hold together with those of `with`; `off` is
    /// the remaining difference.
    Contradiction {
        equation: String,
        with: Vec<String>,
        off: f64,
    },
    /// A body, point, face or node that does not exist or cannot be used.
    BadReference(String),
    /// The two faces of a connection do not lie on each other.
    NotTouching(String),
    /// Parts of the second face lie twice over the first one.
    Ambiguous(String),
    /// The face of a sliding connection has a sharp edge inside.
    SharpFace(String),
    /// The nodes of a link lie on one line, so a moment cannot be carried.
    LineLink(String),
    /// The two ends of a bolt are at the same place, or its section or
    /// material is not usable.
    BadBolt(String),
    /// Nothing holds against the preload of this bolt.
    PreloadNotHeld(String),
    /// Young's modulus or Poisson's ratio of a body is not usable.
    BadMaterial(String),
    /// A freedom no element, link or bolt gives a stiffness to.
    NoStiffness(String),
    /// This body or point can still move freely.
    Loose(String),
    /// The parts that touch did not settle within this many steps.
    NotSettled {
        contact: String,
        steps: usize,
    },
    /// The loads lift the bodies off supports that only press.
    LiftsOff,
    /// What presses on such supports did not stand still in so many rounds.
    RestsNotSettled(usize),
    /// The forces of the solution are not in balance (relative error).
    Unbalanced(f64),
    /// The supports of a body contradict each other or cannot stand there.
    Support {
        body: String,
        error: ConditionError,
    },
    /// The engine refused a body.
    Engine {
        body: String,
        error: FeError,
    },
    Solve(SolveError),
}

impl From<SolveError> for CouplingError {
    fn from(e: SolveError) -> Self {
        CouplingError::Solve(e)
    }
}

impl From<Unsettled> for CouplingError {
    fn from(e: Unsettled) -> Self {
        match e {
            Unsettled::LiftsOff => CouplingError::LiftsOff,
            Unsettled::Rounds(n) => CouplingError::RestsNotSettled(n),
        }
    }
}

impl fmt::Display for CouplingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use CouplingError::*;
        match self {
            Contradiction {
                equation,
                with,
                off,
            } => write!(
                f,
                "{equation} contradicts {} (difference {off:.4e})",
                with.join(", ")
            ),
            BadReference(what) => write!(f, "{what} cannot be used"),
            NotTouching(name) => write!(f, "{name}: the two faces do not touch"),
            Ambiguous(name) => write!(f, "{name}: one face lies over the other more than once"),
            SharpFace(name) => write!(
                f,
                "{name}: a sliding face must be smooth; use one connection per face"
            ),
            LineLink(name) => write!(f, "{name}: the linked nodes lie on one line"),
            BadBolt(name) => write!(f, "{name}: the bolt has no length, section or stiffness"),
            PreloadNotHeld(name) => write!(f, "{name}: nothing holds against the preload"),
            BadMaterial(name) => write!(f, "{name}: the material values are not usable"),
            NoStiffness(what) => write!(f, "{what} is not connected to anything"),
            Loose(what) => write!(f, "not held: {what} can move freely"),
            NotSettled { contact, steps } => write!(
                f,
                "{contact}: what touches did not settle within {steps} steps"
            ),
            LiftsOff => write!(f, "{}", ConditionError::LiftsOff),
            RestsNotSettled(n) => write!(f, "{}", ConditionError::NotSettled(*n)),
            Unbalanced(e) => write!(f, "the forces are not in balance (relative error {e:.1e})"),
            Support { body, error } => write!(f, "{body}: {error}"),
            Engine { body, error } => write!(f, "{body}: {error}"),
            Solve(e) => write!(f, "the equations could not be solved: {e}"),
        }
    }
}

impl std::error::Error for CouplingError {}
