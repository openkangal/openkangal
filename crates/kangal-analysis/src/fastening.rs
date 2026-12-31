// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds and bolts of a computed structure judged by rules: the door to
//! `kangal-fasten` (docs/design/fastening.md).

pub use kangal_fasten::*;

use crate::structure::{JointResult, WeldResult};
use bolt::Loads;
use glam::DVec3;
use weld::{Forces, Frame, SpotForces, Throat};

/// The forces of a seam at its places, for [`weld::judge_seam`], and its
/// length.
pub fn seam_forces(weld: &WeldResult) -> Result<(Vec<(Frame, Forces)>, f64), FastenError> {
    let of = |p: &crate::structure::WeldPiece| {
        let frame = Frame::new(p.along, p.normal).ok_or(FastenError::BadInput("a seam"))?;
        let forces = Forces {
            force: p.force,
            bending: p.bending,
        };
        Ok((frame, forces))
    };
    let at: Result<Vec<_>, FastenError> = weld.pieces.iter().map(of).collect();
    Ok((at?, weld.pieces.iter().map(|p| p.length).sum()))
}

/// The forces of each spot of a weld.
pub fn spot_forces(weld: &WeldResult) -> Vec<SpotForces> {
    let of = |p: &crate::structure::WeldPiece| {
        // On the first sheet: out of it pulls the sheets apart.
        let pull = p.force.dot(p.normal);
        SpotForces {
            shear: (p.force - pull * p.normal).length(),
            pull,
        }
    };
    weld.pieces.iter().map(of).collect()
}

/// The stresses of a seam in several static cases as fields for one fatigue
/// case: see [`weld::stresses_of`].
pub fn seam_fields(cases: &[Vec<Throat>]) -> Vec<Vec<[f64; 6]>> {
    cases.iter().map(|c| weld::stresses_of(c)).collect()
}

/// The moment that bends a bolt along `along` where it stands at `place`,
/// N·mm: its force beside the place turns too.
pub fn bending_at(bolt: &JointResult, place: DVec3, along: DVec3) -> f64 {
    let moment = bolt.moment + (bolt.at - place).cross(bolt.force);
    moment.reject_from_normalized(along).length()
}

/// What the loads do to each of the `bolts` that press one joint of faces
/// together: `faces` is its result under the loads and `preloads` are the
/// tensions after tightening. `normal` stands on the joint, out of its first
/// side.
///
/// The loss of clamping and the shear are those of the whole joint, shared
/// evenly: a joint does not say which bolt holds which part of it. A joint
/// that is loaded at one side needs its bolts looked at one by one. The
/// bending is that at the place of each result.
pub fn bolt_loads(
    faces: &JointResult,
    bolts: &[JointResult],
    preloads: &[f64],
    normal: DVec3,
) -> Result<Vec<Loads>, FastenError> {
    let normal = normal
        .try_normalize()
        .ok_or(FastenError::BadInput("the direction across a joint"))?;
    if bolts.is_empty() || bolts.len() != preloads.len() {
        return Err(FastenError::BadInput("a preload for each bolt"));
    }
    let count = bolts.len() as f64;
    // The second side pushes the first one back.
    let clamped = -faces.force.dot(normal);
    let shear = (faces.force + clamped * normal).length();
    let lost = (preloads.iter().sum::<f64>() - clamped) / count;
    let of = |(bolt, preload): (&JointResult, &f64)| {
        let tension = bolt.tension.ok_or(FastenError::BadInput("a bolt"))?;
        let across = bolt.force - bolt.force.dot(normal) * normal;
        Ok(Loads {
            tension: [tension - preload, 0.0],
            unclamped: lost,
            shear: shear / count + across.length(),
            bending: bending_at(bolt, bolt.at, normal),
            kept: 0.0,
        })
    };
    bolts.iter().zip(preloads).map(of).collect()
}
