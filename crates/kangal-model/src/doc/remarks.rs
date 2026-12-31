// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remarks kept with the features (docs/design/small-helps.md, "Remarks"):
//! why a value is as it is. Beside the features, not in them: a remark
//! changes no geometry and makes nothing old.

use super::{DocState, FeatureId};
use serde::{Deserialize, Serialize};

/// The remark of a feature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remark {
    pub feature: FeatureId,
    pub text: String,
}

impl DocState {
    pub fn remark(&self, feature: FeatureId) -> Option<&str> {
        let own = self.remarks.iter().find(|r| r.feature == feature)?;
        Some(&own.text)
    }

    /// Gives `feature` a remark; an empty one takes it away. Those of
    /// features that are gone go too.
    pub fn set_remark(&mut self, feature: FeatureId, text: &str) {
        let features = &self.features;
        let there = |id: FeatureId| features.iter().any(|f| f.id == id);
        self.remarks
            .retain(|r| r.feature != feature && there(r.feature));
        let text = text.trim();
        if !text.is_empty() {
            self.remarks.push(Remark {
                feature,
                text: text.to_owned(),
            });
        }
    }
}
