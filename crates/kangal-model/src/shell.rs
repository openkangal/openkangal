// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Shell feature: the body hollowed into walls, the removed faces open
//! (docs/design/shell.md). Not the window shell (`modules::shell`).
//!
//! The faces it names (removed, other thickness, ignored) are names in the body as
//! it is before the shell. The result names every face: the outer side of
//! an input face (and the rim left of a removed face) keeps the input
//! face's name; the inner wall made from input face `X` is named as `X`
//! copied by the shell ([`inner_name`]), so a sketch or a later feature on
//! an inner wall follows it through upstream edits.

use crate::body::{face_words, number_pieces, Body, Detail, Failure, Lost};
use crate::doc::{Document, FeatureId, Shell};
use crate::naming::{FaceName, Instance};
use kangal_kernel::brep::FaceId;
use kangal_kernel::shell::{self as ks, ShellError, ShellFace, ShellSpec};

/// The name of the inner wall the shell `feature` makes from the input
/// face called `of`: the input name, owned by the shell, instance 1 of the
/// feature that made the input face (pattern copies are numbered from 2,
/// so the name is never one of theirs).
pub fn inner_name(of: FaceName, feature: FeatureId) -> FaceName {
    FaceName {
        feature,
        piece: 0,
        instance: Some(Instance {
            of: of.feature,
            number: 1,
        }),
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

/// A kernel refusal as the message of a failed shell, naming the faces.
fn failure(doc: &Document, body: &Body, e: &ShellError) -> Failure {
    let faces = |f: &[FaceId]| Some(faces_words(doc, body, f));
    let (key, detail) = match e {
        ShellError::BadValue(_) => ("err_shell_value", None),
        ShellError::AllFacesRemoved => ("err_shell_all_removed", None),
        ShellError::NoWall { face } => ("err_shell_no_wall", faces(&[*face])),
        ShellError::UnsupportedSurface { face, what } => (
            "err_shell_surface",
            Some(faces_words(doc, body, &[*face]).because(what)),
        ),
        ShellError::Curvature { face, radius } => (
            "err_shell_curvature",
            Some(faces_words(doc, body, &[*face]).because(&format!(
                "radius {}",
                crate::command::number_text(*radius, 3)
            ))),
        ),
        ShellError::TangentFaces { faces: f } => ("err_shell_tangent", faces(f)),
        ShellError::Unsupported { faces: f, what } => (
            "err_shell_unsupported",
            Some(faces_words(doc, body, f).because(what)),
        ),
        ShellError::DoesNotFit { faces: f } => ("err_shell_fit", faces(f)),
        ShellError::ShortEdge { faces: f, length } => (
            "err_shell_short_edge",
            Some(faces_words(doc, body, f).because(&format!(
                "edge length {}",
                crate::command::number_text(*length, 7)
            ))),
        ),
        ShellError::CannotIgnore { faces: f } => ("err_shell_ignore", faces(f)),
        ShellError::Boolean(b) => (
            "err_shell_fit",
            Some(Detail::default().because_key(crate::body::boolean_reason(b))),
        ),
        ShellError::UnknownFace(_) | ShellError::InvalidInput(_) => ("err_bool_input", None),
        ShellError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// The shelled body, with face names: `input` with the shell of `feature`
/// applied. A shell that cannot be made is a failure in words, never a
/// broken solid.
pub fn shell(
    doc: &Document,
    shell: &Shell,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    shell_noted(doc, shell, feature, input, &mut None)
}

/// [`shell`], made with the faces that resolve; the note naming those
/// that did not is left in `note` (`body::Lost`). When every face to
/// remove is lost, it fails: a closed shell is not what was asked.
pub fn shell_noted(
    doc: &Document,
    shell: &Shell,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_shell_no_body")?;
    let mut spec = ShellSpec::new(shell.inside, shell.outside);
    let mut lost = Lost::default();
    let found = |name: &FaceName, lost: &mut Lost| match body.resolve_faces(name) {
        Ok(faces) => faces,
        Err(key) => {
            lost.add(key, face_words(doc, name));
            Vec::new()
        }
    };
    for name in &shell.removed {
        for f in found(name, &mut lost) {
            if !spec.remove.contains(&f) {
                spec.remove.push(f);
            }
        }
    }
    if spec.remove.is_empty() && !lost.is_empty() {
        return Err(lost.failure());
    }
    for other in &shell.others {
        for f in found(&other.face, &mut lost) {
            spec = spec.with_other(f, other.thickness);
            if let Some(t) = other.outside {
                spec = spec.with_other_outside(f, t);
            }
        }
    }
    for name in &shell.ignored {
        for f in found(name, &mut lost) {
            if !spec.ignore.contains(&f) && !spec.remove.contains(&f) {
                spec = spec.with_ignored(f);
            }
        }
    }
    *note = lost.note();
    crate::dress_up::count_kernel_run();
    let done = kangal_kernel::recent::run("shell", &[&body.solid], &spec, || {
        ks::shell(&body.solid, &spec)
    })
    .map_err(|e| failure(doc, body, &e))?;
    // An input face keeps the names merged into it (its outer side).
    let merged: Vec<(usize, FaceName)> = done
        .faces
        .iter()
        .enumerate()
        .flat_map(|(i, origin)| match origin {
            ShellFace::Outer { face, .. } => body
                .merged
                .iter()
                .filter(|(g, _)| g == face)
                .map(|(_, name)| (i, *name))
                .collect(),
            ShellFace::Inner { .. } => Vec::new(),
        })
        .collect();
    let mut faces: Vec<FaceName> = done
        .faces
        .iter()
        .map(|origin| match *origin {
            ShellFace::Outer { face, .. } => body.faces[face],
            ShellFace::Inner { face, .. } => inner_name(body.faces[face], feature),
        })
        .collect();
    number_pieces(&done.solid, &mut faces);
    Ok(Body {
        solid: done.solid,
        faces,
        merged,
        lone: Vec::new(),
    })
}
