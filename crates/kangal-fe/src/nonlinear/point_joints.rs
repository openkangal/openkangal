// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints between points (welds, connectors, struts) in the equations of the
//! whole model. With small displacements their axes do not turn, their
//! stiffness never changes, and what they hold or drive stands among the
//! equations of the supports. With large ones they turn with the bodies
//! (`turning/`), and what they hold is a firm spring. Design:
//! `docs/design/nonlinear.md`, "Joints".

use super::turning::{Answer, Maker, Turning};
use super::NonlinearError;
use crate::coupling::{Layout, Model, PointBlock, PointJoint, PointJointForces, Six};

pub(super) enum PointJoints {
    Small(Vec<PointBlock>),
    Large(Vec<Turned>),
}

/// A joint that turns.
pub(super) struct Turned {
    turning: Turning,
    joint: PointJoint,
}

impl Turned {
    /// The force and stiffness of the motion, those that hold or drive with
    /// them; `moved` is the factor of the motions that are driven.
    fn answer(&self, motion: &Six, moved: f64) -> Answer {
        let own = &self.joint;
        let mut stiffness = own.stiffness;
        let mut force: Six = std::array::from_fn(|k| {
            let row = own.stiffness[k].iter().zip(motion);
            own.at_rest[k] + row.map(|(k, m)| k * m).sum::<f64>()
        });
        let firm = self.turning.firm();
        for (k, held) in own.held.iter().enumerate() {
            if let Some(value) = held {
                stiffness[k][k] += firm[k / 3];
                force[k] += firm[k / 3] * (motion[k] - moved * value);
            }
        }
        (force, stiffness)
    }
}

impl PointJoints {
    /// The joints of a model that was assembled, so they are known to be
    /// usable. `turns`: with large displacements.
    pub fn new(
        model: &Model,
        layout: &Layout,
        turns: Option<&Maker>,
    ) -> Result<PointJoints, NonlinearError> {
        let Some(turns) = turns else {
            let block = |j: &PointJoint| j.block(&model.points, layout);
            return Ok(PointJoints::Small(model.joints.iter().map(block).collect()));
        };
        let turned = |j: &PointJoint| {
            Ok(Turned {
                turning: turns.joint(j)?,
                joint: j.clone(),
            })
        };
        let all = model.joints.iter().map(turned);
        Ok(PointJoints::Large(
            all.collect::<Result<_, NonlinearError>>()?,
        ))
    }

    /// The freedoms that each joint brings together.
    pub fn groups(&self) -> impl Iterator<Item = Vec<u32>> + '_ {
        let (small, large) = match self {
            PointJoints::Small(all) => (&all[..], &[][..]),
            PointJoints::Large(all) => (&[][..], &all[..]),
        };
        let small = small.iter().map(|b| b.freedoms.clone());
        small.chain(large.iter().map(|t: &Turned| t.turning.freedoms()))
    }

    /// Adds the forces of the joints on their points or nodes to `out` and
    /// hands their stiffness to `add`.
    pub fn push(
        &self,
        u: &[f64],
        (moved, stressed): (f64, bool),
        out: &mut [f64],
        add: &mut dyn FnMut(&[u32], &[f64]),
    ) {
        match self {
            PointJoints::Small(all) => all.iter().for_each(|b| push(b, u, out, add)),
            PointJoints::Large(all) => {
                for own in all {
                    let law = |motion: &Six| own.answer(motion, moved);
                    own.turning.push(u, law, stressed, out, add);
                }
            }
        }
    }

    /// What each joint carries when they turn, along the axes it has with the
    /// first part.
    pub fn turned(&self, u: &[f64], moved: f64) -> Option<Vec<PointJointForces>> {
        let PointJoints::Large(all) = self else {
            return None;
        };
        let of = |own: &Turned| {
            let motion = own.turning.motion(u);
            PointJointForces {
                force: own.answer(&motion, moved).0,
                motion,
            }
        };
        Some(all.iter().map(of).collect())
    }
}

fn push(block: &PointBlock, u: &[f64], out: &mut [f64], add: &mut dyn FnMut(&[u32], &[f64])) {
    let size = block.freedoms.len();
    let rows = block.stiffness.chunks_exact(size);
    for ((&i, row), rest) in block.freedoms.iter().zip(rows).zip(&block.at_rest) {
        let own = row.iter().zip(&block.freedoms);
        let pull: f64 = own.map(|(k, &j)| k * u[j as usize]).sum();
        out[i as usize] -= pull + rest;
    }
    add(&block.freedoms, &block.stiffness);
}

#[cfg(test)]
#[path = "point_joint_tests.rs"]
mod tests;
