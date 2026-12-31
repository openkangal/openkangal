// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modes as single masses on springs.

use crate::{Complex, Damping, ResponseError};
use std::f64::consts::TAU;

/// Natural frequencies with their damping.
#[derive(Clone, Debug)]
pub struct Modes {
    /// rad/s.
    omega: Vec<f64>,
    viscous: Vec<f64>,
    structural: f64,
}

impl Modes {
    /// From natural frequencies in Hz; 0 for a motion nothing holds.
    pub fn new(frequencies: &[f64], damping: &Damping) -> Result<Modes, ResponseError> {
        damping.check()?;
        if frequencies.is_empty() {
            return Err(ResponseError::BadValue("a list without modes"));
        }
        if !frequencies.iter().all(|f| *f >= 0.0 && f.is_finite()) {
            return Err(ResponseError::BadValue("a natural frequency"));
        }
        let omega: Vec<f64> = frequencies.iter().map(|f| TAU * f).collect();
        let of = |(k, w): (usize, &f64)| damping.viscous(k, *w);
        Ok(Modes {
            viscous: omega.iter().enumerate().map(of).collect(),
            omega,
            structural: damping.structural,
        })
    }

    pub fn len(&self) -> usize {
        self.omega.len()
    }

    pub fn is_empty(&self) -> bool {
        self.omega.is_empty()
    }

    /// Hz.
    pub fn frequency(&self, k: usize) -> f64 {
        self.omega[k] / TAU
    }

    /// Hz.
    pub fn highest(&self) -> f64 {
        self.omega.iter().copied().fold(0.0, f64::max) / TAU
    }

    /// The damping ratio of mode `k`, all kinds together.
    pub fn ratio(&self, k: usize) -> f64 {
        self.viscous[k] + 0.5 * self.structural
    }

    pub(crate) fn omega(&self, k: usize) -> f64 {
        self.omega[k]
    }

    /// The viscous damping force of mode `k` at the speed 1.
    pub(crate) fn viscous_rate(&self, k: usize) -> f64 {
        2.0 * self.viscous[k] * self.omega[k]
    }

    /// The complex stiffness over the real one.
    pub(crate) fn loss(&self) -> Complex {
        Complex::new(1.0, self.structural)
    }

    /// The displacement of mode `k` under a force of 1 that swings with
    /// `omega`, rad/s. `None` when nothing bounds it.
    pub fn transfer(&self, k: usize, omega: f64) -> Option<Complex> {
        let own = self.omega[k];
        let stiff = self.loss() * (own * own);
        let rest = Complex::new(-omega * omega, self.viscous_rate(k) * omega);
        let below = stiff + rest;
        (below.amplitude() > 1e-12 * own * own).then(|| Complex::ONE / below)
    }
}
