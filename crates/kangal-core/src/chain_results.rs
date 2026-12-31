// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the chain of a design graph solved, and results on their way into the
//! analysis it is of (docs/design/design-loop.md, "Results into the
//! analysis"). Nobody but the user puts them there.

use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_fields::Fields;
use crate::doc::Document;
use crate::material::Material;
use std::sync::Arc;

/// A study a chain solved: one of the analysis, or a copy with other values.
#[derive(Clone, Debug)]
pub struct ComputedStudy {
    /// With its solution; its inputs are studies of the same
    /// [`ChainResults`].
    pub study: Study,
    /// The one of the analysis' own it is made of, if it has one.
    pub material: Option<Material>,
    pub fields: Option<Arc<Fields>>,
    /// Results of another analysis went into it, or into one it goes on from:
    /// its stamp does not know of them.
    pub brought: bool,
}

/// The studies of one analysis a chain solved for one design.
#[derive(Clone, Debug)]
pub struct ChainResults {
    /// The permanent id of the analysis.
    pub document: String,
    /// The key of each task (`kangal_loop::Task::key`), which of its states, and
    /// the study it is among `studies`.
    pub tasks: Vec<(u64, u32, ItemId)>,
    /// Each after those whose results go into it.
    pub studies: Vec<ComputedStudy>,
}

/// An analysis with results of a chain in it.
#[derive(Clone, Debug)]
pub struct Put {
    /// The document it was worked out for: it goes in only while the open one
    /// is the same.
    pub before: Arc<Document>,
    pub analysis: Analysis,
    /// Per study the stamp of its solution and its fields.
    pub fields: Vec<(ItemId, String, Arc<Fields>)>,
}
