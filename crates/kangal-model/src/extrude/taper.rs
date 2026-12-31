// SPDX-License-Identifier: AGPL-3.0-or-later
//! The draft of a pad's or pocket's side faces
//! (docs/design/part-options.md §1): the finished tool drafted about the
//! sketch plane, narrowing away from it; with material on both sides of the
//! sketch, on both.

use super::{is_side, Kind, Profile};
use crate::body::{self, Body, Failure};
use crate::doc::{Document, Extrusion};
use crate::naming::FaceName;
use kangal_kernel::draft::{draft, DraftFace, DraftSpec};
use kangal_kernel::tol;

/// `tool` with the draft of `ext` on every side face; as it is without one.
pub(super) fn apply(
    doc: &Document,
    profile: &Profile,
    ext: &Extrusion,
    kind: Kind,
    tool: Body,
) -> Result<Body, Failure> {
    let Some(angle) = ext.draft.filter(|a| a.abs() > tol::ANGULAR) else {
        return Ok(tool);
    };
    if ext.direction.is_some() {
        return Err("err_draft_direction".into());
    }
    let sides: Vec<usize> = (0..tool.faces.len())
        .filter(|&f| is_side(tool.faces[f].role))
        .collect();
    let along = profile.plane.normal() * kind.sign(ext.reversed);
    // How far the tool reaches on each side of the sketch.
    let (mut ahead, mut behind) = (0.0_f64, 0.0_f64);
    for v in &tool.solid.vertices {
        let h = (*v - profile.plane.origin).dot(along);
        ahead = ahead.max(h);
        behind = behind.max(-h);
    }
    let pull = if ahead > tol::LINEAR { along } else { -along };
    let mut spec = DraftSpec::new(sides, angle, profile.plane).with_pull(pull);
    if ahead > tol::LINEAR && behind > tol::LINEAR {
        spec = spec.with_parting(profile.plane).with_both_sides(true);
    }
    crate::dress_up::count_kernel_run();
    let done =
        draft(&tool.solid, &spec).map_err(|e| crate::draft_angle::failure(doc, &tool, &e))?;
    let mut faces: Vec<FaceName> = done
        .faces
        .iter()
        .map(|f| match f {
            DraftFace::Input { face, .. } => tool.faces[*face],
            // Both sides meet on the sketch plane: no step is left there.
            DraftFace::Parting => tool.faces[0],
        })
        .collect();
    body::number_pieces(&done.solid, &mut faces);
    Ok(Body::new(done.solid, faces))
}
