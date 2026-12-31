// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first wall: a plate from a profile.

use super::*;

fn check_plane(plane: &Plane) -> Result<(), SheetError> {
    let unit = |v: DVec3| (v.length() - 1.0).abs() < 1e-9;
    if unit(plane.x) && unit(plane.y) && plane.x.dot(plane.y).abs() < 1e-9 {
        Ok(())
    } else {
        Err(SheetError::BadValue(
            "the profile plane must have unit, orthogonal axes",
        ))
    }
}

/// A plate: the closed profile `curves` (in the frame of `plane`, one
/// domain, holes allowed) thickened by `T` to `side`. Loops are found with
/// tolerance `tol`, as for a pad.
pub fn plate_from_curves(
    plane: &Plane,
    curves: &[Curve2],
    tol: f64,
    params: &SheetParams,
    side: MaterialSide,
) -> Result<Plate, SheetError> {
    let mut found = regions(&find_loops(curves, tol));
    match found.len() {
        0 => Err(SheetError::NoProfile),
        1 => plate(plane, found.remove(0), params, side),
        n => Err(SheetError::SeveralDomains(n)),
    }
}

/// The records of a plate, its solid not made.
pub(super) fn plate_records(
    plane: &Plane,
    region: Region,
    params: &SheetParams,
    side: MaterialSide,
) -> Result<SheetPart, SheetError> {
    params.validate()?;
    check_plane(plane)?;
    let t = params.thickness;
    let offset = match side {
        MaterialSide::Positive => 0.0,
        MaterialSide::Negative => -t,
        MaterialSide::Symmetric => -t / 2.0,
    };
    Ok(SheetPart {
        params: *params,
        offset,
        walls: vec![Wall {
            plane: *plane,
            region,
            cuts: Vec::new(),
            stamps: Vec::new(),
            marks: Vec::new(),
        }],
        bends: Vec::new(),
        formed: None,
    })
}

/// A plate: `region` (in the frame of `plane`, as made by
/// [`crate::profile::regions`]) thickened by `T` to `side`.
pub fn plate(
    plane: &Plane,
    region: Region,
    params: &SheetParams,
    side: MaterialSide,
) -> Result<Plate, SheetError> {
    let part = plate_records(plane, region, params, side)?;
    let solid = part.solid()?;
    Ok(Plate { part, solid })
}

/// Unit outward normal (in the wall's plane coordinates) of the edge from
/// `a` to `b` of a counter-clockwise outer loop.
pub(super) fn outward(a: DVec2, b: DVec2) -> DVec2 {
    let e = (b - a).normalize();
    DVec2::new(e.y, -e.x)
}
