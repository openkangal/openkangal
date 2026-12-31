// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep of metals that harden with the creep strain, together with plastic
//! flow. Design: `docs/design/nonlinear.md`, "Creep".
//!
//! At an even stress `s` the strain is `A s^n t^p`. When the stress changes,
//! the rate is that of the strain gathered so far (strain hardening). Over a
//! step with an even stress this has a closed answer,
//! `e1^(1/p) = e0^(1/p) + (A s^n)^(1/p) dt`, which holds from no strain on. A
//! step takes the mean of that for the stress at its start and at its end.

use super::logstrain::{length, Answer};
use super::plastic::{at, elastic, Memory};
use super::tensor::{double, V6};
use super::Hardening;

/// The creep law of a body at its temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Creep {
    /// The logarithm of A, for a stress in MPa and a time in hours, with the
    /// temperature in it: `ln A0 - Q / (R T)`.
    pub log_factor: f64,
    /// n, from 1 on.
    pub stress_exponent: f64,
    /// p, above 0 and up to 1; 1 is an even rate.
    pub time_exponent: f64,
}

/// Corrections of a point; the brackets halve, so it ends long before.
const ROUNDS: usize = 200;

impl Creep {
    /// An even rate `factor s^exponent` per hour.
    pub fn steady(factor: f64, exponent: f64) -> Creep {
        Creep {
            log_factor: factor.ln(),
            stress_exponent: exponent,
            time_exponent: 1.0,
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        self.log_factor.is_finite()
            && self.stress_exponent >= 1.0
            && self.stress_exponent.is_finite()
            && self.time_exponent > 0.0
            && self.time_exponent <= 1.0
    }

    /// The strain gained in `hours` under `stress` after `gathered`, and how
    /// it grows with the stress.
    pub(super) fn gain(&self, stress: f64, gathered: f64, hours: f64) -> [f64; 2] {
        if stress <= 0.0 || hours <= 0.0 {
            return [0.0; 2];
        }
        let p = self.time_exponent;
        let speed = ((self.log_factor + self.stress_exponent * stress.ln()) / p).exp() * hours;
        let base = gathered.powf(1.0 / p);
        // Not as a difference: it may be small against what was gathered.
        let gain = if base > 0.0 {
            gathered * (p * (speed / base).ln_1p()).exp_m1()
        } else {
            speed.powf(p)
        };
        let slope = (base + speed).powf(p - 1.0) * speed * self.stress_exponent / stress;
        [gain, slope]
    }
}

/// The answer of a point that creeps for `hours`, and flows as well where the
/// stress reaches `curve`.
pub(super) fn answer(
    strain: &V6,
    before: &Memory,
    curve: Option<&Hardening>,
    creep: &Creep,
    shear: f64,
    hours: f64,
) -> (Answer, Memory) {
    let trial = elastic(
        &std::array::from_fn(|k| strain[k] - before.strain[k]),
        shear,
    );
    let size = length(&trial);
    let reach = 1.5f64.sqrt() * size;
    let mut out = Answer {
        stress: trial,
        round: 2.0 * shear,
        along: 0.0,
        flow: [0.0; 6],
    };
    let limit = |x: f64| curve.map_or((f64::INFINITY, 0.0), |c| at(c, before.gathered + x));
    let early = 0.5 * creep.gain(before.stress, before.crept, hours)[0];
    let rest = |s: f64| {
        let [gain, slope] = creep.gain(s, before.crept, hours);
        [early + 0.5 * gain, 0.5 * slope]
    };
    if reach <= 0.0 || (rest(reach)[0] == 0.0 && reach <= limit(0.0).0) {
        let after = Memory {
            stress: reach,
            ..*before
        };
        return (out, after);
    }
    // First without plastic flow: the stress falls while the point creeps.
    let mut plastic = 0.0;
    let mut stress = falling(reach, |s| {
        let [gain, slope] = rest(s);
        [reach - s - 3.0 * shear * gain, -1.0 - 3.0 * shear * slope]
    });
    let mut give = 1.0 / (1.0 + 3.0 * shear * rest(stress)[1]);
    if stress > limit(0.0).0 {
        // On the curve: the plastic strain that takes the rest.
        plastic = falling(reach / (3.0 * shear), |x| {
            let (s, h) = limit(x);
            let [gain, slope] = rest(s);
            [
                reach - s - 3.0 * shear * (x + gain),
                -h - 3.0 * shear * (1.0 + slope * h),
            ]
        });
        let (s, h) = limit(plastic);
        stress = s;
        give = h / (h + 3.0 * shear * (1.0 + rest(s)[1] * h));
    }
    let crept = rest(stress)[0];
    let flow = trial.map(|v| v / size);
    let gain = 1.5f64.sqrt() * (plastic + crept);
    let part = stress / reach;
    out.stress = trial.map(|v| part * v);
    out.round = 2.0 * shear * part;
    out.along = 2.0 * shear * (give - part);
    out.flow = flow;
    let mut after = *before;
    for k in 0..6 {
        after.strain[k] += gain * flow[k] * if k < 3 { 1.0 } else { 2.0 };
    }
    after.gathered += plastic;
    after.crept += crept;
    after.stress = stress;
    after.work += gain * double(&out.stress, &flow);
    (out, after)
}

/// How uneven the creep of a step is: half the difference between that for
/// the stress at its start and at its end, at the worst point, against the
/// largest elastic strain. The error of the step is smaller.
pub(super) fn misjudged(
    creep: &Creep,
    shear: f64,
    before: &[Memory],
    after: &[Memory],
    hours: f64,
) -> f64 {
    if hours <= 0.0 {
        return 0.0;
    }
    let most = after
        .iter()
        .map(|m| m.stress)
        .fold(0.0, kangal_field::larger);
    let off = before.iter().zip(after).map(|(was, now)| {
        let gain = |stress: f64| creep.gain(stress, was.crept, hours)[0];
        0.5 * (gain(was.stress) - gain(now.stress)).abs()
    });
    let off = off.fold(0.0, kangal_field::larger);
    if (off + most).is_nan() {
        return f64::NAN;
    }
    if off == 0.0 {
        0.0
    } else {
        off * 3.0 * shear / most.max(f64::MIN_POSITIVE)
    }
}

/// Where a falling function that is not negative at 0 and not positive at
/// `end` is zero: Newton's method between two ends that close in.
fn falling(end: f64, f: impl Fn(f64) -> [f64; 2]) -> f64 {
    let (mut low, mut high) = (0.0, end);
    let mut x = end;
    for _ in 0..ROUNDS {
        let [value, slope] = f(x);
        if value > 0.0 {
            low = x;
        } else {
            high = x;
        }
        let next = x - value / slope;
        let next = if next > low && next < high {
            next
        } else if value == 0.0 {
            return x;
        } else {
            0.5 * (low + high)
        };
        if (next - x).abs() <= 1e-14 * end {
            return next;
        }
        x = next;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_without_a_number_is_not_even() {
        let creep = Creep::steady(1e-12, 4.0);
        let at = |stress: f64| {
            [Memory {
                stress,
                ..Memory::default()
            }]
        };
        let off = |was, now| misjudged(&creep, 80_000.0, &at(was), &at(now), 10.0);
        assert_eq!(off(100.0, 100.0), 0.0);
        assert!(off(100.0, 90.0) > 0.0);
        assert!(off(100.0, f64::NAN).is_nan());
    }
}
