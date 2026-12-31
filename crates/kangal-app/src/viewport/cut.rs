// SPDX-License-Identifier: AGPL-3.0-or-later
//! The live section in the view (docs/design/view-display.md, "Live
//! section"): what a ray meets of a body cut open. The shader cuts the
//! picture itself; the outline of the cut is `view_settings::outline`.

use super::finer::Finers;
use super::*;
use kangal_core::kernel::transform::Transform;

/// Where a ray first meets the triangles `shape` is drawn with: the
/// distance, the normal and the face.
fn meet(finers: &Finers, shape: &Built, ray: &Ray) -> Option<(f64, DVec3, usize)> {
    let Some(finer) = finers.of_shape(shape) else {
        let (d, tri) = shape.index.raycast(&shape.mesh, ray)?;
        let t = shape.mesh.tri(tri);
        return Some((d, t.normal, t.face as usize));
    };
    // The mesh stands where its body was made, not where this one is.
    let (_, at) = shape.base();
    let (d, tri) = finer.index.raycast(&finer.mesh, &there(ray, at))?;
    let t = &finer.mesh.tris[tri];
    let normal = at.map_or(t.normal, |at| at.direction(t.normal));
    Some((d, normal, t.face as usize))
}

/// `ray` as seen from a body that was moved by `at`.
fn there(ray: &Ray, at: Option<&Transform>) -> Ray {
    at.map_or(*ray, |t| {
        let back = t.inverse();
        Ray {
            origin: back.point(ray.origin),
            dir: back.vector(ray.dir),
        }
    })
}

/// Where a ray first meets what the section leaves of `shape`: the
/// distance, and the face; `None` for the filled cut itself.
pub(super) fn cast(
    session: &Session,
    finers: &Finers,
    shape: &Built,
    ray: &Ray,
) -> Option<(f64, Option<usize>)> {
    let section = &session.cx.view.section;
    if !section.cuts() {
        return meet(finers, shape, ray).map(|(d, _, face)| (d, Some(face)));
    }
    let solid = matches!(shape.solid.kind(), None | Some(BodyKind::Solid));
    for [a, b] in section.spans(ray) {
        let from = Ray {
            origin: ray.origin + ray.dir * a,
            dir: ray.dir,
        };
        let Some((d, normal, face)) = meet(finers, shape, &from) else {
            continue;
        };
        if a + d > b {
            continue;
        }
        // The far side of a face first: the ray entered inside the body.
        if solid && section.caps && ray.dir.dot(normal) > 0.0 {
            return Some((a, None));
        }
        return Some((a + d, Some(face)));
    }
    None
}

/// Whether what the section leaves of `shape` is met before `reach`.
pub(super) fn blocked(
    session: &Session,
    finers: &Finers,
    shape: &Built,
    ray: &Ray,
    reach: f64,
) -> bool {
    if session.cx.view.section.cuts() {
        cast(session, finers, shape, ray).is_some_and(|(d, _)| d < reach)
    } else if let Some(finer) = finers.of_shape(shape) {
        let ray = there(ray, shape.base().1);
        finer.index.blocked(&finer.mesh, &ray, reach)
    } else {
        shape.index.blocked(&shape.mesh, ray, reach)
    }
}
