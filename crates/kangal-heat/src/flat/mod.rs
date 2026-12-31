// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat conduction in a slice: a plane cut through a long body, or half the
//! section of a round one. Nothing changes across the slice, so no heat goes
//! that way. The mesh is a [`FlatMesh`] of triangles with six nodes; units,
//! materials and what acts on a line are those of the crate. Design:
//! `docs/design/slices.md`.
//!
//! A place `(x, y)` of the slice is `(x, y, 0)` for the directions of a
//! material; the axis of a round body is the line `x = 0` along `y`.

mod check;
mod over_time;
mod points;
mod recover;
mod settle;
mod steady;
mod system;

pub use kangal_field::flat::{Extent, FlatFault, FlatMesh, P2};
pub use recover::{flux, flux_error};

use crate::{
    Balance, FaceAction, HeatError, HeatMaterial, HeatSource, Note, SolveOptions, TimeSpan,
};

/// A body of a slice.
#[derive(Clone, Debug, PartialEq)]
pub struct SliceBody {
    /// What it is called in messages.
    pub name: String,
    pub material: HeatMaterial,
}

/// What acts on named lines of the mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct SliceCondition {
    pub name: String,
    pub lines: Vec<String>,
    /// A temperature, a flow, a flux, convection or radiation to large
    /// surroundings. What needs the shape of a surface in space (natural
    /// convection, a moving spot, a field by place) is refused. A flow is that
    /// of the whole body: over its thickness, or all the way round.
    pub action: FaceAction,
}

/// A slice and all that brings heat to it.
#[derive(Clone, Debug)]
pub struct SliceModel<'a> {
    pub mesh: &'a FlatMesh,
    /// The thickness of each body, or all the way round the axis.
    pub extent: Extent,
    /// In the numbers of the bodies of the mesh.
    pub bodies: Vec<SliceBody>,
    pub conditions: Vec<SliceCondition>,
    /// Heat given at nodes ([`crate::Strength::AtNodes`]) is one list for the
    /// whole mesh.
    pub sources: Vec<HeatSource>,
}

/// The state that no longer changes.
#[derive(Clone, Debug)]
pub struct SliceState {
    /// K, at each node.
    pub temperature: Vec<f64>,
    /// mW/mm², at the six nodes of each triangle: the mean of the triangles of
    /// its body that meet there.
    pub flux: Vec<[P2; 6]>,
    /// mW into the bodies through each condition, and made by each source.
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    pub balance: Balance,
    /// How many times the equations were solved.
    pub iterations: usize,
    pub notes: Vec<Note>,
}

/// A computation over time.
#[derive(Clone, Debug)]
pub struct SliceHistory {
    /// The times kept, s, and the temperatures (K) at each node then.
    pub times: Vec<f64>,
    pub temperature: Vec<Vec<f64>>,
    /// The heat each condition brought in, each source made and the bodies took
    /// up from the start to the end, mJ.
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    pub stored: f64,
    /// Of the whole time.
    pub balance: Balance,
    /// How many steps were taken, and the largest error (K) of one.
    pub steps: usize,
    pub largest_error: f64,
    pub notes: Vec<Note>,
}

/// The state that no longer changes, under what acts at time 0. The equations
/// are always solved by a factor.
pub fn steady(model: &SliceModel, options: &SolveOptions) -> Result<SliceState, HeatError> {
    steady::steady(model, options)
}

/// The temperatures from time 0 to the end of `span`. `step` hears the time of
/// every step and ends the computation with `false`.
pub fn over_time(
    model: &SliceModel,
    span: &TimeSpan,
    options: &SolveOptions,
    step: &mut dyn FnMut(f64) -> bool,
) -> Result<SliceHistory, HeatError> {
    over_time::over_time(model, span, options, step)
}
