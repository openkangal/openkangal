// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dampers between places of a structure, as damping of its modes
//! (docs/design/analysis-bodies.md, "Dampers").
//!
//! A damper takes from each mode what the mode moves its ends against each
//! other. That dampers also tie modes to each other is left out: right for
//! light damping and modes well apart. [`damper_work`] says where it is not;
//! `full.rs` leaves nothing out.

use super::check::refuse;
use super::check_fastener::strut_ends;
use super::faces::group;
use super::joints::{coupling_error, linked, middle};
use super::linear::Shape;
use super::{BodyFace, ModalBasis, Structure};
use crate::compute::{positive, unloaded};
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::coupling::{Model, PointJoint};
use std::f64::consts::TAU;

/// A damper between the middles of two groups of faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Damper {
    pub name: String,
    /// An empty second group is the ground.
    pub ends: [Vec<BodyFace>; 2],
    /// `None`: along the line between its ends.
    pub axis: Option<DVec3>,
    /// The force for each speed, N·s/mm.
    pub coefficient: f64,
}

/// What dampers do to the modes.
#[derive(Clone, Debug, PartialEq)]
pub struct DamperWork {
    /// What they add to the damping ratio of each mode, for
    /// [`kangal_response::Damping::per_mode`].
    pub ratios: Vec<f64>,
    /// The two modes they tie to each other most, when that is too much to be
    /// left out.
    pub tied: Option<[usize; 2]>,
}

/// The part of its own swing by which one mode may drive another one through
/// the dampers and still be taken by itself.
const APART: f64 = 0.1;

/// How strongly the dampers tie two modes with `omega` rad/s to each other:
/// what drives one mode out of the swing of the other, over what holds it
/// back there. `damping`: of the
/// one, of the other, between them, 1/s.
fn tie(omega: [f64; 2], [own, other, between]: [f64; 3]) -> f64 {
    let drives = 0.5 * between.abs() * (omega[0] + omega[1]);
    let away = (omega[0] * omega[0] - omega[1] * omega[1]).abs();
    let holds = away + omega[0] * own + omega[1] * other;
    if drives > 0.0 {
        drives / holds
    } else {
        0.0
    }
}

/// What `dampers` add to the damping ratio of each mode of `basis`. The meshes
/// are those the basis was made on.
pub fn damper_ratios(
    structure: &Structure,
    meshed: &[&Meshed],
    basis: &ModalBasis,
    dampers: &[Damper],
) -> Result<Vec<f64>, AnalysisError> {
    Ok(damper_work(structure, meshed, basis, dampers)?.ratios)
}

/// The same, and whether they tie modes to each other.
pub fn damper_work(
    structure: &Structure,
    meshed: &[&Meshed],
    basis: &ModalBasis,
    dampers: &[Damper],
) -> Result<DamperWork, AnalysisError> {
    let Shape { nodes, .. } = &basis.shape;
    let count: usize = meshed.iter().map(|m| m.mesh.nodes.len()).sum();
    if nodes.len() != count {
        return Err(AnalysisError::BadInput("the meshes of the modes"));
    }
    let model = between(structure, meshed, dampers)?;
    let displacement = basis.displacement();
    let modes = &displacement[..basis.frequencies.len()];
    let motions = (model.joint_motions(modes)).map_err(|e| coupling_error("the dampers", e))?;
    // The shapes have a modal mass of one.
    let taken = |i: usize, j: usize| -> f64 {
        let both = motions[i].iter().zip(&motions[j]).zip(dampers);
        both.map(|((a, b), d)| d.coefficient * a[0] * b[0]).sum()
    };
    let omega: Vec<f64> = basis.frequencies.iter().map(|f| TAU * f).collect();
    // A motion as a whole has no critical damping.
    let ratio = |(i, w): (usize, &f64)| match *w > 0.0 {
        true => taken(i, i) / (2.0 * w),
        false => 0.0,
    };
    let ratios = omega.iter().enumerate().map(ratio).collect();
    let mut most = (APART, None);
    for i in 0..omega.len() {
        // A damper that holds a motion as a whole is missing altogether.
        if omega[i] == 0.0 && taken(i, i) > 1e-9 * omega.iter().fold(0.0, |m: f64, w| m.max(*w)) {
            most = (f64::INFINITY, Some([i, i]));
        }
        for j in 0..i {
            let all = [taken(i, i), taken(j, j), taken(i, j)];
            let own = tie([omega[i], omega[j]], all);
            if own > most.0 {
                most = (own, Some([j, i]));
            }
        }
    }
    Ok(DamperWork {
        ratios,
        tied: most.1,
    })
}

