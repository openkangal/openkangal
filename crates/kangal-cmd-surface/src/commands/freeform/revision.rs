// SPDX-License-Identifier: AGPL-3.0-or-later
//! When the result of a freeform dialog has to be made again.

use crate::doc::FeatureId;

/// What a dialog's result depends on: the definition, and the result of
/// every input feature (held, so the handles are never reused while kept).
#[derive(Clone)]
pub(super) struct Revision {
    pub definition: String,
    pub editing: Option<FeatureId>,
    pub inputs: Vec<(
        FeatureId,
        Option<crate::build::Shape>,
        Option<std::sync::Arc<crate::body::Body>>,
    )>,
}

impl PartialEq for Revision {
    fn eq(&self, other: &Self) -> bool {
        fn same<T>(a: Option<&T>, b: Option<&T>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => std::ptr::eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }
        self.definition == other.definition
            && self.editing == other.editing
            && self.inputs.len() == other.inputs.len()
            && self.inputs.iter().zip(&other.inputs).all(|(a, b)| {
                a.0 == b.0
                    && same(a.1.as_deref(), b.1.as_deref())
                    && same(a.2.as_deref(), b.2.as_deref())
            })
    }
}
