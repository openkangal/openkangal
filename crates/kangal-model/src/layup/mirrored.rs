// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layup that is the picture of another one in a plane and follows it
//! (docs/design/composites.md, "A mirrored layup").

use super::{resolve, Laid};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::wireframe::BodyOf;
use kangal_kernel::transform::Transform;
use kangal_layup::area::Area;
use kangal_layup::skin::Skin;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Whose picture a layup is. Its own surface, plies and materials do not count.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mirrored {
    pub layup: FeatureId,
    pub plane: Reference,
}

/// The first layup as it is now, mirrored: surface, directions, plies with
/// their pieces, and what is kept free.
pub(super) fn laid(
    doc: &Document,
    built: &Build,
    def: &Mirrored,
    body_of: BodyOf,
) -> Result<Laid, Failure> {
    let Some(FeatureKind::Layup(first)) = doc.feature(def.layup).map(|f| &f.kind) else {
        return Err("err_layup_mirror_none".into());
    };
    // No row of pictures of pictures, which a damaged file could close to a
    // ring; and a core has no plies.
    if first.mirrored.is_some() || first.makes_core() {
        return Err("err_layup_mirror_first".into());
    }
    let own = resolve(doc, built, first, def.layup, body_of)?;
    let plane = crate::wireframe::plane(doc, built, body_of, &def.plane)?;
    let mirror = Transform::mirror(&plane);
    let areas = |all: &[Area]| -> Vec<Area> { all.iter().map(|a| a.mirrored(&mirror)).collect() };
    let sheet = own.sheet.solid.transformed(&mirror);
    Ok(Laid {
        skin: Skin::new(&sheet, first.flip).map_err(super::build::failed)?,
        sheet: Arc::new(Body::new(sheet, own.sheet.faces.clone())),
        rosette: own.rosette.mirrored(&mirror),
        plies: own.plies.iter().map(|p| p.mirrored(&mirror)).collect(),
        pieces: own.pieces.iter().map(|p| areas(p)).collect(),
        kept: areas(&own.kept),
        // The solid it was made from is the other one.
        source: None,
        ..own
    })
}
