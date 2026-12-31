// SPDX-License-Identifier: AGPL-3.0-or-later
//! The profile of a pocket that takes away what is outside its closed
//! outline (docs/design/extrude-ends.md §4): a square round the body with the
//! outline as a hole. What the outline itself leaves open goes too.

use super::{closed_profile, oblique, Profile};
use crate::body::{Body, Failure};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, Extrusion, FeatureId};
use crate::profile_source::Found;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::profile;
use kangal_kernel::transform::Transform;

/// The element that names the square: no element of a
/// sketch has it. Its side faces lie
/// outside the body, so only the floor carries the name.
const SQUARE: ElementId = ElementId(0);

pub(super) fn profile(
    doc: &Document,
    built: &Build,
    found: &Found,
    ext: &Extrusion,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<Profile, Failure> {
    let input = body.ok_or("err_pocket_no_body")?;
    let inside = closed_profile(found)?;
    let plane = found.plane;
    let n = plane.normal();
    let along = match &ext.direction {
        Some(r) => oblique(doc, built, n, r, feature, body, motion)?,
        None => n,
    };
    let (lo, hi) = crate::body::room(&input.solid).ok_or("err_pocket_no_body")?;
    // The body as the extrusion sees it, on the plane of the outline.
    let corners = (0..8).map(|k| {
        let p = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        plane.project(p - along * ((p - plane.origin).dot(n) / along.dot(n)))
    });
    let outline = inside.outline(0.0).into_iter().map(|p| plane.project(p));
    let (a, b) = corners.chain(outline).fold(
        (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
        |(a, b), p| (a.min(p), b.max(p)),
    );
    let (a, b) = (a - DVec2::ONE, b + DVec2::ONE);
    let square = [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)];
    let elements = found.sketch.profile_elements();
    let mut curves: Vec<SketchEntity> = elements.iter().map(|e| e.curve.clone()).collect();
    let mut ids: Vec<ElementId> = elements.iter().map(|e| e.id).collect();
    for k in 0..4 {
        curves.push(SketchEntity::Line {
            a: square[k],
            b: square[(k + 1) % 4],
        });
        ids.push(SQUARE);
    }
    let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    Ok(Profile::closed(plane, regions, ids))
}