/// For each damper how far its ends move apart by each number of the motion of
/// the nodes, three for each, body after body.
pub(super) fn damper_pulls(
    structure: &Structure,
    meshed: &[&Meshed],
    dampers: &[Damper],
) -> Result<Vec<(f64, Vec<f64>)>, AnalysisError> {
    let model = between(structure, meshed, dampers)?;
    let pulls = (model.joint_pulls()).map_err(|e| coupling_error("the dampers", e))?;
    Ok(dampers.iter().map(|d| d.coefficient).zip(pulls).collect())
}

/// The bodies with a joint for each damper, along its first direction.
fn between(
    structure: &Structure,
    meshed: &[&Meshed],
    dampers: &[Damper],
) -> Result<Model, AnalysisError> {
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    let mut model = Model::default();
    let mut meshes: Vec<_> = meshed.iter().map(|m| (*m.mesh).clone()).collect();
    let mut sides = Vec::with_capacity(dampers.len());
    for (i, damper) in dampers.iter().enumerate() {
        strut_ends(structure, &damper.name, &damper.ends)?;
        if !positive(damper.coefficient) {
            let name = &damper.name;
            return Err(refuse(format!(
                "{name}: its coefficient must be above zero"
            )));
        }
        let mut both = Vec::with_capacity(2);
        for (k, end) in damper.ends.iter().enumerate().filter(|e| !e.1.is_empty()) {
            let faces = end.iter().map(|f| f.face).collect();
            let name = format!("damper:{i}:{k}");
            both.push(group(
                &structure.bodies,
                &mut meshes,
                end[0].body,
                faces,
                name,
            )?);
        }
        sides.push(both);
    }
    for (body, mesh) in structure.bodies.iter().zip(meshes) {
        model.body(body.name.clone(), mesh, unloaded(body.material));
    }
    for (damper, sides) in dampers.iter().zip(&sides) {
        let mut ends = Vec::with_capacity(2);
        for at in sides {
            let place = middle(&model.bodies[at.body].mesh, &at.faces)?;
            ends.push((linked(&mut model, &damper.name, place, at, None).0, place));
        }
        let (first, second) = (ends[0], ends.get(1));
        let line = second.map(|s| s.1 - first.1);
        let axis = damper.axis.or(line).and_then(DVec3::try_normalize);
        let axis = axis.ok_or_else(|| refuse(format!("{}: it needs a direction", damper.name)))?;
        let to = second.map(|s| s.0);
        let joint = PointJoint::new(damper.name.clone(), first.0, to, first.1.into());
        model.joints.push(joint.along(axis.into()));
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::tie;

    /// Two modes a tenth apart, with dampers that take 1 % and 20 %.
    #[test]
    fn near_modes_are_tied_first() {
        let near = [100.0, 110.0];
        assert!(tie(near, [2.0, 2.0, 2.0]) < 0.1);
        assert!(tie(near, [40.0, 40.0, 40.0]) > 0.1);
        assert!(tie([100.0, 1000.0], [40.0, 40.0, 40.0]) < 0.1);
        assert_eq!(tie([100.0, 100.0], [0.0; 3]), 0.0);
    }
}
