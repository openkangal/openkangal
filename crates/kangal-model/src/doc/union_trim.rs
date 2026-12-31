// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of Union Trim (docs/design/union-trim.md).

use super::FeatureId;
use crate::naming::FaceName;
use serde::{Deserialize, Serialize};

/// Union Trim: the operated body is united with the target body, without the
/// pieces of either that stand out of the other and are to go. The feature
/// lies in the target body like an Add.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnionTrim {
    /// The operated body (a `FeatureKind::Body`, never the main body).
    pub body: FeatureId,
    /// Faces of either body; the pieces they bound go.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<FaceName>,
    /// Faces of either body; of a body with one, only the pieces these
    /// faces bound stay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<FaceName>,
    /// The piece both bodies share goes too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_middle: bool,
}

impl UnionTrim {
    pub fn new(body: FeatureId) -> UnionTrim {
        UnionTrim {
            body,
            remove: Vec::new(),
            keep: Vec::new(),
            without_middle: false,
        }
    }

    /// The operated body and the features whose faces it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let faces = self.remove.iter().chain(&self.keep).map(|n| n.feature);
        std::iter::once(self.body).chain(faces)
    }
}
