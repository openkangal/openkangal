// SPDX-License-Identifier: AGPL-3.0-or-later
//! A limit made of several faces (docs/design/up-to-limits.md §5): Up to next
//! of a pad whose rays each meet a different face first (a stepped floor, a web
//! between a boss and a wall), or of a pocket whose rays each leave the
//! material through a different face.
//!
//! The long prism of the profile, `long`, reaches from the start plane
//! beyond the solid. What the feature fills is
//!
//! - for a pad: the lumps of `long − solid` that touch the start plane
//!   (the air in front of the profile, up to the faces it meets first);
//! - for a pocket: the lumps of `long ∩ solid` that touch the start plane
//!   (the material in front of the profile, up to the faces where it
//!   leaves the material).
//!
//! The limit is refused when such a lump reaches the far end of `long` (a
//! ray never meets the solid, or never leaves it), and when the faces that
//! bound it from the solid turn back toward the start plane (an overhang:
//! the region winds round a part of the solid instead of ending on faces
//! each ray meets; "up to next" stops each ray at its first face).
//! [`stepped`] returns the part of `long` beyond the limit, which the tool
//! loses: then a tool reaching back past the start plane (a second limit)
//! keeps that part.

use super::lumps_of;
use super::stop::Effect;
use crate::boolean::{intersect, subtract, BooleanError, BooleanResult};
use crate::brep::Solid;
use crate::tess::tessellate;
use crate::tol;
use glam::DVec3;

/// Why several faces do not make one limit.
#[derive(Clone, Debug, PartialEq)]
pub enum SteppedError {
    /// Part of the profile never meets the solid (pad) or never leaves it
    /// (pocket).
    Open,
    /// A face of the solid bounding the region turns back toward the start
    /// plane: the region winds round the solid.
    Overhang,
    /// Nothing in front of the profile (no air for a pad, no material for a
    /// pocket).
    Nothing,
    Boolean(BooleanError),
}

impl From<BooleanError> for SteppedError {
    fn from(e: BooleanError) -> Self {
        SteppedError::Boolean(e)
    }
}

/// The part of `long` (extruded from the start plane at `origin` along the
/// unit `dir`, `far` long; `deep` measures the way as [`super::StopSpec::dir`]
/// does, `dir` itself when the extrusion does not lean) beyond the faces of `solid` that stop each ray of
/// the profile first: what a tool built to `far` loses (module
/// documentation). `Ok(None)` when nothing is beyond (the region fills the
/// whole of `long`, which [`SteppedError::Open`] refuses first).
pub fn stepped(
    long: &Solid,
    solid: &Solid,
    origin: DVec3,
    dir: DVec3,
    deep: DVec3,
    far: f64,
    effect: Effect,
) -> Result<Solid, SteppedError> {
    let made = match effect {
        Effect::Add => subtract(long, solid)?,
        Effect::Remove => intersect(long, solid)?,
    };
    let BooleanResult::Solid { solid: pieces, .. } = made else {
        return Err(SteppedError::Nothing);
    };
    let depth = |p: DVec3| (p - origin).dot(deep);
    let near = 10.0 * tol::LINEAR;
    let mut keep = Vec::new();
    for l in 0..pieces.lumps.len() {
        let (lo, hi) = lump_depths(&pieces, l, &depth);
        if lo > near {
            continue;
        }
        if hi >= far - near {
            return Err(SteppedError::Open);
        }
        keep.push(l);
    }
    if keep.is_empty() {
        return Err(SteppedError::Nothing);
    }
    let (region, _) = lumps_of(&pieces, &keep);
    if overhangs(&region, long, dir) {
        return Err(SteppedError::Overhang);
    }
    match subtract(long, &region)? {
        BooleanResult::Solid { solid, .. } => Ok(solid),
        BooleanResult::Empty => Err(SteppedError::Open),
    }
}

/// The lowest and highest depth of a vertex of lump `l`.
fn lump_depths(s: &Solid, l: usize, depth: &impl Fn(DVec3) -> f64) -> (f64, f64) {
    s.lumps[l]
        .shells
        .iter()
        .flat_map(|&sh| &s.shells[sh].faces)
        .flat_map(|&f| s.faces[f].loops.iter().flatten())
        .flat_map(|ce| {
            let e = &s.edges[ce.edge];
            [s.vertices[e.start], s.vertices[e.end]]
        })
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(depth(p)), hi.max(depth(p)))
        })
}

/// Does a face of `region` that does not lie on `long`'s boundary face
/// back toward the start plane (its outward normal against `dir`)? The
/// faces on `long`'s boundary are its sides and start cap; the others
/// come from the solid and end the rays.
fn overhangs(region: &Solid, long: &Solid, dir: DVec3) -> bool {
    let mesh = tessellate(region);
    let on_long = |p: DVec3| {
        long.faces
            .iter()
            .any(|f| crate::intersect::signed_distance(&f.surface, p).abs() < 10.0 * tol::LINEAR)
    };
    mesh.tris.iter().any(|t| {
        let n = t.normal;
        if n.dot(dir) >= -1e-6 {
            return false;
        }
        let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        // A face of the start cap faces back too: it is on `long`.
        !on_long(c)
    })
}
