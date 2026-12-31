// SPDX-License-Identifier: AGPL-3.0-or-later
//! The push of the sound back on the body that sends it out: in a liquid it
//! makes a light body heavier and damps it. The body is known by its natural
//! motions, the fluid by the products of the patterns a [`Transfer`] holds.
//! Design: `docs/design/sound.md`, "The push back".

use super::transfer::{Swing, Transfer};
use crate::SoundError;
use kangal_linsolve::{c64, largest_pairs, DenseLu, Pencil, SolveError};
use std::f64::consts::TAU;

/// Rounds in which the added mass is read at the frequency found last.
const ROUNDS: usize = 4;

impl Transfer {
    /// The swing with the push of the fluid. `dry` is the one without, and
    /// `gives` how far a force of one along each pattern moves the body along
    /// it at that frequency; zero for a pattern that is imposed from outside.
    pub fn pushed(&self, dry: &Swing, gives: &[c64]) -> Result<Swing, SoundError> {
        let n = self.patterns();
        if dry.weights.len() != n || gives.len() != n {
            return Err(SoundError::BadValue("the number of patterns".into()));
        }
        let products = self.products(dry.frequency)?;
        // A velocity is the displacement times this.
        let turn = c64::new(0.0, TAU * dry.frequency);
        // Column `i`: what the pressure of pattern `i` does to all others.
        let mut matrix = vec![c64::default(); n * n];
        for i in 0..n {
            for j in 0..n {
                matrix[i * n + j] = gives[j] * turn * products[i * n + j];
            }
            matrix[i * n + i] += 1.0;
        }
        let mut weights = dry.weights.clone();
        DenseLu::factor(matrix, n, &kangal_linsolve::never)?.solve(&mut weights)?;
        Ok(Swing {
            frequency: dry.frequency,
            weights,
        })
    }

    /// The natural frequencies in the fluid, rising, of a body whose first
    /// patterns are its natural motions with a modal mass of one and the
    /// `natural` frequencies without it. Losses to the sound are left out.
    /// Outside the range of the transfer the mass of the fluid at its end is
    /// taken.
    pub fn natural(&self, natural: &[f64]) -> Result<Vec<f64>, SoundError> {
        let n = natural.len();
        if n > self.patterns() || !natural.iter().all(|f| *f > 0.0 && f.is_finite()) {
            return Err(SoundError::BadValue("the natural frequencies".into()));
        }
        let mut out = natural.to_vec();
        for (k, own) in out.iter_mut().enumerate() {
            for _ in 0..ROUNDS {
                let [low, high] = self.range();
                let at = own.clamp(low, high);
                let heavy = Heavy::of(self, natural, at)?;
                let pairs = largest_pairs(&heavy, &[], k + 1, &kangal_linsolve::never)?;
                let theta = pairs.get(k).map_or(0.0, |p| p.theta);
                if !(theta > 0.0) {
                    return Err(SolveError::NotPositiveDefinite.into());
                }
                let next = 1.0 / (TAU * theta.sqrt());
                let near = (next / *own - 1.0).abs() < 1e-6;
                *own = next;
                if near {
                    break;
                }
            }
        }
        out.sort_by(f64::total_cmp);
        Ok(out)
    }
}

/// The body with the mass of the fluid that goes along with it.
struct Heavy {
    /// rad/s, squared.
    stiffness: Vec<f64>,
    /// By rows.
    mass: Vec<f64>,
}

impl Heavy {
    fn of(transfer: &Transfer, natural: &[f64], frequency: f64) -> Result<Heavy, SoundError> {
        let (n, all) = (natural.len(), transfer.patterns());
        let products = transfer.products(frequency)?;
        let w = TAU * frequency;
        // A pressure `j w m` on the velocity is a mass; both halves should be
        // the same and are made so.
        let of =
            |i: usize, j: usize| 0.5 * (products[i * all + j].im + products[j * all + i].im) / w;
        let entry = |at: usize| {
            let (i, j) = (at / n, at % n);
            of(i, j) + if i == j { 1.0 } else { 0.0 }
        };
        Ok(Heavy {
            stiffness: natural.iter().map(|f| (TAU * f).powi(2)).collect(),
            mass: (0..n * n).map(entry).collect(),
        })
    }
}

impl Pencil for Heavy {
    fn size(&self) -> usize {
        self.stiffness.len()
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        Ok(b.iter().zip(&self.stiffness).map(|(b, k)| b / k).collect())
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        let rows = self.mass.chunks_exact(x.len());
        for (y, row) in y.iter_mut().zip(rows) {
            *y = row.iter().zip(x).map(|(m, x)| m * x).sum();
        }
    }
}

#[cfg(test)]
#[path = "pushed_tests.rs"]
mod tests;
