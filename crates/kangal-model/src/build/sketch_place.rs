// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a sketch lies: planes of supports, faces and tangent planes
//! (docs/design/sketch-frame.md).

use super::Build;
use crate::body::{self, Failure};
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, SubName, SubRef};
use crate::sketch::{Sketch, Support};
use crate::sketch_positioning::placed;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;

/// The plane a sketch support stands for, as of the end of the update (for
/// supports being chosen now: a plane, or a face of a displayed solid), in
/// the frame a sketch on it gets (on a plane the origin at the projection of
/// the part origin and the plane's own H / V; on a face the face's own frame,
/// [`made_face_frame`]).
pub fn support_plane(
    doc: &Document,
    built: &Build,
    support: &Support,
) -> Result<Plane, &'static str> {
    own_support_plane(doc, built, support, None).map(|p| place(doc, built, support, p))
}

/// The frame of a sketch on `plane`, the plane `support` stands for
/// (docs/design/sketch-frame.md). `built` holds the planes of the
/// sketches updated so far ([`made_face_frame`]).
pub fn place(doc: &Document, built: &Build, support: &Support, plane: Plane) -> Plane {
    if let Support::Face(name) = support {
        if let Some(frame) = made_face_frame(doc, built, name, &plane) {
            return frame;
        }
    }
    let face_framed = match support {
        Support::Face(_) | Support::TangentAt { .. } => true,
        Support::Plane(id) => crate::reference::plane_axes_from_face(doc, *id),
        Support::Frame { .. } => false,
    };
    support.sketch_frame(plane, face_framed)
}

/// The frame on face `name` of a pad or pocket, whose plane (normal
/// out of the material) is `plane` (measured; V is always normal x H):
/// - a cap (top, bottom, a pocket's floor) takes the profile sketch's H,
///   its origin projected onto the face;
/// - a side swept by a sketch line runs H along the line, from its start,
///   which is the origin (on the profile's plane), whichever way the
///   extrusion goes.
///
/// `None` for any other face (a copy of a pattern, a fillet's, a hole's,
/// an imported solid's, a side of a curve): it takes
/// [`crate::sketch::made_axes`]. `built` must hold the profile sketch's
/// plane, as it does once the feature is updated.
pub(crate) fn made_face_frame(
    doc: &Document,
    built: &Build,
    name: &FaceName,
    plane: &Plane,
) -> Option<Plane> {
    use crate::naming::Role;
    use crate::sketch::SketchEntity;
    if name.instance.is_some() {
        return None;
    }
    let n = plane.normal().try_normalize()?;
    let profile = doc.feature(name.feature)?.kind.extrusion()?.sketch;
    let sp = built.planes.iter().find(|p| p.0 == profile)?.1;
    let onto = |p: glam::DVec3| p - n * (p - plane.origin).dot(n);
    let (origin, h) = match name.role {
        Role::StartCap | Role::EndCap => {
            if sp.normal().try_normalize()?.cross(n).length() > 1e-9 {
                return None;
            }
            (onto(sp.origin), sp.x)
        }
        Role::Side => {
            let SketchEntity::Line { a, b } = doc.sketch(profile)?.element(name.element)?.curve
            else {
                return None;
            };
            let (a, b) = (sp.point(a, 0.0), sp.point(b, 0.0));
            let h = (b - a).try_normalize()?;
            if h.dot(n).abs() > 1e-9 {
                return None;
            }
            (onto(a), h)
        }
        _ => return None,
    };
    let h = (h - n * h.dot(n)).try_normalize()?;
    Some(Plane {
        origin,
        x: h,
        y: n.cross(h),
    })
}

/// Where a sketch expects the piece of its support face: the points of its
/// elements, in the frame each candidate face would give it (naming.md,
/// "Pieces of split faces").
#[doc(hidden)]
pub fn sketch_near<'a>(
    doc: &'a Document,
    built: &'a Build,
    sketch: &'a Sketch,
) -> impl Fn(&Solid, SubRef) -> Vec<glam::DVec3> + 'a {
    move |solid: &Solid, sub: SubRef| {
        let SubRef::Face(f) = sub else {
            return Vec::new();
        };
        let Some(plane) = solid.faces[f].plane() else {
            return Vec::new();
        };
        let made = match &sketch.support {
            Support::Face(name) => made_face_frame(doc, built, name, &plane),
            _ => None,
        };
        let plane = made.unwrap_or_else(|| sketch.support.sketch_frame(plane, true));
        sketch
            .elements
            .iter()
            .flat_map(|e| e.points())
            .map(|(_, p)| plane.point(p, 0.0))
            .collect()
    }
}

