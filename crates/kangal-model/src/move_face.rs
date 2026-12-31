// SPDX-License-Identifier: AGPL-3.0-or-later
//! Move Face: faces of the body moved, turned or given another radius
//! (docs/design/move-face.md).
//!
//! Every face keeps its name, the moved ones too, so later features stay on
//! them. Where a moved face passes a neighbour a face can come in pieces;
//! these are numbered.

use crate::body::{self, face_center, face_words, Body, Detail, Failure, Lost};
use crate::build::Build;
use crate::command::number_text;
use crate::doc::{Document, FeatureId, MoveFace, MoveWay, Reference};
use crate::naming::FaceName;
use crate::transformation::resolve;
use glam::DVec3;
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::move_faces::{self as km, Motion, MoveError, MoveSpec};
use kangal_kernel::surface::Surface;

/// The input faces `faces` in words.
fn words(doc: &Document, body: &Body, faces: &[FaceId]) -> Option<Detail> {
    let mut faces = faces.to_vec();
    faces.sort_unstable();
    faces.dedup();
    let names = faces.iter().filter_map(|&f| body.faces.get(f));
    let all: Vec<Detail> = names.map(|n| face_words(doc, n)).collect();
    (!all.is_empty()).then(|| Detail::join(all, "; "))
}

/// A kernel refusal as the message of the failed feature; a place on the way
/// is told in the values of `data`.
fn failure(doc: &Document, body: &Body, data: &MoveFace, e: &MoveError) -> Failure {
    let faces = |f: &[FaceId]| words(doc, body, f);
    let far = |reached: f64| match data.way {
        MoveWay::Shift { distance, .. } => format!("{} mm", number_text(distance * reached, 3)),
        MoveWay::Turn { angle, .. } => {
            format!("{} deg", number_text(angle.to_degrees() * reached, 3))
        }
        MoveWay::Size { .. } => format!("{} %", number_text(100.0 * reached, 1)),
    };
    let (key, detail) = match e {
        MoveError::NoFaces => ("err_move_face_no_faces", None),
        MoveError::BadValue(_) => ("err_move_face_value", None),
        MoveError::Nothing => ("err_move_face_nothing", None),
        MoveError::NotRound { face } => ("err_move_face_not_round", faces(&[*face])),
        MoveError::Smooth { faces: f } => ("err_move_face_smooth", faces(&f[1..])),
        MoveError::Round { face } => ("err_move_face_round", faces(&[*face])),
        MoveError::Unsupported { faces: f, what } => (
            "err_move_face_unsupported",
            faces(f).map(|d| d.because(what)),
        ),
        MoveError::DoesNotFit { faces: f, reached } if *reached > 0.0 => (
            "err_move_face_reach",
            Some(match faces(f) {
                Some(d) => d.because(&far(*reached)),
                None => Detail::raw(far(*reached)),
            }),
        ),
        MoveError::DoesNotFit { faces: f, .. } => ("err_move_face_fit", faces(f)),
        MoveError::UsedUp { reached } => {
            ("err_move_face_used_up", Some(Detail::raw(far(*reached))))
        }
        MoveError::Apart { reached } => ("err_move_face_apart", Some(Detail::raw(far(*reached)))),
        MoveError::UnknownFace(_) | MoveError::InvalidInput(_) => ("err_bool_input", None),
        MoveError::InvalidResult(_) => ("err_bool_result", None),
    };
    Failure { key, detail }
}

/// The normal of face `f` out of the material at its middle, and that middle.
fn middle(solid: &Solid, f: FaceId) -> Option<(DVec3, DVec3)> {
    let face = &solid.faces[f];
    let uv = face.surface.project(face_center(solid, f));
    Some((face.surface.eval(uv), face.normal(uv).try_normalize()?))
}

/// The line through the middle of the flat face `f` along its longer side.
fn long_line(solid: &Solid, f: FaceId) -> Option<(DVec3, DVec3)> {
    let plane = solid.faces[f].plane()?;
    let points = solid.faces[f].loops.first()?.iter().map(|ce| {
        let e = &solid.edges[ce.edge];
        [e.eval(e.t0), e.eval(0.5 * (e.t0 + e.t1)), e.eval(e.t1)]
    });
    let points: Vec<DVec3> = points.flatten().collect();
    // Along the longest straight edge, else the plane's first axis.
    let edges = points.chunks(3).filter(|p| {
        let bent = (p[1] - 0.5 * (p[0] + p[2])).length();
        bent < 1e-9 * p[0].distance(p[2]).max(1.0)
    });
    let longest = edges.max_by(|a, b| a[0].distance(a[2]).total_cmp(&b[0].distance(b[2])));
    let dir = longest.and_then(|p| (p[2] - p[0]).try_normalize());
    let dir = dir.unwrap_or(plane.x);
    let side = plane.normal().cross(dir);
    let center = [dir, side].map(|d| {
        let (lo, hi) = points.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            let x = (*p - plane.origin).dot(d);
            (lo.min(x), hi.max(x))
        });
        d * (0.5 * (lo + hi))
    });
    Some((plane.origin + center[0] + center[1], dir))
}

