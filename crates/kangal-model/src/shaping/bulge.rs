// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform by a bulge (docs/design/ducts-and-edits.md §9).

use super::deform::{element, failed};
use super::*;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::deform::{bulged, BulgeError, Bulged};

/// `element` bulged by the distance along `towards`, without one off its face.
pub(super) fn bulge(
    def: &Deform,
    element: &Solid,
    towards: Option<DVec3>,
) -> Result<Bulged, Failure> {
    let height = if def.reversed {
        -def.distance
    } else {
        def.distance
    };
    bulged(element, towards, height).map_err(|e| match e {
        BulgeError::Faces => "err_deform_bulge_faces".into(),
        BulgeError::Round => "err_deform_bulge_round".into(),
        BulgeError::Deform(e) => failed(e),
    })
}

/// What the dialog tells of a bulge: how far the skin lies off the exact shape,
/// and whether the element is a trimmed part of it.
pub fn bulge_told(
    doc: &Document,
    built: &Build,
    def: &Deform,
    feature: FeatureId,
    body_of: BodyOf,
) -> Option<(f64, bool)> {
    let (solid, _) = element(doc, built, def, body_of).ok()?;
    let towards = match &def.direction {
        Some(r) => crate::gsd_surface::direction(doc, built, body_of, feature, r)
            .map(Some)
            .ok()?,
        None => None,
    };
    let made = bulge(def, &solid, towards).ok()?;
    Some((made.off, made.trimmed))
}
