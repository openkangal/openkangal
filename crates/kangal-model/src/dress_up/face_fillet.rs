// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face-Face Fillet: a round of a given radius between two faces of the body
//! that need not touch (docs/design/fillet-options.md §6).

use super::options::meet_words;
use super::{count_kernel_run, faces_words, law_kind, named, Origin};
use crate::body::{face_words, Body, Detail, Failure};
use crate::doc::{Document, FaceFillet, FaceFilletSize, FeatureId};
use crate::naming::{FaceName, Role};
use kangal_kernel::fillet::{self as kf, FilletError, FilletFace, SectionShape};

/// Whether the values can make any fillet; else the i18n key of why not.
pub fn check_face_fillet(data: &FaceFillet) -> Result<(), &'static str> {
    let fits = |r: f64| r.is_finite() && r > 0.0;
    match data.size {
        FaceFilletSize::Radius if !fits(data.radius) => return Err("err_fillet_radius"),
        FaceFilletSize::TwoRadii if !(fits(data.radius) && fits(data.end_radius)) => {
            return Err("err_fillet_radius")
        }
        FaceFilletSize::HoldCurve if data.hold.is_empty() => return Err("err_face_fillet_hold"),
        _ => {}
    }
    let [least, most] = SectionShape::RANGE;
    match data.shape() {
        SectionShape::Conic(v) | SectionShape::Curvature(v) if !(least..=most).contains(&v) => {
            Err("err_fillet_shape")
        }
        _ => Ok(()),
    }
}

/// The size of the ball, its held edges found on `body`.
fn ball_size(doc: &Document, data: &FaceFillet, body: &Body) -> Result<kf::BallSize, Failure> {
    Ok(match data.size {
        FaceFilletSize::Radius => kf::BallSize::Even,
        FaceFilletSize::TwoRadii => kf::BallSize::To(data.end_radius, law_kind(data.variation)),
        FaceFilletSize::HoldCurve => {
            let mut edges = Vec::new();
            for name in &data.hold {
                let pieces = body.resolve_edge_pieces(name).map_err(|_| Failure {
                    key: "err_face_fillet_hold_lost",
                    detail: Some(meet_words(doc, name)),
                })?;
                edges.extend(pieces);
            }
            kf::BallSize::Hold(edges)
        }
    })
}

/// The body with the Face-Face Fillet of `feature` applied. The two faces
/// keep their names, what lay between them is gone; the round is
/// `Role::Fillet` element 1 of the feature. A case the kernel cannot make is
/// a failure naming the faces, never a broken solid.
pub fn face_fillet(
    doc: &Document,
    data: &FaceFillet,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_fillet_no_body")?;
    let [a, b] = data.faces[..] else {
        return Err("err_face_fillet_faces".into());
    };
    check_face_fillet(data)?;
    let face = |name: &FaceName| {
        body.resolve_face(name).map_err(|_| Failure {
            key: "err_face_fillet_lost",
            detail: Some(face_words(doc, name)),
        })
    };
    let faces = [face(&a)?, face(&b)?];
    let size = ball_size(doc, data, body)?;
    count_kernel_run();
    let spec = kf::FaceFillet {
        radius: data.radius,
        shape: data.shape(),
    };
    let done = kangal_kernel::recent::run(
        "face_fillet",
        &[&body.solid],
        &(faces, &spec, &size),
        || kf::fillet_faces_sized(&body.solid, faces, &spec, &size),
    )
    .map_err(|e| {
        let (key, detail) = match &e {
            FilletError::Unsupported { what, .. } => (
                "err_face_fillet_unsupported",
                Some(faces_words(doc, body, &faces).because(what)),
            ),
            FilletError::DoesNotFit { faces } => {
                ("err_face_fillet_fit", Some(faces_words(doc, body, faces)))
            }
            FilletError::BadRadius => ("err_fillet_radius", None),
            FilletError::BadShape => ("err_fillet_shape", None),
            FilletError::InvalidInput(_) | FilletError::UnknownEdge(_) => ("err_bool_input", None),
            _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
        };
        Failure { key, detail }
    })?;
    let edge = done.edges.first().copied().unwrap_or(0);
    let origins = done
        .faces
        .iter()
        .map(|origin| match origin {
            FilletFace::Input { face, .. } => Origin::Input(*face),
            FilletFace::Fillet { edge, merged } => Origin::Edge {
                role: Role::Fillet,
                edge: *edge,
                merged,
            },
            _ => Origin::Corner(Role::FilletCorner),
        })
        .collect();
    let through = [(edge, 0)];
    Ok(named(body, feature, &through, done.solid, origins, None))
}
