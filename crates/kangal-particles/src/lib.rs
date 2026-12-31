// SPDX-License-Identifier: AGPL-3.0-or-later
//! Things that are followed one by one: the grains of a bulk solid, which
//! push, rub and roll on each other and on walls, and the parcels a liquid
//! with a free surface is divided into.
//!
//! 1. [`Wall`]s are triangles with a [`Motion`]: a belt, a drum, a screw.
//! 2. [`grains`]: a `Study` holds the kinds of grain, what comes in and what
//!    is there at the start; `grains::run` follows it.
//! 3. [`liquid`]: the same for a liquid; `liquid::run` follows it.
//!
//! Units: m, kg, s, N, Pa. The same input gives the same numbers for any
//! number of threads: every particle adds up what acts on it by itself, in
//! the order of its neighbours, and what is common to all is added up
//! afterwards in the order of the particles.
//! Design: `docs/design/grains-and-free-surfaces.md`.

mod error;
pub mod grains;
mod grid;
mod hollow;
pub mod liquid;
mod parallel;
mod random;
mod room;
mod walls;

pub use error::ParticleError;
pub use hollow::{hollow, Hollow};
pub use room::Room;
pub use walls::{refined, worn_down, Hinge, Motion, Pose, Scores, TriangleScore, Wall};
