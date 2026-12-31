// SPDX-License-Identifier: AGPL-3.0-or-later
//! One Thread/Tap on several cylindrical faces (docs/design/thread_tap.md,
//! "Several faces"): the size and the bottom are chosen once; each further
//! face starts at the flat end it has itself and is resolved like the first.

use super::{lateral, resolve, Lateral, ThreadGeometry};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference, ThreadTap};
use crate::naming::{SubName, SubRef};
use glam::DVec3;

/// How far the radii of the faces may differ (mm).
const RADIUS: f64 = 0.01;

/// Does `face` go with the first one: a cylinder of the same kind (hole or
/// shaft) and radius?
pub fn goes_with(body: &Body, first: &Reference, face: &Reference) -> Result<(), Failure> {
    let (a, b) = (lateral(body, first)?, lateral(body, face)?);
    if a.hole != b.hole || (a.radius - b.radius).abs() > RADIUS {
        return Err("err_thread_tap_other_size".into());
    }
    Ok(())
}

/// The flat face at an end of `cyl` where the thread starts: one that touches
/// the lateral face `on` and is square to its axis, looking the way `like`
/// does when both ends have one.
fn end_face(body: &Body, on: &Reference, cyl: &Lateral, like: DVec3) -> Option<Reference> {
    let Reference::Sub(name) = on else {
        return None;
    };
    let SubRef::Face(index) = body.resolve(name).ok()? else {
        return None;
    };
    let solid = &body.solid;
    let edges = solid.faces[index].loops.iter().flatten();
    let beside = edges.flat_map(|ce| solid.edge_faces(ce.edge));
    let flat = beside.filter_map(|f| {
        let n = solid.faces[f].plane()?.normal();
        // Out of the end it bounds: a floor of a blind hole looks inward.
        let at = (solid.faces[f].plane()?.origin - cyl.axis_origin).dot(cyl.axis);
        let up = if at > (cyl.low + cyl.high) / 2.0 {
            cyl.axis
        } else {
            -cyl.axis
        };
        (n.dot(up) > 1.0 - 1e-9).then_some((n.dot(like), f))
    });
    let best = flat.max_by(|a, b| a.0.total_cmp(&b.0))?.1;
    Some(Reference::Sub(SubName::Face(body.faces[best])))
}

/// The threads of `data`: the first face's, then those of the further faces.
/// A further face the thread does not fit is left out; the last word says why
/// for the first such one.
pub fn resolve_all(
    doc: &Document,
    built: &Build,
    data: &ThreadTap,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<(Vec<ThreadGeometry>, Option<Failure>), Failure> {
    let first = resolve(doc, built, data, feature, input)?;
    let mut out = vec![first];
    let mut note = None;
    let (Some(body), Some(main)) = (input, &data.lateral) else {
        return Ok((out, note));
    };
    for face in &data.more {
        let one = || -> Result<ThreadGeometry, Failure> {
            let later = |f: &FeatureId| feature.is_some_and(|me| doc.is_downstream(*f, me));
            if face.features().iter().any(later) {
                return Err("err_ref_later".into());
            }
            goes_with(body, main, face)?;
            let cyl = lateral(body, face)?;
            let limit = end_face(body, face, &cyl, -out[0].direction);
            let limit = limit.ok_or("err_thread_tap_no_end_face")?;
            let alone = ThreadTap {
                lateral: Some(face.clone()),
                limit: Some(limit),
                reversed: false,
                more: Vec::new(),
                ..data.clone()
            };
            resolve(doc, built, &alone, feature, input)
        };
        match one() {
            Ok(thread) => out.push(thread),
            Err(why) => {
                let named = match face {
                    Reference::Sub(SubName::Face(name)) => {
                        let name = crate::body::face_words(doc, name);
                        let said = [Some(name), why.detail].into_iter().flatten();
                        Some(crate::body::Detail::join(said, ": "))
                    }
                    _ => why.detail,
                };
                note.get_or_insert(Failure {
                    key: why.key,
                    detail: named,
                });
            }
        }
    }
    Ok((out, note))
}
