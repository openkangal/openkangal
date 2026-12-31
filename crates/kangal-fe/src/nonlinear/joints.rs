// SPDX-License-Identifier: AGPL-3.0-or-later
//! What joins the bodies beside ties and is not the same from step to step:
//! faces that can part, bolts, springs, joints between points, and the weak springs of a body that
//! only such joints hold. Design: `docs/design/nonlinear.md`, "Joints".

use super::bolts::{Bolts, Hold};
use super::forces::Factors;
use super::matrix::Square;
use super::point_joints::PointJoints;
use super::rooms::Kept;
use super::touch::Touching;
use super::turning::Maker;
use super::{NonlinearError, Study};
use crate::coupling::contact::NodeMemory;
use crate::coupling::{PointJointForces, System};

/// What the joints remember from one balanced step to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Past {
    pub touches: Vec<NodeMemory>,
    /// The nodes of the faces that slid in the last step.
    pub slides: Vec<bool>,
    pub holds: Vec<Hold>,
    pub rooms: Vec<Kept>,
}

pub(super) struct Joints {
    pub bolts: Bolts,
    points: PointJoints,
    /// Freedom and stiffness of the springs that keep a floating body.
    weak: Vec<(u32, f64)>,
}

/// Something a joint adds to the stiffness.
pub(super) enum Stiff<'a> {
    Square(Square),
    Block(&'a [u32], &'a [f64]),
}

impl Joints {
    pub fn new(study: &Study, system: &System) -> Result<Joints, NonlinearError> {
        let model = study.model;
        let turns = study.large.then_some(Maker {
            model,
            layout: &system.layout,
            meshes: &system.meshes,
            laws: &study.laws,
        });
        let mut weak = Vec::new();
        for (i, body) in model.bodies.iter().enumerate().filter(|b| b.1.floats) {
            let each = crate::coupling::weak_spring(body, &system.meshes[i]);
            let own = system.layout.of_body(i);
            weak.extend(own.map(|f| (f as u32, each)));
        }
        Ok(Joints {
            bolts: Bolts::new(model, &system.layout, turns.as_ref())?,
            points: PointJoints::new(model, &system.layout, turns.as_ref())?,
            weak,
        })
    }

    /// Before anything happened.
    pub fn untouched(&self, touching: &Touching) -> Past {
        Past {
            touches: touching.untouched(),
            slides: Vec::new(),
            holds: vec![Hold::default(); self.bolts.shanks.len()],
            rooms: Vec::new(),
        }
    }

    pub fn groups(&self) -> impl Iterator<Item = Vec<u32>> + '_ {
        let single = self.weak.iter().map(|w| vec![w.0]);
        self.bolts
            .groups()
            .chain(self.points.groups())
            .chain(single)
    }

    /// The forces of the joints on the freedoms at `u`; their stiffness goes
    /// to `add`, `stressed` as in [`super::element::Ask`].
    pub fn push(
        &self,
        touching: &Touching,
        u: &[f64],
        past: &Past,
        (factors, stressed): (&Factors, bool),
        add: &mut dyn FnMut(Stiff),
    ) -> Vec<f64> {
        let mut out = vec![0.0; u.len()];
        touching.push(u, &past.touches, &mut out, &mut |s| add(Stiff::Square(s)));
        self.bolts.push(
            u,
            &past.holds,
            (factors.pulling.as_ref(), stressed),
            &mut out,
            &mut |f, k| add(Stiff::Block(f, k)),
        );
        let how = (factors.moved, stressed);
        (self.points).push(u, how, &mut out, &mut |f, k| add(Stiff::Block(f, k)));
        for &(i, k) in &self.weak {
            out[i as usize] -= k * u[i as usize];
            add(Stiff::Block(&[i], &[k]));
        }
        out
    }

    /// What the joints between points carry when they turn; `None` with small
    /// displacements, where their equations tell.
    pub fn turned(&self, u: &[f64], moved: f64) -> Option<Vec<PointJointForces>> {
        self.points.turned(u, moved)
    }

    /// Takes a balanced step over.
    pub fn keep(&self, touching: &Touching, u: &[f64], factors: &Factors, past: &mut Past) {
        past.slides = touching.anchor(u, &mut past.touches);
        (self.bolts).keep(u, &mut past.holds, factors.pulling.as_ref());
    }
}
