// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements and materials of a nonlinear study for engines that step
//! through time by themselves: forces only, no stiffness, so a point costs
//! about a microsecond. Same laws, same points, same sharing of the change of
//! volume as the static engine. Design: `docs/design/impact.md`, "Elements".

use super::apart::Apart;
use super::element::{respond, Time};
pub use super::kind::MOST_POINTS;
use super::logstrain::{first, length};
use super::plastic::Memory;
use super::point::{embedded, PointFault};
use super::renewed::{begin_anew, begins_anew, seen, shear_of};
use super::solid::{Place, Sharing, Solid};
use super::swelling::finite;
use super::tensor::{
    column, det, eigen, inverse, matrix, product, transposed, turned, M3, UNIT, V6,
};
use super::Law;
use crate::FeError;
use kangal_field::{ElementType, Mesh};

/// Nodes of the largest element.
pub use kangal_field::solid::MOST_NODES;

/// A body in elements, without its displacements.
pub struct Particles {
    solid: Solid,
}

/// What the answer of an element tells beside its forces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answered {
    /// The elastic energy without that of the volume.
    pub energy: f64,
    /// The largest equivalent (von Mises) true stress of its points.
    pub mises: f64,
    /// The largest pulling true stress of its points.
    pub pull: f64,
    /// The largest shear of a point that flowed by a law of its own, which
    /// counts from one start shape: from 1 on its stress is not right.
    pub sheared: f64,
    /// A point whose law gave no answer: the forces have no meaning then.
    pub fault: Option<PointFault>,
}

/// The plastic strain since the last start shape from which on a point begins
/// anew. Steps in time are so short that every one of them would be a waste.
const FAR: f64 = 0.02;

/// A stress of the undeformed body, second Piola-Kirchhoff.
struct Pointed {
    stress: M3,
    energy: f64,
}

impl Particles {
    /// Elements of any shape. A brick with 20 nodes takes all its 27 points: its
    /// neighbours may break away, and with 8 it could then fold for nothing.
    pub fn new(mesh: &Mesh, law: &Law) -> Result<Particles, FeError> {
        let solid = Solid::with(0, mesh, law.clone(), true)?;
        Ok(Particles { solid })
    }

    pub fn elements(&self) -> usize {
        self.solid.elements()
    }

    pub fn element(&self, e: usize) -> &[u32] {
        self.solid.element(e)
    }

    pub fn element_type(&self, e: usize) -> ElementType {
        self.solid.kind(e).ty
    }

    /// Integration points of element `e`.
    pub fn points(&self, e: usize) -> usize {
        self.solid.points(e).len()
    }

    /// Those of all elements.
    pub fn all_points(&self) -> usize {
        self.solid.count()
    }

    pub fn sharing(&self, e: usize) -> Sharing {
        self.solid.sharing(e)
    }

    /// Do some elements share their change of volume in this way?
    pub fn any_shares(&self, how: Sharing) -> bool {
        self.solid.any_shares(how)
    }

    /// The undeformed volume of point `p` of element `e` and the slopes of the
    /// shape functions of its nodes.
    pub fn point(&self, e: usize, p: usize) -> (f64, &[[f64; 3]]) {
        let Place { slopes, volume } = self.solid.place(e, p);
        (volume, slopes)
    }

    /// The volume of every point of element `e` over its undeformed one, for
    /// the displacements `u` of its nodes.
    pub fn ratios(&self, e: usize, u: &[[f64; 3]; MOST_NODES]) -> [f64; MOST_POINTS] {
        let mut out = [1.0; MOST_POINTS];
        for (p, out) in out.iter_mut().enumerate().take(self.points(e)) {
            *out = det(&self.gradient(e, p, u));
        }
        out
    }

    /// The mean stress (positive when pulled) and the energy per undeformed
    /// volume at a ratio of volumes.
    pub fn mean(&self, ratio: f64) -> (f64, f64) {
        let one = finite(ratio, 0.0, self.solid.law.bulk_beside());
        (one.mean, one.energy)
    }

    /// What the points of element `e` answer beside the change of volume they
    /// share: `None` where they share all of it. `ratios` as from
    /// [`Particles::ratios`], `memory` of its points.
    pub fn apart(&self, e: usize, ratios: &[f64], memory: &[Memory]) -> Option<Apart> {
        self.solid.apart(e, ratios, memory)
    }

    /// Books what the flow since [`Particles::apart`] set free as its work.
    pub fn settle(&self, apart: &Apart, memory: &mut [Memory]) {
        self.solid.settle(apart, memory);
    }

    pub fn gradient(&self, e: usize, p: usize, u: &[[f64; 3]; MOST_NODES]) -> M3 {
        self.solid.place(e, p).gradient(u)
    }

