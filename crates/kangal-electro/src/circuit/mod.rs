// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a circuit sees of conductors: their matrices joined as they are
//! wired, over the frequency, and as the text of a circuit
//! (docs/design/electro.md, "Conductors joined").

mod file;
mod joined;
mod ladder;
mod square;

pub use kangal_linsolve::c64;

pub use file::{circuit_text, Currents, FileError, Voltages};
pub use joined::{join_currents, join_voltages, Carries, Holds, JoinError, Joined};
pub use ladder::{Ladder, Step, MOST_STEPS};
pub use square::Matrix;

#[cfg(test)]
mod tests;
