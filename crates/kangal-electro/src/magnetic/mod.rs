// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady currents, permanent magnets and iron: the magnetic field, what it
//! does to bodies, and the inductances of windings.
//!
//! The flux density is the curl of a vector potential `A` whose values are
//! those along the edges of the elements and, of second order, two more on
//! each face. `curl (H(curl A)) = J`; `H(B)` is a straight line, one that a
//! magnet shifts, or a law that bends ([`Law`]), for which Newton's method is
//! used.
//!
//! [`solve_alternating`] does the same for currents that alternate, with
//! those they drive in metal; [`Running`] goes on from moment to moment with
//! any course of currents or voltages, also while a body moves.

mod alternating;
mod boundary;
mod curve;
mod equations;
mod fields;
mod flow;
mod gauge;
mod given;
mod laws;
mod mistakes;
mod model;
mod potential;
mod ready;
#[cfg(test)]
mod ready_tests;
mod result;
mod solve;
mod time;

pub use alternating::{
    alternating_mistakes, field_of_ring, peak, skin_depth, skins, solid_drives, solve_alternating,
    solve_alternating_on, AlternatingModel, AlternatingState, BySkin, Circuit, CircuitState, Coat,
    CoreLoss, Drive, DriveWay, Ends, Member, Phasor, RoundWire, Sheets, SkinMesh, SolidDrive,
    DENSEST,
};
pub use curve::BhCurve;
pub use flow::{between, ring, Flow, Terminal, Way};
pub use given::{is_beyond_knee, shielding, weakened, Given};
pub use laws::{Grain, Law, MagnetCurve, Slope, Stack};
pub use mistakes::magnetic_mistakes;
pub use model::{MagneticMaterial, MagneticModel, Remanence, Winding};
pub use result::MagneticState;
pub use solve::{solve, solve_from};
pub use time::{
    pull_table, run, Asked, Body, Fed, Moment, Motion, PullTable, Ran, Row, Running, Steps,
    Stretch, TimedCoil, TimedField, TimedModel,
};
