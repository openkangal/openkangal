// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a sketch-based feature takes its profile from when it is not the
//! whole sketch: some elements of the sketch, a planar face, a closed planar
//! curve (docs/design/part-options.md §2).

use super::{FeatureId, Reference};
use crate::sketch::ElementId;
use serde::{Deserialize, Serialize};

/// A profile that is not the whole sketch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ProfileSource {
    /// The outlines of the feature's sketch these elements lie on: each
    /// element stands for every curve joined to it end to end.
    Elements(Vec<ElementId>),
    /// A planar face, or a planar curve of a surface workbench. The feature's
    /// `sketch` is then the feature that made it (no sketch).
    Geometry(Reference),
}

impl ProfileSource {
    /// The geometry it names, when it is no part of the sketch.
    pub fn geometry(&self) -> Option<&Reference> {
        match self {
            ProfileSource::Geometry(r) => Some(r),
            ProfileSource::Elements(_) => None,
        }
    }

    pub fn geometry_mut(&mut self) -> Option<&mut Reference> {
        match self {
            ProfileSource::Geometry(r) => Some(r),
            ProfileSource::Elements(_) => None,
        }
    }

    /// The features it names (none for elements: the sketch is stored
    /// beside it).
    pub fn features(&self) -> Vec<FeatureId> {
        self.geometry().map(Reference::features).unwrap_or_default()
    }
}

/// Does the profile lie in the feature's own sketch?
pub(super) fn in_sketch(source: &Option<ProfileSource>) -> bool {
    !matches!(source, Some(ProfileSource::Geometry(_)))
}
