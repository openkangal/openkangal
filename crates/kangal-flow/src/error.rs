// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a flow cannot be computed.

use crate::Place;
use glam::DVec3;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum FlowError {
    /// The region runs out into the open; near this place, through a gap
    /// about this wide (m).
    Leak { at: DVec3, width: f64 },
    /// The wall at the rim of an opening is too thin for the cells to tell the fluid before
    /// the opening from that beside it: where, its thickness and the size of the cells, m.
    ThinRim { at: DVec3, wall: f64, cell: f64 },
    /// Some holes of openings lead only out into the open, while others of the same opening
    /// do not: the opening, and the place of the hole in its `rim`.
    LeadOut(Vec<(u32, usize)>),
    /// No fluid was found where the region should be.
    Empty,
    /// More cells than allowed.
    TooManyCells { allowed: usize },
    /// The cells do not close, worst here: a fault of the program, not of the part.
    OpenCells { at: DVec3 },
    /// A value that makes no sense, and which.
    BadInput(&'static str),
    /// An opening has no condition.
    NoCondition(Place),
    /// A condition names a boundary the region does not have.
    UnknownPlace(Place),
    /// More enters than leaves (m³/s) and no opening is free to balance it.
    Unbalanced(f64),
    /// Moving walls push fluid out of a room near this place that no opening of known
    /// pressure leaves.
    NoWayOut { at: DVec3 },
    /// The values grew without limit after this many rounds.
    Diverged(usize),
    /// The same of a flow that was begun anew from a good state several times: where it was
    /// fastest at the end, m.
    BlewUp { rounds: usize, at: DVec3 },
    /// How a result changes with the walls cannot be told here, and why not.
    Untold(&'static str),
    /// `stopped` said so.
    Stopped,
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlowError::Leak { at, width } => write!(
                f,
                "the region is not closed: it runs out near ({:.4}, {:.4}, {:.4}) m through a gap about {:.1e} m wide",
                at.x, at.y, at.z, width
            ),
            FlowError::ThinRim { at, wall, cell } => write!(
                f,
                "the wall at the rim of an opening near ({:.4}, {:.4}, {:.4}) m is {wall:.1e} m thick and the cells are {cell:.1e} m: take cells no larger than the wall",
                at.x, at.y, at.z
            ),
            FlowError::LeadOut(holes) => write!(
                f,
                "{} holes of the openings lead only from the outside to the outside",
                holes.len()
            ),
            FlowError::Empty => write!(f, "there is no room for the fluid"),
            FlowError::TooManyCells { allowed } => {
                write!(f, "more than {allowed} cells are needed: take larger cells")
            }
            FlowError::OpenCells { at } => write!(
                f,
                "the cells do not close near ({:.4}, {:.4}, {:.4}) m: take slightly larger or smaller cells",
                at.x, at.y, at.z
            ),
            FlowError::BadInput(what) => write!(f, "not a usable value: {what}"),
            FlowError::NoCondition(p) => write!(f, "{p} has no condition"),
            FlowError::UnknownPlace(p) => write!(f, "{p} does not touch the fluid"),
            FlowError::Unbalanced(q) => write!(
                f,
                "{q:.3e} m³/s more enter than leave: one opening needs a pressure instead of a velocity"
            ),
            FlowError::NoWayOut { at } => write!(
                f,
                "fluid that cannot be pressed together has no way out of the room near ({:.4}, {:.4}, {:.4}) m: an opening with a pressure has to lead into it",
                at.x, at.y, at.z
            ),
            FlowError::Diverged(n) => write!(f, "the flow blew up after {n} rounds"),
            FlowError::BlewUp { rounds, at } => write!(
                f,
                "the flow blew up again and again, also with shorter steps, near ({:.4}, {:.4}, {:.4}) m after {rounds} rounds",
                at.x, at.y, at.z
            ),
            FlowError::Untold(why) => {
                write!(f, "how a result changes with the walls cannot be told {why}")
            }
            FlowError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for FlowError {}
