// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two fluids that do not mix, in one room and over time: a liquid with a free
//! surface and the gas above it.
//!
//! The share of liquid is carried through the cells with a plane in each cell that has
//! both (`front`), so the surface stays one cell thick, the volume of each fluid is kept
//! to rounding and the share stays between nothing and all (`advect`). What the masses
//! carry goes with the same flows through the faces (`momentum`), and weight and surface
//! tension stand where the pressure stands, so still water stays still (`pressure`).
//!
//! Design and sources: `docs/design/flow-two-fluids.md`.

mod advect;
mod bend;
mod boxes;
mod case;
mod facets;
mod front;
mod levels;
mod momentum;
mod plane;
mod pockets;
mod pressure;
mod result;
mod rims;
mod run;
mod start;
mod state;
mod vapour;
mod wet;

pub use case::{Cushion, End, Level, Matter, Moved, Pulls, Runs, Tension, TwoFluids, Wave};
pub use facets::Facet;
pub use levels::wave_number;
pub use result::{Moment, Push, Sample, TwoFlow};
pub use run::{solve_two, Progress};
pub use start::Filled;
pub use vapour::{
    solve_cavity, Bubbles, Cavity, CavityFlow, CavityPoint, Passage, Rounds, Through,
};

#[cfg(test)]
#[path = "../two_tests/mod.rs"]
mod tests;
