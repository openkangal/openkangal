// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nitric oxide by the thermal way of Zeldovich: O + N2 = NO + N, N + O2 = NO + O and
//! N + OH = NO + H, in burnt gas that stays as hot as it is. The nitrogen atoms go as fast as
//! they come. The other gases are at rest with each other, the oxygen atoms too: in the flame
//! itself there are more of them, so that it leaves more nitric oxide than this.
//!
//! The rates are those of a public scheme for natural gas (cm³, mol, cal): N + NO to N2 + O
//! 2.7e13 exp(-355/RT), N + O2 9.0e9 T exp(-6500/RT), N + OH 3.36e13 exp(-385/RT). The first is
//! turned round by its equilibrium.

use crate::gas::{Gas, R};
use crate::{BurnError, Settled};

/// cal/(mol K)
const CALORIES: f64 = 1.987_204_259;

/// What a time in hot gas makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nitric {
    /// Nitric oxide by amount, of all the gas.
    pub share: f64,
    /// What it comes to in the end.
    pub most: f64,
    /// How fast it is made at first, of all the gas in a second.
    pub pace: f64,
}

/// m³/(mol s) of a rate in cm³, mol, s and cal.
fn rate(factor: f64, power: f64, energy: f64, t: f64) -> f64 {
    1e-6 * factor * t.powf(power) * (-energy / (CALORIES * t)).exp()
}

/// Of O + N2 to NO + N, m³/(mol s).
pub(crate) fn first(t: f64) -> f64 {
    let free = |g: Gas| g.enthalpy(t) - t * g.entropy(t);
    let goes = free(Gas::NitricOxide) + free(Gas::NitrogenAtom)
        - free(Gas::OxygenAtom)
        - free(Gas::Nitrogen);
    rate(2.7e13, 0.0, 355.0, t) * (-goes / (R * t)).exp()
}

/// How the nitric oxide of a gas goes to its end.
struct Pace {
    /// The end, of all the gas.
    end: f64,
    /// How fast it is made from none, over its end, 1/s.
    first: f64,
    /// How much what is there slows it.
    slows: f64,
}

fn pace(burnt: &Settled) -> Pace {
    let t = burnt.temperature;
    let all = burnt.pressure / (R * t);
    let held = |g: Gas| burnt.mixture.share(g) * all;
    let end = held(Gas::NitricOxide);
    // mol/(m³ s) at rest, each step as fast forth as back.
    let one = first(t) * held(Gas::OxygenAtom) * held(Gas::Nitrogen);
    if !(end > 0.0 && one > 0.0) {
        return Pace {
            end: end / all,
            first: 0.0,
            slows: 0.0,
        };
    }
    // So few that the gas at rest does not list them: from the first step going back.
    let atoms = one / (rate(2.7e13, 0.0, 355.0, t) * end);
    let two = rate(9.0e9, 1.0, 6500.0, t) * atoms * held(Gas::Oxygen);
    let three = rate(3.36e13, 0.0, 385.0, t) * atoms * held(Gas::Hydroxyl);
    Pace {
        end: end / all,
        first: 2.0 * one / end,
        slows: one / (two + three).max(f64::MIN_POSITIVE),
    }
}

/// The nitric oxide after `time` s in the `burnt` gas, which has none at first.
pub fn nitric(burnt: &Settled, time: f64) -> Result<Nitric, BurnError> {
    if !(time > 0.0 && time.is_finite()) {
        return Err(BurnError::BadInput("the time in the hot gas"));
    }
    let own = pace(burnt);
    let share = match own.first > 0.0 {
        true => own.end * reached(own.first * time, own.slows),
        false => 0.0,
    };
    Ok(Nitric {
        share,
        most: own.end,
        pace: own.first * own.end,
    })
}

/// The share of nitric oxide after `time` s in the `burnt` gas, which has `share` at first: more
/// than its end falls back to it.
pub(crate) fn nitric_later(burnt: &Settled, share: f64, time: f64) -> f64 {
    let own = pace(burnt);
    if own.first <= 0.0 {
        return share;
    }
    let (now, on) = (share / own.end, own.first * time);
    let part = match now < 1.0 {
        true => reached(needed(now, own.slows) + on, own.slows),
        false => fallen(now, on, own.slows),
    };
    own.end * part
}