/// How the first of `faces` moves in space.
pub fn motion(
    doc: &Document,
    built: &Build,
    body: &Body,
    data: &MoveFace,
    first: FaceId,
    feature: Option<FeatureId>,
) -> Result<Motion, Failure> {
    let at = |r: &Reference| resolve(doc, built, Some(body), feature, r);
    Ok(match &data.way {
        MoveWay::Shift {
            distance,
            direction,
        } => {
            let dir = match direction {
                Some(r) => at(r)?.direction().ok_or("err_move_face_direction")?,
                None if body.solid.faces[first].plane().is_some() => {
                    middle(&body.solid, first).ok_or("err_bool_input")?.1
                }
                None => return Err("err_move_face_needs_direction".into()),
            };
            Motion::Shift(dir.normalize_or_zero() * *distance)
        }
        MoveWay::Turn { angle, axis } => {
            let (origin, dir) = match axis {
                Some(r) => at(r)?.axis().ok_or("err_move_face_axis")?,
                None => long_line(&body.solid, first).ok_or("err_move_face_needs_axis")?,
            };
            Motion::Turn {
                origin,
                dir,
                angle: *angle,
            }
        }
        MoveWay::Size { radius } => Motion::Radius(*radius),
    })
}

/// The body with the faces of a Move Face moved. Faces that do not resolve
/// are named in `note`.
pub fn move_face_noted(
    doc: &Document,
    built: &Build,
    data: &MoveFace,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_move_face_no_body")?;
    let mut lost = Lost::default();
    let mut faces: Vec<FaceId> = Vec::new();
    for name in &data.faces {
        match body.resolve_faces(name) {
            Ok(found) => faces.extend(
                found
                    .into_iter()
                    .filter(|f| !faces.contains(f))
                    .collect::<Vec<_>>(),
            ),
            Err(key) => lost.add(key, face_words(doc, name)),
        }
    }
    let Some(&first) = faces.first() else {
        return Err(match lost.is_empty() {
            true => "err_move_face_no_faces".into(),
            false => lost.failure(),
        });
    };
    let spec = MoveSpec {
        motion: motion(doc, built, body, data, first, feature)?,
        faces,
        smooth: data.smooth,
    };
    *note = lost.note();
    crate::dress_up::count_kernel_run();
    let made = kangal_kernel::recent::run("move_faces", &[&body.solid], &spec, || {
        km::move_faces(&body.solid, &spec)
    })
    .map_err(|e| failure(doc, body, data, &e))?;
    let mut names: Vec<FaceName> = made.faces.iter().map(|f| body.faces[f.face]).collect();
    let mut merged = Vec::new();
    for (g, name) in &body.merged {
        if let Some(i) = made.faces.iter().position(|f| f.face == *g) {
            merged.push((i, *name));
        }
    }
    if made.events > 0 {
        body::number_pieces(&made.solid, &mut names);
    }
    Ok(Body {
        solid: made.solid,
        faces: names,
        merged,
        lone: Vec::new(),
    })
}

/// The radius of a bore, a pin or a round.
pub fn radius_of(body: &Body, name: &FaceName) -> Option<f64> {
    let f = body.resolve_face(name).ok()?;
    match &body.solid.faces[f].surface {
        Surface::Cylinder(c) => Some(c.radius),
        Surface::Torus(t) => Some(t.minor),
        Surface::Sphere(s) => Some(s.radius),
        _ => None,
    }
}

/// The faces of `body` like one of `faces` and not among them: bores, pins or
/// rounds of the same radius.
pub fn alike(body: &Body, faces: &[FaceName]) -> Vec<FaceId> {
    let ids: Vec<FaceId> = faces
        .iter()
        .filter_map(|n| body.resolve_face(n).ok())
        .collect();
    let mut out: Vec<FaceId> = ids
        .iter()
        .flat_map(|&f| km::alike(&body.solid, f))
        .filter(|f| !ids.contains(f))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
