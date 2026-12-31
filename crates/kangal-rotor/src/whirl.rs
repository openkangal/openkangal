// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a rotor whirls by itself at one speed.
//!
//! The quadratic problem `(s² M + s C + K) x = 0` is written in the modes of
//! the rotor at rest without damping, `u = P q` with `Pᵀ M P = 1` and
//! `Pᵀ K0 P = W²`. In `y = (W q, q')` its matrix is
//! `[0, W; -W - D W⁻¹, -Pᵀ C P]`, `D` what the stiffness has beside `K0`: no
//! entry is larger than the highest frequency, so the low ones keep their
//! digits.

use crate::matrices::Matrices;
use crate::{Rotor, RotorError};
use faer::{Mat, Side};
use kangal_response::Complex;

/// A whirling motion `Re(shape exp((growth + i omega) t))`.
#[derive(Clone, Debug)]
pub struct Whirl {
    /// rad/s, above zero.
    pub omega: f64,
    /// 1/s: below zero it dies out, above zero it grows.
    pub growth: f64,
    /// 1: circles with the turning; -1: against it; between them ellipses.
    pub sense: f64,
    /// `x` and `y` at every station, the longest 1. A housing goes along and
    /// is not told.
    pub shape: Vec<[Complex; 2]>,
    /// What is left of the equations over their largest part.
    pub remainder: f64,
}

impl Whirl {
    /// Of the critical damping.
    pub fn damping_ratio(&self) -> f64 {
        -self.growth / self.omega.hypot(self.growth)
    }

    /// The logarithm of the amplitude over that of a turn later.
    pub fn decrement(&self) -> f64 {
        -std::f64::consts::TAU * self.growth / self.omega
    }
}

/// Unknowns of the modes at rest that are kept: more than a rotor of fifty
/// stations has.
const KEPT: usize = 200;
/// A stiffness below this part of the largest one holds nothing.
const NOTHING: f64 = 1e-13;
/// Below this frequency over its decay a motion creeps.
const CREEP: f64 = 0.1;
/// Modes this much stiffer than the first (squares of the frequencies) are
/// left out: they add no motion that could be seen.
const STIFF: f64 = 1e-12;

/// The modes at rest: columns `P` and their frequencies `W`.
pub(crate) struct AtRest {
    pub p: Mat<f64>,
    pub omega: Vec<f64>,
}

impl AtRest {
    pub fn of(m: &Matrices) -> Result<AtRest, RotorError> {
        let n = m.mass.nrows();
        let bad = |_| RotorError::NoConvergence;
        // The stiffness scaled to a diagonal of 1 and its inverse root. Solved
        // as `P^T M P = 1 / W²`, so the lowest modes are the largest values and
        // stay exact beside parts of nearly no mass.
        let scale: Vec<f64> = (0..n).map(|i| m.stiffness[(i, i)].sqrt().recip()).collect();
        if !scale.iter().all(|s| s.is_finite()) {
            return Err(RotorError::NotHeld);
        }
        let even = Mat::from_fn(n, n, |i, j| {
            0.5 * scale[i] * (m.stiffness[(i, j)] + m.stiffness[(j, i)]) * scale[j]
        });
        let stiffness = even.self_adjoint_eigen(Side::Lower).map_err(bad)?;
        let value = |k: usize| stiffness.S()[k];
        if !(value(0) > NOTHING * value(n - 1)) {
            return Err(RotorError::NotHeld);
        }
        let root = Mat::from_fn(n, n, |i, j| {
            scale[i] * stiffness.U()[(i, j)] / value(j).sqrt()
        });
        let reduced = root.transpose() * &m.mass * &root;
        let eigen = reduced.self_adjoint_eigen(Side::Lower).map_err(bad)?;
        // By falling value: the lowest frequency first.
        let theta = |k: usize| eigen.S()[n - 1 - k];
        let kept = (0..n.min(KEPT)).take_while(|&k| theta(k) > STIFF * theta(0));
        let kept = kept.count();
        if kept == 0 {
            return Err(RotorError::BadValue("a rotor without mass"));
        }
        let own = Mat::from_fn(n, kept, |i, k| eigen.U()[(i, n - 1 - k)] / theta(k).sqrt());
        Ok(AtRest {
            p: &root * own,
            omega: (0..kept).map(|k| theta(k).sqrt().recip()).collect(),
        })
    }
}

