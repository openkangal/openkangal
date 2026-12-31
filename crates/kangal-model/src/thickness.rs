// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Thickness feature: chosen faces of the body moved along their
//! normal, adding or removing material (docs/design/thickness.md).
//!
//! The faces it names are names in the body as it is before the
//! thickness. The kernel keeps the faces, so every one keeps its name (the
//! moved ones too): a sketch or a later feature on a thickened face follows
//! it. The step where a thickened face ends beside a tangent neighbour is a
//! new face, a side of the thickness ([`step_name`]).

use crate::body::{face_words, number_pieces, Body, Detail, Failure, Lost};
use crate::doc::{Document, FeatureId, Thickness};
use crate::naming::{FaceName, Role};
use kangal_kernel::brep::FaceId;
use kangal_kernel::thickness::{self as kt, ThicknessError, ThicknessFace, ThicknessSpec};

/// The name of a step the thickness `feature` makes at the end of the moved
/// face called `of`: a side of the thickness, with the element of `of`.
/// Several steps of one name are told apart by `piece`.
pub fn step_name(of: FaceName, feature: FeatureId) -> FaceName {
    FaceName {
        feature,
        role: Role::Side,
        piece: 0,
        instance: None,
        seen: None,
        ..of
    }
}

/// The input faces `faces` in words.
fn faces_words(doc: &Document, body: &Body, faces: &[FaceId]) -> Detail {
    Detail::join(
        faces
            .iter()
            .filter_map(|&f| body.faces.get(f))
            .map(|n| face_words(doc, n)),
        "; ",
    )
}

/// The names merged into the faces of `body`, where those faces are in the
/// result.
fn merged(body: &Body, faces: &[ThicknessFace]) -> Vec<(usize, FaceName)> {
    let at = |g: FaceId| faces.iter().position(|f| f.face == g && !f.step);
    let own = body.merged.iter();
    own.filter_map(|&(g, name)| Some((at(g)?, name))).collect()
}

/// A kernel refusal as the message of a failed thickness, naming the
/// faces.
fn failure(doc: &Document, body: &Body, e: &ThicknessError) -> Failure {
    let faces = |f: &[FaceId]| Some(faces_words(doc, body, f));
    let (key, detail) = match e {
        ThicknessError::NoFaces => ("err_thickness_no_faces", None),
        ThicknessError::BadValue(_) => ("err_thickness_value", None),
        ThicknessError::UnsupportedSurface { face, what } => (
            "err_thickness_surface",
            Some(faces_words(doc, body, &[*face]).because(what)),
        ),
        ThicknessError::CannotIgnore { faces: f } => ("err_thickness_ignore", faces(f)),
        ThicknessError::Curvature { face, radius } => (
            "err_thickness_curvature",
            Some(faces_words(doc, body, &[*face]).because(&format!(
                "radius {}",
                crate::command::number_text(*radius, 3)
            ))),
        ),
        ThicknessError::TangentFaces { faces: f } => ("err_thickness_tangent", faces(f)),
        ThicknessError::Unsupported { faces: f, what } => (
            "err_thickness_unsupported",
            Some(faces_words(doc, body, f).because(what)),
        ),
        ThicknessError::DoesNotFit { faces: f } => ("err_thickness_fit", faces(f)),
        ThicknessError::ShortEdge { faces: f, length } => (
            "err_thickness_short_edge",
            Some(faces_words(doc, body, f).because(&format!(
                "edge length {}",
                crate::command::number_text(*length, 7)
            ))),
        ),
        ThicknessError::UnknownFace(_) | ThicknessError::InvalidInput(_) => {
            ("err_bool_input", None)
        }
        ThicknessError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// The thickened body, with face names: `input` with the thickness of
/// `feature` applied. A thickness that cannot be made is a failure in
/// words, never a broken solid.
pub fn thickness(
    doc: &Document,
    data: &Thickness,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    thickness_noted(doc, data, feature, input, &mut None)
}

/// [`thickness`], made with the faces that resolve; the note naming those
/// that did not is left in `note` (`body::Lost`).
pub fn thickness_noted(
    doc: &Document,
    data: &Thickness,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_thickness_no_body")?;
    let mut spec = ThicknessSpec::new();
    let mut lost = Lost::default();
    let mut any = false;
    // Other-thickness faces come last: their own value wins.
    let faces = data
        .faces
        .iter()
        .map(|f| (f, data.thickness))
        .chain(data.others.iter().map(|o| (&o.face, o.thickness)));
    for (name, value) in faces {
        match body.resolve_faces(name) {
            Ok(faces) => {
                for f in faces {
                    spec = spec.with_face(f, value);
                }
                any = true;
            }
            Err(key) => lost.add(key, face_words(doc, name)),
        }
    }
    for name in &data.ignored {
        match body.resolve_faces(name) {
            Ok(faces) => {
                for f in faces {
                    spec = spec.with_ignored(f);
                }
            }
            Err(key) => lost.add(key, face_words(doc, name)),
        }
    }
    if !any && !lost.is_empty() {
        return Err(lost.failure());
    }
    *note = lost.note();
    crate::dress_up::count_kernel_run();
    let done = kangal_kernel::recent::run("thickness", &[&body.solid], &spec, || {
        kt::thickness(&body.solid, &spec)
    })
    .map_err(|e| failure(doc, body, &e))?;
    let mut faces: Vec<FaceName> = done
        .faces
        .iter()
        .map(|f| {
            let of = body.faces[f.face];
            if f.step {
                step_name(of, feature)
            } else {
                of
            }
        })
        .collect();
    // Only the steps are numbered: the input faces keep their pieces.
    let kept = done.faces.iter().filter(|f| !f.step).count();
    let mut numbered = faces.clone();
    number_pieces(&done.solid, &mut numbered);
    faces[kept..].copy_from_slice(&numbered[kept..]);
    Ok(Body {
        solid: done.solid,
        faces,
        merged: merged(body, &done.faces),
        lone: Vec::new(),
    })
}
