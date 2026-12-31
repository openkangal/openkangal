// SPDX-License-Identifier: AGPL-3.0-or-later
//! The next values from the rounds before (docs/design/study-loops.md, "From
//! the rounds before"): the mean of what they gave whose difference would be
//! smallest. J. Degroote, K.-J. Bathe, J. Vierendeels, "Performance of a new
//! partitioned procedure versus a monolithic procedure in fluid-structure
//! interaction", Computers & Structures 87 (2009).

/// So many rounds are kept at most, and at least.
const MOST: usize = 20;
const FEWEST: usize = 3;
/// So many numbers are kept at most in all.
const NUMBERS: usize = 40_000_000;
/// A round that adds less than this part of itself to the others is left out.
const NOTHING_NEW: f64 = 1e-2;

/// The difference and the outcome of a round, wire by wire.
type Round = (Vec<Vec<f64>>, Vec<Vec<f64>>);

#[derive(Clone, Debug)]
pub(super) struct Secants {
    most: usize,
    /// The last one at the end.
    rounds: Vec<Round>,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// `a - b`, every wire divided by its size and the root of its length, one
/// after the other.
fn apart(a: &[Vec<f64>], b: &[Vec<f64>], sizes: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(a.iter().map(Vec::len).sum());
    for ((a, b), size) in a.iter().zip(b).zip(sizes) {
        let by = 1.0 / (size * (a.len().max(1) as f64).sqrt());
        out.extend(a.iter().zip(b).map(|(a, b)| by * (a - b)));
    }
    out
}

impl Secants {
    /// For rounds of `count` values in all.
    pub(super) fn for_values(count: usize) -> Secants {
        Secants {
            most: (NUMBERS / (2 * count.max(1))).clamp(FEWEST, MOST) + 1,
            rounds: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, difference: &[Vec<f64>], given: &[Vec<f64>]) {
        if self.rounds.len() >= self.most {
            self.rounds.remove(0);
        }
        self.rounds.push((difference.to_vec(), given.to_vec()));
    }

    /// The values that go into the next round, after the last of the rounds
    /// gave `given`.
    pub(super) fn next(&self, given: &[Vec<f64>], sizes: &[f64]) -> Vec<Vec<f64>> {
        let Some(((now, _), before)) = self.rounds.split_last() else {
            return given.to_vec();
        };
        // An orthogonal basis of how the differences changed, the newest
        // first, and the old rounds each of them is made of.
        let mut basis: Vec<Vec<f64>> = Vec::new();
        let mut upper: Vec<Vec<f64>> = Vec::new();
        let mut used: Vec<&Round> = Vec::new();
        for old in before.iter().rev() {
            let mut own = apart(now, &old.0, sizes);
            let length = dot(&own, &own).sqrt();
            let mut along = vec![0.0; basis.len() + 1];
            // Twice, for what rounding leaves of the first time.
            for _ in 0..2 {
                for (k, b) in basis.iter().enumerate() {
                    let part = dot(b, &own);
                    along[k] += part;
                    own.iter_mut().zip(b).for_each(|(o, b)| *o -= part * b);
                }
            }
            let left = dot(&own, &own).sqrt();
            if !left.is_finite() || left <= NOTHING_NEW * length || left == 0.0 {
                continue;
            }
            own.iter_mut().for_each(|v| *v /= left);
            along[basis.len()] = left;
            basis.push(own);
            upper.push(along);
            used.push(old);
        }
        let none: Vec<Vec<f64>> = now.iter().map(|w| vec![0.0; w.len()]).collect();
        let still = apart(now, &none, sizes);
        let mut parts: Vec<f64> = basis.iter().map(|b| -dot(b, &still)).collect();
        for k in (0..parts.len()).rev() {
            for later in k + 1..parts.len() {
                parts[k] -= upper[later][k] * parts[later];
            }
            parts[k] /= upper[k][k];
        }
        let mut out = given.to_vec();
        for (old, part) in used.iter().zip(&parts) {
            for ((out, now), old) in out.iter_mut().zip(given).zip(&old.1) {
                let both = now.iter().zip(old);
                let own = out.iter_mut().zip(both);
                own.for_each(|(o, (now, old))| *o += part * (now - old));
            }
        }
        out
    }
}
