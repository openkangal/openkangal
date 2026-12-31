// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why there is no result. Design: `docs/design/heat.md`.

use kangal_linsolve::SolveError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum HeatError {
    /// A value cannot be used; in words, with the name of what it is of.
    BadValue(String),
    /// A body or a face that is not there.
    BadReference(String),
    /// A mesh without elements, with faulty ones, or with linear and parabolic
    /// ones side by side.
    BadMesh(String),
    /// An element with no or a negative volume.
    BadElement {
        body: String,
        element: usize,
    },
    /// Nothing sets the level of the temperature of these bodies.
    NoLevel(Vec<String>),
    /// These conductors are joined to no voltage.
    NoVoltage(Vec<String>),
    /// The faces of a contact are not within reach of each other.
    Apart(String),
    /// A gap without width would let any amount of heat through.
    NoWidth(String),
    /// Nothing of the faces of a rod lies in its zone.
    EmptyZone(String),
    /// A field of convection says nothing about one of its faces.
    NoFilm {
        condition: String,
        face: String,
    },
    /// Much of the view of a closed space leaves it; the part.
    NotClosed {
        enclosure: String,
        part: f64,
    },
    /// Something lies behind a plane of symmetry.
    BehindMirror(String),
    /// A body has no heat capacity.
    NoCapacity(String),
    /// The temperatures did not settle; the change (K) still made.
    NotSettled {
        time: Option<f64>,
        change: f64,
    },
    /// The equations need more memory than there is.
    TooLarge,
    Solve(String),
    Stopped,
}

impl fmt::Display for HeatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HeatError::BadValue(what) => write!(f, "{what} cannot be used"),
            HeatError::BadReference(what) => write!(f, "{what} does not exist"),
            HeatError::BadMesh(body) => {
                write!(
                    f,
                    "{body}: its mesh has no elements, faulty ones, or some with and some \
                     without middle nodes"
                )
            }
            HeatError::BadElement { body, element } => {
                write!(f, "{body}: element {element} is degenerate")
            }
            HeatError::NoLevel(bodies) => write!(
                f,
                "nothing sets the temperature of {}: it needs a face with a temperature, \
                 convection or radiation, or a contact with a body that has one",
                bodies.join(", ")
            ),
            HeatError::NoVoltage(bodies) => write!(
                f,
                "nothing sets the voltage of {}: a terminal with a voltage must be on it or on a \
                 conductor it touches",
                bodies.join(", ")
            ),
            HeatError::Apart(contact) => write!(
                f,
                "{contact}: the faces do not lie on each other; choose other faces or raise the \
                 distance up to which heat passes"
            ),
            HeatError::NoWidth(contact) => write!(
                f,
                "{contact}: the faces touch, so there is no gap; give it a width or let the heat \
                 pass without a gap"
            ),
            HeatError::EmptyZone(rod) => {
                write!(f, "{rod}: nothing of its faces lies near its end")
            }
            HeatError::NoFilm { condition, face } => write!(
                f,
                "{condition}: there is no film coefficient for the face {face}"
            ),
            HeatError::NotClosed { enclosure, part } => write!(
                f,
                "{enclosure}: {:.0} % of what its faces see is no face of it; add the faces that \
                 are missing or give the temperature of the surroundings",
                100.0 * part
            ),
            HeatError::BehindMirror(enclosure) => {
                write!(f, "{enclosure}: a body lies behind a plane of symmetry")
            }
            HeatError::NoCapacity(body) => write!(
                f,
                "{body}: its material has no density or specific heat, which a computation over \
                 time needs"
            ),
            HeatError::NotSettled { time, change } => {
                write!(f, "the temperatures did not settle")?;
                if let Some(t) = time {
                    write!(f, " at {t:.4} s")?;
                }
                write!(f, "; they still changed by {change:.3} K")
            }
            HeatError::TooLarge => {
                write!(f, "the equations need too much memory; use larger elements")
            }
            HeatError::Solve(why) => write!(f, "solution: {why}"),
            HeatError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for HeatError {}

impl From<SolveError> for HeatError {
    fn from(e: SolveError) -> Self {
        match e {
            SolveError::Stopped => HeatError::Stopped,
            SolveError::TooLarge(_) => HeatError::TooLarge,
            SolveError::NoConvergence(left) => HeatError::Solve(format!(
                "the iteration did not converge (an error of {left:.1e} is left)"
            )),
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => {
                HeatError::Solve("the equations have no single solution".into())
            }
            e => HeatError::Solve(e.to_string()),
        }
    }
}
