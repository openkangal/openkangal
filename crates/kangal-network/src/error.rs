// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a network gives no answer, in words for its user.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum NetworkError {
    /// An input that cannot be, by the name of the part and of the value.
    Bad {
        part: String,
        what: &'static str,
    },
    /// Two fluids meet at this node.
    Mixed(String),
    /// Nothing says how high the pressure is where this node hangs.
    NoPressure(String),
    /// The fluid at this node leaves what is known of it, at this moment, s.
    OutOfRange {
        node: String,
        time: f64,
    },
    /// The steady state was not found; where it moved most.
    NotSettled(String),
    /// Time stopped getting on at this moment, s, because of this part.
    Stuck {
        time: f64,
        part: String,
    },
    /// More steps than are allowed.
    TooLong {
        time: f64,
    },
    Stopped,
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetworkError::Bad { part, what } => write!(f, "{part}: {what} cannot be so"),
            NetworkError::Mixed(node) => write!(f, "two fluids meet at {node}"),
            NetworkError::NoPressure(node) => write!(
                f,
                "nothing sets the pressure at {node}: join an open end or a tank to it"
            ),
            NetworkError::OutOfRange { node, time } => write!(
                f,
                "at {node} ({time:.4} s) the fluid is too hot, too cold, under too much pressure or \
                 too close to its critical point for what is known of it"
            ),
            NetworkError::NotSettled(part) => write!(
                f,
                "no steady state was found; {part} did not come to rest. \
                 Look at it over time to see what it does"
            ),
            NetworkError::Stuck { time, part } => write!(
                f,
                "at {time:.4} s the network could not be followed any further, because of {part}"
            ),
            NetworkError::TooLong { time } => write!(
                f,
                "too many steps; the time reached is {time:.4} s. \
                 Something in the network swings much faster than the time asked for"
            ),
            NetworkError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for NetworkError {}
