// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal with holes that grow until it tears (Gurson 1977, Tvergaard,
//! Needleman). Design: `docs/design/special-laws.md`, "Growing holes".

use crate::six::{as_strain, elastic, equivalent, shape, symmetric, trace, work, Six};
use crate::small::{solve, Four};
use crate::{not_negative, positive, Flow, Moduli};
use kangal_fe::nonlinear::point::{
    slope_by_differences, About, Number, PointAnswer, PointFault, PointLaw, PointStep,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Holes {
    pub moduli: Moduli,
    /// Of the metal between the holes.
    pub flow: Flow,
    /// The three constants of the surface: 1.5, 1 and the square of the first
    /// are usual.
    pub surface: [f64; 3],
    /// The share of holes at the start.
    pub starts: f64,
    /// Holes that are born: their share, the plastic strain around which, and
    /// how far that spreads.
    pub born: [f64; 3],
    /// From this share on the holes run together.
    pub joins: f64,
    /// At this one it tears.
    pub tears: f64,
}

const fn number(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 9] = [
    number("plastic strain xx"),
    number("plastic strain yy"),
    number("plastic strain zz"),
    number("plastic strain yz"),
    number("plastic strain xz"),
    number("plastic strain xy"),
    number("equivalent plastic strain"),
    number("holes gained"),
    number("holes over those it tears at"),
];
const GATHERED: usize = 6;
const GAINED: usize = 7;
const TORN: usize = 8;

const ROUNDS: usize = 40;
/// The part of the stiffness a torn point keeps, so that the equations of a
/// study without time have an answer.
const REST: f64 = 1e-4;

/// What stands still while the balance of a step is sought.
pub(crate) struct Sought {
    /// The elastic answer: equivalent and mean stress.
    pub size: f64,
    pub mean: f64,
    pub gathered: f64,
    pub holes: f64,
}

impl Holes {
    /// The share that counts, and how it goes with the real one.
    fn counted(&self, f: f64) -> [f64; 2] {
        if f <= 0.0 {
            return [0.0, 0.0];
        }
        if f <= self.joins {
            return [f, 1.0];
        }
        let end = 1.0 / self.surface[0];
        let steep = (end - self.joins) / (self.tears - self.joins);
        [(self.joins + steep * (f - self.joins)).min(end), steep]
    }

    /// Holes born for a plastic strain, and how that goes on.
    fn births(&self, p: f64) -> [f64; 2] {
        let [share, at, spread] = self.born;
        if share <= 0.0 {
            return [0.0; 2];
        }
        let off = (p - at) / spread;
        let now = share / (spread * (2.0 * std::f64::consts::PI).sqrt()) * (-0.5 * off * off).exp();
        [now, -now * off / spread]
    }

    /// The four equations at `x`, the flow by volume, that by shape, the
    /// plastic strain and the holes; and their slopes.
    pub(crate) fn off(&self, of: &Sought, x: &Four) -> ([Four; 4], Four) {
        let Moduli { shear, bulk } = self.moduli;
        let [q1, q2, q3] = self.surface;
        let [dv, dg, p, f] = *x;
        let (q, m) = (of.size - 3.0 * shear * dg, of.mean - bulk * dv);
        let [y, h] = self.flow.at(p);
        let [c, steep] = self.counted(f);
        let a = 1.5 * q2 / y;
        let (sinh, cosh) = ((a * m).sinh(), (a * m).cosh());
        let turn = -a * m / y * h;
        let pull = 3.0 * q1 * q2;
        let done = m * dv + q * dg;
        let room = (1.0 - f) * y;
        let [an, bends] = self.births(p);
        let gained = p - of.gathered;
        let value = [
            q * q / (y * y) + 2.0 * q1 * c * cosh - 1.0 - q3 * c * c,
            dv * 2.0 * q / y - dg * pull * c * sinh,
            gained - done / room,
            f - of.holes - (1.0 - f) * dv - an * gained,
        ];
        let slope = [
            [
                -2.0 * q1 * c * sinh * a * bulk,
                -6.0 * shear * q / (y * y),
                -2.0 * q * q * h / (y * y * y) + 2.0 * q1 * c * sinh * turn,
                (2.0 * q1 * cosh - 2.0 * q3 * c) * steep,
            ],
            [
                2.0 * q / y + dg * pull * c * cosh * a * bulk,
                -6.0 * shear * dv / y - pull * c * sinh,
                -2.0 * dv * q * h / (y * y) - dg * pull * c * cosh * turn,
                -dg * pull * steep * sinh,
            ],
            [
                -(m - bulk * dv) / room,
                -(q - 3.0 * shear * dg) / room,
                1.0 + done * h / (room * y),
                -done / (room * (1.0 - f)),
            ],
            [-(1.0 - f), 0.0, -an - bends * gained, 1.0 + dv],
        ];
        (slope, value)
    }

    fn balance(&self, of: &Sought) -> Option<Four> {
        let y = self.flow.at(of.gathered)[0];
        let first = ((of.size - y) / (3.0 * self.moduli.shear)).max(0.0);
        let mut x = [0.0, first, of.gathered + first, of.holes];
        // The strains against one that is well plastic.
        let small = y / self.moduli.shear;
        let size = |v: &Four| {
            v[0].abs()
                .max(v[1].abs() / small)
                .max(v[2].abs() / small)
                .max(v[3].abs() / small)
        };
        let (mut slope, mut value) = self.off(of, &x);
        for _ in 0..ROUNDS {
            let now = size(&value);
            if now <= 1e-11 {
                return Some(x);
            }
            let more = solve(slope, value)?;
            let mut part = 1.0;
            loop {
                let next: Four = std::array::from_fn(|k| x[k] - part * more[k]);
                let inside = next[3] < 1.0
                    && next[2] >= of.gathered
                    && of.size - 3.0 * self.moduli.shear * next[1] > 0.0;
                if inside {
                    let (s, v) = self.off(of, &next);
                    let found = size(&v);
                    if found < now || part < 1e-3 {
                        (x, slope, value) = (next, s, v);
                        break;
                    }
                }
                part *= 0.5;
                if part < 1e-9 {
                    return None;
                }
            }
        }
        (size(&value) <= 1e-8).then_some(x)
    }
}

impl PointLaw for Holes {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            // The holes make volume.
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: Some(TORN),
        }
    }

    fn fault(&self) -> Option<&'static str> {
        let [share, at, spread] = self.born;
        if !self.flow.is_usable() {
            Some("the curve of the metal between the holes does not begin above zero, or it falls")
        } else if !positive(&self.surface) {
            Some("a constant of the surface with holes is not above zero")
        } else if !not_negative(&[self.starts, share, at]) || (share > 0.0 && !positive(&[spread]))
        {
            Some("a value of the holes that are born is not usable")
        } else if !(self.starts < self.joins
            && self.joins < self.tears
            && self.tears < 1.0
            && self.joins < 1.0 / self.surface[0])
        {
            Some("its holes have to begin below the share at which they run together, and that below the one at which it tears")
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
        if kept[TORN] >= 1.0 {
            // Next to nothing holds any more.
            let left = elastic(REST * shear, REST * bulk);
            let stress = crate::six::times(&left, &own);
            return Ok(PointAnswer {
                stress,
                slope: step.slope.then_some(left),
                stored: 0.5 * work(&stress, &own),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        let trial = shape(&own, shear);
        let of = Sought {
            size: equivalent(&trial),
            mean: bulk * trace(&own),
            gathered: kept[GATHERED],
            holes: self.starts + kept[GAINED],
        };
        let whole = |s: &Six, m: f64| -> Six {
            std::array::from_fn(|k| if k < 3 { s[k] + m } else { s[k] })
        };
        let still = [0.0, 0.0, of.gathered, of.holes];
        if self.off(&of, &still).1[0] <= 0.0 {
            let stress = whole(&trial, of.mean);
            return Ok(PointAnswer {
                stress,
                slope: step.slope.then(|| elastic(shear, bulk)),
                stored: 0.5 * work(&stress, &own),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        // Too far at once finds no balance.
        let [dv, dg, p, f] = self.balance(&of).ok_or(PointFault::TooLong(0.5))?;
        let (q, m) = (of.size - 3.0 * shear * dg, of.mean - bulk * dv);
        let n = trial.map(|s| 1.5 * s / of.size.max(f64::MIN_POSITIVE));
        let flow = as_strain(&n);
        for k in 0..6 {
            keeps[k] = kept[k] + dg * flow[k] + if k < 3 { dv / 3.0 } else { 0.0 };
        }
        keeps[GATHERED] = p;
        keeps[GAINED] = f - self.starts;
        keeps[TORN] = (f / self.tears).clamp(0.0, 1.0);
        let scale = if of.size > 0.0 { q / of.size } else { 1.0 };
        let stress = whole(&trial.map(|s| scale * s), m);
        let slope = match step.slope {
            true => Some(symmetric(&slope_by_differences(self, step, kept)?)),
            false => None,
        };
        let held: Six = std::array::from_fn(|k| step.strain[k] - keeps[k]);
        Ok(PointAnswer {
            stress,
            slope,
            stored: 0.5 * work(&stress, &held),
            lost: m * dv + q * dg,
            flowed: p - of.gathered,
            crept: 0.0,
        })
    }
}
