// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform by a raised area (docs/design/ducts-and-edits.md §4).

use super::*;
use kangal_kernel::brep::Solid;
use kangal_kernel::deform::{raised, RaiseError};

/// `element` with the area inside the outline moved off its face.
pub(super) fn raise(
    doc: &Document,
    built: &Build,
    def: &Deform,
    element: &Solid,
    body_of: BodyOf,
) -> Result<Solid, Failure> {
    let outline = def.outline.as_ref().ok_or("err_gsd_missing")?;
    let outline = curves(doc, built, body_of, outline)?;
    if element.faces.is_empty() {
        return Err("err_deform_raise_face".into());
    }
    let height = if def.reversed {
        -def.distance
    } else {
        def.distance
    };
    raised(element, &outline, height, def.soft).map_err(|e| match e {
        RaiseError::BadValue => "err_deform_value".into(),
        RaiseError::Open => "err_deform_raise_open".into(),
        RaiseError::Corner { .. } => "err_deform_raise_corner".into(),
        RaiseError::Off { .. } => "err_deform_raise_off".into(),
        RaiseError::Opening => "err_deform_raise_opening".into(),
        RaiseError::Room { width } => with("err_deform_raise_room", format!("{width:.3} mm")),
        RaiseError::Middle => "err_deform_raise_middle".into(),
        RaiseError::Fit(e) => super::deform::failed(e),
        e @ RaiseError::InvalidResult(_) => with("err_gsd_failed", e.to_string()),
    })
}
