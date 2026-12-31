// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pad or pocket with a Thick Profile (Thin Pad and Thin Pocket,
//! docs/design/part-options.md §1): the profile's curves thickened before
//! they are extruded, and Merge ends, which carries the open ends of the
//! wall on along their tangents to the material.

use super::{Kind, Profile};
use crate::body::{self, Body, Failure};
use crate::doc::{Document, Extrusion, FeatureId, LimitType, ThinProfile};
use crate::naming::{FaceName, Role};
use crate::profile_source::Found;
use crate::sketch::SketchEntity;
use crate::thin_profile::{thicken, OpenEnd};
use glam::DVec2;
use kangal_kernel::boolean::Operation;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{Loop, Region};
use kangal_kernel::rib::{merged_end, EndFace, SweepTag};
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;

/// The curves of `found` thickened, and the open ends of the wall.
pub(super) fn profile(
    found: &Found,
    thin: &ThinProfile,
) -> Result<(Profile, Vec<OpenEnd>), Failure> {
    let mut curves = Vec::new();
    let mut ids = Vec::new();
    for e in found.sketch.profile_elements() {
        if !matches!(e.curve, SketchEntity::Point { .. }) {
            curves.push(e.curve.clone());
            ids.push(e.id);
        }
    }
    if curves.is_empty() {
        return Err("err_no_profile".into());
    }
    let (left, right) = thin.sides();
    let thick = thicken(&curves, &ids, left, right)?;
    let (roles, elements) = thick.names.into_iter().unzip();
    Ok((
        Profile {
            plane: found.plane,
            along: None,
            regions: thick.regions,
            elements,
            roles,
        },
        thick.ends,
    ))
}

/// `tool` with the open `ends` of its wall carried on to the material of
/// `body` (Merge ends): each end's rectangle extruded along the profile's
/// tangent until it meets the material (a pad) or leaves it (a pocket). An
/// end with no material ahead stays as it is. Dimension limits only, square
/// to the sketch and without draft: the end is a rectangle then.
#[allow(clippy::too_many_arguments)]
pub(super) fn merged(
    doc: &Document,
    profile: &Profile,
    ends: &[OpenEnd],
    thin: &ThinProfile,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    tool: Body,
) -> Result<Body, Failure> {
    let Some(body) = body.filter(|_| thin.merge_ends && !ends.is_empty()) else {
        return Ok(tool);
    };
    let (first, second) = (ext.first_limit(), ext.second_limit());
    let square = ext.direction.is_none() && ext.draft.is_none();
    if !square || first.kind != LimitType::Dimension || second.kind != LimitType::Dimension {
        return Err("err_thin_merge_dimension".into());
    }
    let s = kind.sign(ext.reversed);
    let (a, b) = (s * first.length, -s * second.length);
    let (h0, h1) = (a.min(b), a.max(b));
    let (low, high) = if a > b {
        (Role::StartCap, Role::EndCap)
    } else {
        (Role::EndCap, Role::StartCap)
    };
    let n = profile.plane.normal();
    let mut out = tool;
    for end in ends {
        let width = end.left.distance(end.right);
        if width <= tol::LINEAR {
            continue;
        }
        let across = (end.right - end.left) / width;
        // The end's own plane: x across the wall, y along the extrusion.
        let plane = Plane {
            origin: profile.plane.point(end.left, 0.0),
            x: profile.plane.x * across.x + profile.plane.y * across.y,
            y: n,
        };
        let region = Region {
            outer: Loop::polygon(
                vec![
                    DVec2::new(0.0, h0),
                    DVec2::new(width, h0),
                    DVec2::new(width, h1),
                    DVec2::new(0.0, h1),
                ],
                vec![0, 1, 2, 3],
            ),
            holes: Vec::new(),
        };
        let out_dir = profile.plane.x * end.out.x + profile.plane.y * end.out.y;
        let extension = merged_end(
            &plane,
            &[region],
            &Transform::identity(),
            out_dir,
            &body.solid,
            kind == Kind::Pad,
        )
        .map_err(|_| Failure::from("err_rib_merge_no_material"))?;
        let Some(m) = extension else { continue };
        let side = |role| FaceName::new(feature, role, end.element, 0);
        let mut names: Vec<FaceName> = m
            .faces
            .iter()
            .map(|f| match f {
                EndFace::Extension(SweepTag::Side { curve, .. }) => match curve {
                    0 => side(low),
                    1 => side(Role::OtherSide),
                    2 => side(high),
                    _ => side(Role::Side),
                },
                EndFace::Extension(_) => side(Role::Side),
                EndFace::Body(i) => body.faces[*i],
            })
            .collect();
        body::number_pieces(&m.solid, &mut names);
        let extension = Body::new(m.solid, names);
        out = body::combine(doc, Operation::Unite, &out, &extension)?.ok_or("err_bool_result")?;
    }
    Ok(out)
}
