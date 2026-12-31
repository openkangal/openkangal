// SPDX-License-Identifier: AGPL-3.0-or-later
//! An alloy that comes back: it takes a large strain by changing its phase
//! and gives it back when the load goes (after Auricchio 1997, without a
//! memory of direction). One number stays, the share of the second phase.
//! Design: `docs/design/special-laws.md`, "Alloys that return".

use crate::radial::Trial;
use crate::{positive, Moduli};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alloy {
    pub moduli: Moduli,
    /// The strain when all of it has changed.
    pub largest: f64,
    /// The stresses at which the change begins and ends while the load rises,
    /// and at which the way back begins and ends. MPa.
    pub up: [f64; 2],
    pub back: [f64; 2],
}

const NUMBERS: [Number; 1] = [Number {
    name: "share of the second phase",
    unit: "",
}];

impl Alloy {
    /// At `kelvin`: every stress rises by `by_kelvin` from the temperature at
    /// which that change happens without a load. `changes`: the second phase
    /// begins and ends on cooling, the first one on warming.
    pub fn at(
        moduli: Moduli,
        largest: f64,
        by_kelvin: f64,
        changes: [f64; 4],
        kelvin: f64,
    ) -> Alloy {
        let [a, b, c, d] = changes.map(|t| by_kelvin * (kelvin - t));
        Alloy {
            moduli,
            largest,
            up: [a, b],
            back: [c, d],
        }
    }

    /// The energy per volume the share `z` holds: the mean of both ways.
    fn held(&self, z: f64) -> f64 {
        let [[a, b], [c, d]] = [self.up, self.back];
        self.largest * (0.5 * (a + d) * z + 0.25 * ((b - a) + (c - d)) * z * z)
    }

    /// What is lost between two shares: half the gap of the loop.
    fn lost(&self, from: f64, to: f64) -> f64 {
        let [[a, b], [c, d]] = [self.up, self.back];
        let gap = |z: f64| 0.5 * (a - d) * z + 0.25 * ((b - a) - (c - d)) * z * z;
        self.largest * (gap(to) - gap(from)).abs()
    }
}

impl PointLaw for Alloy {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            shares_volume: true,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let [[a, b], [c, d]] = [self.up, self.back];
        if !positive(&[self.largest]) {
            Some("the largest strain of its change of phase is not above zero")
        } else if !(d > 0.0) {
            Some("so cold it keeps its strain until it is warmed, which its law does not follow")
        } else if !(b >= a && c >= d && a > d && b > c && b.is_finite()) {
            Some("the stresses of its change of phase are not in order")
        } else {
            None
        }
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let before = kept[0];
        let trial = Trial::new(&step.strain, &[0.0; 6], self.moduli);
        let taken = 3.0 * self.moduli.shear * self.largest;
        let [[a, b], [c, d]] = [self.up, self.back];
        let up = (trial.size - a) / (taken + b - a);
        let back = (trial.size - d) / (taken + c - d);
        let (share, change) = if up > before {
            (up.min(1.0), if up < 1.0 { taken + b - a } else { 0.0 })
        } else if back < before {
            (back.max(0.0), if back > 0.0 { taken + c - d } else { 0.0 })
        } else {
            (before, 0.0)
        };
        let size = trial.size - taken * share;
        let give = match change > 0.0 {
            true => 1.0 - taken / change,
            false => 1.0,
        };
        let end = trial.ended(size, give, self.moduli);
        keeps[0] = share;
        Ok(PointAnswer {
            stress: end.stress,
            slope: step.slope.then_some(end.slope),
            stored: trial.energy(size, self.moduli) + self.held(share),
            lost: self.lost(before, share),
            flowed: 0.0,
            crept: 0.0,
        })
    }
}
