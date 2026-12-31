// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Face and Replace Face (the defeaturing dress-ups,
//! docs/design/remove-face.md): faces of the body taken out and the gap
//! healed by their neighbours, or faces replaced by a surface.
//!
//! Names. A face of the result that is an input face keeps its name (the
//! extended neighbours too); a new face on a neighbour's surface carried
//! over the gap takes that neighbour's name as a further piece; a face on
//! the replacing surface is the surface's face copied by the feature
//! ([`crate::operations::copied`], copy 2), as the faces a Split closes
//! the solid with.

use crate::body::{self, face_words, Body, Detail, Failure, Lost};
use crate::build::Build;
use crate::doc::{Document, FeatureId, RemoveFace, RemoveLump, ReplaceFace};
use crate::naming::FaceName;
use crate::operations::BodyOf;
use kangal_kernel::brep::FaceId;
use kangal_kernel::defeature::{self as kd, DefeatureError, Healed, HealedFace};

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

/// A kernel refusal as the message of the failed feature, naming faces.
fn failure(doc: &Document, body: &Body, e: &DefeatureError) -> Failure {
    let faces = |f: &[FaceId]| Some(faces_words(doc, body, f)).filter(|d| !d.0.is_empty());
    let (key, detail) = match e {
        DefeatureError::NoFaces => ("err_remove_face_no_faces", None),
        DefeatureError::AllFaces => ("err_remove_face_all", None),
        DefeatureError::SheetKind => ("err_replace_face_kind", None),
        DefeatureError::UnsupportedSurface { face, what } => (
            "err_remove_face_surface",
            Some(faces_words(doc, body, &[*face]).because(what)),
        ),
        DefeatureError::DoesNotClose { faces: f } => ("err_remove_face_close", faces(f)),
        DefeatureError::NotCovered { faces: f } => ("err_replace_face_cover", faces(f)),
        DefeatureError::Kept { faces: f } => ("err_remove_face_kept", faces(f)),
        DefeatureError::Boolean(b) => ("err_remove_face_boolean", Some(Detail::raw(b.to_string()))),
        DefeatureError::UnknownFace(_) | DefeatureError::InvalidInput(_) => {
            ("err_bool_input", None)
        }
        DefeatureError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// The faces `names` resolved in `body`; those that do not resolve go to
/// `lost`.
fn resolve(doc: &Document, body: &Body, names: &[FaceName], lost: &mut Lost) -> Vec<FaceId> {
    let mut out = Vec::new();
    for name in names {
        match body.resolve_faces(name) {
            Ok(faces) => {
                for f in faces {
                    if !out.contains(&f) {
                        out.push(f)
                    }
                }
            }
            Err(key) => lost.add(key, face_words(doc, name)),
        }
    }
    out
}

/// The healed solid with names (module documentation); `sheet` names the
/// faces on a replacing surface.
fn named(body: &Body, healed: Healed, sheet: &[FaceName]) -> Body {
    let mut faces: Vec<FaceName> = healed
        .faces
        .iter()
        .map(|o| match *o {
            HealedFace::Input { face, .. } => body.faces[face],
            HealedFace::Extended { neighbour } => body.faces[neighbour],
            HealedFace::Replacing { face } => sheet[face.min(sheet.len().saturating_sub(1))],
        })
        .collect();
    body::number_pieces(&healed.solid, &mut faces);
    let mut merged = Vec::new();
    for (i, o) in healed.faces.iter().enumerate() {
        if let HealedFace::Input { face, .. } = o {
            for (g, name) in &body.merged {
                if g == face {
                    merged.push((i, *name));
                }
            }
        }
    }
    Body {
        solid: healed.solid,
        faces,
        merged,
        lone: Vec::new(),
    }
}

/// The body without the faces of a Remove Face, healed: `input` with the
/// feature applied. Faces that do not resolve are named in `note`; a face
/// to keep that the heal would take away fails the feature.
pub fn remove_face_noted(
    doc: &Document,
    data: &RemoveFace,
    _feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_remove_face_no_body")?;
    let mut lost = Lost::default();
    let faces = resolve(doc, body, &data.faces, &mut lost);
    if faces.is_empty() {
        return Err(if lost.is_empty() {
            "err_remove_face_no_faces".into()
        } else {
            lost.failure()
        });
    }
    let keep = resolve(doc, body, &data.keep, &mut Lost::default());
    if let Some(&both) = faces.iter().find(|f| keep.contains(f)) {
        return Err(Failure {
            key: "err_remove_face_both",
            detail: Some(faces_words(doc, body, &[both])),
        });
    }
    *note = lost.note();
    crate::dress_up::count_kernel_run();
    let healed = kangal_kernel::recent::run("remove_faces", &[&body.solid], &faces, || {
        kd::remove_faces(&body.solid, &faces)
    })
    .map_err(|e| failure(doc, body, &e))?;
    let gone: Vec<FaceId> = healed
        .also_removed
        .iter()
        .copied()
        .filter(|f| keep.contains(f))
        .collect();
    if !gone.is_empty() {
        return Err(Failure {
            key: "err_remove_face_keep",
            detail: Some(faces_words(doc, body, &gone)),
        });
    }
    Ok(named(body, healed, &[]))
}

/// `body` without the faces `ids`, healed, and which of its faces each of the
/// old ones is now. The faces left keep their names, but the pieces of a face
/// are numbered anew.
pub(crate) fn without_faces(
    body: &Body,
    ids: &[FaceId],
) -> Result<(Body, Vec<Vec<FaceId>>), DefeatureError> {
    crate::dress_up::count_kernel_run();
    let healed = kangal_kernel::recent::run("remove_faces", &[&body.solid], &ids, || {
        kd::remove_faces(&body.solid, ids)
    })?;
    let mut now = vec![Vec::new(); body.faces.len()];
    for (i, o) in healed.faces.iter().enumerate() {
        if let HealedFace::Input { face, .. } = *o {
            now[face].push(i);
        }
    }
    Ok((named(body, healed, &[]), now))
}

/// The body with the faces of a Replace Face replaced by its surface.
pub fn replace_face_noted(
    doc: &Document,
    built: &Build,
    data: &ReplaceFace,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_replace_face_no_body")?;
    let r = data.surface.as_ref().ok_or("err_replace_face_no_surface")?;
    let mut lost = Lost::default();
    let faces = resolve(doc, body, &data.faces, &mut lost);
    if faces.is_empty() {
        return Err(if lost.is_empty() {
            "err_replace_face_no_faces".into()
        } else {
            lost.failure()
        });
    }
    *note = lost.note();
    let sheet = crate::cutting::cutter_sheet(doc, built, r, feature, body_of, &body.solid)?;
    crate::dress_up::count_kernel_run();
    let solids = [&body.solid, &sheet.solid];
    let (healed, by) =
        kangal_kernel::recent::run("replace_faces", &solids, &(&faces, data.reverse), || {
            kd::replace_faces_run_on(&body.solid, &faces, &sheet.solid, data.reverse)
        })
        .map_err(|e| failure(doc, body, &e))?;
    if by > 0.0 && note.is_none() {
        *note = Some(Failure {
            key: "note_replace_face_run_on",
            detail: Some(Detail::raw(format!("{by:.1} mm"))),
        });
    }
    Ok(named(body, healed, &sheet.faces))
}

/// The body without the lumps of a Remove Lump: those holding a face to remove,
/// and with faces to keep, those holding none of them. Every face keeps its
/// name.
pub fn remove_lump_noted(
    doc: &Document,
    data: &RemoveLump,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_remove_lump_no_body")?;
    let mut lost = Lost::default();
    let remove = resolve(doc, body, &data.faces, &mut lost);
    let keep = resolve(doc, body, &data.keep, &mut lost);
    if remove.is_empty() && keep.is_empty() {
        return Err(if lost.is_empty() {
            "err_remove_lump_no_faces".into()
        } else {
            lost.failure()
        });
    }
    *note = lost.note();
    let made = kd::remove_lumps(&body.solid, &remove, &keep).map_err(|e| match e {
        DefeatureError::Kept { faces } => Failure {
            key: "err_remove_lump_both",
            detail: Some(faces_words(doc, body, &faces)),
        },
        DefeatureError::AllFaces => "err_remove_lump_all".into(),
        e => failure(doc, body, &e),
    })?;
    Ok(lumps_body(body, made))
}

/// Some lumps of `body` as a body of their own: every face keeps its name.
pub(crate) fn lumps_body(body: &Body, made: kd::Lumps) -> Body {
    let faces = made.faces.iter().map(|&f| body.faces[f]).collect();
    let merged = body
        .merged
        .iter()
        .filter_map(|(g, name)| made.faces.iter().position(|f| f == g).map(|i| (i, *name)))
        .collect();
    Body {
        solid: made.solid,
        faces,
        merged,
        lone: Vec::new(),
    }
}
