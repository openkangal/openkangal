// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sew Surface (Part Design, docs/design/sew-surface.md): a surface made part
//! of the body's boundary, the material between the surface and the body added
//! or removed, built on [`kangal_kernel::sew_surface`].
//!
//! A surface whose boundary lies on the body's faces adds the material
//! it closes off outside the body (a dome on a lid) or removes what it
//! closes off inside (a dent); one that cuts the body through keeps the
//! side its normal points to, or the other one (`other_side`).
//!
//! Names: the body's faces keep their names (pieces numbered); the
//! surface's faces are copied by the feature (copy 1), as Close Surface
//! names them.

use crate::body::{self, Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::operations::BodyOf;
use kangal_kernel::boolean::split::Keep;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::sew_surface::{sew_surface, SewError};
use serde::{Deserialize, Serialize};

/// A Sew Surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SewSurface {
    /// A whole surface; `None` until one is picked.
    pub surface: Option<Reference>,
    /// For a surface cutting the body through, and one whose boundary runs
    /// round the body: keep the side its normal points away from (the arrow
    /// clicked).
    #[serde(default)]
    pub other_side: bool,
}

impl SewSurface {
    pub fn new() -> SewSurface {
        SewSurface::default()
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.surface.iter().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.surface.iter_mut()
    }
}

fn failed(e: SewError) -> Failure {
    let key = match &e {
        SewError::Kind | SewError::InvalidInput(_) => "err_cut_not_surface",
        SewError::Closed => "err_sew_closed",
        SewError::Partial => "err_sew_partial",
        SewError::Inside => "err_sew_inside",
        SewError::OnFaces => "err_sew_on_faces",
        SewError::Empty => "err_sew_empty",
        SewError::NotParted => "err_sew_parted",
        SewError::Split(kangal_kernel::boolean::split::SplitError::NotThrough) => {
            "err_cut_not_through"
        }
        _ => {
            return Failure {
                key: "err_sew_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The body's solid after a Sew Surface.
pub fn sew(
    doc: &Document,
    built: &Build,
    def: &SewSurface,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let input = input.ok_or("err_sew_no_body")?;
    let r = def.surface.as_ref().ok_or("err_sew_no_surface")?;
    // A face or an edge of a surface result stands for the surface.
    let whole = match r {
        Reference::Sub(_) => match r.features().last() {
            Some(&id)
                if doc
                    .feature(id)
                    .is_some_and(|f| f.kind.is_geometry_feature()) =>
            {
                Reference::Plane(id)
            }
            _ => return Err("err_cut_not_surface".into()),
        },
        r => r.clone(),
    };
    let sheet = crate::operations::input(doc, built, &whole, body_of)?;
    if sheet.solid.kind() != Some(BodyKind::Sheet) {
        return Err("err_cut_not_surface".into());
    }
    let keep = if def.other_side {
        Keep::Back
    } else {
        Keep::Front
    };
    let made = sew_surface(&input.solid, &sheet.solid, keep).map_err(failed)?;
    let me = feature.unwrap_or(FeatureId(0));
    let copied = Body::new(
        sheet.solid.clone(),
        crate::operations::copied(sheet.faces.iter().map(|n| (*n, 1)), me),
    );
    Ok(body::from_history(
        made.solid,
        &made.history,
        input,
        &copied,
    ))
}
