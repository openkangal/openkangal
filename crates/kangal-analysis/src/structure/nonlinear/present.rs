// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, joints and restraints that come and go from stage to stage
//! (docs/design/nonlinear.md, "Things that come and go"), as the element layer
//! takes them.

use super::super::check::refuse;
use super::super::joints::Parts;
use super::super::statics::hold;
use super::super::{JointKind, Structure};
use super::Nonlinear;
use crate::{AnalysisError, Hold};
use kangal_fe::coupling::Model;
use kangal_fe::nonlinear::{Holds, There};

/// What is there while a stage lasts whose [`super::Stage::there`] is the
/// number of it in [`Nonlinear::present`]. An empty list: all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Present {
    pub bodies: Vec<bool>,
    /// Only pairs of faces can come and go; a bolt is loosened.
    pub joints: Vec<bool>,
    pub restraints: Vec<bool>,
    /// By body: the free strain at which it is without stress when it comes.
    /// `None`: that of its places then.
    pub free_at: Vec<Option<f64>>,
}

impl Present {
    fn has(list: &[bool], i: usize) -> bool {
        list.get(i).copied().unwrap_or(true)
    }

    pub fn body(&self, i: usize) -> bool {
        Present::has(&self.bodies, i)
    }
}

/// Refuses what cannot come and go, before anything is computed.
pub(super) fn check(structure: &Structure, how: &Nonlinear) -> Result<(), AnalysisError> {
    let sound = |p: &Present| {
        let fits = |n: usize, all: usize| n == 0 || n == all;
        fits(p.bodies.len(), structure.bodies.len())
            && fits(p.joints.len(), structure.joints.len())
            && fits(p.restraints.len(), structure.restraints.len())
            && fits(p.free_at.len(), structure.bodies.len())
    };
    let named = |s: &super::Stage| s.there == 0 || s.there < how.present.len();
    if !how.present.iter().all(sound) || !how.stages.iter().all(named) {
        return Err(AnalysisError::BadInput("what is there in a stage"));
    }
    for joint in &structure.joints {
        let JointKind::Connector(c) = &joint.kind else {
            continue;
        };
        let to_ground = c.ends[1].is_empty();
        let gone = |p: &Present| c.ends[0].iter().any(|f| !p.body(f.body));
        if to_ground && how.present.iter().any(gone) {
            return Err(refuse(format!(
                "{}: a body held from a point cannot come or go in a step: hold its faces \
                 themselves",
                joint.name
            )));
        }
    }
    // What pushes back from where it was drawn cannot begin at a new place.
    for pair in how.stages.windows(2) {
        let [before, after] = [&pair[0], &pair[1]].map(|s| how.present.get(s.there));
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        for (i, r) in structure.restraints.iter().enumerate() {
            let comes = !Present::has(&before.restraints, i) && Present::has(&after.restraints, i);
            if comes && matches!(r.hold, Hold::Elastic { .. } | Hold::Resting { .. }) {
                return Err(refuse(
                    "an elastic support can be taken away in a step, but not come: set it from the \
                     beginning"
                        .into(),
                ));
            }
        }
    }
    Ok(())
}

/// What is there, in terms of `model` and of what became of each joint.
pub(super) fn there(
    structure: &Structure,
    model: &Model,
    parts: &[Parts],
    present: &Present,
) -> Result<There, AnalysisError> {
    let mut ties = vec![true; model.ties.len()];
    let mut contacts = vec![true; model.contacts.len()];
    for (i, own) in parts.iter().enumerate() {
        if Present::has(&present.joints, i) {
            continue;
        }
        match own {
            Parts::Ties(all) => all.iter().for_each(|t| ties[*t] = false),
            Parts::Contacts(all) => all.iter().for_each(|c| contacts[*c] = false),
            Parts::Apart => {}
            _ => {
                return Err(refuse(format!(
                    "{}: only faces that meet can be joined and parted in a step; a bolt is loose \
                     at 0 times its tension",
                    structure.joints[i].name
                )))
            }
        }
    }
    let holds = if present.restraints.iter().all(|r| *r) {
        Vec::new()
    } else {
        let mut holds = vec![Holds::default(); model.bodies.len()];
        for (i, r) in structure.restraints.iter().enumerate() {
            if !Present::has(&present.restraints, i) {
                continue;
            }
            for (b, own) in r.by_body() {
                let to = &mut holds[b];
                let into = (&mut to.supports, &mut to.beds, &mut to.rests);
                hold(structure, (b, own), &model.bodies[b].mesh, into)?;
            }
        }
        holds
    };
    Ok(There {
        bodies: present.bodies.clone(),
        ties,
        contacts,
        holds,
        free_at: present.free_at.clone(),
    })
}
