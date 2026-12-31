// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rubber and plastics whose stress falls while they are held: springs beside
//! dampers (a Prony series). Design: `docs/design/nonlinear.md`,
//! "Relaxation".
//!
//! At once the material answers with the stress `S0` of its own law. Each
//! branch carries a share of it that dies away with its own time, so
//! `S = left S0 + sum of h`, `h' = share S0' - h / time`. Over a step in which
//! `S0` changes evenly this has a closed answer (Simo 1987, Taylor, Pister and
//! Goudreau 1970): any step is exact for a strain that is held. The stress is
//! that of the undeformed body, so a turn of the body changes nothing. The
//! change of volume does not relax.

use super::plastic::Memory;
use super::rubber::Pulled;
use super::tensor::V6;

/// The most branches a material has.
pub const MOST_BRANCHES: usize = 6;

/// How the stress of a material dies away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Relaxation {
    /// `[share of the stress at once, time in hours]`; the shares add up to
    /// less than 1.
    pub branches: Vec<[f64; 2]>,
}

impl Relaxation {
    /// What is left after a long time.
    pub fn left(&self) -> f64 {
        1.0 - self.branches.iter().map(|b| b[0]).sum::<f64>()
    }

    /// What is left after `hours` of an even strain.
    pub fn after(&self, hours: f64) -> f64 {
        let part = |b: &[f64; 2]| b[0] * (-hours / b[1]).exp();
        self.left() + self.branches.iter().map(part).sum::<f64>()
    }

    pub(super) fn is_usable(&self) -> bool {
        let fine = |b: &[f64; 2]| b[0] > 0.0 && b[1] > 0.0 && b[1].is_finite();
        (1..=MOST_BRANCHES).contains(&self.branches.len())
            && self.branches.iter().all(fine)
            && self.left() > 0.0
    }

    /// The stress a point carries that remembers `memory` for `at_once`.
    pub(super) fn held(&self, at_once: &V6, memory: &Memory) -> V6 {
        std::array::from_fn(|k| {
            let branches = memory.branches.iter().take(self.branches.len());
            self.left() * at_once[k] + branches.map(|h| h[k]).sum::<f64>()
        })
    }
}

/// `(1 - exp(-x)) / x`.
fn mean_left(x: f64) -> f64 {
    if x < 1e-12 {
        1.0
    } else {
        -(-x).exp_m1() / x
    }
}

/// The answer of a point after `hours`, from the one `own` its law gives at
/// once for `strain` (Green's or the small one).
pub(super) fn answer(
    own: Pulled,
    strain: &V6,
    before: &Memory,
    relaxation: &Relaxation,
    hours: f64,
) -> (Pulled, Memory) {
    let mut after = *before;
    let mut part = relaxation.left();
    for (h, [share, time]) in after.branches.iter_mut().zip(&relaxation.branches) {
        let x = hours / time;
        let gain = share * mean_left(x);
        part += gain;
        for (k, h) in h.iter_mut().enumerate() {
            *h = (-x).exp() * *h + gain * (own.stress[k] - before.at_once[k]);
        }
    }
    after.speed = std::array::from_fn(|k| {
        if hours > 0.0 {
            (own.stress[k] - before.at_once[k]) / hours
        } else {
            0.0
        }
    });
    after.at_once = own.stress;
    after.strain = *strain;
    let stress = relaxation.held(&own.stress, &after);
    let was = relaxation.held(&before.at_once, before);
    // What was done on the point and is not in the spring that stays: held in
    // the branches or turned to heat, it is counted together.
    let done: f64 = (0..6)
        .map(|k| 0.5 * (stress[k] + was[k]) * (strain[k] - before.strain[k]))
        .sum();
    let energy = relaxation.left() * own.energy;
    after.work += done - (energy - before.kept);
    after.kept = energy;
    let out = Pulled {
        energy,
        stress,
        stiffness: own.stiffness.map(|row| row.map(|v| part * v)),
    };
    (out, after)
}

/// The largest part of the stress that died away in a step, of the stress at
/// once. In a step that is not held the stress is taken as rising evenly.
pub(super) fn died(relaxation: &Relaxation, before: &[Memory], hours: f64) -> f64 {
    let gone = relaxation.branches.iter().enumerate();
    let gone: Vec<(usize, f64)> = gone.map(|(i, b)| (i, -(-hours / b[1]).exp_m1())).collect();
    let size = |v: &V6| v.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let most = before
        .iter()
        .map(|m| size(&m.at_once))
        .fold(0.0, kangal_field::larger);
    if most <= 0.0 {
        return 0.0;
    }
    let lost = |m: &Memory| -> f64 {
        let lost = gone.iter().map(|(i, part)| part * size(&m.branches[*i]));
        lost.sum::<f64>() / most
    };
    before.iter().map(lost).fold(0.0, kangal_field::larger)
}

/// How far a step may be off because the stress at once did not change evenly
/// in it, of the largest such stress: what changed otherwise than in the step
/// before could have come at the end as well. A held strain and one that
/// changes evenly are exact and cost no steps.
pub(super) fn uneven(
    relaxation: &Relaxation,
    before: &[Memory],
    after: &[Memory],
    hours: f64,
) -> f64 {
    if hours <= 0.0 {
        return 0.0;
    }
    let size = |v: &V6| v.iter().fold(0.0, |m, v| kangal_field::larger(m, v.abs()));
    let most = (before.iter().chain(after))
        .map(|m| size(&m.at_once))
        .fold(0.0, kangal_field::larger);
    let other = before.iter().zip(after).map(|(was, now)| {
        let other = |k: usize| now.at_once[k] - was.at_once[k] - was.speed[k] * hours;
        size(&std::array::from_fn(other))
    });
    let other = other.fold(0.0, kangal_field::larger);
    if other == 0.0 {
        return 0.0;
    }
    let open = |[share, time]: &[f64; 2]| share * (1.0 - mean_left(hours / time));
    relaxation.branches.iter().map(open).sum::<f64>() * other / most
}
