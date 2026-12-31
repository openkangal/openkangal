// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the faces of the contacts meet, and the equations of the whole
//! model, whose structure depends on it. With large displacements the faces
//! are met again on the moved bodies before every step: directions and areas
//! are those of its start. Design: `docs/design/nonlinear.md`, "Faces that can
//! part".

use super::joints::Past;
use super::matrix::Equations;
use super::setup::{groups, Ready};
use super::touch::Touching;
use super::NonlinearError;
use crate::coupling::contact::{plan, plan_own, ContactPlan};
use crate::coupling::{Contact, CouplingError, Follower, Layout};
use kangal_field::Mesh;
use std::rc::Rc;

/// How far the faces may be apart and still be looked at, against the size of
/// their facets: a node goes no further in a step.
const NEAR: f64 = 1.0;

pub(super) struct Meeting {
    pub touching: Touching,
    pub equations: Rc<Equations>,
    /// The displacements the faces were met at; empty: without load.
    pub at: Vec<f64>,
}

impl Ready<'_> {
    /// Meets the faces on the bodies as they stand at `u` and carries over
    /// what the joints remember. Tells how far the faces turned since the
    /// last time. `going_on`: the last step is balanced once more where it
    /// came to, and what slid in it is still sliding.
    pub fn meet_again(
        &self,
        u: &[f64],
        past: &mut Past,
        going_on: bool,
    ) -> Result<f64, NonlinearError> {
        let old = self.meeting();
        if !self.study.large || old.touching.is_empty_for_good() {
            return Ok(0.0);
        }
        let mut meshes = self.meshes.clone();
        for (b, mesh) in meshes.iter_mut().enumerate() {
            let own = &u[self.layout.of_body(b)];
            for (p, d) in mesh.nodes.iter_mut().zip(own.chunks_exact(3)) {
                (0..3).for_each(|k| p[k] += d[k]);
            }
        }
        let contacts = self.study.model.contacts.iter().enumerate();
        let plans = (contacts.zip(old.touching.plans()))
            .map(|((i, contact), was)| match self.stand.is_parted(i) {
                true => Ok(was.clone()),
                false => self.plan_again(contact, was, &meshes),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let touching = Touching::again(plans, &old.touching, &self.places, u);
        touching.carry(&old.touching, past, u, going_on);
        let turned = touching.turned(&old.touching);
        let same = touching.groups().eq(old.touching.groups());
        // The structure is worked out again only when other nodes meet.
        let next = if same {
            Meeting {
                equations: old.equations.clone(),
                touching,
                at: u.to_vec(),
            }
        } else {
            let all = groups(self.study, &self.solids)
                .chain(self.joints.groups())
                .chain(touching.groups());
            Meeting {
                equations: Rc::new(Equations::new(self.transform.matrix(), all, self.memory)?),
                touching,
                at: u.to_vec(),
            }
        };
        drop(old);
        *self.meeting.borrow_mut() = Rc::new(next);
        Ok(turned)
    }

    fn plan_again(
        &self,
        contact: &Contact,
        was: &ContactPlan,
        meshes: &[Mesh],
    ) -> Result<ContactPlan, NonlinearError> {
        let model = self.study.model;
        let mut contact = Contact {
            follower: if was.first_follows {
                Follower::First
            } else {
                Follower::Second
            },
            // Those of the shape without load.
            normals: Default::default(),
            start: Default::default(),
            ..contact.clone()
        };
        let layout: &Layout = &self.layout;
        let faces = [&contact.first, &contact.second];
        let ([a, b], offsets) = model.facing(faces, layout, meshes)?;
        let young = faces.map(|f| self.study.laws[f.body].young());
        if contact.itself {
            let mesh = &meshes[contact.first.body];
            let place = |n: u32| mesh.nodes[n as usize - offsets[0]];
            contact.max_gap = None;
            let known = was.own.as_ref();
            return Ok(plan_own(&contact, &a, offsets[0], &place, young[0], known)?);
        }
        let near = NEAR * a.facet_size().min(b.facet_size());
        contact.max_gap = Some(contact.max_gap.unwrap_or(0.0).max(near));
        match plan(&contact, [&a, &b], offsets, young) {
            Ok(plan) => Ok(plan),
            Err(CouplingError::NotTouching(_)) => Ok(ContactPlan {
                nodes: Vec::new(),
                ..was.clone()
            }),
            Err(e) => Err(e.into()),
        }
    }
}
