// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small network from a detailed part: conductances, never below zero,
//! between a few places, from runs under other coolings (docs/design/
//! fast-models.md, "Small networks"; Bornoff 2019 for the way of testing).

use crate::largest;
use crate::nonneg::nonneg;

/// A run that has settled: at each place its temperature, the power put in and
/// the heat that leaves it to the outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    pub warmth: Vec<f64>,
    pub power: Vec<f64>,
    pub leaves: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Links {
    /// Two places and the conductance between them.
    pub between: Vec<([usize; 2], f64)>,
    /// The largest heat that is missing at a place of a run, as a part of the
    /// power of that run.
    pub error: f64,
}

/// The conductances that balance the heat of every place in every `run`; none:
/// fewer runs than places, or runs too much alike.
pub fn links(runs: &[Settled]) -> Option<Links> {
    let places = runs.first()?.warmth.len();
    let whole = |v: &[f64]| v.len() == places;
    let fits = |r: &Settled| whole(&r.warmth) && whole(&r.power) && whole(&r.leaves);
    if runs.len() < places || !runs.iter().all(fits) {
        return None;
    }
    let pairs: Vec<[usize; 2]> = (0..places)
        .flat_map(|a| (a + 1..places).map(move |b| [a, b]))
        .collect();
    let (mut rows, mut b) = (Vec::new(), Vec::new());
    for r in runs {
        // Runs with much power do not count for more.
        let power = r.power.iter().map(|p| p.abs()).sum::<f64>();
        if !(power > 0.0) {
            return None;
        }
        for n in 0..places {
            let one = |[a, b]: &[usize; 2]| match n {
                n if n == *a => (r.warmth[*a] - r.warmth[*b]) / power,
                n if n == *b => (r.warmth[*b] - r.warmth[*a]) / power,
                _ => 0.0,
            };
            rows.push(pairs.iter().map(one).collect::<Vec<f64>>());
            b.push((r.power[n] - r.leaves[n]) / power);
        }
    }
    let found = nonneg(&rows, &b)?;
    let off = rows
        .iter()
        .zip(&b)
        .map(|(r, b)| crate::dense::dot(r, &found) - b);
    Some(Links {
        error: largest(off),
        between: pairs.into_iter().zip(found).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dense::least_one;

    #[test]
    fn made_up_conductances_come_back() {
        let known = [
            ([0, 1], 0.5),
            ([0, 2], 0.2),
            ([0, 3], 0.0),
            ([1, 2], 0.1),
            ([1, 3], 0.3),
            ([2, 3], 0.05),
        ];
        let films = [
            [0.05, 1.0, 0.3],
            [1.5, 0.02, 0.4],
            [0.3, 0.2, 1.8],
            [1.0, 1.2, 0.03],
        ];
        let run = |film: &[f64; 3]| {
            let mut k = vec![vec![0.0; 4]; 4];
            for ([a, b], g) in known {
                k[a][a] += g;
                k[b][b] += g;
                k[a][b] -= g;
                k[b][a] -= g;
            }
            for (n, h) in film.iter().enumerate() {
                k[n + 1][n + 1] += h;
            }
            let power = vec![10.0, 0.0, 0.0, 0.0];
            let warmth = least_one(&k, &power).unwrap();
            let leaves = (0..4).map(|n| if n == 0 { 0.0 } else { film[n - 1] * warmth[n] });
            Settled {
                leaves: leaves.collect(),
                warmth,
                power,
            }
        };
        let runs: Vec<Settled> = films.iter().map(run).collect();
        let own = links(&runs).unwrap();
        for ((pair, g), (of, known)) in own.between.iter().zip(known) {
            assert_eq!(*pair, of);
            assert!((g - known).abs() < 1e-9, "{pair:?}: {g}");
        }
        assert!(own.error < 1e-12);
        assert!(links(&runs[..3]).is_none());
    }
}
