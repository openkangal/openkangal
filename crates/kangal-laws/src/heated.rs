// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that is strained fast warms itself and gets softer (the flow stress
//! of Johnson and Cook 1985, without conduction). Design:
//! `docs/design/special-laws.md`, "Heat of yielding".

use crate::root::falling;
use crate::six::{as_strain, elastic, equivalent, shape, symmetric, trace, work, Six};
use crate::{not_negative, positive, Moduli};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

/// The yield stress is `(first + gain p^exponent) (1 + by_speed ln(v / v0))
/// (1 - h^softens)`, `h` the temperature from `room` (0) to `melts` (1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heated {
    pub moduli: Moduli,
    pub first: f64,
    pub gain: f64,
    pub exponent: f64,
    pub by_speed: f64,
    /// 1/s.
    pub speed: f64,
    pub softens: f64,
    /// K; `starts` is the temperature of the body.
    pub room: f64,
    pub melts: f64,
    pub starts: f64,
    /// The share of the work that becomes heat.
    pub share: f64,
    /// Density times specific heat, MPa/K.
    pub holds: f64,
}

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 8] = [
    strain("plastic strain xx"),
    strain("plastic strain yy"),
    strain("plastic strain zz"),
    strain("plastic strain yz"),
    strain("plastic strain xz"),
    strain("plastic strain xy"),
    strain("equivalent plastic strain"),
    Number {
        name: "warmed by",
        unit: "K",
    },
];
const GATHERED: usize = 6;
const WARMED: usize = 7;

impl Heated {
    /// The share of the work that becomes heat where nothing is measured.
    pub const SHARE: f64 = 0.95;
    /// s: in a longer step the heat has gone, and none is counted.
    pub const LONG: f64 = 1.0;

    /// The yield stress after the plastic strain `p` at the speed `v`, warmed
    /// by `warmed`.
    pub(crate) fn yields(&self, p: f64, v: f64, warmed: f64) -> f64 {
        let hot = (self.starts + warmed - self.room) / (self.melts - self.room);
        if hot >= 1.0 {
            return 0.0;
        }
        let hot = hot.max(0.0).powf(self.softens);
        let fast = 1.0 + self.by_speed * (v / self.speed).max(1.0).ln();
        (self.first + self.gain * p.powf(self.exponent)) * fast * (1.0 - hot)
    }
}

impl PointLaw for Heated {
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
        let above = [self.first, self.speed, self.softens, self.holds];
        if !positive(&above) || !not_negative(&[self.gain, self.exponent, self.by_speed]) {
            Some("a value of its yield stress by speed and heat is not usable")
        } else if !(self.melts > self.room && self.room > 0.0) {
            Some("it melts below the temperature of its values")
        } else if self.starts >= self.melts {
            Some("it is hotter than it melts at")
        } else if !(0.0..=1.0).contains(&self.share) {
            Some("the share of the work that becomes heat lies between 0 and 1")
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
        let Moduli { shear, bulk } = self.moduli;
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let trial = shape(&own, shear);
        let size = equivalent(&trial);
        let (gathered, warmed) = (kept[GATHERED], kept[WARMED]);
        let heats = step.seconds > 0.0 && step.seconds < Heated::LONG;
        let part = if heats { self.share / self.holds } else { 0.0 };
        let speed = |d: f64| {
            if step.seconds > 0.0 {
                d / step.seconds
            } else {
                0.0
            }
        };
        // With the balanced stress its own heat is known too.
        let over = |d: f64| {
            let left = size - 3.0 * shear * d;
            left - self.yields(gathered + d, speed(d), warmed + part * left.max(0.0) * d)
        };
        let d = match over(0.0) > 0.0 {
            true => falling(0.0, size / (3.0 * shear), over),
            false => 0.0,
        };
        let left = size - 3.0 * shear * d;
        let scale = if size > 0.0 { left / size } else { 1.0 };
        let shape = trial.map(|s| scale * s);
        let flow = as_strain(&trial.map(|s| 1.5 * s / size.max(f64::MIN_POSITIVE)));
        for k in 0..6 {
            keeps[k] = kept[k] + d * flow[k];
        }
        keeps[GATHERED] = gathered + d;
        keeps[WARMED] = warmed + part * left * d;
        let swell = trace(&own);
        let stress: Six = std::array::from_fn(|k| {
            if k < 3 {
                shape[k] + bulk * swell
            } else {
                shape[k]
            }
        });
        let slope = match step.slope {
            true if d == 0.0 => Some(elastic(shear, bulk)),
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        let held: Six = std::array::from_fn(|k| own[k] - d * flow[k]);
        Ok(PointAnswer {
            stress,
            slope,
            stored: 0.5 * work(&stress, &held),
            lost: left * d,
            flowed: d,
            crept: 0.0,
        })
    }
}
