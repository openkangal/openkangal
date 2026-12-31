// SPDX-License-Identifier: AGPL-3.0-or-later
//! A blend that trims its supports and is joined to them
//! (docs/design/gsd-offset-extrapolate-blend.md §6).

use super::blend::{blend, support_normal, BlendError, BlendSide, BlendSpec};
use super::cut_along::{cut_along_from, CutAlongError};
use crate::brep::{FaceId, Solid};
use crate::sew::{join, JoinError, JoinOptions};
use glam::{DVec2, DVec3};
use std::fmt;

/// A blend with what is left of its supports.
#[derive(Clone, Debug)]
pub struct TrimmedBlend {
    pub blend: Solid,
    /// What is left of the support of each side that was to be trimmed; two
    /// sides on one support share the first.
    pub supports: [Option<Solid>; 2],
    /// The blend and these as one sheet.
    pub joined: Solid,
    /// Where every face of `joined` comes from.
    pub faces: Vec<BlendFace>,
}

/// Where a face of a [`TrimmedBlend`] comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendFace {
    /// This face of the blend.
    Blend(FaceId),
    /// This face of the support of side `side` as it was given.
    Support { side: usize, face: FaceId },
}

/// Why a blend does not trim its supports.
#[derive(Clone, Debug)]
pub enum TrimError {
    Blend(BlendError),
    /// Side `side` is to be trimmed and has no support.
    NoSupport {
        side: usize,
    },
    /// The support of `side` cannot be cut along the side's curve.
    Cut {
        side: usize,
        error: CutAlongError,
    },
    Join(JoinError),
}

impl fmt::Display for TrimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrimError::Blend(e) => write!(f, "{e}"),
            TrimError::NoSupport { side } => write!(f, "curve {} has no support", side + 1),
            TrimError::Cut { side, error } => write!(f, "support {}: {error}", side + 1),
            TrimError::Join(e) => write!(f, "the blend and its supports do not join: {e}"),
        }
    }
}

impl std::error::Error for TrimError {}

/// The [`blend`] of two sides; each support marked in `trim` loses its part
/// on the blend's side of the curve, and what is left is joined to the blend.
pub fn blend_trimmed(
    sides: [&BlendSide; 2],
    coupling: BlendSpec,
    trim: [bool; 2],
) -> Result<TrimmedBlend, TrimError> {
    let made = blend(sides, coupling).map_err(TrimError::Blend)?;
    let one = match (sides[0].support, sides[1].support) {
        (Some(a), Some(b)) => std::ptr::eq(a, b) || a == b,
        _ => false,
    };
    let mut supports: [Option<(Solid, Vec<FaceId>)>; 2] = [None, None];
    for side in 0..2 {
        if !trim[side] {
            continue;
        }
        let own = sides[side].support.ok_or(TrimError::NoSupport { side })?;
        let slot = if one { 0 } else { side };
        let (sheet, from) = (supports[slot].take())
            .unwrap_or_else(|| (own.clone(), (0..own.faces.len()).collect()));
        let into = |p: DVec3| into_blend(&made, p, side, own);
        let cut = cut_along_from(&sheet, sides[side].curve, &into)
            .map_err(|error| TrimError::Cut { side, error })?;
        supports[slot] = Some(match cut {
            Some((left, faces)) => (left, faces.iter().map(|&f| from[f]).collect()),
            None => (sheet, from),
        });
    }
    let mut parts = vec![&made];
    let mut sources = vec![(0..made.faces.len())
        .map(BlendFace::Blend)
        .collect::<Vec<_>>()];
    for (side, support) in supports.iter().enumerate() {
        if let Some((left, faces)) = support {
            parts.push(left);
            sources.push(
                faces
                    .iter()
                    .map(|&face| BlendFace::Support { side, face })
                    .collect(),
            );
        }
    }
    let (joined, faces) = match parts.len() {
        1 => (made.clone(), sources.remove(0)),
        _ => {
            let joined = join(&parts, &JoinOptions::default()).map_err(TrimError::Join)?;
            let faces = joined.faces.iter().map(|&(k, f)| sources[k][f]).collect();
            (joined.body, faces)
        }
    };
    let supports = supports.map(|s| s.map(|x| x.0));
    Ok(TrimmedBlend {
        blend: made,
        supports,
        joined,
        faces,
    })
}

/// The way the blend leaves side `side` at the point `p` of its curve, laid
/// into the support: a blend's patches run across from side 0 to side 1.
fn into_blend(blend: &Solid, p: DVec3, side: usize, support: &Solid) -> DVec3 {
    let way = (blend.faces.iter())
        .map(|face| {
            let v = face.surface.domain().v[side];
            let uv = DVec2::new(face.surface.project(p).x, v);
            let across = face.surface.d1(uv)[1];
            let into = if side == 0 { across } else { -across };
            (face.surface.eval(uv).distance(p), into)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(DVec3::ZERO, |x| x.1);
    let normal = support_normal(support, p).map_or(DVec3::ZERO, |x| x.0);
    (way - normal * way.dot(normal)).normalize_or_zero()
}
