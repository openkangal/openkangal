// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does a limit stop the whole profile? (docs/design/up-to-limits.md)
//!
//! An extrusion limited by a face of a solid (Up to next, Up to last, Up to
//! surface on a face) is built to the face's surface, which reaches beyond
//! the face. [`stop`] says whether the face, not only its surface, stops
//! every ray of the profile: whether the end of the tool lies where the
//! limit means, entering the material (a pad up to the next face) or leaving
//! it (a pocket or a hole up to the next face, anything up to the last
//! face), wherever that matters to the result.
//!
//! A ray whose end lies off the face is wrong only when the feature then
//! adds or removes the wrong material: a pad ending in the air, a pocket
//! leaving a floor in the material. A pad ending inside material, or a
//! pocket ending in the air, changes nothing (an oversized pocket profile
//! through all is the usual way to trim an edge). So one boolean of the tool
//! with the solid decides, by what is left of the tool's end faces:
//!
//! | Feature | Limit | Wrong end | Boolean | End faces left when |
//! |---|---|---|---|---|
//! | adds | entering | no material beyond | `tool ∪ solid` | air beyond |
//! | adds | leaving | no material before | `tool − solid` | air before |
//! | removes | leaving | material beyond | `solid − tool` | material beyond |
//! | removes | entering | material before | `tool ∩ solid` | material before |
//!
//! Any piece left means the limit face covers only part of the profile
//! ([`Stop::Partial`]). For Up to next, a ray must also not meet the
//! boundary on its way: the material the tool crosses (adds, `tool ∩
//! solid`) or the air it crosses (removes, `tool − solid`) must touch the
//! start plane; a piece away from it is a ray that entered or left the
//! material before its end ([`Stop::Earlier`]).

use crate::boolean::{intersect, subtract, unite, BooleanError, BooleanResult, History, Operand};
use crate::brep::{FaceId, Solid};
use crate::measure::face_properties;
use crate::tol;
use glam::DVec3;

/// Where the rays of the profile meet the limit face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// They enter the material there (Pad up to next).
    Enter,
    /// They leave the material there (Pocket and Hole up to next, Up to
    /// last).
    Leave,
}

/// What the feature does with its tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Adds it to the solid (Pad).
    Add,
    /// Removes it from the solid (Pocket, Hole).
    Remove,
}

/// How [`stop`] looks at a tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopSpec {
    /// A point of the start plane.
    pub origin: DVec3,
    /// The way into the extrusion: a point `p` is `(p - origin) · dir` deep.
    /// The unit direction of the extrusion when it is square to the start
    /// plane; when it leans, the start plane's normal over its share along
    /// the direction.
    pub dir: DVec3,
    pub side: Side,
    pub effect: Effect,
    /// No ray may meet the boundary before its end (Up to next).
    pub first: bool,
}

/// What [`stop`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Every ray ends where the limit means, or where ending changes
    /// nothing.
    Whole,
    /// Part of the end lies off the face where it matters: the limit face
    /// covers only part of the profile.
    Partial,
    /// Some ray meets the boundary before it reaches the end: a nearer face
    /// stops it (checked for Up to next only).
    Earlier,
}

/// Does the extrusion `tool`, whose end faces on the limit are `ends`,
/// stop on the boundary of `solid` with every ray, as `spec` says?
pub fn stop(
    tool: &Solid,
    ends: &[FaceId],
    solid: &Solid,
    spec: &StopSpec,
) -> Result<Stop, BooleanError> {
    let end_area: f64 = ends
        .iter()
        .filter_map(|&f| face_properties(tool, f))
        .map(|p| p.area.abs())
        .sum();
    // A piece smaller than this is a sliver of the imprint, not a gap.
    let sliver = 1e-6 * end_area + tol::LINEAR;
    let left = |r: &BooleanResult, operand: Operand| match r {
        BooleanResult::Empty => 0.0,
        BooleanResult::Solid { solid, history } => end_area_left(solid, history, operand, ends),
    };
    let (result, operand) = match (spec.effect, spec.side) {
        (Effect::Add, Side::Enter) => (unite(tool, solid)?, Operand::A),
        (Effect::Add, Side::Leave) => (subtract(tool, solid)?, Operand::A),
        (Effect::Remove, Side::Leave) => (subtract(solid, tool)?, Operand::B),
        (Effect::Remove, Side::Enter) => (intersect(tool, solid)?, Operand::A),
    };
    if left(&result, operand) > sliver {
        return Ok(Stop::Partial);
    }
    if spec.first {
        let crossed = match spec.effect {
            Effect::Add => intersect(tool, solid)?,
            Effect::Remove => subtract(tool, solid)?,
        };
        if let BooleanResult::Solid { solid: s, .. } = &crossed {
            let depth = |p: DVec3| (p - spec.origin).dot(spec.dir);
            let away = (0..s.lumps.len())
                .any(|l| !lump_vertices(s, l).any(|p| depth(p) <= 10.0 * tol::LINEAR));
            if away {
                return Ok(Stop::Earlier);
            }
        }
    }
    Ok(Stop::Whole)
}

/// Does air run through `solid` all along the extrusion `long`, from its start
/// plane (at `origin`, `dir` as in [`StopSpec::dir`]) to its far end at depth
/// `far`? `long` reaches beyond the solid. When it does, some rays of the
/// profile meet no material at all, so no set of faces of the solid could stop
/// them; when it does not, the faces in front of the profile together close it
/// off (Up to next / last of a pad whose rays each meet a different face
/// first).
///
/// Air that winds round between two parts of the solid at different depths
/// also counts as running through, although every ray may meet one of
/// them: the answer only chooses between two refusals.
pub fn air_through(
    long: &Solid,
    solid: &Solid,
    origin: DVec3,
    dir: DVec3,
    far: f64,
) -> Result<bool, BooleanError> {
    let BooleanResult::Solid { solid: air, .. } = subtract(long, solid)? else {
        return Ok(false);
    };
    let depth = |p: DVec3| (p - origin).dot(dir);
    let near = 10.0 * tol::LINEAR;
    Ok((0..air.lumps.len()).any(|l| {
        let (lo, hi) = lump_vertices(&air, l)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(depth(p)), hi.max(depth(p)))
            });
        lo <= near && hi >= far - near
    }))
}

/// The area of the faces of a boolean result that lie on one of the end
/// faces `ends` of the tool (operand `operand`).
fn end_area_left(solid: &Solid, history: &History, operand: Operand, ends: &[FaceId]) -> f64 {
    history
        .faces
        .iter()
        .enumerate()
        .filter(|(_, o)| {
            std::iter::once(&o.source)
                .chain(&o.merged)
                .any(|r| r.operand == operand && ends.contains(&r.face))
        })
        .filter_map(|(f, _)| face_properties(solid, f))
        .map(|p| p.area.abs())
        .sum()
}

fn lump_vertices(s: &Solid, l: usize) -> impl Iterator<Item = DVec3> + '_ {
    s.lumps[l]
        .shells
        .iter()
        .flat_map(move |&sh| &s.shells[sh].faces)
        .flat_map(move |&f| s.faces[f].loops.iter().flatten())
        .flat_map(move |ce| {
            let e = &s.edges[ce.edge];
            [s.vertices[e.start], s.vertices[e.end]]
        })
}
