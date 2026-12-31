// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of other analyses as loads of a study (docs/design/design-loop.md,
//! "Results that travel"): the pressure on the walls of a flow for a part
//! computed on its own, the temperatures of an assembly for one of its
//! parts. A graph brings them in for one computation; no document has them.

use crate::analysis_fields::Fields;
use kangal_analysis::Meshed;
use kangal_kernel::transform::Transform;
use std::sync::Arc;

/// What can go from one analysis into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Travels {
    /// K in the bodies: they want to expand.
    Temperature,
    /// MPa on the skin, positive against it.
    Pressure,
}

/// A result of another analysis for a study of this one.
#[derive(Clone, Debug)]
pub struct Brought {
    pub what: Travels,
    /// The study it comes from, in words.
    pub of: String,
    /// Its nodes and skin.
    pub fields: Arc<Fields>,
    /// A value at each of the nodes.
    pub values: Vec<f64>,
    /// The meshes the nodes are of, one after the other; none when it was
    /// computed on something else, whose skin alone has values.
    pub meshes: Vec<Arc<Meshed>>,
    /// From where the loaded bodies are to where the other analysis had
    /// them.
    pub place: Transform,
}
