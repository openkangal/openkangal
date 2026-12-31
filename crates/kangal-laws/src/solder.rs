// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that always flows a little, the faster the more it carries: solder,
//! and other metal near its melting point (Anand 1985, Brown, Kim and Anand
//! 1989). One number, its resistance, grows or falls towards an end that goes
//! with the speed. Design: `docs/design/special-laws.md`, "Solder".

use crate::radial::Trial;
use crate::root::falling;
use crate::{not_negative, positive, Moduli};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// Speed of flow `a [sinh(x q / s)]^(1 / m)`, with the temperature in `a`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solder {
    pub moduli: Moduli,
    /// `A exp(-Q / (R T))`, 1/s: [`Solder::fluidity`].
    pub fluidity: f64,
    /// x.
    pub multiplier: f64,
    /// m.
    pub sensitivity: f64,
    /// S, MPa, and n: the resistance ends at `S (v / a)^n`.
    pub ends_at: f64,
    pub end_exponent: f64,
    /// h0, MPa.
    pub hardening: f64,
    /// a, from 1 on.
    pub hardening_exponent: f64,
    /// The resistance at the start, MPa.
    pub starts_at: f64,
    /// How much of itself the resistance may change by in one step.
    pub longest: f64,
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
    Number {
        name: "resistance gained",
        unit: "MPa",
    },
    strain("equivalent plastic strain"),
];
const RESISTANCE: usize = 6;
const GATHERED: usize = 7;

impl Solder {
    pub const LONGEST: f64 = 0.2;

    /// The speed factor at `kelvin`; `energy` is the activation energy over
    /// the gas constant, in kelvin.
    pub fn fluidity(factor: f64, energy: f64, kelvin: f64) -> f64 {
        factor * (-energy / kelvin).exp()
    }

    /// The resistance after the plastic strain `d` of a step from `before`,
    /// at `y`, the speed over the fluidity to the power `m`.
    fn resistance(&self, before: f64, d: f64, y: f64) -> f64 {
        let end = self.ends_at * y.powf(self.end_exponent / self.sensitivity);
        let (low, high) = (before.min(end), before.max(end));
        falling(low, high, |s| {
            let away = 1.0 - s / end;
            before + self.hardening * away.abs().powf(self.hardening_exponent) * d * away.signum()
                - s
        })
    }

    /// The stress that flows the plastic strain `d` in `seconds`, and the
    /// resistance then.
    fn carries(&self, before: f64, d: f64, seconds: f64) -> [f64; 2] {
        let y = (d / (seconds * self.fluidity)).powf(self.sensitivity);
        let s = self.resistance(before, d, y);
        [s / self.multiplier * y.asinh(), s]
    }

    /// The stress it settles at when it is strained at an even speed, 1/s.
    pub fn settled(&self, speed: f64) -> f64 {
        let over = speed / self.fluidity;
        self.ends_at / self.multiplier
            * over.powf(self.end_exponent)
            * over.powf(self.sensitivity).asinh()
    }
}

impl PointLaw for Solder {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            shares_volume: true,
            needs_time: true,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let above = [
            self.fluidity,
            self.multiplier,
            self.sensitivity,
            self.ends_at,
            self.starts_at,
        ];
        if !positive(&above) {
            Some("a constant of its flow by speed is not above zero")
        } else if !not_negative(&[self.end_exponent, self.hardening]) {
            Some("a constant of the hardening of its flow by speed is below zero")
        } else if !(self.hardening_exponent >= 1.0 && self.hardening_exponent.is_finite()) {
            Some("the exponent of the hardening of its flow by speed is below 1")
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
        let three = 3.0 * self.moduli.shear;
        let trial = Trial::new(&step.strain, &kept[..6], self.moduli);
        let still = step.seconds <= 0.0 || trial.size <= 0.0;
        if still {
            let end = trial.ended(trial.size, 1.0, self.moduli);
            return Ok(PointAnswer {
                stress: end.stress,
                slope: step.slope.then_some(end.slope),
                stored: trial.energy(trial.size, self.moduli),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        let before = self.starts_at + kept[RESISTANCE];
        // The strain that `y` stands for: with it the search is smooth down
        // to no speed at all.
        let most = step.seconds * self.fluidity;
        let strain_of = |y: f64| most * y.powf(1.0 / self.sensitivity);
        let highest = (trial.size / three / most).powf(self.sensitivity);
        let y = falling(0.0, highest, |y| {
            if y <= 0.0 {
                return trial.size;
            }
            let d = strain_of(y);
            let s = self.resistance(before, d, y);
            trial.size - three * d - s / self.multiplier * y.asinh()
        });
        let d = strain_of(y);
        if !(d > 0.0 && d.is_finite()) {
            // Too slow for the numbers of the machine: it stands.
            let end = trial.ended(trial.size, 1.0, self.moduli);
            return Ok(PointAnswer {
                stress: end.stress,
                slope: step.slope.then_some(end.slope),
                stored: trial.energy(trial.size, self.moduli),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        let [_, resistance] = self.carries(before, d, step.seconds);
        let changed = (resistance - before).abs();
        if changed > self.longest * before {
            return Err(PointFault::TooLong(0.9 * self.longest * before / changed));
        }
        let size = trial.size - three * d;
        let by = 1e-5 * d;
        let hard = (self.carries(before, d + by, step.seconds)[0]
            - self.carries(before, d - by, step.seconds)[0])
            / (2.0 * by);
        let end = trial.ended(size, hard / (hard + three), self.moduli);
        for k in 0..6 {
            keeps[k] = kept[k] + d * end.flow[k];
        }
        keeps[RESISTANCE] = resistance - self.starts_at;
        keeps[GATHERED] = kept[GATHERED] + d;
        Ok(PointAnswer {
            stress: end.stress,
            slope: step.slope.then_some(end.slope),
            stored: trial.energy(size, self.moduli),
            lost: size * d,
            flowed: d,
            crept: 0.0,
        })
    }
}
