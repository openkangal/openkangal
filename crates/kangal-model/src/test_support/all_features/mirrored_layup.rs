// SPDX-License-Identifier: AGPL-3.0-or-later
//! The picture of a layup in a plane.

use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::layup::{Layup, Mirrored};

pub(super) fn mirrored_layup(doc: &mut Document, plane: FeatureId, layup: FeatureId) {
    let picture = Layup {
        mirrored: Some(Mirrored {
            layup,
            plane: Reference::Plane(plane),
        }),
        ..Layup::default()
    };
    doc.add("Layup", FeatureKind::Layup(Box::new(picture)));
}
