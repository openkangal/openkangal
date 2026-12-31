// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a motion could not be computed.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum MotionError {
    /// A value that cannot be used, in words.
    BadValue(String),
    /// The body of this name has no mass or no inertia, but moves.
    NoMass(String),
    /// Nothing can move, or nothing is there.
    NothingMoves,
    /// The joints of these names cannot all hold where the parts are.
    DoesNotClose(Vec<String>),
    /// Something falls, slides or is pushed on without end.
    NoRest,
    /// Drives ask for motions that exclude each other, or that a joint does
    /// not let happen, at this time.
    Fighting(f64),
    /// The mechanism can go no further than at this time.
    Stuck(f64),
    /// From this time on the steps became too small: something is too stiff.
    TooStiff(f64),
    Stopped,
}

impl fmt::Display for MotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MotionError::BadValue(what) => write!(f, "{what} cannot be used"),
            MotionError::NoMass(body) => write!(f, "{body} moves but has no mass"),
            MotionError::NothingMoves => write!(f, "nothing can move"),
            MotionError::DoesNotClose(joints) => {
                write!(f, "these joints cannot all hold: {}", joints.join(", "))
            }
            MotionError::NoRest => write!(
                f,
                "no place of rest was found: without friction and contact something falls, \
                 slides or is pushed on without end"
            ),
            MotionError::Fighting(t) => write!(
                f,
                "at {t:.6} s the drives ask for motions that exclude each other or that a joint \
                 does not allow"
            ),
            MotionError::Stuck(t) => {
                write!(f, "the mechanism can go no further than at {t:.6} s")
            }
            MotionError::TooStiff(t) => write!(
                f,
                "at {t:.6} s the steps in time became too small: a spring, stop, contact or \
                 damper is too stiff for the masses it moves"
            ),
            MotionError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for MotionError {}
