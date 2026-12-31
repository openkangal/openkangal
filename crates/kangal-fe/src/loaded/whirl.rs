// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Coriolis forces make of the modes of a structure that turns:
//! pairs that swung in two planes become one that runs with the turning and
//! one that runs against it. Worked out within the modes that are there, so
//! some more than those looked at should be computed.
//!
//! With modal mass 1, `q'' + 2 w c q' + diag(w_k²) q = 0`, `c` skew. In
//! `y = (w_k q, q')` this is `y' = S y` with a skew `S`, so nothing grows or
//! dies out and `-S² = SᵀS` has every `s²` twice.

use super::modes::{LoadedMode, Turning};
use super::parts::PerPair;
use super::LoadedError;
use crate::conditions::vector::cross;
use faer::{Mat, Side};
use kangal_linsolve::SolveError;

/// The Coriolis matrix between the modes.
#[derive(Clone, Debug)]
pub struct Coriolis {
    /// Of the turning, rad/s.
    speed: f64,
    omega: Vec<f64>,
    /// `2 w φ_iᵀ M (a × φ_j)`, row by row.
    values: Vec<f64>,
}

/// A mode of the turning structure, `Re((re + i im) exp(i w t))` as a sum over
/// the modes without Coriolis forces.
#[derive(Clone, Debug)]
pub struct Whirl {
    /// Seen from the turning structure, rad/s.
    pub omega: f64,
    pub re: Vec<f64>,
    pub im: Vec<f64>,
    /// 1: every point runs around the axis with the turning; -1: against it;
    /// between them: on ellipses or lines.
    pub sense: f64,
}

impl Whirl {
    /// The frequency seen from outside of a mode that moves the axis itself
    /// (bending of a shaft, one nodal diameter), rad/s; negative: against the
    /// turning.
    pub fn of_shaft_from_outside(&self, speed: f64) -> f64 {
        self.sense.signum() * self.omega + speed
    }
}

impl Coriolis {
    pub(super) fn new(turning: &Turning, modes: &[LoadedMode], mass: &PerPair) -> Coriolis {
        let n = modes.len();
        let mut values = vec![0.0; n * n];
        for (j, mode) in modes.iter().enumerate() {
            let turned: Vec<f64> = (mode.shape.chunks_exact(3))
                .flat_map(|u| cross(turning.axis.direction, [u[0], u[1], u[2]]))
                .collect();
            let mut force = vec![0.0; turned.len()];
            mass.apply(&turned, &mut force);
            for (i, other) in modes.iter().enumerate() {
                let along: f64 = other.shape.iter().zip(&force).map(|(a, b)| a * b).sum();
                values[i * n + j] = 2.0 * turning.speed * along;
            }
        }
        Coriolis {
            speed: turning.speed,
            omega: modes.iter().map(|m| m.omega2.sqrt()).collect(),
            values,
        }
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        // Skew also after rounding.
        let n = self.omega.len();
        0.5 * (self.values[i * n + j] - self.values[j * n + i])
    }

    /// `S y`.
    fn step(&self, y: &[f64]) -> Vec<f64> {
        let n = self.omega.len();
        let (place, speed) = y.split_at(n);
        let first = self.omega.iter().zip(speed).map(|(w, v)| w * v);
        let second = (0..n).map(|i| {
            let turned: f64 = (0..n).map(|j| self.at(i, j) * speed[j]).sum();
            -self.omega[i] * place[i] - turned
        });
        first.chain(second).collect()
    }

    /// The modes with the Coriolis forces, by rising frequency.
    pub fn whirls(&self) -> Result<Vec<Whirl>, LoadedError> {
        let n = self.omega.len();
        let unit = |k: usize| {
            let mut e = vec![0.0; 2 * n];
            e[k] = 1.0;
            self.step(&e)
        };
        let columns: Vec<Vec<f64>> = (0..2 * n).map(unit).collect();
        let square = Mat::from_fn(2 * n, 2 * n, |i, j| {
            columns[i]
                .iter()
                .zip(&columns[j])
                .map(|(a, b)| a * b)
                .sum::<f64>()
        });
        let eigen =
            (square.self_adjoint_eigen(Side::Lower)).map_err(|_| SolveError::NoConvergence(1.0))?;
        let mut planes: Vec<Vec<f64>> = Vec::with_capacity(2 * n);
        let mut out = Vec::with_capacity(n);
        for e in 0..2 * n {
            if out.len() == n {
                break;
            }
            // Each frequency comes with a plane of two vectors.
            let mut y: Vec<f64> = (0..2 * n).map(|i| eigen.U()[(i, e)]).collect();
            for p in &planes {
                let along: f64 = p.iter().zip(&y).map(|(a, b)| a * b).sum();
                y.iter_mut().zip(p).for_each(|(y, p)| *y -= along * p);
            }
            let length = y.iter().map(|y| y * y).sum::<f64>().sqrt();
            if length < 0.5 {
                continue;
            }
            y.iter_mut().for_each(|y| *y /= length);
            let omega = eigen.S()[e].max(0.0).sqrt();
            if omega == 0.0 {
                return Err(LoadedError::Unstable);
            }
            let after: Vec<f64> = self.step(&y).iter().map(|s| s / omega).collect();
            // y cos(w t) + after sin(w t)
            let place = |v: &[f64], sign: f64| -> Vec<f64> {
                v.iter()
                    .zip(&self.omega)
                    .map(|(v, w)| sign * v / w)
                    .collect()
            };
            let (re, im) = (place(&y[..n], 1.0), place(&after[..n], -1.0));
            let sense = self.sense(&re, &im);
            planes.push(y);
            planes.push(after);
            out.push(Whirl {
                omega,
                re,
                im,
                sense,
            });
        }
        Ok(out)
    }

    /// The area the points run around in, against that of circles as long:
    /// `u × u'` along the axis, weighed with the mass. It is a sum with the
    /// Coriolis matrix.
    fn sense(&self, re: &[f64], im: &[f64]) -> f64 {
        if self.speed == 0.0 {
            return 0.0;
        }
        let row = |i: usize| (0..re.len()).map(|j| self.at(i, j) * re[j]).sum::<f64>();
        let area: f64 = im.iter().enumerate().map(|(i, x)| x * row(i)).sum();
        let size: f64 = re.iter().chain(im).map(|x| x * x).sum();
        -area / (self.speed.abs() * size)
    }
}