/// The plane of a support in its own frame (a face's plane as the kernel
/// gives it). For the support of `sketch` (when given), a support face
/// split in pieces is the piece the sketch lies on.
fn own_support_plane(
    doc: &Document,
    built: &Build,
    support: &Support,
    sketch: Option<&Sketch>,
) -> Result<Plane, &'static str> {
    match support {
        Support::Plane(id) => crate::reference::plane_feature(doc, built, *id),
        Support::Frame { system, part } => crate::reference::frame_plane(
            doc,
            built,
            crate::reference::FrameRef::of(*system, *part),
        ),
        Support::Face(name) => {
            let shape = built.shape(name.feature).ok_or("err_upstream")?;
            let near = sketch.map(|s| sketch_near(doc, built, s));
            let near = near.as_ref().map(|n| n as body::Near);
            let SubRef::Face(face) =
                body::resolve_named(&shape.named(), &SubName::Face(*name), near)?
            else {
                unreachable!("a face name resolves to a face")
            };
            // The plane with its normal out of the material.
            shape.solid.faces[face]
                .plane()
                .ok_or("err_support_not_planar")
        }
        Support::TangentAt { face: name, at } => {
            let shape = built.shape(name.feature).ok_or("err_upstream")?;
            let SubRef::Face(face) =
                body::resolve_named(&shape.named(), &SubName::Face(*name), None)?
            else {
                unreachable!("a face name resolves to a face")
            };
            tangent_plane(&shape.solid, face, *at)
        }
    }
}

/// The plane tangent to face `f` of `solid` at the point of it nearest
/// `at`, its normal out of the material, its origin at that point
///  (`Support::TangentAt`). On a planar face, the face's plane
/// through that point.
#[doc(hidden)]
pub fn tangent_plane(solid: &Solid, f: usize, at: [f64; 3]) -> Result<Plane, &'static str> {
    let face = &solid.faces[f];
    let at = glam::DVec3::from(at);
    if let Some(p) = face.plane() {
        let n = p.normal();
        return Ok(Plane {
            origin: at - n * (at - p.origin).dot(n),
            ..p
        });
    }
    let uv = face.surface.project(at);
    let origin = face.surface.eval(uv);
    let n = face
        .normal(uv)
        .try_normalize()
        .ok_or("err_support_not_planar")?;
    let x = n.any_orthonormal_vector();
    if !origin.is_finite() {
        return Err("err_support_not_planar");
    }
    Ok(Plane {
        origin,
        x,
        y: n.cross(x),
    })
}

/// The plane of a sketch: as resolved when the sketch was updated, or, for a
/// sketch the last update did not see, from its support now.
pub fn sketch_plane(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
) -> Result<Plane, &'static str> {
    if let Some((_, plane)) = built.planes.iter().find(|p| p.0 == sketch) {
        return Ok(*plane);
    }
    if built.failed(sketch) {
        return Err("err_upstream");
    }
    let sketch = doc.sketch(sketch).ok_or("err_no_profile")?;
    let plane = own_support_plane(doc, built, &sketch.support, Some(sketch))
        .map(|p| place(doc, built, &sketch.support, p))?;
    let body = crate::reference::final_body(built);
    placed(doc, built, &body, sketch.positioning.as_deref(), plane)
}

/// The plane of a sketch whose profile (or points) a feature consumes:
/// [`sketch_plane`], refused with `err_upstream` while the sketch is
/// unsolved (its geometry does not follow its constraints, features.md
/// §14), so the feature reports that an input failed.
pub fn profile_plane(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
) -> Result<Plane, &'static str> {
    if built.unsolved(sketch).is_some() {
        return Err("err_upstream");
    }
    sketch_plane(doc, built, sketch)
}

/// The failure of an unsolved sketch (inconsistent, or over-constrained): its
/// conflicting or redundant constraints by name (`Radius.5; Radius.7`, as MCP
/// and the tree name them), else the elements the solve blames.
pub(super) fn unsolved_failure(
    s: &crate::sketch::Sketch,
    u: &crate::constrain::Unsolved,
) -> Failure {
    use crate::body::{Detail, Word};
    let mut words = Vec::new();
    for c in &u.constraints {
        if !words.is_empty() {
            words.push(Word::Sep("; "));
        }
        let name = match s.constraint(*c) {
            Some(k) => k.name(),
            None => format!("Constraint.{}", c.0),
        };
        words.push(Word::Raw(name));
    }
    if words.is_empty() {
        for e in &u.elements {
            if !words.is_empty() {
                words.push(Word::Sep("; "));
            }
            words.push(Word::Element(e.0));
        }
    }
    Failure {
        key: if u.over {
            "err_sketch_over"
        } else {
            "err_sketch_unsolved"
        },
        detail: (!words.is_empty()).then_some(Detail(words)),
    }
}
