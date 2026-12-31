// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rigid floors: a node below one is pushed out by a stiff spring, as between
//! bodies (`contact.rs`).

use crate::bodies::{Bodies, State};
use crate::contact::{kept, rub, Touched, ROOM, STIFF};
use crate::friction::Friction;
use crate::giving_back::parts;
use crate::vec3::{add_to, dot, length, scale, sub, unit, V3};
use crate::{Floor, ImpactError, Study};

pub(crate) struct Ground {
    point: V3,
    normal: V3,
    friction: Friction,
    /// For each node the force of friction of the last step.
    stuck: Vec<V3>,
    /// The stiffness each node was pushed with in the last step; 0: it was free.
    held: Vec<f64>,
}

impl Ground {
    pub fn new(study: &Study, floor: &Floor, nodes: usize) -> Result<Ground, ImpactError> {
        let normal = unit(floor.normal).ok_or(ImpactError::Input("a floor needs a direction"))?;
        let friction = Friction::of(study, floor.friction)?;
        let rubs = if friction.is_there() { nodes } else { 0 };
        Ok(Ground {
            point: floor.point,
            normal,
            friction,
            stuck: vec![[0.0; 3]; rubs],
            held: vec![0.0; nodes],
        })
    }

    /// Adds the forces of the floor to `force`; `force` of the answer is that
    /// on the bodies. `nodes`: those that may touch it, with half the thickness of
    /// their walls. `crowd`: what other springs have of the room of a node.
    pub fn push(
        &mut self,
        bodies: &Bodies,
        state: &State,
        nodes: impl Iterator<Item = (u32, f64)>,
        (hardness, crowd): (f64, &[f64]),
        step: f64,
        force: &mut [V3],
    ) -> Touched {
        let mut out = Touched::default();
        for (n, half) in nodes {
            let n = n as usize;
            let depth = half - dot(sub(bodies.at(state, n), self.point), self.normal);
            // A node without mass goes where others lead it, and they are pushed.
            if depth <= 0.0 || bodies.mass[n] <= 0.0 {
                self.held[n] = 0.0;
                if self.friction.is_there() {
                    self.stuck[n] = [0.0; 3];
                }
                continue;
            }
            // A tenth at least, or a node between a body and the floor would
            // go through it: 0.03, still within the 0.76 the step leaves.
            let part = ((ROOM - crowd[n]) / STIFF).clamp(0.1, 1.0);
            let before = Some(self.held[n]).filter(|k| *k > 0.0);
            let stiffness = kept(before, hardness * part * bodies.mass[n]);
            self.held[n] = stiffness;
            let mass = bodies.mass[n];
            let speed = -dot(state.v[n], self.normal);
            let whole = stiffness * depth;
            let others = dot(force[n], self.normal) / mass;
            let [part, back] = parts([whole / mass, others], depth, speed, step);
            let push = whole * part;
            let mut pull = scale(self.normal, push);
            out.kept += 0.5 * whole * depth * back;
            out.depth = out.depth.max(depth);
            if self.friction.is_there() {
                let mut slip = state.v[n];
                let off = dot(slip, self.normal);
                add_to(&mut slip, self.normal, -off);
                let most = self.friction.at(length(slip)) * push;
                let along = rub(
                    self.stuck[n],
                    scale(slip, step),
                    self.normal,
                    stiffness,
                    most,
                );
                out.rubbed -= step * dot(along, slip);
                self.stuck[n] = along;
                add_to(&mut pull, along, 1.0);
            }
            add_to(&mut force[n], pull, 1.0);
            add_to(&mut out.force, pull, 1.0);
        }
        out
    }
}
