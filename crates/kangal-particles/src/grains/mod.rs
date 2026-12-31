// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk solids grain by grain (P. A. Cundall, O. D. L. Strack, A discrete
//! numerical model for granular assemblies, Géotechnique 29 (1979)): every
//! grain moves by Newton's laws under its weight and the pushes of what it
//! touches.
//!
//! 1. A [`Study`] has the materials ([`Stuff`], [`Rub`]), the [`Kind`]s of
//!    grain, the walls, what is there at the start ([`filled`]) and what
//!    comes in ([`Inflow`]).
//! 2. [`estimated`] says how long it will take and what it needs.
//! 3. [`run`] follows it and gives an [`Outcome`].

mod blows;
mod bonds;
mod breaking;
mod contacts;
mod damp;
mod estimate;
mod flat;
mod heap;
mod inflow;
mod law;
mod mixing;
mod outcome;
mod paths;
mod run;
mod shape;
mod soft;
pub mod standin;
mod state;
mod study;
mod warm;
mod waters;

pub use blows::{Blows, Met, Work};
pub use bonds::{untied, Bond};
pub use breaking::{finer, pieces_finer, Broken, Stone};
pub use damp::Damp;
pub use estimate::{estimated, Estimate};
pub use flat::Solid;
pub use heap::{fitted, heaped, Fit, Heaped, FRICTION, ROLLING};
pub use inflow::{filled, Inflow};
pub use law::{Rub, Stuff};
pub use mixing::mixed;
pub use outcome::{Frame, Outcome, Sample, Seen};
pub use run::run;
pub use shape::{Ball, Shape, MOST_BALLS};
pub use soft::{softness, work_when_softened};
pub use study::{Breaks, Grain, Kind, More, Now, Settings, Study};
pub use warm::{through_contact, through_gap, Gas, Paths, Warm};
