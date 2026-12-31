// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values, sections, paths and sums from results on a mesh.
//!
//! A [`Model`] is a checked mesh that answers "which element holds this
//! point". A [`ResultField`] is any named result on it, of any study kind, and
//! a [`Measure`] says which number to read from it. Every tool takes these
//! three and returns plain data; nothing here draws.
//!
//! Design note: docs/design/result-tools.md.

mod axes;
mod combine;
mod cut;
mod element;
mod envelope;
mod error;
mod extremes;
mod faces;
mod field;
mod linearise;
mod means;
mod measure;
mod model;
mod overlay;
mod path;
mod pieces;
mod probe;
mod quadrature;
mod rigid;
mod safety;
mod section;
mod sheet;
mod spots;
mod sums;
mod swirl;
mod tensor;
mod tree;
mod volume;

pub use axes::{in_axes, Axes, AxisKind, AxisValues};
pub use combine::{combine, compare, Comparison};
pub use cut::iso_surface;
pub use envelope::{envelope, Envelope, Keep};
pub use error::PostError;
pub use extremes::{extremes, Extreme, ExtremeOptions, Extremes};
pub use field::{average_to_nodes, FieldInfo, Location, ResultField, Shear, Step};
pub use linearise::{linearise, linearise_widening, Equivalents, Linearised, Widened, Widening};
pub use means::Through;
pub use measure::{Measure, Quantity};
pub use model::{Model, Place};
pub use overlay::{Overlay, Shares};
pub use path::{Path, PathPoint};
pub use probe::{probe, Probe};
pub use rigid::RigidMove;
pub use safety::{safety_factor, Criterion};
pub use section::{cut_away, elements_behind, CutAway, Plane, Section};
pub use sheet::{Patch, Sheet};
pub use sums::{flux, integral, nodal_resultant, resultant, Integral, Region, Resultant};
pub use swirl::Swirl;
pub use tensor::{principal, principals, tresca, von_mises, Principal};
pub use volume::{over_volume, Held};