/// The time, over that of the first pace, that `part` of the end needs: d(part)/dt =
/// (1 - part²) / (1 + `slows` part).
fn needed(part: f64, slows: f64) -> f64 {
    part.atanh() - 0.5 * slows * (-part * part).ln_1p()
}

/// The part of its end that is reached at `time`.
fn reached(time: f64, slows: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..200 {
        let middle = 0.5 * (low + high);
        match needed(middle, slows) < time {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

/// The same from `part`, which is above the end.
fn fallen(part: f64, time: f64, slows: f64) -> f64 {
    let of = |x: f64| 0.5 * ((x + 1.0) / (x - 1.0)).ln() - 0.5 * slows * (x * x - 1.0).ln();
    let wanted = of(part) + time;
    let (mut low, mut high) = (1.0, part);
    for _ in 0..200 {
        let middle = 0.5 * (low + high);
        match of(middle) > wanted {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{at_temperature, Mixture};

    fn lean(t: f64) -> Settled {
        let fed = Mixture::of(&[
            (Gas::Nitrogen, 0.76),
            (Gas::Oxygen, 0.08),
            (Gas::Steam, 0.1),
            (Gas::CarbonDioxide, 0.06),
        ]);
        at_temperature(&fed, t, 101_325.0).unwrap()
    }

    /// The rates of the scheme file at 1800 K, cm³/(mol s).
    #[test]
    fn rates_are_those_of_the_file() {
        for (own, known) in [
            (rate(2.7e13, 0.0, 355.0, 1800.0), 2.444904e13),
            (rate(9.0e9, 1.0, 6500.0, 1800.0), 2.632225e12),
        ] {
            assert!((own * 1e6 / known - 1.0).abs() < 1e-6, "{own}");
        }
        // The usual printed form of the way back, 1.8e14 exp(-38370/T), is of this size.
        for t in [1600.0f64, 2000.0, 2400.0] {
            let usual = 1.8e8 * (-38_370.0 / t).exp();
            let own = first(t) / usual;
            assert!((0.4..2.5).contains(&own), "{own} at {t}");
        }
    }

    /// d(part)/dt from the closed form against small steps.
    #[test]
    fn the_part_reached_follows_its_equation() {
        for slows in [0.0, 0.3, 5.0] {
            let (mut x, step) = (0.0f64, 1e-5);
            for _ in 0..200_000 {
                x += step * (1.0 - x * x) / (1.0 + slows * x);
            }
            assert!((reached(2.0, slows) - x).abs() < 1e-4, "{slows}: {x}");
            // From above it falls by the same equation.
            let mut x = 3.0f64;
            for _ in 0..50_000 {
                x += step * (1.0 - x * x) / (1.0 + slows * x);
            }
            assert!((fallen(3.0, 0.5, slows) - x).abs() < 1e-4, "{slows}: {x}");
        }
    }

    /// In two halves as in one.
    #[test]
    fn it_goes_on_from_what_is_there() {
        let gas = lean(2200.0);
        let whole = nitric(&gas, 2e-3).unwrap();
        let half = nitric_later(&gas, 0.0, 1e-3);
        assert!((nitric_later(&gas, half, 1e-3) / whole.share - 1.0).abs() < 1e-9);
        assert!((nitric_later(&gas, 2.0 * whole.most, 1e3) / whole.most - 1.0).abs() < 1e-6);
    }

    #[test]
    fn it_grows_evenly_at_first_and_ends_at_rest() {
        let gas = lean(2000.0);
        let short = nitric(&gas, 1e-5).unwrap();
        assert!((short.share / (short.pace * 1e-5) - 1.0).abs() < 1e-3);
        let long = nitric(&gas, 1e4).unwrap();
        assert!((long.share / long.most - 1.0).abs() < 1e-6);
        // Some hundred times as fast in 400 K.
        let ratio =
            nitric(&lean(2200.0), 1e-5).unwrap().pace / nitric(&lean(1800.0), 1e-5).unwrap().pace;
        assert!(ratio > 50.0, "{ratio}");
    }
}