    /// Adds the forces the nodes need against element `e` to `force`, three
    /// for each node, and brings what its points remember up to date. `mean`:
    /// the mean stress at every point. `seconds`: the time since they were
    /// answered last; 0 when nothing was before.
    pub fn answer(
        &self,
        e: usize,
        u: &[[f64; 3]; MOST_NODES],
        (mean, seconds): (&[f64; MOST_POINTS], f64),
        memory: &mut [Memory],
        force: &mut [f64],
    ) -> Answered {
        let mut out = Answered::default();
        let anew = begins_anew(&self.solid.law);
        let own_law = matches!(self.solid.law, Law::Own(_));
        let (size, shared) = match &self.solid.law {
            Law::Own(own) => (self.solid.size(e), own.about().shares_volume),
            _ => (0.0, false),
        };
        for (p, memory) in memory.iter_mut().enumerate().take(self.points(e)) {
            let place = self.solid.place(e, p);
            let f = place.gradient(u);
            let own = match self.at(
                &f,
                memory,
                Since::Seconds([seconds, size], shared.then_some(mean[p])),
            ) {
                Ok(own) => own,
                Err(fault) => {
                    out.fault = Some(fault);
                    return out;
                }
            };
            out.energy += place.volume * own.energy;
            let j = det(&f);
            let back = transposed(&inverse(&f, j));
            let mut pushed = product(&f, &own.stress);
            for (row, b) in pushed.iter_mut().zip(&back) {
                row.iter_mut()
                    .zip(b)
                    .for_each(|(v, b)| *v += mean[p] * j * b);
            }
            for (f, g) in force.chunks_exact_mut(3).zip(place.slopes) {
                for (f, r) in f.iter_mut().zip(&pushed) {
                    *f += place.volume * (r[0] * g[0] + r[1] * g[1] + r[2] * g[2]);
                }
            }
            let (mises, pull) = sizes(&true_stress(&f, j, &own.stress, mean[p]));
            out.mises = out.mises.max(mises);
            out.pull = out.pull.max(pull);
            if anew && memory.strain.iter().any(|e| e.abs() > FAR) {
                begin_anew(memory, &f, self.solid.law.shear());
            }
            if own_law && memory.gathered > 0.0 {
                out.sheared = kangal_field::larger(out.sheared, shear_of(&f));
            }
        }
        out
    }

    /// The true stress at point `p` of element `e`, for points that remember
    /// `memory` already.
    pub fn stress(
        &self,
        e: usize,
        p: usize,
        u: &[[f64; 3]; MOST_NODES],
        mean: f64,
        memory: &Memory,
    ) -> V6 {
        let f = self.gradient(e, p, u);
        let own = self.at(&f, &mut memory.clone(), Since::Nothing);
        let own = own.expect("a point that has answered is not asked again");
        true_stress(&f, det(&f), &own.stress, mean)
    }

    /// The law at a point for the gradient `f`.
    fn at(&self, f: &M3, memory: &mut Memory, since: Since) -> Result<Pointed, PointFault> {
        let c = product(&transposed(f), f);
        let law = &self.solid.law;
        if let Law::Rubber { energy, .. } = law {
            let (own, after) = energy.remembered(&c, false, memory);
            *memory = after;
            return Ok(Pointed {
                stress: matrix(&own.stress),
                energy: own.energy,
            });
        }
        let start = memory.start;
        let (c, q) = eigen(&seen(&c, &start));
        let e = c.map(|c| 0.5 * c.ln());
        let turn = |d: [f64; 3]| {
            let of = |i: usize, j: usize| (0..3).map(|k| q[i][k] * d[k] * q[j][k]).sum::<f64>();
            [0, 1, 2].map(|i| [0, 1, 2].map(|j| of(i, j)))
        };
        let mut strain = column(&turn(e));
        strain[3..].iter_mut().for_each(|v| *v *= 2.0);
        // `kangal-impact` refuses laws that take time.
        let fast = law.hardening().is_some_and(|h| h.faster.is_some());
        let (stress, energy) = match (law, since) {
            (Law::Own(own), Since::Seconds(passed, mean)) => {
                let own = embedded(own, &strain, memory, (passed, mean), false)?;
                *memory = own.memory;
                (own.stress, own.energy)
            }
            (Law::Own(_), Since::Nothing) => (memory.at_once, 0.0),
            // The stress over the curve is there because it flowed; without
            // time nothing flows on.
            (_, Since::Nothing) if fast => {
                let still = Law::Elastic {
                    young: law.young(),
                    poisson: law.poisson(),
                };
                let own = std::array::from_fn(|k| strain[k] - memory.strain[k]);
                let (answer, energy, _) = respond(&still, &own, &Memory::NEW, Time::default());
                (answer.stress, energy)
            }
            _ => {
                let seconds = match since {
                    Since::Seconds([seconds, _], _) => Some(seconds),
                    Since::Nothing => None,
                };
                let time = Time {
                    hours: 0.0,
                    seconds,
                };
                let (answer, energy, after) = respond(law, &strain, memory, time);
                *memory = after;
                (answer.stress, energy)
            }
        };
        // From the stress on the logarithmic strain to that on Green's.
        let mut own = turned(&transposed(&q), &matrix(&stress));
        for (i, row) in own.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v *= first(c[i], c[j]);
            }
        }
        let own = turned(&q, &own);
        Ok(Pointed {
            stress: match start == UNIT {
                true => own,
                false => turned(&start, &own),
            },
            energy,
        })
    }
}

/// What passed since a point was answered last.
#[derive(Clone, Copy)]
enum Since {
    /// And the size of its element and the mean stress it shares, for a law
    /// of its own.
    Seconds([f64; 2], Option<f64>),
    /// It remembers its state as it is.
    Nothing,
}

fn true_stress(f: &M3, j: f64, stress: &M3, mean: f64) -> V6 {
    let mut out = column(&turned(f, stress)).map(|s| s / j);
    out[..3].iter_mut().for_each(|s| *s += mean);
    out
}

/// The equivalent stress and the largest principal stress, that by Lode's
/// angle: no axes are needed.
fn sizes(s: &V6) -> (f64, f64) {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let own = super::tensor::deviator(s);
    let mises = 1.5f64.sqrt() * length(&own);
    if mises <= 0.0 {
        return (0.0, mean);
    }
    let cube = 13.5 * det(&matrix(&own)) / mises.powi(3);
    let angle = cube.clamp(-1.0, 1.0).acos() / 3.0;
    (mises, mean + 2.0 / 3.0 * mises * angle.cos())
}
