// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies computed on a slice instead of their volume (docs/design/slices.md):
//! a cut across a long or thin body, or half the section of a round one. What
//! acts on the faces of the solids goes to the lines the plane cuts them in;
//! the result is that of whole bodies again, drawn over their length or turned
//! round the axis, so that everything that reads the result of a solid reads
//! this one too.
//!
//! `cut.rs` cuts the solids, `section.rs` meshes what is cut, `acting.rs` says
//! what the conditions of a structure are on it, `statics.rs`, `joints.rs` and
//! `heat.rs` compute, `shown.rs` turns the answer back into bodies.

mod acting;
pub(crate) mod cut;
mod heat;
mod joints;
mod section;
mod shown;
mod statics;

pub use heat::{compute_heat_slice, compute_heat_slice_steps};
pub use section::{section, Section};
pub use shown::Shown;
pub use statics::compute_slice;

use crate::{AnalysisError, MeshSpec};
use glam::DVec3;

/// What the slice stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceWay {
    /// A thin plate: no stress across it.
    FlatStress,
    /// A long body between ends that do not give: no strain across.
    FlatStrain,
    /// A long body whose ends stay flat, but move and tilt.
    FlatEnds,
    /// All the way round an axis.
    Round,
}

/// Which slice of the bodies is computed.
#[derive(Clone, Debug)]
pub struct SliceSpec {
    pub way: SliceWay,
    /// Across the plane; of a round one along the axis.
    pub toward: DVec3,
    /// A point of the axis of a round one.
    pub point: DVec3,
    /// How far the plane of a flat one lies from the middle of the bodies, mm.
    pub off_middle: f64,
    /// Of a long body: the length the loads are for, mm; `None`: as drawn.
    pub depth: Option<f64>,
    /// The sizes of the elements of each body.
    pub sizes: Vec<MeshSpec>,
}

fn refuse<T>(what: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{what}: {why}")))
}
