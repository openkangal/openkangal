// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges of a surface rounded (docs/design/fillet-options.md §12): what an
//! Edge Fillet does to a body, done to a sheet in a geometrical set.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{ChamferObject, Document, EdgeFillet, FeatureId, Reference};
use crate::wireframe::BodyOf;
use kangal_kernel::brep::BodyKind;
use serde::{Deserialize, Serialize};

/// Edges of one surface with a round along each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkinFillet {
    /// The surface, as a whole (`Plane` of its feature).
    pub surface: Option<Reference>,
    /// The edges, by name in that surface, and everything a round may have.
    pub fillet: EdgeFillet,
}

impl Default for SkinFillet {
    fn default() -> Self {
        SkinFillet {
            surface: None,
            fillet: EdgeFillet::new(Vec::new()),
        }
    }
}

impl SkinFillet {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let f = &self.fillet;
        let points = f.variable.iter().flat_map(|v| &v.points);
        self.surface
            .iter()
            .flat_map(|r| r.features())
            .chain(f.objects.iter().flat_map(ChamferObject::features))
            .chain(points.flat_map(|p| p.vertex.faces.iter().map(|x| x.feature)))
            .chain(f.options.references())
    }
}

/// The surface of `def` with its edges rounded, named for `feature`: the
/// rounds are its `Fillet` and `FilletCorner` faces, the others copies of the
/// surface's.
pub fn skin_fillet(
    doc: &Document,
    built: &Build,
    def: &SkinFillet,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let surface = def.surface.as_ref().ok_or("err_gsd_missing")?;
    let owner = *surface.features().last().ok_or("err_ref_missing")?;
    let sheet = body_of(owner).ok_or("err_upstream")?;
    if sheet.solid.kind() != Some(BodyKind::Sheet) {
        return Err("err_offset_not_surface".into());
    }
    let mut lost = None;
    let made =
        crate::dress_up::fillet_noted(doc, built, &def.fillet, feature, Some(&sheet), &mut lost)?;
    // An edge that is gone is no round fewer: the surface would be another.
    if let Some(gone) = lost {
        return Err(gone);
    }
    let is_own = |i: usize| made.faces[i].feature == feature;
    let old = (0..made.faces.len()).filter(|&i| !is_own(i));
    let mut copies =
        crate::operations::copied(old.map(|i| (made.faces[i], 1)), feature).into_iter();
    let names = (0..made.faces.len())
        .filter_map(|i| {
            if is_own(i) {
                Some(made.faces[i])
            } else {
                copies.next()
            }
        })
        .collect();
    Ok(Body::new(made.solid, names))
}
