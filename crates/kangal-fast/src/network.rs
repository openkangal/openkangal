// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a place warms up, as a row of resistances each with a store beside it
//! (Foster): fitted to the answer to a power that is switched on, then run
//! over any course of power (docs/design/fast-models.md, "Warmth").

use crate::dense::{dot, least_one};
use crate::largest;
use crate::nonneg::nonneg;

/// Times for each factor of ten in the first pass.
const FINE: f64 = 10.0;
/// Neighbours nearer than this factor become one.
const NEAR: f64 = 1.4;
const ROUNDS: usize = 60;
const SETTLED: f64 = 1e-6;
/// The largest change of a logarithm in a round.
const LONGEST: f64 = 0.5;
/// More terms than this tell nothing new.
const MOST: usize = 12;

/// `sum R (1 - exp(-t / tau))`.
#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    /// Rise for each unit of power, the fastest term first.
    pub resistance: Vec<f64>,
    pub time: Vec<f64>,
}

fn risen(t: f64, tau: f64) -> f64 {
    -(-t / tau).exp_m1()
}

/// The power just after `from` and just before `to`, with no point of the
/// course between them.
fn power_in(power: &[[f64; 2]], from: f64, to: f64) -> [f64; 2] {
    let (Some(first), Some(last)) = (power.first(), power.last()) else {
        return [0.0; 2];
    };
    match power.iter().position(|p| p[0] >= to) {
        Some(0) => [first[1]; 2],
        None => [last[1]; 2],
        Some(i) => {
            let ([a, pa], [b, pb]) = (power[i - 1], power[i]);
            [from, to].map(|t| pa + (pb - pa) * (t - a) / (b - a))
        }
    }
}

/// The answers of terms with the times `tau` and a resistance of 1 to a course
/// of power, at each of the moments `at` (rising, none before 0). The power is
/// straight between its points, the first before and the last behind them; two
/// at one time are a jump. Exact for such a course.
pub fn states(tau: &[f64], power: &[[f64; 2]], at: &[f64]) -> Vec<Vec<f64>> {
    let mut x = vec![0.0; tau.len()];
    let mut now = 0.0;
    let mut go = |x: &mut [f64], to: f64| {
        let h = to - now;
        if h > 0.0 {
            let [p0, p1] = power_in(power, now, to);
            for (x, tau) in x.iter_mut().zip(tau) {
                let left = (-h / tau).exp();
                let mean = risen(h, *tau) * tau / h;
                *x = left * *x + p0 * (mean - left) + p1 * (1.0 - mean);
            }
            now = to;
        }
    };
    let mut points = power.iter().map(|p| p[0]).peekable();
    let mut out = Vec::with_capacity(at.len());
    for to in at {
        while let Some(t) = points.next_if(|t| t < to) {
            go(&mut x, t);
        }
        go(&mut x, *to);
        out.push(x.clone());
    }
    out
}

impl Network {
    /// Fitted to `answer`: moments above 0, rising, and the rise for a unit of
    /// power that is on since 0. The largest error is to be not above `wished`
    /// of the largest rise; so many terms as that needs, not more than
    /// `most`. None: it does not rise, or there are too few moments.
    pub fn fit(answer: &[[f64; 2]], wished: f64, most: usize) -> Option<Network> {
        let most = most.min(MOST).min((answer.len().max(1) - 1) / 2);
        let top = answer.iter().map(|p| p[1]).fold(0.0, f64::max);
        let (first, last) = (answer.first()?[0], answer.last()?[0]);
        if !(top > 0.0 && first > 0.0 && last > first && most > 0) {
            return None;
        }
        let fit = Fitting {
            answer,
            weights: answer.iter().map(|p| 1.0 / p[1].max(0.01 * top)).collect(),
        };
        let mut own = fit.freed(fit.on_a_grid(0.5 * first, last)?);
        let mut off = fit.largest_error(&own);
        while own.time.len() > 1 {
            let least = (0..own.time.len())
                .min_by(|a, b| own.resistance[*a].total_cmp(&own.resistance[*b]))?;
            let mut fewer = own.clone();
            fewer.resistance.remove(least);
            fewer.time.remove(least);
            let fewer = fit.freed(fewer);
            let error = fit.largest_error(&fewer);
            if own.time.len() <= most && error > off.max(wished * top) {
                break;
            }
            (own, off) = (fewer, error);
        }
        let mut order: Vec<usize> = (0..own.time.len()).collect();
        order.sort_by(|a, b| own.time[*a].total_cmp(&own.time[*b]));
        Some(Network {
            resistance: order.iter().map(|i| own.resistance[*i]).collect(),
            time: order.iter().map(|i| own.time[*i]).collect(),
        })
    }

