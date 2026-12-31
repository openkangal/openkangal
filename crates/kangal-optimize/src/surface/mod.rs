// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth surface through computed values that knows how unsure it is
//! between them.
//!
//! A Gaussian process with a constant mean and a Matérn kernel (ν = 5/2)
//! with a length for each variable; the lengths are those for which the
//! values are most likely (Rasmussen and Williams, "Gaussian Processes for
//! Machine Learning", 2006, chapters 2, 4 and 5). Positive values are fitted
//! by their logarithm where that makes them more likely: a stress over a
//! thickness, but not a squared error that comes near zero.
//!
//! Where the slopes are known the surface follows them too. How far they may
//! be off is found like the lengths, so slopes that scatter count little; those
//! wrong everywhere in the same way are for [`crate::Foretold`] to find.

mod kernel;
mod scale;
#[cfg(test)]
mod tests;

pub(crate) use scale::Column;

use crate::place::{chosen, distance2};
use kernel::{backward, forward, Sites};
use scale::Scale;

#[derive(Clone, Debug)]
pub(crate) struct Surface {
    sites: Sites,
    form: Form,
    factor: Vec<f64>,
    weights: Vec<f64>,
    /// `K⁻¹ 1`, and the sum over the values, for the unsureness of the mean.
    ones: Vec<f64>,
    whole: f64,
    mean: f64,
    variance: f64,
    scale: Scale,
}

/// What the kernel is like.
#[derive(Clone, Debug)]
struct Form {
    /// One over the squared length of each variable.
    rates: Vec<f64>,
    /// How far slopes may be off; without them it means nothing.
    doubt: f64,
}

/// Added to the diagonal for the sake of rounding.
const NUGGET: f64 = 1e-9;

/// A fit with a given form, and how unlikely the numbers are with it.
struct Fit {
    factor: Vec<f64>,
    weights: Vec<f64>,
    ones: Vec<f64>,
    whole: f64,
    mean: f64,
    variance: f64,
    unlikely: f64,
}

fn fit(sites: &Sites, numbers: &[f64], form: &Form, nugget: f64) -> Option<Fit> {
    let (n, all) = (sites.points.len(), numbers.len());
    let factor = sites.factor(&form.rates, nugget, form.doubt)?;
    let solve = |mut b: Vec<f64>| {
        forward(&factor, &mut b);
        backward(&factor, &mut b);
        b
    };
    // The mean is one of the values; slopes have none.
    let mut one = vec![0.0; all];
    one[..n].fill(1.0);
    let ones = solve(one);
    let whole: f64 = ones[..n].iter().sum();
    let mean = dot(&ones, numbers) / whole;
    let mut away = numbers.to_vec();
    away[..n].iter_mut().for_each(|v| *v -= mean);
    let weights = solve(away.clone());
    let variance = (dot(&away, &weights) / all as f64).max(1e-14);
    let spread: f64 = (0..all).map(|r| factor[r * all + r].ln()).sum();
    // Lengths far beyond the range are all alike: keep them near.
    let tame: f64 = form.rates.iter().map(|r| 0.02 * r.ln().powi(2)).sum();
    Some(Fit {
        unlikely: 0.5 * all as f64 * variance.ln() + spread + tame,
        factor,
        weights,
        ones,
        whole,
        mean,
        variance,
    })
}

/// Bounds of the logarithm of a rate: lengths from 0.05 to 10 ranges.
const RATES: (f64, f64) = (-4.6, 6.0);
/// And of the doubt: from next to none to slopes that say nothing.
const DOUBT: (f64, f64) = (-11.0, 7.0);

impl Form {
    fn read(logs: &[f64], dims: usize) -> Form {
        Form {
            rates: logs[..dims].iter().map(|l| l.exp()).collect(),
            doubt: logs.get(dims).map_or(1.0, |l| l.exp()),
        }
    }

    fn logs(&self, has_slopes: bool) -> Vec<f64> {
        let rates = self.rates.iter().map(|r| r.ln());
        rates.chain(has_slopes.then(|| self.doubt.ln())).collect()
    }
}

impl Surface {
    /// Fits `of` at `points` (parts of the ranges; the slopes too are for the
    /// whole range). `near`: a surface fitted before, whose lengths are a good
    /// start.
    pub fn new(points: &[Vec<f64>], of: Column, near: Option<&Surface>) -> Surface {
        let plain = Surface::scaled(points, of, near, Scale::of(of.values, false));
        if of.values.iter().any(|v| *v <= 0.0) {
            return plain.1;
        }
        let bent = Surface::scaled(points, of, near, Scale::of(of.values, true));
        if bent.0 < plain.0 {
            bent.1
        } else {
            plain.1
        }
    }

