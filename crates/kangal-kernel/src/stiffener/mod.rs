// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fill of a stiffener: the part of a tool that lies in the air the
//! material closes off (docs/design/stiffener.md §1).
//!
//! The caller builds a tool that reaches beyond the body: the thickened
//! profile extruded down past the material (From Top), or swept sideways past
//! it (From Side), its open ends prolonged past it too. Some faces of the
//! tool are *far*: they lie beyond the material, so air that reaches them is
//! not closed off. *Anchors* are points of the original profile on the
//! tool's boundary (on the sketch plane for From Top, on the profile faces
//! for From Side).
//!
//! [`fill`] subtracts the body from the tool and looks at the lumps of the
//! air that is left:
//!
//! - when no lump holds an anchor, the profile lies in the material:
//!   [`FillError::StartsInMaterial`];
//! - when no lump holding an anchor meets the body, the profile meets no
//!   material at all: [`FillError::NoMaterial`];
//! - a lump holding an anchor that reaches a far face is air the profile
//!   starts in that no material closes: [`FillError::Through`];
//! - a lump holding an anchor, bounded by the body and by no far face, is a
//!   piece of the stiffener: kept;
//! - every other lump (air beyond the material, beside it, or reached only by
//!   the prolonged ends) is dropped.
//!
//! So the prolonged ends stop at the material they meet, and the extrusion
//! stops where every ray meets material, exactly, with booleans only.

#[cfg(test)]
mod tests;

use crate::boolean::chart::{FaceChart, Where};
use crate::boolean::{subtract, BooleanError, BooleanResult, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::tol;
use crate::up_to::lumps_of;
use glam::DVec3;
use std::fmt;

/// Where a face of the fill comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillFace {
    /// A face (or a piece of a face) of the tool.
    Tool(FaceId),
    /// A face (or a piece of a face) of the body, where the fill meets the
    /// material.
    Body(FaceId),
}

/// The fill: the kept lumps of `tool − body`. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub solid: Solid,
    /// Where every face of `solid` comes from (same indices).
    pub faces: Vec<FillFace>,
}

/// Why a fill cannot be made.
#[derive(Clone, Debug, PartialEq)]
pub enum FillError {
    /// `far` does not give one flag per face of the tool, or no anchors.
    BadInput(&'static str),
    /// The tool or the body does not pass [`check_solid`].
    InvalidInput(Vec<Defect>),
    /// No air of the tool around the anchors is closed off by the body: the
    /// stiffener meets no material.
    NoMaterial,
    /// Every anchor lies in the material (or on its boundary), none in the air
    /// the tool leaves: the profile starts inside the part (a From Top sketch
    /// on the outer face of a floor).
    StartsInMaterial,
    /// Air the profile starts in runs to a far face of the tool: part of the
    /// stiffener meets no material.
    Through,
    Boolean(BooleanError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FillError::BadInput(what) => write!(f, "bad input: {what}"),
            FillError::InvalidInput(d) => {
                write!(f, "an input is not a valid solid ({} defects)", d.len())
            }
            FillError::NoMaterial => write!(f, "the tool meets no material"),
            FillError::StartsInMaterial => write!(f, "the profile starts inside the material"),
            FillError::Through => write!(f, "part of the tool meets no material"),
            FillError::Boolean(e) => write!(f, "boolean: {e}"),
            FillError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for FillError {}

impl From<BooleanError> for FillError {
    fn from(e: BooleanError) -> Self {
        FillError::Boolean(e)
    }
}

/// The air of `tool` that `body` closes off around the `anchors`: the lumps
/// of `tool − body` that hold an anchor on their boundary, meet the body and
/// reach no face of the tool flagged in `far` (one flag per tool face).
/// Passes [`check_solid`].
pub fn fill(
    tool: &Solid,
    far: &[bool],
    anchors: &[DVec3],
    body: &Solid,
) -> Result<Filled, FillError> {
    crate::diag::refused(module_path!(), "fill", fill_in(tool, far, anchors, body))
}

/// [`fill`] without the log line of a refusal.
fn fill_in(
    tool: &Solid,
    far: &[bool],
    anchors: &[DVec3],
    body: &Solid,
) -> Result<Filled, FillError> {
    if far.len() != tool.faces.len() {
        return Err(FillError::BadInput("one far flag per face of the tool"));
    }
    if anchors.is_empty() {
        return Err(FillError::BadInput("no anchor points"));
    }
    check_solid(tool).map_err(FillError::InvalidInput)?;
    check_solid(body).map_err(FillError::InvalidInput)?;
    let (air, history) = match subtract(tool, body)? {
        BooleanResult::Solid { solid, history } => (solid, history),
        // The whole tool lies in the material.
        BooleanResult::Empty => return Err(FillError::NoMaterial),
    };
    // The lumps holding an anchor: whether each reaches a far face and
    // whether it meets the body.
    let mut anchored = Vec::new();
    for l in 0..air.lumps.len() {
        let faces: Vec<FaceId> = air.lumps[l]
            .shells
            .iter()
            .flat_map(|&sh| air.shells[sh].faces.iter().copied())
            .collect();
        if !anchors
            .iter()
            .any(|&p| faces.iter().any(|&f| on_face(&air, f, p)))
        {
            continue;
        }
        let mut reaches_far = false;
        let mut meets_body = false;
        for &f in &faces {
            let origin = &history.faces[f];
            for r in std::iter::once(&origin.source).chain(&origin.merged) {
                match r.operand {
                    Operand::A => reaches_far |= far[r.face],
                    Operand::B => meets_body = true,
                }
            }
        }
        anchored.push((l, reaches_far, meets_body));
    }
    // No air holds the profile: it lies in the material.
    if anchored.is_empty() {
        return Err(FillError::StartsInMaterial);
    }
    // No air the profile starts in touches the body: it meets nothing (a
    // profile beside the part, or a depth pointing away from it).
    if !anchored.iter().any(|&(_, _, meets)| meets) {
        return Err(FillError::NoMaterial);
    }
    if anchored.iter().any(|&(_, far, _)| far) {
        return Err(FillError::Through);
    }
    let keep: Vec<usize> = anchored
        .iter()
        .filter(|&&(_, _, meets)| meets)
        .map(|&(l, _, _)| l)
        .collect();
    let (solid, map) = lumps_of(&air, &keep);
    check_solid(&solid).map_err(FillError::InvalidResult)?;
    let faces = map
        .iter()
        .map(|&f| {
            let source = history.faces[f].source;
            match source.operand {
                Operand::A => FillFace::Tool(source.face),
                Operand::B => FillFace::Body(source.face),
            }
        })
        .collect();
    Ok(Filled { solid, faces })
}

/// Does `p` lie inside face `f` of `solid` (on its surface, not on its
/// boundary)?
fn on_face(solid: &Solid, f: FaceId, p: DVec3) -> bool {
    let face = &solid.faces[f];
    if face.surface.distance(p) > 10.0 * tol::LINEAR {
        return false;
    }
    FaceChart::new(&solid.vertices, &solid.edges, face)
        .is_ok_and(|chart| chart.contains(p) == Where::In)
}