impl Rotor {
    /// The whirling motions at `speed` by rising frequency, at most `count`.
    /// Motions that creep back without swinging are left out, also those that
    /// only seem to circle because the creeping shaft turns (damping above
    /// 0.995 of the critical one).
    pub fn whirls(&self, speed: f64, count: usize) -> Result<Vec<Whirl>, RotorError> {
        let m = self.matrices(speed)?;
        let rest = AtRest::of(&m)?;
        let (n, r) = (m.mass.nrows(), rest.omega.len());
        let damping = rest.p.transpose() * &m.damping * &rest.p;
        // The part of the stiffness that is not symmetric.
        let skew = Mat::from_fn(n, n, |i, j| {
            0.5 * (m.stiffness[(i, j)] - m.stiffness[(j, i)])
        });
        let more = rest.p.transpose() * &skew * &rest.p;
        let w = &rest.omega;
        let a = Mat::from_fn(2 * r, 2 * r, |i, j| match (i < r, j < r) {
            (true, true) => 0.0,
            (true, false) => f64::from(u8::from(i == j - r)) * w[i],
            (false, true) => -f64::from(u8::from(i - r == j)) * w[j] - more[(i - r, j)] / w[j],
            (false, false) => -damping[(i - r, j - r)],
        });
        let eigen = a.eigen().map_err(|_| RotorError::NoConvergence)?;
        let mut found: Vec<(usize, f64, f64)> = (0..2 * r)
            .map(|k| (k, eigen.S()[k].re, eigen.S()[k].im))
            .filter(|(_, growth, omega)| *omega > (1e-9 * w[0]).max(CREEP * growth.abs()))
            .collect();
        found.sort_by(|a, b| a.2.total_cmp(&b.2));
        found.truncate(count);
        let whirl = |(k, growth, omega): (usize, f64, f64)| {
            let part = |i: usize| {
                let v = eigen.U()[(i, k)];
                Complex::new(v.re, v.im) * (1.0 / w[i])
            };
            let q: Vec<Complex> = (0..r).map(part).collect();
            let all = (0..n).map(|i| {
                let mut sum = Complex::ZERO;
                for (j, q) in q.iter().enumerate() {
                    sum += *q * rest.p[(i, j)];
                }
                sum
            });
            describe(&m, all.collect(), growth, omega)
        };
        Ok(found.into_iter().map(whirl).collect())
    }
}

fn describe(m: &Matrices, mut all: Vec<Complex>, growth: f64, omega: f64) -> Whirl {
    /// Below this part of the way of its housing the shaft stands still.
    const STILL: f64 = 1e-9;
    let n = m.plane;
    let size = |x: Complex, y: Complex| x.amplitude().hypot(y.amplitude());
    let largest = (0..n / 2)
        .map(|s| size(all[2 * s], all[n + 2 * s]))
        .fold(0.0, f64::max);
    let under = all[2 * n..].iter().map(|x| x.amplitude());
    let largest = largest.max(STILL * under.fold(0.0, kangal_field::larger));
    all.iter_mut().for_each(|x| *x = *x * (1.0 / largest));
    let shape: Vec<[Complex; 2]> = (0..n / 2).map(|s| [all[2 * s], all[n + 2 * s]]).collect();
    // The part of the circle with the turning less that against it.
    let (mut turned, mut whole) = (0.0, 0.0);
    for [x, y] in &shape {
        turned += 2.0 * (x.im * y.re - x.re * y.im);
        whole += x.along(*x) + y.along(*y);
    }
    let s = Complex::new(growth, omega);
    let (mut left, mut most) = (0.0f64, 0.0f64);
    for i in 0..all.len() {
        let mut parts = [Complex::ZERO; 3];
        for (j, x) in all.iter().enumerate() {
            parts[0] += *x * m.mass[(i, j)];
            parts[1] += *x * m.damping[(i, j)];
            parts[2] += *x * m.stiffness[(i, j)];
        }
        let parts = [parts[0] * s * s, parts[1] * s, parts[2]];
        left += (parts[0] + parts[1] + parts[2]).amplitude().powi(2);
        most += parts
            .iter()
            .map(|p| p.amplitude().powi(2))
            .fold(0.0, f64::max);
    }
    Whirl {
        omega,
        growth,
        sense: turned / whole,
        shape,
        // A free shaft at rest has nothing at work and nothing left over.
        remainder: if left == 0.0 {
            0.0
        } else {
            (left / most).sqrt()
        },
    }
}

/// How alike two motions are, 0 to 1.
pub(crate) fn alike(a: &Whirl, b: &Whirl) -> f64 {
    let mut both = Complex::ZERO;
    for (x, y) in a.shape.iter().flatten().zip(b.shape.iter().flatten()) {
        both += Complex::new(x.along(*y), x.im * y.re - x.re * y.im);
    }
    let own = |w: &Whirl| w.shape.iter().flatten().map(|x| x.along(*x)).sum::<f64>();
    both.along(both) / (own(a) * own(b))
}
