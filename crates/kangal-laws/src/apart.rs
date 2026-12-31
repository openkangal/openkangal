// SPDX-License-Identifier: AGPL-3.0-or-later
//! Honeycomb, wood across its grain and other stuff that crushes in each of
//! its directions by a curve of its own, until it is full; then it is the
//! metal it is made of. Design: `docs/design/special-laws.md`, "Curves by
//! direction".

use crate::six::{elastic, equivalent, symmetric, times, trace, work, Six};
use crate::{positive, Moduli};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

/// `[crushing, stress in MPa]`, the ends hold beside it.
type Curve = Vec<[f64; 2]>;

#[derive(Clone, Debug, PartialEq)]
pub struct CurvesApart {
    /// Of each stress alone: three along the axes, then shear `yz xz xy`.
    pub stiffness: Six,
    pub pushed: [Curve; 3],
    pub pulled: [Curve; 3],
    pub sheared: [Curve; 3],
    /// The crushing `1 - V / V0` at which it is full.
    pub full_at: f64,
    pub solid: Moduli,
    /// The yield stress of the solid.
    pub solid_yields: f64,
}

const fn stress(name: &'static str) -> Number {
    Number { name, unit: "MPa" }
}

const NUMBERS: [Number; 7] = [
    stress("stress xx"),
    stress("stress yy"),
    stress("stress zz"),
    stress("stress yz"),
    stress("stress xz"),
    stress("stress xy"),
    Number {
        name: "largest crushing",
        unit: "",
    },
];
const CRUSHED: usize = 6;

fn on(curve: &Curve, x: f64) -> f64 {
    let next = curve.partition_point(|p| p[0] <= x);
    match (next.checked_sub(1).map(|k| curve[k]), curve.get(next)) {
        (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]),
        (Some(one), None) => one[1],
        (None, Some(one)) => one[1],
        (None, None) => 0.0,
    }
}

impl CurvesApart {
    /// The stiffness of each stress after the crushing `u`: it goes to that
    /// of the solid in a straight line.
    fn stiff(&self, u: f64) -> Six {
        let part = (u / self.full_at).clamp(0.0, 1.0);
        let Moduli { shear, bulk } = self.solid;
        let young = 9.0 * bulk * shear / (3.0 * bulk + shear);
        std::array::from_fn(|k| {
            let end = if k < 3 { young } else { shear };
            self.stiffness[k] + part * (end - self.stiffness[k])
        })
    }

    fn held(&self, stress: &Six, u: f64) -> f64 {
        if u >= self.full_at {
            let mean = trace(stress) / 3.0;
            let size = equivalent(&deviator(stress));
            return size * size / (6.0 * self.solid.shear) + 0.5 * mean * mean / self.solid.bulk;
        }
        let stiff = self.stiff(u);
        stress
            .iter()
            .zip(&stiff)
            .map(|(s, e)| 0.5 * s * s / e)
            .sum()
    }
}

fn deviator(s: &Six) -> Six {
    let mean = trace(s) / 3.0;
    std::array::from_fn(|k| if k < 3 { s[k] - mean } else { s[k] })
}

impl PointLaw for CurvesApart {
    fn about(&self) -> About {
        // Full it is as stiff as the solid: steps through time go by that.
        About {
            numbers: &NUMBERS,
            shear: self.solid.shear,
            bulk: self.solid.bulk,
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let usable = |c: &Curve| {
            c.first().is_some_and(|p| p[0] == 0.0)
                && c.windows(2).all(|w| w[1][0] > w[0][0])
                && c.iter().all(|p| positive(&[p[1]]) && p[0].is_finite())
        };
        let young = {
            let Moduli { shear, bulk } = self.solid;
            9.0 * bulk * shear / (3.0 * bulk + shear)
        };
        let softer = (self.stiffness.iter().enumerate())
            .all(|(k, e)| *e <= if k < 3 { young } else { self.solid.shear });
        let mut curves = self.pushed.iter().chain(&self.pulled).chain(&self.sheared);
        if !positive(&self.stiffness) || !positive(&[self.solid_yields]) {
            Some("a stiffness, or the yield stress of the solid, is not above zero")
        } else if !softer {
            Some("it is stiffer than the solid it is made of")
        } else if !(self.full_at > 0.0 && self.full_at < 1.0) {
            Some("the crushing at which it is full lies between 0 and 1")
        } else if !curves.all(usable) {
            Some("each of its curves has to begin at no crushing, with a stress above zero everywhere")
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
        let before = kept[CRUSHED];
        let most = before.max(-trace(&step.strain).exp_m1());
        keeps[CRUSHED] = most;
        let from: Six = std::array::from_fn(|k| kept[k]);
        let more: Six = std::array::from_fn(|k| step.strain[k] - step.before[k]);
        let mut flowed = 0.0;
        let stress: Six = if most >= self.full_at {
            let own = times(&elastic(self.solid.shear, self.solid.bulk), &more);
            let trial: Six = std::array::from_fn(|k| from[k] + own[k]);
            let (mean, shape) = (trace(&trial) / 3.0, deviator(&trial));
            let size = equivalent(&shape);
            let part = (self.solid_yields / size).min(1.0);
            flowed = (size - self.solid_yields).max(0.0) / (3.0 * self.solid.shear);
            std::array::from_fn(|k| part * shape[k] + if k < 3 { mean } else { 0.0 })
        } else {
            let stiff = self.stiff(most);
            std::array::from_fn(|k| {
                let [low, high] = match k {
                    0 | 1 | 2 => [on(&self.pushed[k], most), on(&self.pulled[k], most)],
                    _ => [on(&self.sheared[k - 3], most); 2],
                };
                let trial = from[k] + stiff[k] * more[k];
                let out = trial.min(high).max(-low);
                flowed += (trial - out).abs() / stiff[k];
                out
            })
        };
        keeps[..6].copy_from_slice(&stress);
        let slope = match step.slope {
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        let mean: Six = std::array::from_fn(|k| 0.5 * (from[k] + stress[k]));
        let stored = self.held(&stress, most);
        Ok(PointAnswer {
            stress,
            slope,
            stored,
            lost: work(&mean, &more) - (stored - self.held(&from, before)),
            flowed,
            crept: 0.0,
        })
    }
}
