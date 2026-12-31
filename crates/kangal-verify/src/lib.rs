// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reference problems with known answers, and the table that compares them
//! (docs/design/verification.md).
//!
//! A [`Problem`] is data: what is computed, where its reference values come
//! from, how far off a result may be, and at which element sizes. Those of
//! the linear static base also carry a function that solves them; those of
//! physics to come are listed as open. [`study`] runs one at several sizes
//! and works out the observed order of convergence; [`table::render`] writes
//! docs/verification.md.
//!
//! Units: mm, N, MPa, s, °C and kg, unless a value says otherwise.

mod alternating;
mod assembly;
mod electric;
mod engine;
mod error;
mod fit;
mod flow;
mod gas;
mod geometry;
mod heat;
mod impact;
pub mod kept;
mod magnetic;
mod nonlinear;
mod order;
mod problem;
pub mod problems;
mod sample;
mod sound;
mod strain_energy;
mod study;
pub mod table;

pub use error::VerifyError;
pub use order::{Observed, ROUNDING};
pub use problem::{Accept, Check, Input, Method, Physics, Problem, Run, Source, Status};
pub use problems::{all, find};
pub use study::{study, Outcome, Study};
