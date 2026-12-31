// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plastic flow after von Mises with isotropic and kinematic hardening:
//! return to the yield surface along the radius, and the stiffness that
//! belongs to it. Method: Simo and Hughes, Computational Inelasticity, 1998.
//! Design: `docs/design/nonlinear.md`, "Materials".

use super::logstrain::{length, Answer};
use super::relaxing::MOST_BRANCHES;
use super::tensor::{deviator, double, M3, UNIT, V6};
use super::{faster, Hardening};

/// What a point remembers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    /// The plastic and the creep strain, with engineering shear; of a
    /// material that relaxes the whole strain at the end of the last step.
    pub strain: V6,
    /// The middle of the yield surface.
    pub back: V6,
    /// The equivalent plastic strain gathered so far.
    pub gathered: f64,
    /// The equivalent creep strain gathered so far.
    pub crept: f64,
    /// The equivalent stress at the end of the last step; kept where it
    /// creeps. Of rubber that softens: the largest energy of its shape so far.
    pub stress: f64,
    /// The work per volume that flow and creep took per volume.
    pub work: f64,
    /// Of a material that relaxes: the stress its law gave at once at the end
    /// of the last step, what each branch still carries of it, and the energy
    /// of the part that stays.
    pub at_once: V6,
    pub branches: [V6; MOST_BRANCHES],
    /// How fast the stress at once changed in the last step, by the hour.
    pub speed: V6,
    pub kept: f64,
    /// The start shape it counts its strain from, as a gradient on the
    /// undeformed body (`renewed.rs`).
    pub start: M3,
}

impl Memory {
    /// A point to which nothing has happened yet.
    pub const NEW: Memory = Memory {
        strain: [0.0; 6],
        back: [0.0; 6],
        gathered: 0.0,
        crept: 0.0,
        stress: 0.0,
        work: 0.0,
        at_once: [0.0; 6],
        branches: [[0.0; 6]; MOST_BRANCHES],
        speed: [0.0; 6],
        kept: 0.0,
        start: UNIT,
    };

    /// The number `k` that a law of its own keeps.
    pub fn number(&self, k: usize) -> f64 {
        self.branches.as_flattened()[k]
    }
}

impl Default for Memory {
    fn default() -> Memory {
        Memory::NEW
    }
}

/// The stress for strains with engineering shear, `2 mu` times the strain
/// without its mean part.
pub(super) fn elastic(strain: &V6, shear: f64) -> V6 {
    let e = deviator(strain);
    std::array::from_fn(|k| {
        if k < 3 {
            2.0 * shear * e[k]
        } else {
            shear * e[k]
        }
    })
}

/// The answer of a point that remembers `before` to the whole strain
/// `strain`, and what it remembers then.
#[cfg(test)]
pub(super) fn answer(
    strain: &V6,
    before: &Memory,
    curve: &Hardening,
    shear: f64,
) -> (Answer, Memory) {
    answer_within(strain, before, curve, shear, None)
}

/// [`answer`] at the end of a step of so many seconds, which counts for metal
/// that carries more when it flows fast.
pub(super) fn answer_within(
    strain: &V6,
    before: &Memory,
    curve: &Hardening,
    shear: f64,
    seconds: Option<f64>,
) -> (Answer, Memory) {
    let mut stress = elastic(
        &std::array::from_fn(|k| strain[k] - before.strain[k]),
        shear,
    );
    let over: V6 = std::array::from_fn(|k| stress[k] - before.back[k]);
    let size = length(&over);
    let trial = 1.5f64.sqrt() * size;
    let from = before.gathered;
    let now = at(curve, from).0;
    let moved = curve.kinematic * (now - curve.points[0][1]);
    let mut out = Answer {
        stress,
        round: 2.0 * shear,
        along: 0.0,
        flow: [0.0; 6],
    };
    if trial <= now - moved {
        return (out, *before);
    }
    let (mut to, mut slope) = meet(curve, from, trial + moved, 3.0 * shear);
    if let (Some(law), Some(seconds)) = (curve.faster, seconds.filter(|s| *s > 0.0)) {
        to = faster::meet(curve, law, from, to, [trial + moved, 3.0 * shear, seconds]);
        let speed = (to - from) / seconds;
        let (stress, own) = at(curve, to);
        slope = law.times(speed) * own + stress * law.growth(speed) / seconds;
    }
    let more = to - from;
    let flow = over.map(|v| v / size);
    let gain = 1.5f64.sqrt() * more;
    let mut after = *before;
    let back = (2.0f64 / 3.0).sqrt() * curve.kinematic * (at(curve, to).0 - now);
    for k in 0..6 {
        stress[k] -= 2.0 * shear * gain * flow[k];
        after.strain[k] += gain * flow[k] * if k < 3 { 1.0 } else { 2.0 };
        after.back[k] += back * flow[k];
    }
    after.gathered = to;
    // Along the flow the stress rises from the edge of yielding to that at the end:
    // their mean, or the heat would depend on the length of the steps. With a
    // stress that rises with the speed the edge itself has moved.
    let ends = double(&stress, &flow);
    let begins = match curve.faster {
        None => (2.0f64 / 3.0).sqrt() * (now - moved) + double(&before.back, &flow),
        Some(_) => ends,
    };
    after.work += gain * 0.5 * (begins + ends);
    let share = 3.0 * shear * more / trial;
    out.stress = stress;
    out.round = 2.0 * shear * (1.0 - share);
    out.along = 2.0 * shear * (share - 3.0 * shear / (3.0 * shear + slope));
    out.flow = flow;
    (out, after)
}

/// Is a point that remembers `memory` under `stress` at the edge of yielding,
/// but for rounding?
pub(super) fn flows(stress: &V6, memory: &Memory, curve: &Hardening) -> bool {
    let over: V6 = std::array::from_fn(|k| stress[k] - memory.back[k]);
    let now = at(curve, memory.gathered).0;
    let edge = now - curve.kinematic * (now - curve.points[0][1]);
    memory.gathered > 0.0 && 1.5f64.sqrt() * length(&over) >= (1.0 - 1e-6) * edge
}

/// The stress of the curve at a plastic strain and its slope from there on.
pub(super) fn at(curve: &Hardening, strain: f64) -> (f64, f64) {
    let p = &curve.points;
    let i = p.partition_point(|q| q[0] <= strain).max(1);
    match p.get(i) {
        Some(b) => {
            let a = p[i - 1];
            let slope = (b[1] - a[1]) / (b[0] - a[0]);
            (a[1] + slope * (strain - a[0]), slope)
        }
        None => (p[p.len() - 1][1], 0.0),
    }
}

/// The plastic strain `x` from `from` on where `reach - stiff (x - from)`
/// meets the curve, and the slope of the curve there.
fn meet(curve: &Hardening, from: f64, reach: f64, stiff: f64) -> (f64, f64) {
    let mut x = from;
    loop {
        let (stress, slope) = at(curve, x);
        let next = x + (reach - stiff * (x - from) - stress) / (stiff + slope);
        let end = (curve.points.iter().map(|p| p[0])).find(|e| *e > x);
        match end {
            Some(end) if next > end => x = end,
            _ => return (next.max(from), slope),
        }
    }
}
