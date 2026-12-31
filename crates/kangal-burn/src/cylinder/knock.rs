// SPDX-License-Identifier: AGPL-3.0-or-later
//! Would the gas not yet burnt ignite by itself before the flame gets to it? The time it would
//! wait at each state is summed up, `∫ dt / wait`, J. C. Livengood and P. C. Wu 1955: at 1 it
//! ignites. A sign, not a yes or no: this gas is even, a real one has hot spots.

use super::{Charge, Cylinder, Ran};
use crate::scheme::{Keeps, Scheme};
use crate::{BurnError, Mixture};

/// Colder gas waits so long that it does not count, K.
const COLD: f64 = 600.0;
/// Pressures and temperatures the waiting is computed at.
const PRESSURES: usize = 3;
const WARMTHS: usize = 6;
/// Longer than this gas is not followed, s: a cycle is far shorter.
const LONGEST: f64 = 1.0;

/// How long a gas waits before it ignites by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Waits {
    /// `s (p / 1 bar)^-n exp(B / T)`: s, n and B in K.
    Law([f64; 3]),
    /// The logarithm of the wait at logarithms of pressures, and at 1/T from low to high.
    Table {
        pressures: Vec<f64>,
        colds: Vec<f64>,
        /// For each pressure in turn.
        waits: Vec<Vec<f64>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knock {
    /// Where the sum reaches 1, rad, and what is not burnt then; `None`: it does not while
    /// there is fresh gas.
    pub at: Option<[f64; 2]>,
    /// The sum at the end.
    pub sum: f64,
}

/// Between two of `at`, or beyond the last ones in the same line: the place of the first, and
/// the part of the second.
fn between(at: &[f64], x: f64) -> (usize, f64) {
    if at.len() < 2 {
        return (0, 0.0);
    }
    let i = at.partition_point(|a| *a <= x).clamp(1, at.len() - 1) - 1;
    (i, (x - at[i]) / (at[i + 1] - at[i]))
}

impl Waits {
    /// s
    pub fn at(&self, pressure: f64, t: f64) -> f64 {
        match self {
            Waits::Law([s, n, b]) => s * (1e-5 * pressure).powf(-n) * (b / t).exp(),
            Waits::Table {
                pressures,
                colds,
                waits,
            } => {
                let (i, by) = between(pressures, pressure.ln());
                let (j, part) = between(colds, 1.0 / t);
                let row = |i: usize| {
                    let own = &waits[i];
                    match own.get(j + 1) {
                        Some(next) => own[j] + part * (next - own[j]),
                        None => own[j],
                    }
                };
                let own = match waits.len() > i + 1 {
                    true => row(i) + by * (row(i + 1) - row(i)),
                    false => row(i),
                };
                own.exp()
            }
        }
    }
}

/// The waits of the gas not yet burnt over the states `ran` takes it through, by the steps of
/// `scheme`, shut in at each volume. `None`: it never gets warm enough to count.
pub fn waits(
    scheme: &Scheme,
    charge: &Charge,
    ran: &Ran,
    go: &dyn Fn() -> bool,
) -> Result<Option<Waits>, BurnError> {
    let none = BurnError::BadInput("the gases of the charge");
    let gases = charge.gases.ok_or(none)?;
    let states: Vec<[f64; 2]> = (ran.course.iter())
        .filter(|p| p.share < 1.0)
        .filter_map(|p| Some([p.pressure, p.fresh.filter(|t| *t > COLD)?]))
        .collect();
    if states.is_empty() {
        return Ok(None);
    }
    let ends = |of: fn(&[f64; 2]) -> f64| {
        let least = states.iter().map(of).fold(f64::INFINITY, f64::min);
        [
            least,
            states.iter().map(of).fold(f64::NEG_INFINITY, f64::max),
        ]
    };
    let spread = |[a, b]: [f64; 2], count: usize| -> Vec<f64> {
        // One state only: nothing to spread.
        if b - a < 1e-6 * b.abs() {
            return vec![a];
        }
        let last = (count - 1) as f64;
        (0..count).map(|i| a + (b - a) * i as f64 / last).collect()
    };
    let pressures = spread(ends(|s| s[0].ln()), PRESSURES);
    let colds = spread(ends(|s| 1.0 / s[1]), WARMTHS);
    // The burnt gas left from before is as good as still.
    let left = ran.left;
    let burnt = crate::at_temperature(&gases, super::gas::STILL, 2e6)?.mixture;
    let mixed = (Mixture::default().plus(&gases, 1.0 - left)).plus(&whole(&burnt), left);
    let mut waits = Vec::with_capacity(pressures.len());
    for p in &pressures {
        let mut row = Vec::with_capacity(colds.len());
        for cold in &colds {
            let start = scheme.lot(&mixed, 1.0 / cold)?;
            let ran = scheme.runs(&start, Keeps::Volume(p.exp()), LONGEST, go)?;
            row.push(ran.ignition().after.unwrap_or(LONGEST).ln());
        }
        waits.push(row);
    }
    Ok(Some(Waits::Table {
        pressures,
        colds,
        waits,
    }))
}

/// Without the traces a scheme may not have.
fn whole(burnt: &Mixture) -> Mixture {
    let mut out = *burnt;
    let least = 1e-3 * burnt.amount();
    out.mol
        .iter_mut()
        .filter(|n| **n < least)
        .for_each(|n| *n = 0.0);
    out
}

/// Sums the waiting up from the closing of the intake.
pub fn knock(of: &Cylinder, ran: &Ran, waits: &Waits) -> Knock {
    let mut sum = 0.0;
    let pace = |p: &super::Point| match p.fresh {
        Some(t) if t > COLD => 1.0 / waits.at(p.pressure, t),
        _ => 0.0,
    };
    for w in ran.course.windows(2) {
        // What has burnt no longer waits.
        if w[1].share >= 1.0 || w[1].fresh.is_none() {
            break;
        }
        let time = (w[1].angle - w[0].angle) / of.speed;
        let more = 0.5 * time * (pace(&w[0]) + pace(&w[1]));
        if sum + more >= 1.0 {
            let part = (1.0 - sum) / more;
            let at = w[0].angle + part * (w[1].angle - w[0].angle);
            let share = w[0].share + part * (w[1].share - w[0].share);
            return Knock {
                at: Some([at, 1.0 - share]),
                sum: 1.0,
            };
        }
        sum += more;
    }
    Knock { at: None, sum }
}
