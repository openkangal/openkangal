// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the change of a value each input causes (Sobol 1993), by two
//! sets of places of which one column at a time is exchanged (Saltelli 2002),
//! with the sums of Jansen 1999.

use crate::random::Random;
use crate::sampling::latin;

/// Places in each of the two sets.
const PLACES: usize = 4096;

/// Parts of the variance of a value while all inputs run over their ranges,
/// 0 to 1, in the order of the inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct Shares {
    /// What an input causes by itself.
    pub own: Vec<f64>,
    /// With all it causes together with others. Far more than `own`: it
    /// matters through the others.
    pub total: Vec<f64>,
}

/// The shares of `f` over `inputs` parts from 0 to 1, each as likely as any
/// other.
pub fn shares(f: &dyn Fn(&[f64]) -> f64, inputs: usize, seed: u64) -> Shares {
    let mut random = Random::new(seed);
    // Both sets as one, so that they are even together.
    let both = latin(PLACES, 2 * inputs, &mut random);
    let of = |p: &[f64]| f(p);
    let first: Vec<f64> = both.iter().map(|p| of(&p[..inputs])).collect();
    let second: Vec<f64> = both.iter().map(|p| of(&p[inputs..])).collect();
    let count = 2.0 * PLACES as f64;
    let mean = first.iter().chain(&second).sum::<f64>() / count;
    let away = first.iter().chain(&second).map(|v| (v - mean).powi(2));
    let whole = away.sum::<f64>() / count;
    let mut out = Shares {
        own: vec![0.0; inputs],
        total: vec![0.0; inputs],
    };
    // A value that does not change has no shares.
    if !(whole > 1e-24 * mean * mean) {
        return out;
    }
    let mut place = vec![0.0; inputs];
    for i in 0..inputs {
        let (mut own, mut total) = (0.0, 0.0);
        for (n, p) in both.iter().enumerate() {
            place.copy_from_slice(&p[..inputs]);
            place[i] = p[inputs + i];
            let v = f(&place);
            own += (second[n] - v).powi(2);
            total += (first[n] - v).powi(2);
        }
        out.own[i] = (1.0 - own / (count * whole)).clamp(0.0, 1.0);
        out.total[i] = (total / (count * whole)).clamp(0.0, 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Ishigami's function, whose shares are known in closed form: with
    /// a = 7 and b = 0.1 the variance is a²/8 + bπ⁴/5 + b²π⁸/18 + 1/2.
    #[test]
    fn the_shares_of_a_known_function() {
        let f = |p: &[f64]| {
            let x = |i: usize| PI * (2.0 * p[i] - 1.0);
            x(0).sin() * (1.0 + 0.1 * x(2).powi(4)) + 7.0 * x(1).sin().powi(2)
        };
        let s = shares(&f, 3, 1);
        let known = [(0.3139, 0.5576), (0.4424, 0.4424), (0.0, 0.2437)];
        for (i, (own, total)) in known.into_iter().enumerate() {
            assert!((s.own[i] - own).abs() < 0.03, "{i}: {}", s.own[i]);
            assert!((s.total[i] - total).abs() < 0.03, "{i}: {}", s.total[i]);
        }
    }

    #[test]
    fn a_value_that_stays_has_no_shares() {
        let s = shares(&|_| 3.0, 2, 1);
        assert_eq!(s.total, [0.0, 0.0]);
    }
}
