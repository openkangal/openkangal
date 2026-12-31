// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges asked for instead of listed: all those between two features
//! (docs/design/fillet-options.md, "All edges between two features").

use super::FeatureId;
use serde::{Deserialize, Serialize};

/// Every edge at which a face made by one feature meets a face made by the
/// other, found anew at each update: a boss that a later change adds to the
/// sketch gets its fillet too. The copies a pattern makes of a feature count
/// as that feature's, and all copies of a pattern as the pattern's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Between {
    pub one: FeatureId,
    pub other: FeatureId,
}

impl Between {
    /// The two in the order of their ids, so that a pair picked the other
    /// way round is the same; `None` for a feature and itself.
    pub fn new(a: FeatureId, b: FeatureId) -> Option<Between> {
        (a != b).then(|| Between {
            one: FeatureId(a.0.min(b.0)),
            other: FeatureId(a.0.max(b.0)),
        })
    }

    pub fn features(&self) -> [FeatureId; 2] {
        [self.one, self.other]
    }
}
