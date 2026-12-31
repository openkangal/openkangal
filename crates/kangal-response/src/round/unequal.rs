// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sectors that are not quite equal. Each has the stiffness of the equal one
//! times `(1 + e_j)²`, `e_j` the part by which it would swing faster alone.
//! Between the waves `a` and `b` this makes
//! `(1 / N) sum_j ((1 + e_j)² - 1) exp(i (d_b - d_a) j t) x_aᴴ K x_b`,
//! so every wave drives the others. It is damped like the rest: a sector that
//! is stiffer has the same part of its own critical damping.

use super::dense::solve;
use super::{driven, RoundModel};
use crate::{Complex, ResponseError};
use std::f64::consts::TAU;

/// More equations than this take too long, frequency by frequency.
const MOST: usize = 600;

/// A wave of the model that runs one way.
#[derive(Clone, Copy)]
struct Running {
    wave: usize,
    back: bool,
    /// Its number with the sign of its way.
    turns: f64,
}

/// The wheel with its deviations under one order.
pub struct Unequal<'a> {
    model: &'a RoundModel,
    all: Vec<Running>,
    /// What does not depend on the frequency.
    still: Vec<Complex>,
    force: Vec<Complex>,
}

impl<'a> Unequal<'a> {
    /// `force` as in [`RoundModel::answer`]; `off`: the part by which each
    /// sector deviates in frequency.
    pub fn new(
        model: &'a RoundModel,
        order: usize,
        force: &[Complex],
        off: &[f64],
    ) -> Result<Unequal<'a>, ResponseError> {
        model.check()?;
        let (count, n) = (model.count, model.waves.len());
        if off.len() != count || off.iter().any(|e| !e.is_finite() || e.abs() >= 0.5) {
            return Err(ResponseError::BadValue("the deviations of the sectors"));
        }
        if force.len() != n || model.elastic.len() != 4 * n * n {
            return Err(ResponseError::BadValue("the products of the waves"));
        }
        let mut all = Vec::new();
        for (wave, w) in model.waves.iter().enumerate() {
            let d = w.diameters as f64;
            let one = |back: bool| Running {
                wave,
                back,
                turns: if back { -d } else { d },
            };
            all.push(one(false));
            if w.diameters != 0 && 2 * w.diameters != count {
                all.push(one(true));
            }
        }
        if all.len() > MOST {
            return Err(ResponseError::BadValue(
                "so many sectors times motions of each number of waves (600 at most)",
            ));
        }
        // The deviations as waves around the wheel, by the difference of two
        // numbers of waves.
        let more: Vec<f64> = off.iter().map(|e| (1.0 + e) * (1.0 + e) - 1.0).collect();
        let around: Vec<Complex> = (0..count)
            .map(|k| {
                let mut sum = Complex::ZERO;
                for (j, e) in more.iter().enumerate() {
                    sum += Complex::turned(TAU * (j * k % count) as f64 / count as f64) * *e;
                }
                sum * (1.0 / count as f64)
            })
            .collect();
        let mut still = Vec::with_capacity(all.len() * all.len());
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                let steps = (b.turns - a.turns).rem_euclid(count as f64) as usize % count;
                let mut v = around[steps] * model.strain(a, b) * model.loss();
                if i == j {
                    v += model.damped(a.wave);
                }
                still.push(v);
            }
        }
        let d = driven(order, count);
        let own = |r: &Running| {
            let fits = model.waves[r.wave].diameters == d.diameters && r.back == d.back;
            if fits {
                force[r.wave]
            } else {
                Complex::ZERO
            }
        };
        Ok(Unequal {
            model,
            force: all.iter().map(own).collect(),
            still,
            all,
        })
    }

    /// The weights of all waves when the wheel is shaken at `omega`, rad/s.
    pub fn answer(&self, omega: f64) -> Result<Vec<Complex>, ResponseError> {
        let n = self.all.len();
        let mut a = self.still.clone();
        for (i, r) in self.all.iter().enumerate() {
            for (j, s) in self.all.iter().enumerate() {
                if r.turns == s.turns {
                    let blown = self.model.blown(r.wave, s.wave, r.back);
                    a[i * n + j] += self.model.whirl(r.wave, s.wave, r.back, omega.into()) - blown;
                }
            }
            a[i * n + i] += Complex::from(-omega * omega);
        }
        solve(a, self.force.clone()).ok_or(ResponseError::BadValue("the waves of the wheel"))
    }

    /// How sector `sector` moves under `weights`, in its own axes: for every
    /// wave of the model the weight of its real part and of its imaginary
    /// one.
    pub fn sector(&self, weights: &[Complex], sector: usize) -> Vec<[Complex; 2]> {
        let mut out = vec![[Complex::ZERO; 2]; self.model.waves.len()];
        let step = TAU / self.model.count as f64;
        for (r, p) in self.all.iter().zip(weights) {
            let here = *p * Complex::turned(r.turns * step * sector as f64);
            let across = if r.back { -1.0 } else { 1.0 };
            let [re, im] = &mut out[r.wave];
            *re += here;
            *im += Complex::I * here * across;
        }
        out
    }
}

impl RoundModel {
    /// `x_aᴴ K x_b` of two waves that run.
    fn strain(&self, a: &Running, b: &Running) -> Complex {
        let at = |i: usize, j: usize| self.elastic[i * 2 * self.waves.len() + j];
        let [s, t] = [a, b].map(|r| if r.back { -1.0 } else { 1.0 });
        let (i, j) = (2 * a.wave, 2 * b.wave);
        Complex::new(
            at(i, j) + s * t * at(i + 1, j + 1),
            t * at(i, j + 1) - s * at(i + 1, j),
        )
    }
}

/// How many times the swing of the equal wheel one sector of an unequal one
/// can reach when each has one way to move, whatever the deviations:
/// `(1 + sqrt(N)) / 2` (Whitehead, J. Mech. Eng. Sci. 8 (1966); in the form of
/// Lee, Castanier and Pierre, AIAA 2005-1990, eq. 37).
pub fn limit(count: usize) -> f64 {
    0.5 * (1.0 + (count as f64).sqrt())
}

/// Deviations of `count` sectors spread by the bell curve with the standard
/// deviation `spread`, about zero. The same `seed` gives the same ones.
pub fn scattered(count: usize, spread: f64, seed: u64) -> Vec<f64> {
    // Marsaglia's xorshift, started away from zero.
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut even = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    // The first numbers after a small seed are alike.
    (0..16).for_each(|_| {
        even();
    });
    let mut one = || (-2.0 * even().ln()).sqrt() * (TAU * even()).cos() * spread;
    // Beyond three times the spread a part is sorted out.
    let mut kept = || loop {
        let e = one();
        if e.abs() <= 3.0 * spread {
            return e;
        }
    };
    (0..count).map(|_| kept()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scattered_deviations_have_their_spread() {
        let all = scattered(4000, 0.01, 7);
        let mean = all.iter().sum::<f64>() / 4000.0;
        let square = all.iter().map(|e| e * e).sum::<f64>() / 4000.0;
        assert!(mean.abs() < 6e-4, "{mean}");
        // Without the ends beyond three spreads: 0.987 of it.
        assert!((square.sqrt() / 0.00987 - 1.0).abs() < 0.04);
        assert_eq!(all, scattered(4000, 0.01, 7));
        assert_ne!(all, scattered(4000, 0.01, 8));
    }
}
