// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep in three stages: a first one that settles, an even one, and one that
//! runs away while damage grows (Kachanov 1958, Rabotnov 1969). Each stage
//! has a memory of its own. At an even stress a step of any length is exact.
//! Design: `docs/design/special-laws.md`, "Creep in stages".

use crate::radial::Trial;
use crate::root::falling;
use crate::{not_negative, positive, Moduli, GAS};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

/// A number at the stress all are given for, and the power of the stress it
/// goes with.
pub type AtStress = [f64; 2];

/// Damage that grows until it breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThirdStage {
    /// Hours until it breaks under the stress all numbers are given for.
    pub life: f64,
    /// How the speed of the damage goes with the stress.
    pub exponent: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Staged {
    pub moduli: Moduli,
    /// The stress the numbers are given for, MPa.
    pub reference: f64,
    /// The strain the first stage ends at.
    pub first: AtStress,
    /// How fast it gets there, by the hour.
    pub settles: AtStress,
    /// The strain of the even stage by the hour.
    pub even: AtStress,
    pub third: Option<ThirdStage>,
    /// How many times as fast everything goes as at the temperature the
    /// numbers are given for.
    pub speed: f64,
    /// How far the creep of a step may differ between the stress at its start
    /// and at its end, over the elastic strain.
    pub uneven: f64,
}

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 10] = [
    strain("creep strain xx"),
    strain("creep strain yy"),
    strain("creep strain zz"),
    strain("creep strain yz"),
    strain("creep strain xz"),
    strain("creep strain xy"),
    strain("creep strain of the first stage"),
    strain("creep strain of the even stage"),
    strain("damage by creep"),
    Number {
        name: "equivalent stress",
        unit: "MPa",
    },
];
const FIRST: usize = 6;
const EVEN: usize = 7;
const DAMAGE: usize = 8;
const STRESS: usize = 9;

/// The part of the life that is left when a point counts as broken.
const END: f64 = 0.02;
/// No step ends with less than this.
const GONE: f64 = 1e-9;

/// What a point has behind it.
#[derive(Clone, Copy)]
struct Behind {
    first: f64,
    even: f64,
    damage: f64,
}

impl Staged {
    pub const UNEVEN: f64 = 0.1;

    /// How many times as fast a process with the energy `activation`, J/mol,
    /// goes at `kelvin` as at `from`.
    pub fn speed_at(activation: f64, from: f64, kelvin: f64) -> f64 {
        (activation / GAS * (1.0 / from - 1.0 / kelvin)).exp()
    }

    fn at(&self, [value, exponent]: AtStress, stress: f64) -> f64 {
        value * (stress / self.reference).powf(exponent)
    }

    /// What is behind the point after `hours` under `stress`; `None` when it
    /// breaks before.
    fn after(&self, was: Behind, stress: f64, hours: f64) -> Option<Behind> {
        if stress <= 0.0 || hours <= 0.0 {
            return Some(was);
        }
        let hours = hours * self.speed;
        let end = self.at(self.first, stress);
        let first = match was.first < end {
            true => end + (was.first - end) * (-self.at(self.settles, stress) * hours).exp(),
            false => was.first,
        };
        let rate = self.at(self.even, stress);
        let Some(third) = self.third else {
            return Some(Behind {
                first,
                even: was.even + rate * hours,
                damage: was.damage,
            });
        };
        // The part of the life that is left falls evenly under an even stress.
        let life = third.life * (self.reference / stress).powf(third.exponent);
        let power = third.exponent + 1.0;
        let left = (1.0 - was.damage).powf(power);
        let now = left - hours / life;
        if now <= 0.0 {
            return None;
        }
        let slow = 1.0 - self.even[1] / power;
        let gone = match slow.abs() > 1e-9 {
            true => (left.powf(slow) - now.powf(slow)) / slow,
            false => (left / now).ln(),
        };
        Some(Behind {
            first,
            even: was.even + rate * life * gone,
            damage: 1.0 - now.powf(1.0 / power),
        })
    }

    /// The creep strain gained; endless when it breaks.
    fn gain(&self, was: Behind, stress: f64, hours: f64) -> f64 {
        self.after(was, stress, hours).map_or(f64::INFINITY, |now| {
            (now.first - was.first) + (now.even - was.even)
        })
    }
}

impl PointLaw for Staged {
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
        let stages = [self.first, self.settles, self.even];
        let third = self.third.map_or([1.0; 2], |t| [t.life, t.exponent]);
        if !positive(&[self.reference, self.speed]) {
            Some("the stress or the temperature its creep in stages is given for is not usable")
        } else if !not_negative(stages.as_flattened()) {
            Some("a number of its creep in stages is below zero")
        } else if self.even[1] < 1.0 && self.even[0] > 0.0 {
            Some("the exponent of its even creep is below 1")
        } else if !positive(&third) {
            Some("the life or the exponent of its third stage of creep is not above zero")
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
        let hours = step.seconds / 3600.0;
        let was = Behind {
            first: kept[FIRST],
            even: kept[EVEN],
            damage: kept[DAMAGE],
        };
        let three = 3.0 * self.moduli.shear;
        let trial = Trial::new(&step.strain, &kept[..6], self.moduli);
        let reach = trial.size;
        let rest = |s: f64| reach - s - three * self.gain(was, s, hours);
        let size = falling(0.0, reach, rest);
        // Where the strain asks for more creep than breaks it, the search ends
        // at the last stress before the break.
        let power = 1.0 + self.third.map_or(0.0, |t| t.exponent);
        let left = (1.0 - was.damage).powf(power);
        let stands = |b: &Behind| left > END && (1.0 - b.damage).powf(power) > GONE;
        let Some(now) = self.after(was, size, hours).filter(stands) else {
            return Err(match left > END {
                true => PointFault::TooLong(0.5),
                false => PointFault::EndOfData("it breaks by creep here"),
            });
        };
        let before = kept[STRESS];
        if before > 0.0 && hours > 0.0 {
            let apart = self.gain(was, before, hours) - self.gain(was, size, hours);
            if !(0.5 * three * apart.abs() <= self.uneven * before.max(size)) {
                return Err(PointFault::TooLong(0.5));
            }
        }
        let gain = (now.first - was.first) + (now.even - was.even);
        let give = match gain > 0.0 && size > 0.0 {
            true => {
                let by = 1e-5 * size;
                let change = self.gain(was, size + by, hours) - self.gain(was, size - by, hours);
                let slope = change / (2.0 * by);
                match slope.is_finite() {
                    true => 1.0 / (1.0 + three * slope),
                    // A little more stress would break it within the step.
                    false => return Err(PointFault::TooLong(0.5)),
                }
            }
            false => 1.0,
        };
        let end = trial.ended(size, give, self.moduli);
        for k in 0..6 {
            keeps[k] = kept[k] + gain * end.flow[k];
        }
        keeps[FIRST] = now.first;
        keeps[EVEN] = now.even;
        keeps[DAMAGE] = now.damage;
        keeps[STRESS] = size;
        Ok(PointAnswer {
            stress: end.stress,
            slope: step.slope.then_some(end.slope),
            stored: trial.energy(size, self.moduli),
            lost: size * gain,
            flowed: 0.0,
            crept: gain,
        })
    }
}
