// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow of liquids and slow gases, and the heat they carry.
//!
//! 1. [`Walls`] tell the way to the nearest wall, a [`Room`] and a
//!    [`Fineness`] say where the fluid is and how fine the cells are.
//! 2. A [`Case`] holds the fluid and what happens at each [`Place`].
//! 3. The result is a [`Flow`]: values in cells, at walls and at openings.
//!
//! A gas that burns ([`Burning`]) flows with the density its heat gives it.
//!
//! Finite volumes on Cartesian cells cut at the walls. SI units throughout.
//! The same input gives the same numbers on every computer.
//! Design: `docs/design/flow-core.md`.

mod adjoint;
pub mod air;
mod blades;
mod blower;
mod bodies;
mod burning;
mod case;
mod error;
mod finer;
mod fluid;
pub mod gas;
mod gases;
mod grid;
pub mod hand;
mod heat;
mod layers;
mod linear;
mod marks;
mod mesh;
mod moving;
mod options;
mod parallel;
mod read;
mod region;
mod result;
#[cfg(test)]
mod samples;
mod scheme;
mod shine;
mod solve;
pub mod spray;
mod substance;
mod swarm;
mod turbulence;
pub mod two;
mod unseen;
mod walls;
mod zones;

pub use adjoint::{Change, Goal, Movable, Weighed};
pub use blades::{
    by_rings, held_by_rings, BladedDisc, DiscSeen, Foil, Load as DiscLoad, RingLoad, Station,
};
pub use blower::FanCurve;
pub use bodies::{Bodies, Body};
pub use burning::{Burning, Burnt, BurntOpening};
pub use case::{
    Axis, ByPlace, Case, Condition, Corrections, Entering, Fluid, Followed, Heat, Motion, Onset,
    Place, Solid, Tuning, Turbulence, Velocity, Wall, WallHeat,
};
pub use error::FlowError;
pub use finer::{Finer, Space};
pub use fluid::{Changes, Other, OverTemperature, Shear, Shifts, Swells};
pub use gas::{
    march_gas, solve_gas, Comes, ComesBy, Fed, Gas, GasCase, GasCondition, GasEntering, GasFlow,
    GasOpening, HeatCurve, Jet, JetSeen, Sutherland,
};
pub use gases::{Dew, Gases, Mixed, GASES};
pub use grid::{build, Layered, LayeredFace, Region, Why};
pub use kangal_limits::limit_threads;
pub use layers::{growth, Layers};
pub use marks::Marks;
pub use mesh::{blocks, Beyond, Bound, Brought, BroughtFace, Face, Flat, Mesh, Sector, Unfit};
pub use moving::{Agreement, DrawnSweep, Framed, MovingFlow, Pose, Posed, Sweeps, Swept, Volumes};
pub use options::{ByError, March, Marched, Options, Round, Start, Time, Watch, Watched};
pub use read::{
    doubt_of_mean, ending, extrapolate, jumps, to_halve, told, Budget, Eddies, Ending, Entered,
    EvenWalls, Extrapolated, Finding, Flight, For, Force, Inlet, Means, Measures, Particle,
    Quality, Reader, Sizes, Strike, Told, Tone, Track, TrackEnd, Tracks, Verdict, WallPieces,
};
pub use region::{Around, Fineness, Nearest, Opening, Room, Slab, Thin, Walls};
pub use result::{Flow, OpeningValue, TurbulentFields, WallValue};
pub use shine::{Patches, Piece, Shine, ShineBy, Shone};
pub use solve::{solve, solve_march};
pub use walls::{
    Ball, Block, Bore, ClosedGap, Iced, Joined, NoWalls, Plugged, Repeated, Rod, Triangles,
    WallLayer,
};
pub use zones::{Rule, Shape, Zone};