    /// The rise at `t` for a unit of power that is on since 0.
    pub fn rise(&self, t: f64) -> f64 {
        let both = self.resistance.iter().zip(&self.time);
        both.map(|(r, tau)| r * risen(t, *tau)).sum()
    }

    /// The rise under a course of power, as [`states`] takes it.
    pub fn course(&self, power: &[[f64; 2]], at: &[f64]) -> Vec<f64> {
        let all = states(&self.time, power, at);
        all.iter().map(|x| dot(x, &self.resistance)).collect()
    }

    /// The rise when the power stays on for good.
    pub fn whole(&self) -> f64 {
        self.resistance.iter().sum()
    }
}

struct Fitting<'a> {
    answer: &'a [[f64; 2]],
    weights: Vec<f64>,
}

impl Fitting<'_> {
    /// The largest error, not weighed.
    fn largest_error(&self, n: &Network) -> f64 {
        largest(self.answer.iter().map(|p| n.rise(p[0]) - p[1]))
    }

    /// Of many times those that count, neighbours joined.
    fn on_a_grid(&self, from: f64, to: f64) -> Option<Network> {
        let count = (FINE * (to / from).log10()).ceil().max(1.0) as usize;
        let of = |i: usize| from * (to / from).powf(i as f64 / count as f64);
        let grid: Vec<f64> = (0..=count).map(of).collect();
        let both = || self.answer.iter().zip(&self.weights);
        let row = |(p, w): (&[f64; 2], &f64)| grid.iter().map(|t| w * risen(p[0], *t)).collect();
        let rows: Vec<Vec<f64>> = both().map(row).collect();
        let b: Vec<f64> = both().map(|(p, w)| w * p[1]).collect();
        let found = nonneg(&rows, &b)?;
        let mut out = Network {
            resistance: Vec::new(),
            time: Vec::new(),
        };
        let mut before = 0.0;
        for (r, tau) in found.iter().zip(&grid).filter(|(r, _)| **r > 0.0) {
            match (out.resistance.last_mut(), out.time.last_mut()) {
                (Some(own), Some(time)) if *tau < NEAR * before => {
                    let part = r / (*own + r);
                    *time = (time.ln() * (1.0 - part) + tau.ln() * part).exp();
                    *own += r;
                }
                _ => {
                    out.resistance.push(*r);
                    out.time.push(*tau);
                }
            }
            before = *tau;
        }
        (!out.time.is_empty()).then_some(out)
    }

    fn misses(&self, n: &Network) -> Vec<f64> {
        let both = self.answer.iter().zip(&self.weights);
        both.map(|(p, w)| w * (n.rise(p[0]) - p[1])).collect()
    }

    /// All resistances and times moved at once, by their logarithms (damped
    /// least squares).
    fn freed(&self, mut own: Network) -> Network {
        let terms = own.time.len();
        let mut misses = self.misses(&own);
        let mut damping = 1e-6;
        for _ in 0..ROUNDS {
            let slopes = |(p, w): (&[f64; 2], &f64)| {
                let both = own.resistance.iter().zip(&own.time);
                let by_size = both.clone().map(|(r, tau)| w * r * risen(p[0], *tau));
                let by_time = both.map(|(r, tau)| -w * r * (-p[0] / tau).exp() * p[0] / tau);
                by_size.chain(by_time).collect::<Vec<f64>>()
            };
            let mut rows: Vec<Vec<f64>> =
                self.answer.iter().zip(&self.weights).map(slopes).collect();
            let size = |c: usize| rows.iter().map(|r| r[c] * r[c]).sum::<f64>();
            let sizes: Vec<f64> = (0..2 * terms).map(size).collect();
            let whole = largest(sizes.iter().copied());
            for (c, s) in sizes.iter().enumerate() {
                // A little of the whole too: a term can lose all its slope.
                let mut row = vec![0.0; 2 * terms];
                row[c] = (damping * (s + 1e-9 * whole)).sqrt();
                rows.push(row);
            }
            let mut b: Vec<f64> = misses.iter().map(|m| -m).collect();
            b.resize(rows.len(), 0.0);
            let Some(step) = least_one(&rows, &b) else {
                break;
            };
            let long = largest(step.iter().copied());
            let part = (LONGEST / long).min(1.0);
            let moved = |v: &[f64], d: &[f64]| -> Vec<f64> {
                v.iter().zip(d).map(|(v, d)| v * (part * d).exp()).collect()
            };
            let next = Network {
                resistance: moved(&own.resistance, &step[..terms]),
                time: moved(&own.time, &step[terms..]),
            };
            let left = self.misses(&next);
            if dot(&left, &left) <= dot(&misses, &misses) {
                (own, misses) = (next, left);
                damping = (0.1 * damping).max(1e-12);
                if long < SETTLED {
                    break;
                }
            } else {
                damping *= 10.0;
                if damping > 1e6 {
                    break;
                }
            }
        }
        own
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// A slab of 10 mm, 100 mm², 0.05 W/(mm K), 0.0025 J/(mm³ K): power into
    /// one face, the other held. The series of its answer.
    pub(crate) fn slab(terms: usize) -> Network {
        let (l, k, c, area) = (10.0, 0.05, 0.0025, 100.0);
        let odd = |n: usize| PI * (2 * n + 1) as f64;
        let mut resistance: Vec<f64> = (0..terms)
            .map(|n| 8.0 * l / (k * area) / odd(n).powi(2))
            .collect();
        // What the terms left out give is there at once.
        resistance[terms - 1] += l / (k * area) - resistance.iter().sum::<f64>();
        Network {
            resistance,
            time: (0..terms)
                .map(|n| 4.0 * c * l * l / k / odd(n).powi(2))
                .collect(),
        }
    }

    pub(crate) fn even_steps(from: f64, to: f64, count: usize) -> Vec<f64> {
        let part = |i: usize| i as f64 / (count - 1) as f64;
        (0..count)
            .map(|i| from * (to / from).powf(part(i)))
            .collect()
    }

    #[test]
    fn a_slab_becomes_few_terms_that_foretell_another_course() {
        let own = slab(2000);
        for (t, z) in [(0.1, 0.319_154), (1.0, 1.008_176), (5.0, 1.862_519)] {
            assert!((own.rise(t) - z).abs() < 1e-6, "{}", own.rise(t));
        }
        let times = even_steps(1e-3, 60.0, 121);
        let answer: Vec<[f64; 2]> = times.iter().map(|t| [*t, own.rise(*t)]).collect();
        let few = Network::fit(&answer, 1e-3, 12).unwrap();
        assert!(few.time.len() <= 8, "{few:?}");
        let off = largest(answer.iter().map(|p| few.rise(p[0]) - p[1]));
        assert!(off < 1e-3 * 2.0, "{off}");
        assert!((few.whole() - 2.0).abs() < 2e-3);
        // Up to 20 W in 2 s, held to 5 s, then 5 W.
        let power = [[0.0, 0.0], [2.0, 20.0], [5.0, 20.0], [5.0, 5.0]];
        let at = [2.0, 5.0, 12.0];
        let known = [18.911, 35.311, 10.620];
        let whole = own.course(&power, &at);
        for ((k, w), f) in known.iter().zip(&whole).zip(few.course(&power, &at)) {
            assert!((k - w).abs() < 1e-3, "{w} for {k}");
            assert!((f - w).abs() < 2e-3 * 35.3, "{f} for {w}");
        }
        // More moments on the way change nothing.
        let fine: Vec<f64> = (1..=48).map(|i| 0.25 * f64::from(i)).collect();
        let last = few.course(&power, &fine)[47];
        assert!((last - few.course(&power, &at)[2]).abs() < 1e-12 * 35.3);
    }

    #[test]
    fn what_does_not_rise_has_no_network() {
        let flat: Vec<[f64; 2]> = (1..20).map(|i| [f64::from(i), 0.0]).collect();
        assert_eq!(Network::fit(&flat, 0.01, 8), None);
        assert_eq!(Network::fit(&[[1.0, 1.0], [2.0, 1.5]], 0.01, 8), None);
    }
}
