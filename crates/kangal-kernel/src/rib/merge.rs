// SPDX-License-Identifier: AGPL-3.0-or-later
//! Merge ends: the end of a rib or a slot carried on, straight along the
//! end tangent, up to the material (docs/design/rib_slot.md §4).
//!
//! The end section is extruded far past the body. For a rib the part of
//! that extension in the air the body closes off is kept
//! ([`crate::stiffener::fill`]): the rib runs on until it meets the
//! material; an end with no material ahead stays as it is. For a slot the part of the extension inside the body that
//! touches the end section is kept: the slot runs on until it leaves the
//! material.

use super::{extrude_placed, SweepError, SweepTag};
use crate::boolean::{intersect, BooleanResult, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::check_solid;
use crate::geom::Plane;
use crate::profile::{triangulate, Region};
use crate::stiffener::{fill, FillError, FillFace};
use crate::transform::Transform;
use crate::up_to::lumps_of;
use glam::{DVec2, DVec3};

/// Where a face of a merged end comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndFace {
    /// A face (or a piece of one) of the extension: the end section swept
    /// along the end tangent, tagged as a sweep's faces.
    Extension(SweepTag),
    /// A face (or a piece of one) of the body.
    Body(FaceId),
}

/// The extension of a merged end. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub solid: Solid,
    /// Where every face of `solid` comes from (same indices).
    pub faces: Vec<EndFace>,
}

/// Why an end cannot be merged.
fn failed(_: impl std::fmt::Debug) -> SweepError {
    SweepError::Unsupported("the end cannot be carried on to the material")
}

/// A point well inside every region (the middle of its largest triangle).
fn inner_points(regions: &[Region]) -> Vec<DVec2> {
    regions
        .iter()
        .filter_map(|r| {
            let holes: Vec<Vec<DVec2>> = r.holes.iter().map(|h| h.outline()).collect();
            let (pts, tris) = triangulate(&r.outer.outline(), &holes);
            tris.iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| pts[i]);
                    ((b - a).perp_dot(c - a).abs(), (a + b + c) / 3.0)
                })
                .max_by(|x, y| x.0.total_cmp(&y.0))
                .map(|(_, p)| p)
        })
        .collect()
}

/// The extension of a sweep's end: the profile `regions` in `plane`,
/// carried by `place` (the section at the end), extruded along the unit
/// `dir` up to `body`. `adds` for a rib (the extension stops where it meets
/// the material), not for a slot (it stops where it leaves it). `None` when
/// there is nothing to add: a rib end already in the material or with no
/// material ahead (a free end stays as it is), a slot end already in the
/// air.
pub fn merged_end(
    plane: &Plane,
    regions: &[Region],
    place: &Transform,
    dir: DVec3,
    body: &Solid,
    adds: bool,
) -> Result<Option<Merged>, SweepError> {
    let Some((lo, hi)) = body
        .vertices
        .iter()
        .fold(None, |b: Option<(DVec3, DVec3)>, &p| {
            Some(b.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))))
        })
    else {
        return Ok(None);
    };
    let start = place.point(plane.origin);
    let length = 2.0 * (hi - lo).length() + 2.0 * start.distance((lo + hi) / 2.0) + 10.0;
    let ext = extrude_placed(plane, regions, place, dir, length)?;
    let anchors: Vec<DVec3> = inner_points(regions)
        .into_iter()
        .map(|p| place.point(plane.point(p, 0.0)))
        .collect();
    if anchors.is_empty() {
        return Err(SweepError::Empty);
    }
    if adds {
        let far: Vec<bool> = ext
            .tags
            .iter()
            .map(|t| matches!(t, SweepTag::EndCap { .. }))
            .collect();
        return match fill(&ext.solid, &far, &anchors, body) {
            Ok(filled) => Ok(Some(Merged {
                faces: filled
                    .faces
                    .iter()
                    .map(|f| match *f {
                        FillFace::Tool(i) => EndFace::Extension(ext.tags[i].clone()),
                        FillFace::Body(i) => EndFace::Body(i),
                    })
                    .collect(),
                solid: filled.solid,
            })),
            // The end lies in the material already, the extension meets none at
            // all, or part of the end runs on into the air: under Merge rib's
            // ends, an end is carried on only where there is material ahead and a
            // free end stays as it is.
            Err(FillError::NoMaterial | FillError::StartsInMaterial | FillError::Through) => {
                Ok(None)
            }
            Err(e) => Err(failed(e)),
        };
    }
    let (inside, history) = match intersect(&ext.solid, body).map_err(failed)? {
        BooleanResult::Solid { solid, history } => (solid, history),
        BooleanResult::Empty => return Ok(None),
    };
    // The lumps that touch the end section: a face of theirs comes from
    // the near cap of the extension.
    let keep: Vec<usize> = (0..inside.lumps.len())
        .filter(|&l| {
            inside.lumps[l]
                .shells
                .iter()
                .flat_map(|&sh| inside.shells[sh].faces.iter().copied())
                .any(|f| {
                    let source = history.faces[f].source;
                    matches!(source.operand, Operand::A)
                        && matches!(ext.tags[source.face], SweepTag::StartCap { .. })
                })
        })
        .collect();
    if keep.is_empty() {
        return Ok(None);
    }
    let (solid, map) = lumps_of(&inside, &keep);
    check_solid(&solid).map_err(SweepError::InvalidResult)?;
    let faces = map
        .iter()
        .map(|&f| {
            let source = history.faces[f].source;
            match source.operand {
                Operand::A => EndFace::Extension(ext.tags[source.face].clone()),
                Operand::B => EndFace::Body(source.face),
            }
        })
        .collect();
    Ok(Some(Merged { solid, faces }))
}
