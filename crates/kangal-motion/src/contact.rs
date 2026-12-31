// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contact between the surfaces of two bodies. Each tile of one that lies
//! behind the other is pushed back by a bed of springs (an elastic
//! foundation, as Bei and Fregly, "Multibody dynamic simulation of knee
//! contact mechanics", 2004), and rubs along it.

use crate::bounce::{loss, press};
use crate::force::{Applied, By, Gathered};
use crate::state::State;
use crate::Skin;
use glam::DVec3;
use std::sync::Arc;

/// Two surfaces that may touch.
#[derive(Clone, Debug)]
pub struct Contact {
    pub name: String,
    pub bodies: [usize; 2],
    pub skins: [Arc<Skin>; 2],
    /// Pressure per depth. For a layer that gives way: its modulus over its
    /// thickness.
    pub stiffness: f64,
    /// The part of its speed with which a body leaves, 0 to 1.
    pub bounce: f64,
    pub friction: f64,
}

/// What a contact does at one moment.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Touch {
    /// The fastest approach of a tile that touches; `None`: none does.
    pub approach: Option<f64>,
}

/// A tile counts as behind a surface when the way out is about square to it:
/// beside an edge it is not.
const SQUARE: f64 = 0.7;
/// Tiles deeper than this part of the size of the surface went round it.
const DEEPEST: f64 = 0.25;

impl Contact {
    pub(crate) fn is_usable(&self) -> bool {
        let some = |v: f64| v.is_finite() && v >= 0.0;
        self.skins.iter().all(|s| !s.is_empty())
            && self.stiffness > 0.0
            && self.stiffness.is_finite()
            && (0.0..=1.0).contains(&self.bounce)
            && some(self.friction)
    }

    /// Adds its forces. `centres` are the centres of mass in the position of
    /// the model, `met` the speed at which the two met.
    pub(crate) fn act(
        &self,
        i: usize,
        s: &State,
        centres: &[DVec3],
        (met, slow): (f64, f64),
        out: &mut Gathered,
    ) -> Touch {
        let mut touch = Touch::default();
        let loss = loss(self.bounce);
        // On the first body: the force, its moment about the origin and the
        // size of all pushes with their middle.
        let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
        let (mut size, mut middle) = (0.0, DVec3::ZERO);
        for (own, other) in [(0, 1), (1, 0)] {
            let [a, b] = [own, other].map(|k| self.bodies[k]);
            let (pa, pb) = (&s.places[a], &s.places[b]);
            let (ca, cb) = (centres[a], centres[b]);
            let [lo, hi] = self.skins[other].extent();
            let reach = DEEPEST * (hi - lo).length();
            let (lo, hi) = (lo - DVec3::splat(reach), hi + DVec3::splat(reach));
            for tile in self.skins[own].tiles() {
                let at = pa.point(tile.at - ca);
                // As the other body has it in the position of the model.
                let there = pb.back(at - pb.at) + cb;
                if there.cmplt(lo).any() || there.cmpgt(hi).any() {
                    continue;
                }
                let faces = pb.back(pa.direction(tile.normal));
                let Some((on, normal)) = self.skins[other].nearest(there, reach) else {
                    continue;
                };
                let out_of = on - there;
                let depth = out_of.dot(normal);
                // Only surfaces that face each other press.
                let facing = faces.dot(normal) < 0.0;
                if !facing || depth <= 0.0 || depth < SQUARE * out_of.length() {
                    continue;
                }
                let n = pb.direction(normal);
                let speed = s.speeds[a].at(at - pa.at) - s.speeds[b].at(at - pb.at);
                let approach = -speed.dot(n);
                touch.approach = Some(touch.approach.map_or(approach, |t| t.max(approach)));
                // Both surfaces are looked at: each gives half.
                let k = 0.5 * self.stiffness * tile.area;
                let p = press(k, depth, approach, loss, met, slow);
                let along = speed + approach * n;
                let fast = along.length();
                let rubs = if fast > 0.0 {
                    self.friction * p.force * (fast / slow).tanh() / fast
                } else {
                    0.0
                };
                let f = p.force * n - rubs * along;
                out.flow.stored += p.stored;
                out.flow.lost += p.lost + rubs * fast * fast;
                let f = if own == 0 { f } else { -f };
                force += f;
                moment += at.cross(f);
                size += p.force;
                middle += p.force * at;
            }
        }
        if size > 0.0 {
            let at = middle / size;
            let moment = moment - at.cross(force);
            for (k, sign) in [(0, 1.0), (1, -1.0)] {
                out.applied.push(Applied {
                    by: By::Contact(i),
                    body: self.bodies[k],
                    at,
                    force: sign * force,
                    moment: sign * moment,
                });
            }
        }
        touch
    }
}
