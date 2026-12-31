// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Variable Offset over the plies of a layup (docs/design/composites.md,
//! "Smooth top"): the face another layup is laid on.

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureKind, Reference};
use crate::wireframe::BodyOf;
use kangal_layup::top::Top;

pub(super) fn top(
    doc: &Document,
    built: &Build,
    layup: &Reference,
    body_of: BodyOf,
) -> Result<Top, Failure> {
    let Reference::Plane(id) = layup else {
        return Err("err_offset_over".into());
    };
    let Some(FeatureKind::Layup(def)) = doc.feature(*id).map(|f| &f.kind) else {
        return Err("err_offset_over".into());
    };
    let laid = crate::layup::resolve(doc, built, def, *id, body_of)?;
    Top::new(&laid.with(&[])).map_err(|e| Failure {
        key: "err_layup",
        detail: Some(Detail::raw(e.to_string())),
    })
}
