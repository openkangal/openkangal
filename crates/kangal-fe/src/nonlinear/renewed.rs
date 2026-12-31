// SPDX-License-Identifier: AGPL-3.0-or-later
//! The start shape a point of metal counts its strain from. The plastic part
//! is taken off the logarithmic strain as a sum, which holds only while the
//! directions of the strain stay: sheared by 1 from one start shape metal
//! comes out 3 % too soft, by 2 a fifth, by 4 more than half. So after every
//! balanced step in which it flowed a point begins anew: its shape without
//! load is the new start, only the elastic strain, the gathered plastic
//! strain and the turned middle of the yield surface go over. Design:
//! `docs/design/nonlinear.md`, "Large displacements".
//!
//! With `F = R U` and `S` of the last step `tau = F S Fᵀ`, the elastic strain
//! in the axes of the room is `e = dev(tau) / 2G`, and the new start
//! `F⁻¹ exp(e)`: what `F` times it says is elastic alone. The change of volume
//! is counted beside, on the undeformed body, and never begins anew.

use super::logstrain::LogStrain;
use super::plastic::{elastic, Memory};
use super::solid::Solid;
use super::tensor::{
    column, det, deviator, eigen, inverse, matrix, product, transposed, turned, M3, M6, UNIT, V6,
};
use super::uneven::Here;
use super::Law;

/// `C` seen from the start shape `start`.
pub(super) fn seen(c: &M3, start: &M3) -> M3 {
    if *start == UNIT {
        *c
    } else {
        turned(&transposed(start), c)
    }
}

/// A second Piola-Kirchhoff stress of the start shape as that of the
/// undeformed body.
pub(super) fn stress_on_first(stress: V6, start: &M3) -> V6 {
    if *start == UNIT {
        stress
    } else {
        column(&turned(start, &matrix(&stress)))
    }
}

/// The same for its change with Green's strain.
pub(super) fn slope_on_first(slope: M6, start: &M3) -> M6 {
    if *start == UNIT {
        slope
    } else {
        super::logstrain::congruent(&super::logstrain::lift(start), &slope)
    }
}

/// Does the start shape of `law` begin anew? Elastic bodies and rubber have
/// one energy of the whole strain, which needs none; a law of its own keeps
/// numbers nobody else can turn.
pub(super) fn begins_anew(law: &Law) -> bool {
    matches!(law, Law::Plastic { .. } | Law::Creeping { .. })
}

/// A function of the values of a symmetric matrix.
fn of_values((values, axes): &([f64; 3], M3), f: impl Fn(f64) -> f64) -> M3 {
    let own = values.map(f);
    let of = |i: usize, j: usize| (0..3).map(|k| axes[i][k] * own[k] * axes[j][k]).sum();
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| of(i, j)))
}

/// What a point carries, in the axes of the room.
pub(super) struct InRoom {
    /// The elastic strain without its change of volume, logarithmic; as a
    /// matrix.
    pub left: M3,
    /// The middle of the yield surface.
    pub back: M3,
}

/// What a point of an elastic body or a metal with the gradient `f` carries, at a
/// place that differs as `here` says: `shear` is that of the law.
pub(super) fn in_room(memory: &Memory, f: &M3, shear: f64, here: &Here) -> InRoom {
    let own = product(f, &memory.start);
    let c = product(&transposed(&own), &own);
    let log = LogStrain::new(&c);
    let here = here.from(&memory.start);
    let shear = here.times * shear;
    let strain = here.with(&log.strain());
    let held: V6 = std::array::from_fn(|k| strain[k] - memory.strain[k]);
    let stress = elastic(&held, shear);
    let pulled = log.pulled_any(&stress, &[[0.0; 6]; 6], false).0;
    let carried = deviator(&column(&turned(&own, &matrix(&pulled))));
    // R = F U⁻¹.
    let turn = product(&own, &of_values(&eigen(&c), |c| 1.0 / c.sqrt()));
    InRoom {
        left: matrix(&carried.map(|s| s / (2.0 * shear))),
        back: matrix(&deviator(&column(&turned(&turn, &matrix(&memory.back))))),
    }
}

/// The same of rubber, all of whose strain is elastic.
pub(super) fn rubber_in_room(memory: &Memory, f: &M3) -> InRoom {
    let own = product(f, &memory.start);
    let left = of_values(&eigen(&product(&own, &transposed(&own))), |b| 0.5 * b.ln());
    InRoom {
        left: matrix(&deviator(&column(&left))),
        back: [[0.0; 3]; 3],
    }
}

/// `exp` of an elastic strain: the start shape of a point whose body is
/// counted from the shape it has now.
pub(super) fn drawn_by(left: &M3) -> M3 {
    of_values(&eigen(left), f64::exp)
}

/// Lets a point with the shear modulus `shear` begin anew from the gradient
/// `f`. Done twice at one place it changes nothing more.
pub(super) fn begin_anew(memory: &mut Memory, f: &M3, shear: f64) {
    begin_anew_at(memory, f, shear, &Here::PLAIN);
}

/// The same at a place that differs: `shear` is that of the law.
pub(super) fn begin_anew_at(memory: &mut Memory, f: &M3, shear: f64, here: &Here) {
    if memory.strain == [0.0; 6] {
        return;
    }
    let own = in_room(memory, f, shear, here);
    memory.back = column(&own.back);
    memory.start = product(&inverse(f, det(f)), &drawn_by(&own.left));
    memory.strain = [0.0; 6];
}

impl Solid {
    /// Lets every point that flowed begin anew at the displacements `u` of all
    /// bodies.
    pub fn begin_anew(&self, u: &[f64], memory: &mut [Memory]) {
        if !begins_anew(&self.law) || self.asleep {
            return;
        }
        let shear = self.law.shear();
        for e in 0..self.elements() {
            let points = self.points(e);
            if memory[points.clone()].iter().all(|m| m.strain == [0.0; 6]) {
                continue;
            }
            let moved = self.moved(u, e);
            let here = self.here(e);
            for (p, own) in memory[points].iter_mut().enumerate() {
                begin_anew_at(own, &self.place(e, p).gradient(&moved), shear, &here);
            }
        }
    }

    /// The largest shear of a point that flowed by a law of its own, whose
    /// start shape stays: the difference of its largest and smallest stretch.
    pub fn sheared(&self, u: &[f64], memory: &[Memory]) -> f64 {
        if !matches!(self.law, Law::Own(_)) || self.asleep {
            return 0.0;
        }
        let mut most = 0.0;
        for e in 0..self.elements() {
            let moved = self.moved(u, e);
            for (p, own) in memory[self.points(e)].iter().enumerate() {
                if own.gathered > 0.0 {
                    let f = self.place(e, p).gradient(&moved);
                    most = kangal_field::larger(most, shear_of(&f));
                }
            }
        }
        most
    }
}

/// How far a gradient shears: `g` of the simple shear `x + g y`.
pub(super) fn shear_of(f: &M3) -> f64 {
    let long = eigen(&product(&transposed(f), f)).0.map(f64::sqrt);
    let [a, b, c] = long;
    a.max(b).max(c) - a.min(b).min(c)
}
