// SPDX-License-Identifier: AGPL-3.0-or-later
//! The directions components of a result are along when no face gives them
//! (docs/design/analysis-results-kept.md, "Directions").

use crate::doc::FeatureId;
use serde::{Deserialize, Serialize};

/// The axes of the analysed document, of one of its axis systems, or round
/// ones about an axis of these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemAxes {
    /// The axis system; absent: the axes of the document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<FeatureId>,
    /// 0 to 2: radial, tangential and axial about X, Y or Z of it; absent:
    /// along its three axes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<u8>,
}

impl SystemAxes {
    pub(super) fn is_usable(&self) -> bool {
        self.about.is_none_or(|axis| axis < 3)
    }

    /// Are they other than the axes of the document?
    pub fn is_own(&self) -> bool {
        *self != SystemAxes::default()
    }
}
