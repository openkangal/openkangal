// SPDX-License-Identifier: AGPL-3.0-or-later
//! A motion a drive follows: a value over time with its first and second
//! derivative. A formula gives only the value; its derivatives are then taken
//! from five values beside each other (weights: Fornberg, "Generation of
//! finite difference formulas on arbitrarily spaced grids", 1988).

use std::fmt;
use std::sync::Arc;

type Three = dyn Fn(f64) -> [f64; 3] + Send + Sync;

/// A value over time.
#[derive(Clone)]
pub struct Law(Arc<Three>);

/// How many values a derivative is taken from.
const POINTS: usize = 5;
/// How far they are apart: this part of the time, at most so many seconds.
const APART: f64 = 1e-4;
const FURTHEST: f64 = 1e-3;

impl Law {
    /// A law that knows its derivatives: value, speed and acceleration.
    pub fn new(of: impl Fn(f64) -> [f64; 3] + Send + Sync + 'static) -> Law {
        Law(Arc::new(of))
    }

    /// `at` all the time.
    pub fn still(at: f64) -> Law {
        Law::new(move |_| [at, 0.0, 0.0])
    }

    /// From `at` on with an even speed.
    pub fn even(at: f64, speed: f64) -> Law {
        Law::new(move |t| [at + speed * t, speed, 0.0])
    }

    /// A formula of the time, asked for nothing outside 0 to `end`.
    pub fn of_values(value: impl Fn(f64) -> f64 + Send + Sync + 'static, end: f64) -> Law {
        let h = (APART * end).min(FURTHEST);
        let weights: [[[f64; POINTS]; 3]; POINTS] = std::array::from_fn(weights);
        Law::new(move |t| {
            // The time is one of the points, the middle one where it can be.
            let room = |time: f64| ((time / h).floor().max(0.0) as usize).min(POINTS - 1);
            let least = POINTS - 1 - room(end - t);
            let own = (POINTS / 2).max(least).min(room(t));
            let values: [f64; POINTS] =
                std::array::from_fn(|i| value(t + (i as f64 - own as f64) * h));
            let sum = |k: usize| -> f64 {
                let w = &weights[own][k];
                w.iter().zip(&values).map(|(w, v)| w * v).sum()
            };
            [values[own], sum(1) / h, sum(2) / (h * h)]
        })
    }

    /// Value, speed and acceleration at `t`.
    pub fn at(&self, t: f64) -> [f64; 3] {
        (self.0)(t)
    }
}

impl fmt::Debug for Law {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Law(from {:?})", self.at(0.0))
    }
}

/// The weights of the values at 0, 1, ... for the value and its first two
/// derivatives at point `own`.
fn weights(own: usize) -> [[f64; POINTS]; 3] {
    let z = own as f64;
    let mut c = [[0.0; POINTS]; 3];
    c[0][0] = 1.0;
    let (mut c1, mut c4) = (1.0, -z);
    for i in 1..POINTS {
        let most = i.min(2);
        let (mut c2, c5) = (1.0, c4);
        c4 = i as f64 - z;
        for j in 0..i {
            let c3 = (i - j) as f64;
            c2 *= c3;
            if j == i - 1 {
                for k in (1..=most).rev() {
                    c[k][i] = c1 * (k as f64 * c[k - 1][i - 1] - c5 * c[k][i - 1]) / c2;
                }
                c[0][i] = -c1 * c5 * c[0][i - 1] / c2;
            }
            for k in (1..=most).rev() {
                c[k][j] = (c4 * c[k][j] - k as f64 * c[k - 1][j]) / c3;
            }
            c[0][j] = c4 * c[0][j] / c3;
        }
        c1 = c2;
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weights_of_the_middle_are_the_known_ones() {
        let [_, first, second] = weights(2);
        let known = [1.0, -8.0, 0.0, 8.0, -1.0].map(|v| v / 12.0);
        let bent = [-1.0, 16.0, -30.0, 16.0, -1.0].map(|v| v / 12.0);
        for i in 0..POINTS {
            assert!((first[i] - known[i]).abs() < 1e-14);
            assert!((second[i] - bent[i]).abs() < 1e-14);
        }
    }

    #[test]
    fn a_formula_has_its_derivatives_up_to_both_ends() {
        let w = 7.0;
        // Asked outside its time it gives no number.
        let of = move |t: f64| {
            if (-1e-12..=2.0 + 1e-12).contains(&t) {
                (w * t).sin()
            } else {
                f64::NAN
            }
        };
        let law = Law::of_values(of, 2.0);
        for t in [0.0, 1e-4, 3e-4, 0.7, 2.0 - 3e-4, 2.0 - 1e-4, 2.0] {
            let [v, s, a] = law.at(t);
            assert!((v - (w * t).sin()).abs() < 1e-14, "{t}");
            assert!((s - w * (w * t).cos()).abs() < 1e-7, "{t}: {s}");
            assert!((a + w * w * (w * t).sin()).abs() < 1e-3, "{t}: {a}");
        }
    }
}
