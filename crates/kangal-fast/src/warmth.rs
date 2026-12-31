// SPDX-License-Identifier: AGPL-3.0-or-later
//! The warmth of every place of a body for any course of power, taught by one
//! run with the power switched on: one list of times for all places, and for
//! each place its own resistances (docs/design/fast-models.md, "Warmth").

use crate::dense::{dot, least};
use crate::{largest, states, Network};

/// Fewer moments teach nothing.
const LEAST: usize = 8;

/// Why there is no model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoWarmth {
    /// So many moments after the start are needed.
    TooFew(usize),
    /// Nothing warms up, or it swings: a steady power does not do that.
    NoRise,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warmth {
    /// Of the place that gets warmest.
    pub network: Network,
    pub warmest: usize,
    /// For each place a resistance for each time of the network; below 0
    /// where the warmth comes late.
    places: Vec<Vec<f64>>,
}

/// So much of each unknown each moment says, for the times `tau`.
fn shares(tau: &[f64], at: &[f64]) -> Option<Vec<Vec<f64>>> {
    let rows = states(tau, &[[0.0, 1.0]], at);
    let one = |r: usize| (0..at.len()).map(|c| f64::from(u8::from(r == c))).collect();
    let rhs: Vec<Vec<f64>> = (0..at.len()).map(one).collect();
    least(&rows, &rhs)
}

impl Warmth {
    /// From the rises over the start at the moments `at` (above 0, rising),
    /// of every place, for a power of 1; `wished` is the error allowed, as a
    /// part of the largest rise.
    pub fn teach(at: &[f64], rises: &[Vec<f64>], wished: f64) -> Result<Warmth, NoWarmth> {
        if at.len() < LEAST {
            return Err(NoWarmth::TooFew(LEAST));
        }
        let last = rises.last().ok_or(NoWarmth::NoRise)?;
        let warmest = (0..last.len()).max_by(|a, b| last[*a].total_cmp(&last[*b]));
        let warmest = warmest.ok_or(NoWarmth::NoRise)?;
        let answer: Vec<[f64; 2]> = (at.iter().zip(rises))
            .map(|(t, r)| [*t, r[warmest]])
            .collect();
        let mut most = usize::MAX;
        // The fewer times, the farther apart: until the places can be told.
        let (network, shares) = loop {
            let own = Network::fit(&answer, wished, most).ok_or(NoWarmth::NoRise)?;
            match shares(&own.time, at) {
                Some(shares) => break (own, shares),
                None => most = own.time.len() - 1,
            }
        };
        let of_place = |n: usize| -> Vec<f64> {
            let own: Vec<f64> = rises.iter().map(|r| r[n]).collect();
            shares.iter().map(|s| dot(s, &own)).collect()
        };
        Ok(Warmth {
            places: (0..last.len()).map(of_place).collect(),
            network,
            warmest,
        })
    }

    /// The rise of every place at the moments `at` under a course of power, as
    /// [`states`] takes it.
    pub fn rises(&self, power: &[[f64; 2]], at: &[f64]) -> Vec<Vec<f64>> {
        let all = states(&self.network.time, power, at);
        let one = |x: &Vec<f64>| self.places.iter().map(|r| dot(r, x)).collect();
        all.iter().map(one).collect()
    }

    /// The largest miss of any place at any moment against `rises`, which were
    /// computed under `power`, as a part of the largest of them.
    pub fn misses(&self, power: &[[f64; 2]], at: &[f64], rises: &[Vec<f64>]) -> f64 {
        let own = self.rises(power, at);
        let both = own.iter().flatten().zip(rises.iter().flatten());
        let whole = largest(rises.iter().flatten().copied());
        largest(both.map(|(a, b)| a - b)) / whole.max(f64::MIN_POSITIVE)
    }

    /// Taught by every other moment, what does it miss at those between?
    /// None: too few are left.
    pub fn left_out(at: &[f64], rises: &[Vec<f64>], wished: f64) -> Option<f64> {
        // The first and the last teach: outside them it knows nothing.
        let teaches = |i: &usize| i % 2 == 0 || *i + 1 == at.len();
        let pick = |all: &mut dyn Iterator<Item = usize>| -> (Vec<f64>, Vec<Vec<f64>>) {
            all.map(|i| (at[i], rises[i].clone())).unzip()
        };
        let (t, r) = pick(&mut (0..at.len()).filter(teaches));
        let own = Warmth::teach(&t, &r, wished).ok()?;
        let (t, r) = pick(&mut (0..at.len()).filter(|i| !teaches(i)));
        let whole = largest(rises.iter().flatten().copied());
        let part = largest(r.iter().flatten().copied()) / whole.max(f64::MIN_POSITIVE);
        Some(own.misses(&[[0.0, 1.0]], &t, &r) * part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::tests::even_steps;

    /// Two stores in a row, 1 J/K each, 1 K/W between them and to the
    /// outside; heated in the first. Times by `s² + 3 s + 1`.
    fn two_stores(power: &[[f64; 2]], at: &[f64]) -> Vec<Vec<f64>> {
        let root = 5f64.sqrt();
        let poles = [(3.0 - root) / 2.0, (3.0 + root) / 2.0];
        let tau = poles.map(|p| 1.0 / p);
        // First: (s + 2) / ((s + p)(s + q)); second: 1 / the same.
        let apart = poles[1] - poles[0];
        let first = [
            (2.0 - poles[0]) / apart / poles[0],
            (poles[1] - 2.0) / apart / poles[1],
        ];
        let second = [1.0 / apart / poles[0], -1.0 / apart / poles[1]];
        let all = states(&tau, power, at);
        let one = |x: &Vec<f64>| vec![dot(&first, x), dot(&second, x)];
        all.iter().map(one).collect()
    }

    #[test]
    fn the_late_place_is_told_with_the_heated_one() {
        let on = [[0.0, 1.0]];
        let at = even_steps(0.05, 20.0, 31);
        let rises = two_stores(&on, &at);
        // In the end 2 K and 1 K for each watt.
        assert!((rises[30][0] - 2.0).abs() < 2e-3 && (rises[30][1] - 1.0).abs() < 2e-3);
        let own = Warmth::teach(&at, &rises, 1e-6).unwrap();
        assert_eq!((own.warmest, own.network.time.len()), (0, 2));
        assert!(own.places[1].iter().any(|r| *r < 0.0));
        let pulses = [[0.0, 5.0], [2.0, 5.0], [2.0, 0.0], [4.0, 0.0], [6.0, 3.0]];
        let moments: Vec<f64> = (1..=40).map(|i| 0.2 * f64::from(i)).collect();
        let off = own.misses(&pulses, &moments, &two_stores(&pulses, &moments));
        assert!(off < 1e-5, "{off}");
        assert!(Warmth::left_out(&at, &rises, 1e-6).unwrap() < 1e-5);
    }

    #[test]
    fn too_few_moments_are_refused() {
        let rises = vec![vec![1.0]; 5];
        let own = Warmth::teach(&[1.0, 2.0, 3.0, 4.0, 5.0], &rises, 0.01);
        assert_eq!(own, Err(NoWarmth::TooFew(LEAST)));
    }
}
