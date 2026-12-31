// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a shaft line twists by itself.

use super::ShaftLine;
use crate::RotorError;
use faer::{Mat, Side};

/// A motion by which the line twists to and fro.
#[derive(Clone, Debug, PartialEq)]
pub struct TwistMode {
    /// rad/s.
    pub omega: f64,
    /// Of the critical damping, from the dampers of the line along this
    /// shape: right while it is small.
    pub damping_ratio: f64,
    /// How far each disc turns, at its own speed; the largest is 1.
    pub shape: Vec<f64>,
}

impl ShaftLine {
    /// The lowest `count` motions, by rising frequency.
    pub fn modes(&self, count: usize) -> Result<Vec<TwistMode>, RotorError> {
        let [inertia, damping, stiffness] = self.matrices()?;
        let n = self.discs.len();
        let bad = |_| RotorError::NoConvergence;
        // The inverse root of the inertia, scaled to a diagonal of 1.
        let scale: Vec<f64> = (0..n).map(|i| inertia[(i, i)].sqrt().recip()).collect();
        let even = Mat::from_fn(n, n, |i, j| scale[i] * inertia[(i, j)] * scale[j]);
        let own = even.self_adjoint_eigen(Side::Lower).map_err(bad)?;
        if !(0..n).all(|k| own.S()[k] > 0.0) {
            return Err(RotorError::BadValue("a disc without inertia"));
        }
        let root = Mat::from_fn(n, n, |i, j| scale[i] * own.U()[(i, j)] / own.S()[j].sqrt());
        let reduced = root.transpose() * &stiffness * &root;
        let eigen = reduced.self_adjoint_eigen(Side::Lower).map_err(bad)?;
        // The first one turns the whole line without twisting it.
        let last = n.min(count.saturating_add(1));
        let mode = |k: usize| {
            let angles: Vec<f64> = (0..n)
                .map(|i| (0..n).map(|j| root[(i, j)] * eigen.U()[(j, k)]).sum())
                .collect();
            let omega = eigen.S()[k].max(0.0).sqrt();
            let mut lost = 0.0;
            for i in 0..n {
                for j in 0..n {
                    lost += angles[i] * damping[(i, j)] * angles[j];
                }
            }
            let turned = angles.iter().zip(&self.discs).map(|(a, d)| a * d.ratio);
            let turned: Vec<f64> = turned.collect();
            let most =
                (turned.iter()).fold(0.0, |m: f64, v| if v.abs() > m.abs() { *v } else { m });
            TwistMode {
                omega,
                damping_ratio: lost / (2.0 * omega),
                shape: turned.iter().map(|v| v / most).collect(),
            }
        };
        let all: Vec<TwistMode> = (1..last).map(mode).collect();
        match all.iter().all(|m| m.omega > 0.0) {
            true => Ok(all),
            false => Err(RotorError::NoConvergence),
        }
    }
}
