// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where in a design space the material should be
//! (docs/design/topology-optimisation.md).
//!
//! A [`Problem`] is a grid of voxels, each free, kept or empty, with what
//! holds it, the load cases, a [`Goal`] and a [`Shape`] the result must
//! respect. [`optimise`] moves the density of the free voxels round by
//! round (the density method: Bendsøe and Sigmund, "Topology Optimization",
//! 2003) and gives an [`Outcome`]. Its density becomes a body in
//! `kangal-generate`.
//!
//! [`Outcome::quality`] says how far it can be trusted; [`hand`] has formulas
//! to check it with.
//!
//! [`elastic`] is the solver underneath: linear elasticity on a voxel grid
//! by multigrid, also for cells of a lattice ([`elastic::Solver`]).
//!
//! Units: mm, N, MPa and t, so energies are in N mm. [`heat`] says how the same
//! rounds place a material that conducts.

mod best;
mod drive;
pub mod elastic;
pub mod hand;
pub mod heat;
mod limits;
mod optimise;
mod problem;
mod quality;
mod shape;
mod stage;
mod tone;
mod update;

pub use drive::Drive;
pub use limits::away_from_loads;
pub use optimise::{optimise, Outcome, Round};
pub use problem::{
    Cell, Direction, Goal, Limit, Load, Over, Problem, Process, Repeat, Run, Shape, Tools,
    TopologyError,
};
pub use quality::{Quality, Remark};
pub use tone::tones_of;