    /// The surface in one scale, and how unlikely the values are with it.
    fn scaled(
        points: &[Vec<f64>],
        of: Column,
        near: Option<&Surface>,
        scale: Scale,
    ) -> (f64, Surface) {
        let dims = points[0].len();
        let is_range = |d: &usize| points.iter().all(|p| chosen(p[*d]).is_none());
        let along: Vec<usize> = (0..dims).filter(is_range).collect();
        let numbers = scale.numbers(of, &along);
        let with_slopes = |n: &usize| of.slopes.get(*n).is_some_and(Option::is_some);
        let sites = Sites {
            points: points.to_vec(),
            sloped: (0..points.len()).filter(with_slopes).collect(),
            along,
        };
        let has_slopes = !(sites.sloped.is_empty() || sites.along.is_empty());
        let start = |rate: f64, doubt: f64| {
            let mut own = vec![rate; dims];
            own.extend(has_slopes.then_some(doubt));
            own
        };
        let mut starts = vec![start(0.0, -4.0), start(2.5, -4.0)];
        if has_slopes {
            starts.push(start(0.0, 2.0));
        }
        if let Some(near) = near {
            starts.insert(0, near.form.logs(has_slopes));
        }
        let unlikely = |logs: &[f64]| {
            let own = fit(&sites, &numbers, &Form::read(logs, dims), NUGGET);
            own.map_or(f64::INFINITY, |f| f.unlikely)
        };
        let within = |d: usize, v: f64| {
            let (low, high) = if d < dims { RATES } else { DOUBT };
            v.clamp(low, high)
        };
        let mut best = (f64::INFINITY, start(0.0, -4.0));
        for start in starts {
            let found = descend(&unlikely, &within, start);
            if found.0 < best.0 {
                best = found;
            }
        }
        let form = Form::read(&best.1, dims);
        let mut nugget = NUGGET;
        let fit = loop {
            match fit(&sites, &numbers, &form, nugget) {
                Some(fit) => break fit,
                None => nugget *= 10.0,
            }
        };
        let unlikely = fit.unlikely + scale.unlikely(of, sites.along.len());
        let surface = Surface {
            sites,
            form,
            factor: fit.factor,
            weights: fit.weights,
            ones: fit.ones,
            whole: fit.whole,
            mean: fit.mean,
            variance: fit.variance,
            scale,
        };
        (unlikely, surface)
    }

    /// The fitted number and its spread, in the surface's own scale.
    pub fn at(&self, p: &[f64]) -> (f64, f64) {
        let mut k = self.kernels(p);
        let mean = self.mean + dot(&k, &self.weights);
        // What the mean itself leaves open (ordinary kriging).
        let open = 1.0 - dot(&k, &self.ones);
        forward(&self.factor, &mut k);
        let left = 1.0 - dot(&k, &k) + open * open / self.whole;
        (mean, (self.variance * left.max(0.0)).sqrt())
    }

    /// The fitted number alone, in the surface's own scale.
    pub fn mean(&self, p: &[f64]) -> f64 {
        self.mean + dot(&self.kernels(p), &self.weights)
    }

    /// The fitted value.
    pub fn value(&self, p: &[f64]) -> f64 {
        self.scale.outwards(self.mean(p))
    }

    /// A value in the surface's own scale.
    pub fn inwards(&self, v: f64) -> f64 {
        self.scale.inwards(v)
    }

    /// A number of the surface's own scale as a value.
    pub fn outwards(&self, v: f64) -> f64 {
        self.scale.outwards(v)
    }

    /// The matrix, by rows, that turns the numbers fitted into what is left of
    /// them: the inverse of the kernel, less what the mean takes. A block of
    /// it solved for the same rows of its product with the numbers gives how
    /// far the surface through the others, with the same lengths, is off there
    /// (Dubrule, "Cross validation of kriging in a unique neighborhood",
    /// 1983). For a surface without slopes.
    pub fn leaving(&self) -> Vec<f64> {
        let all = self.ones.len();
        let mut out = vec![0.0; all * all];
        for c in 0..all {
            let mut b = vec![0.0; all];
            b[c] = 1.0;
            forward(&self.factor, &mut b);
            backward(&self.factor, &mut b);
            for r in 0..all {
                out[r * all + c] = b[r] - self.ones[r] * self.ones[c] / self.whole;
            }
        }
        out
    }

    fn kernels(&self, p: &[f64]) -> Vec<f64> {
        self.sites.beside(&self.form.rates, p)
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The least of `f` by steps along the axes that halve when none helps.
fn descend(
    f: &impl Fn(&[f64]) -> f64,
    within: &impl Fn(usize, f64) -> f64,
    mut at: Vec<f64>,
) -> (f64, Vec<f64>) {
    let mut here = f(&at);
    let mut step = 1.5;
    while step > 0.1 {
        let mut moved = false;
        for d in 0..at.len() {
            for way in [step, -step] {
                let mut there = at.clone();
                there[d] = within(d, at[d] + way);
                let value = f(&there);
                if value < here - 1e-9 {
                    (here, at, moved) = (value, there, true);
                    break;
                }
            }
        }
        if !moved {
            step *= 0.5;
        }
    }
    (here, at)
}

/// How likely a point can be computed, from those that could not: a failed
/// point casts a doubt that reaches halfway to the nearest good one.
pub(crate) fn chance(p: &[f64], good: &[Vec<f64>], failed: &[Vec<f64>]) -> f64 {
    failed
        .iter()
        .map(|f| {
            let nearest = good.iter().map(|g| distance2(f, g)).fold(1.0, f64::min);
            1.0 - (-distance2(p, f) / (0.25 * nearest).max(1e-12)).exp()
        })
        .product()
}
