// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal constraint solver core (docs/design/solver.md).
//!
//! A [`System`] holds unknowns (some fixed) and [`Equation`]s over them. Solving
//! splits it into independent components, runs a damped Newton iteration with
//! minimum-norm steps on each, and reports for every component whether it is
//! fully defined, under-defined, has redundant equations or cannot be solved,
//! naming the constraints involved by the caller's tags. Nothing here knows
//! about sketches or assemblies; `kangal-core` maps those onto equations.

mod bounded;
mod clash;
mod dual;
pub mod equation;
mod freedom;
pub mod joint;
pub mod linalg;
pub mod rigid;
pub mod rigid_chain;
pub mod rigid_doubled;
mod rigid_jacobian;
mod rigid_numbers;
mod rigid_pull;
pub mod rigid_rates;
pub mod rigid_room;
pub mod system;
pub mod track;

pub use equation::{directed_value, Affine, Along, Ellipse, Equation, Kind, Numeric, Point};
pub use freedom::Freedom;
pub use system::{Component, Options, Report, Status, System};

/// An unknown of a [`System`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParamId(pub usize);
