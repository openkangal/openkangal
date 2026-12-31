// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces that hold a model, split over its supports and the joints
//! between points, and the balance of all outer forces together. Design:
//! `docs/design/nonlinear.md`, "Quality".

use super::forces::Forces;
use super::setup::Ready;

type V3 = [f64; 3];

/// What the constraints put on the freedoms.
pub(super) struct Split {
    /// Of the supports of bodies and points.
    pub supports: Vec<f64>,
    /// Of what joints to the ground hold or drive.
    ground: Vec<f64>,
    /// Of the equations of each joint between points: force and moment on its
    /// first point, about that point.
    pub holding: Vec<(V3, V3)>,
}

impl Ready<'_> {
    pub fn split(&self, forces: &Forces) -> Split {
        let need: Vec<f64> = forces.left().iter().map(|f| -f).collect();
        let split = self.transform.multipliers(&need);
        let model = self.study.model;
        let mut out = Split {
            supports: vec![0.0; need.len()],
            ground: vec![0.0; need.len()],
            holding: vec![([0.0; 3], [0.0; 3]); model.joints.len()],
        };
        // The groups come in this order: supports of the bodies, nodes
        // without elements, ties, links, joints, supports of the points.
        let bodies = self.solids.len();
        let points = self.constraints.groups.len() - model.points.len();
        let joints = points - model.joints.len();
        self.constraints
            .each_force(&split.values, |group, freedom, force| {
                let group = group as usize;
                if group < bodies || group >= points {
                    out.supports[freedom] += force;
                } else if group >= joints {
                    let joint = &model.joints[group - joints];
                    let first = self.layout.of_point(joint.from);
                    if joint.to.is_none() {
                        out.ground[freedom] += force;
                    }
                    let own = &mut out.holding[group - joints];
                    match freedom.checked_sub(first) {
                        Some(k @ 0..=2) => own.0[k] += force,
                        Some(k @ 3..=5) => own.1[k - 3] += force,
                        _ => {}
                    }
                }
            });
        out
    }

    /// The forces on nodes and points without the moments on points.
    pub fn pushes(&self, on_freedoms: &[f64]) -> Vec<f64> {
        let mut out = on_freedoms.to_vec();
        for i in 0..self.study.model.points.len() {
            let at = self.layout.of_point(i) + 3;
            out[at..at + 3].fill(0.0);
        }
        out
    }

    /// What is left of all outer forces together, and their sizes.
    pub fn balance(&self, forces: &Forces, split: &Split) -> [f64; 2] {
        let (mut sum, mut size) = ([0.0; 3], 0.0);
        let outer = [
            &forces.outer,
            &forces.beds,
            &forces.inertia,
            &split.supports,
        ];
        for v in outer {
            for f in self.pushes(v).chunks_exact(3) {
                (0..3).for_each(|k| sum[k] += f[k]);
                size += length(f);
            }
        }
        // Between two parts these cancel; what is left goes to the ground.
        for v in [&forces.joints, &split.ground] {
            for f in self.pushes(v).chunks_exact(3) {
                (0..3).for_each(|k| sum[k] += f[k]);
            }
        }
        [length(&sum), size]
    }
}

fn length(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
